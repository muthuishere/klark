//! `klark hub serve`: install, start and keep a local klark hub in one line.
//!
//! The hub (klarkhub) is not bundled: the first run downloads the binary that matches klark's
//! own version from the GitHub release, checks its sha256 and runs it as a supervised klark
//! start hook (`[[hooks.start]]`, restart on-failure). Everything for one hub lives in
//! `~/.klark/hubs/<name>/`:
//!
//! ```text
//! hub.env            0600  HUB_ADDR, HUB_DATA_DIR, HUB_MACHINES (the sha256 of this machine's token)
//! first-start.env    0600  HUB_ADMIN_PASSWORD; exists until the first start is healthy, then removed
//! credentials.json   0600  the first-run admin password, for `klark hub creds`
//! run.sh             0700  what the hook runs: loads the env files, execs the pinned klarkhub
//! state.json               port, bind address, machine name, installed version
//! data/                    HUB_DATA_DIR (hub.db, session.key, backup/)
//! serve.log                what each run did, never a secret
//! ```
//!
//! The admin password reaches the hub only on its first start (auth.Seed keeps an existing
//! admin when the variable is unset), so a password changed in the hub stays changed.

use std::io::{IsTerminal, Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::hub_cmd::{Hubs, SavedHub};

const DEFAULT_PORT: u16 = 7470;
const HEALTH_WAIT: Duration = Duration::from_secs(60);
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);

pub const USAGE: &str = "usage: klark hub serve [<name>] [--port 7470] [--lan] [--no-browser] [--json]
       klark hub creds [<name>]          the admin password (on a terminal, outside a klark pane)
       klark hub stop-server [<name>]    stops the hub process, keeps its data (serve starts it again)
       serve installs the hub the first time (downloads klarkhub for this klark version), runs it as
       a klark start hook, links this machine and opens the browser. Later runs reuse it, and after a
       klark update they upgrade it (hub.db is backed up first). <name> defaults to local; the files
       are in ~/.klark/hubs/<name>/. KLARK_HUB_BINARY=/path/to/klarkhub skips the download.";

// ------------------------------------------------------------------ options

#[derive(Debug, Default, PartialEq)]
pub struct ServeOptions {
    pub name: String,
    pub port: Option<u16>,
    pub lan: bool,
    pub no_browser: bool,
    pub json: bool,
}

pub fn parse_serve(args: &[String]) -> Result<ServeOptions, String> {
    let mut o = ServeOptions::default();
    let mut name = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--lan" => o.lan = true,
            "--no-browser" => o.no_browser = true,
            "--json" => o.json = true,
            "--port" => {
                let v = it.next().ok_or("--port needs a value")?;
                o.port = Some(
                    v.parse::<u16>()
                        .ok()
                        .filter(|p| *p > 0)
                        .ok_or(format!("--port {v}: expected 1-65535"))?,
                );
            }
            other if other.starts_with('-') => return Err(format!("unknown argument: {other}")),
            n if name.is_none() => name = Some(n.to_string()),
            extra => return Err(format!("unexpected argument: {extra}")),
        }
    }
    o.name = name.unwrap_or_else(|| "local".to_string());
    valid_hub_name(&o.name)?;
    Ok(o)
}

/// A hub name is also a folder name and part of a hook name.
pub fn valid_hub_name(name: &str) -> Result<(), String> {
    crate::config::validate_hook_name(name).map_err(|e| format!("hub name {name:?}: {e}"))?;
    if name == "bin" {
        return Err("hub name \"bin\" is reserved (shared binaries live there)".into());
    }
    Ok(())
}

// ------------------------------------------------------------------ pure helpers

/// Single-quote `s` for `sh`.
pub fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The leading numeric x.y.z of a version ("0.13.5-preview.2" is (0, 13, 5)).
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    let patch = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    Some((major, minor, patch))
}

/// True when the installed hub is older than this klark. An unreadable version counts as older
/// (a "dev" build is replaced by the matching release).
pub fn needs_upgrade(installed: &str, current: &str) -> bool {
    match (parse_version(installed), parse_version(current)) {
        (Some(a), Some(b)) => a < b,
        (None, Some(_)) => true,
        _ => false,
    }
}

/// The first free port at or after `start`, trying 100 ports.
pub fn pick_port(start: u16, is_free: impl Fn(u16) -> bool) -> Option<u16> {
    (start..=start.saturating_add(100)).find(|p| is_free(*p))
}

pub fn hook_name(hub: &str) -> String {
    format!("klarkhub-{hub}")
}

fn markers(hub: &str) -> (String, String) {
    (
        format!("# >>> klark hub serve {hub:?}: managed by klark, `klark hub serve` rewrites this block >>>"),
        format!("# <<< klark hub serve {hub:?} <<<"),
    )
}

/// The managed config.toml block: one start hook that runs `run_script`.
pub fn hook_block(hub: &str, run_script: &str) -> String {
    let (open, close) = markers(hub);
    format!(
        "{open}\n[[hooks.start]]\nname = {}\nrun = {}\nrestart = \"on-failure\"\n{close}\n",
        toml::Value::String(hook_name(hub)),
        toml::Value::String(shq(run_script)),
    )
}

/// Replace the managed block for `hub` in `text`, or append it. Everything else is untouched.
pub fn upsert_block(text: &str, hub: &str, block: &str) -> String {
    let (open, close) = markers(hub);
    if let (Some(a), Some(b)) = (text.find(&open), text.find(&close)) {
        if a < b {
            let end = b + close.len();
            let end = if text[end..].starts_with('\n') {
                end + 1
            } else {
                end
            };
            return format!("{}{}{}", &text[..a], block, &text[end..]);
        }
    }
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(block);
    out
}

/// Whether `text` already holds exactly this managed block.
pub fn has_block(text: &str, hub: &str, block: &str) -> bool {
    upsert_block(text, hub, block) == text
}

/// `name=<sha256 of token>` for HUB_MACHINES.
pub fn machines_entry(machine: &str, token: &str) -> String {
    format!("{machine}={}", sha256_hex(token.as_bytes()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A machine name klarkhub accepts in HUB_MACHINES (no `,`, `=` or spaces).
pub fn sanitize_machine(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    if s.is_empty() {
        "this-machine".into()
    } else {
        s
    }
}

/// `klarkhub-<os>-<arch>.gz` for a platform; None when no hub is published for it.
pub fn asset_name(os: &str, arch: &str) -> Option<String> {
    let os = match os {
        "macos" | "darwin" => "darwin",
        "linux" => "linux",
        "windows" => "windows",
        _ => return None,
    };
    let arch = match arch {
        "aarch64" | "arm64" => "arm64",
        "x86_64" | "x64" => "x64",
        _ => return None,
    };
    let ext = if os == "windows" { ".exe" } else { "" };
    Some(format!("klarkhub-{os}-{arch}{ext}.gz"))
}

/// The hash in a `.sha256` file ("<hex>  name" or just "<hex>").
pub fn parse_sha256_file(text: &str) -> Option<String> {
    let h = text.split_whitespace().next()?.to_ascii_lowercase();
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then_some(h)
}

const PASSWORD_ALPHABET: &[u8; 32] = b"abcdefghjkmnpqrstuvwxyz23456789X";

/// 25 characters in groups of 5 (about 125 bits), no look-alike characters.
pub fn password_from(bytes: &[u8]) -> String {
    let chars: Vec<char> = bytes
        .iter()
        .take(25)
        .map(|b| PASSWORD_ALPHABET[(b & 31) as usize] as char)
        .collect();
    chars
        .chunks(5)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

fn random_bytes(n: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| format!("no random source (/dev/urandom): {e}"))?;
    Ok(buf)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Write `body` to `path` through a temp file, with `mode` (unix) from the first byte.
pub fn write_atomic(path: &Path, body: &str, mode: u32) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let mut f = opts
        .open(&tmp)
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    f.write_all(body.as_bytes())
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    drop(f);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode));
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn mkdir_private(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// The shell script the hook runs. The admin password file is sourced only while it exists.
pub fn run_script(dir: &Path, bin: &Path) -> String {
    let env = shq(&dir.join("hub.env").to_string_lossy());
    let first = shq(&dir.join("first-start.env").to_string_lossy());
    format!(
        "#!/bin/sh\n# written by klark hub serve; do not edit\nset -a\n. {env}\nif [ -f {first} ]; then . {first}; fi\nset +a\nexec {}\n",
        shq(&bin.to_string_lossy())
    )
}

pub fn hub_env(dir: &Path, addr: &str, machines: &str) -> String {
    format!(
        "HUB_ADDR={}\nHUB_DATA_DIR={}\nHUB_MACHINES={}\n",
        shq(addr),
        shq(&dir.join("data").to_string_lossy()),
        shq(machines)
    )
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Creds {
    pub user: String,
    pub password: String,
}

/// `credentials.json`, 0600.
pub fn write_creds(path: &Path, creds: &Creds) -> Result<(), String> {
    write_atomic(
        path,
        &serde_json::to_string_pretty(creds).map_err(|e| e.to_string())?,
        0o600,
    )
}

pub fn read_creds(path: &Path) -> Option<Creds> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub port: u16,
    pub bind: String,
    pub machine: String,
    /// The klarkhub version the hook runs; None until the first start was healthy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

impl State {
    fn addr(&self) -> String {
        format!("{}:{}", self.bind, self.port)
    }
    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

// ------------------------------------------------------------------ reporting

struct Report {
    json: bool,
    steps: Vec<Value>,
    log: Option<std::fs::File>,
}

impl Report {
    fn note(&mut self, line: &str) {
        if let Some(f) = self.log.as_mut() {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(f, "{secs} {line}");
        }
    }
    fn line(&mut self, mark: &str, step: &str, msg: &str) {
        self.note(&format!("{mark} {step}: {msg}"));
        self.steps
            .push(json!({"step": step, "ok": mark != "✗", "message": msg}));
        if !self.json {
            println!("  {mark} {msg}");
        }
    }
    fn ok(&mut self, step: &str, msg: &str) {
        self.line("✓", step, msg);
    }
    fn warn(&mut self, step: &str, msg: &str) {
        self.line("!", step, msg);
    }
    /// Printed to the terminal only: never to serve.log, --json or the step list.
    fn say_private(&mut self, msg: &str) {
        if !self.json {
            println!("{msg}");
        }
    }
    fn say(&mut self, msg: &str) {
        self.note(msg);
        if !self.json {
            println!("{msg}");
        }
    }
}

// ------------------------------------------------------------------ environment

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "no home folder (HOME is not set)".to_string())
}

fn hubs_root() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".klark").join("hubs"))
}

fn in_klark_pane() -> bool {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    set("KLARK_PANE_ID") || std::env::var("KLARK_ENV").as_deref() == Ok("1")
}

fn health_ok(port: u16) -> bool {
    matches!(
        klark_link::http::request("GET", &format!("http://127.0.0.1:{port}/healthz"), None, None, HTTP_TIMEOUT),
        Ok(r) if r.ok()
    )
}

fn port_free(bind: &str, port: u16) -> bool {
    let ip: Ipv4Addr = bind.parse().unwrap_or(Ipv4Addr::LOCALHOST);
    TcpListener::bind((ip, port)).is_ok()
}

fn wait_healthy(port: u16, within: Duration) -> bool {
    let end = Instant::now() + within;
    while Instant::now() < end {
        if health_ok(port) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

fn klark_cmd(args: &[&str]) -> (bool, String) {
    let Ok(exe) = std::env::current_exe() else {
        return (false, "cannot find the klark binary".into());
    };
    match Command::new(exe).args(args).stdin(Stdio::null()).output() {
        Ok(o) => (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            )
            .trim()
            .to_string(),
        ),
        Err(e) => (false, e.to_string()),
    }
}

fn last_lines(path: &Path, n: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn hook_log(hub: &str) -> PathBuf {
    crate::config::config_dir()
        .join("hooks")
        .join(format!("{}.log", hook_name(hub)))
}

// ------------------------------------------------------------------ the binary

fn bin_path(root: &Path, version: &str) -> PathBuf {
    root.join("bin").join(format!("klarkhub-{version}"))
}

fn release_base(version: &str) -> String {
    std::env::var("KLARK_HUB_RELEASE_BASE")
        .ok()
        .filter(|b| !b.is_empty())
        .map(|b| b.trim_end_matches('/').to_string())
        .unwrap_or_else(|| {
            format!("https://github.com/muthuishere/klark/releases/download/v{version}")
        })
}

fn curl_to(url: &str, out: &Path) -> Result<(), String> {
    let st = crate::noninteractive_process::curl_command()
        .args(["-sfL", "--max-time", "300", "-o"])
        .arg(out)
        .arg(url)
        .status()
        .map_err(|e| format!("curl: {e}"))?;
    st.success()
        .then_some(())
        .ok_or_else(|| format!("GET {url} failed"))
}

#[cfg(unix)]
fn make_executable(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("chmod {}: {e}", p.display()))
}
#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<(), String> {
    Ok(())
}

fn hub_version_of(bin: &Path) -> Option<String> {
    let o = Command::new(bin)
        .arg("version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Make sure `bin/klarkhub-<version>` exists. Returns how, for the step line.
fn ensure_binary(root: &Path, version: &str) -> Result<(PathBuf, String), String> {
    let dest = bin_path(root, version);
    mkdir_private(&root.join("bin"))?;
    if let Some(src) = std::env::var_os("KLARK_HUB_BINARY").filter(|s| !s.is_empty()) {
        let src = PathBuf::from(src);
        let same = dest.exists()
            && matches!(
                (crate::checksum::file_sha256(&src), crate::checksum::file_sha256(&dest)),
                (Ok(a), Ok(b)) if a == b
            );
        if !same {
            let tmp = root
                .join("bin")
                .join(format!(".klarkhub-{}.tmp", std::process::id()));
            std::fs::copy(&src, &tmp).map_err(|e| {
                format!(
                    "KLARK_HUB_BINARY {}: {e}: point it at a klarkhub binary",
                    src.display()
                )
            })?;
            make_executable(&tmp)?;
            std::fs::rename(&tmp, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
        return Ok((dest, format!("klarkhub {version} from KLARK_HUB_BINARY")));
    }
    if dest.exists() {
        return Ok((dest, format!("klarkhub {version} already downloaded")));
    }
    let asset = asset_name(std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| {
        format!(
            "no klarkhub download for {}-{}: set KLARK_HUB_BINARY=/path/to/klarkhub",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })?;
    let base = release_base(version);
    let work = root.join("bin").join(format!(".dl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    mkdir_private(&work)?;
    let result = (|| {
        let gz = work.join(&asset);
        let sum = work.join(format!("{asset}.sha256"));
        curl_to(&format!("{base}/{asset}"), &gz).map_err(|e| {
            format!("could not download klarkhub {version} ({e}): check the network, or this release has no hub yet; KLARK_HUB_BINARY=/path/to/klarkhub skips the download")
        })?;
        curl_to(&format!("{base}/{asset}.sha256"), &sum)
            .map_err(|e| format!("could not download the checksum ({e}): try again"))?;
        let expected = parse_sha256_file(&std::fs::read_to_string(&sum).unwrap_or_default())
            .ok_or("the downloaded checksum file is not a sha256: try again")?;
        crate::checksum::verify_sha256(&gz, &expected)
            .map_err(|e| format!("klarkhub download failed its checksum ({e}): try again"))?;
        let out = work.join("klarkhub");
        let f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        let st = Command::new("gzip")
            .args(["-dc"])
            .arg(&gz)
            .stdout(f)
            .status()
            .map_err(|e| format!("gzip: {e}: install gzip"))?;
        if !st.success() {
            return Err(
                "could not unpack the klarkhub download (gzip failed): try again".to_string(),
            );
        }
        make_executable(&out)?;
        match hub_version_of(&out) {
            Some(v) if v == version => {}
            Some(v) => {
                return Err(format!(
                    "downloaded klarkhub says it is {v}, expected {version}: report this release"
                ))
            }
            None => {
                return Err(
                    "the downloaded klarkhub does not run on this machine: report this release"
                        .to_string(),
                )
            }
        }
        std::fs::rename(&out, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result?;
    Ok((dest, format!("klarkhub {version} downloaded, checksum ok")))
}

/// Keep the current binary and the newest other one.
fn prune_binaries(root: &Path, current: &str) {
    let Ok(rd) = std::fs::read_dir(root.join("bin")) else {
        return;
    };
    let mut old: Vec<((u64, u64, u64), PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let v = name.strip_prefix("klarkhub-")?.to_string();
            (v != current).then(|| (parse_version(&v).unwrap_or((0, 0, 0)), e.path()))
        })
        .collect();
    old.sort();
    old.pop(); // the previous version stays, for a rollback
    for (_, p) in old {
        let _ = std::fs::remove_file(p);
    }
}

// ------------------------------------------------------------------ config.toml hook

fn config_path() -> PathBuf {
    crate::config::config_dir().join("config.toml")
}

/// Add or update the hub's managed hook block. Returns true when config.toml changed.
fn ensure_hook(hub: &str, script: &Path) -> Result<bool, String> {
    let path = config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let block = hook_block(hub, &script.to_string_lossy());
    if has_block(&text, hub, &block) {
        return Ok(false);
    }
    // A hook with this name that klark did not write: leave it alone.
    let (open, _) = markers(hub);
    if !text.contains(&open) && text.contains(&format!("name = \"{}\"", hook_name(hub))) {
        return Err(format!(
            "config.toml already has a hook named {}: rename or remove it, then run klark hub serve again",
            hook_name(hub)
        ));
    }
    let new = upsert_block(&text, hub, &block);
    let parsed: toml::Value = new.parse().map_err(|e| {
        format!(
            "config.toml is not valid TOML after adding the hub hook ({e}): fix {} and run again",
            path.display()
        )
    })?;
    let has = parsed
        .get("hooks")
        .and_then(|h| h.get("start"))
        .and_then(|s| s.as_array())
        .is_some_and(|a| {
            a.iter()
                .any(|h| h.get("name").and_then(|n| n.as_str()) == Some(&hook_name(hub)))
        });
    if !has {
        return Err(format!(
            "config.toml writes hooks in a form klark cannot add to: add the [[hooks.start]] block by hand (name {})",
            hook_name(hub)
        ));
    }
    let mode = 0o600;
    write_atomic(&path, &new, mode)?;
    Ok(true)
}

/// Ask the supervisor to run (or re-run) the hub hook.
fn apply_hook(hub: &str, restart: bool) -> Result<String, String> {
    let name = hook_name(hub);
    if crate::hooks::is_running() {
        let first: &[&str] = if restart {
            &["hooks", "restart"]
        } else {
            &["hooks", "start"]
        };
        let mut args = first.to_vec();
        args.push(&name);
        let (ok, out) = klark_cmd(&args);
        if ok {
            return Ok(out);
        }
        // restart of a hook the supervisor has not read yet: start it
        let (ok2, out2) = klark_cmd(&["hooks", "start", &name]);
        return if ok2 {
            Ok(out2)
        } else {
            Err(format!("{out}; {out2}"))
        };
    }
    let (ok, out) = klark_cmd(&["hooks", "start"]);
    if ok {
        Ok(format!(
            "{out} (the hooks supervisor was not running; it starts every hook in config.toml)"
        ))
    } else {
        Err(out)
    }
}

// ------------------------------------------------------------------ serve

struct Ctx {
    root: PathBuf,
    dir: PathBuf,
    name: String,
    version: String,
}

impl Ctx {
    fn p(&self, f: &str) -> PathBuf {
        self.dir.join(f)
    }
    fn load_state(&self) -> Option<State> {
        serde_json::from_str(&std::fs::read_to_string(self.p("state.json")).ok()?).ok()
    }
    fn save_state(&self, s: &State) -> Result<(), String> {
        write_atomic(
            &self.p("state.json"),
            &serde_json::to_string_pretty(s).map_err(|e| e.to_string())?,
            0o644,
        )
    }
}

enum Outcome {
    Done(Value),
    Failed(String),
}

pub fn run(args: &[String]) -> ! {
    let o = match parse_serve(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("klark hub: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    let json = o.json;
    let mut rep = Report {
        json,
        steps: Vec::new(),
        log: None,
    };
    let out = serve(&o, &mut rep);
    let code = match out {
        Outcome::Done(mut v) => {
            v["ok"] = json!(true);
            v["steps"] = json!(rep.steps);
            if json {
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            0
        }
        Outcome::Failed(msg) => {
            rep.line("✗", "failed", &msg);
            if json {
                println!("{}", json!({"ok": false, "error": msg, "steps": rep.steps}));
            }
            1
        }
    };
    std::process::exit(code)
}

fn serve(o: &ServeOptions, rep: &mut Report) -> Outcome {
    #[cfg(not(unix))]
    {
        let _ = (o, &rep);
        return Outcome::Failed("klark hub serve is not available on Windows yet: run klarkhub in Docker (see the hub docs)".into());
    }
    #[cfg(unix)]
    match serve_unix(o, rep) {
        Ok(v) => Outcome::Done(v),
        Err(e) => Outcome::Failed(e),
    }
}

#[cfg(unix)]
fn serve_unix(o: &ServeOptions, rep: &mut Report) -> Result<Value, String> {
    let root = hubs_root()?;
    mkdir_private(&root)?;
    let dir = root.join(&o.name);
    mkdir_private(&dir)?;
    mkdir_private(&dir.join("data"))?;
    let cx = Ctx {
        root,
        dir,
        name: o.name.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    };
    rep.log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(cx.p("serve.log"))
        .ok();
    let hub = hook_name(&cx.name);
    let creds_path = cx.p("credentials.json");
    let first_run = read_creds(&creds_path).is_none();
    // The admin password is passed to the hub until its first healthy start (also after an interrupted run).
    let seeding = first_run || cx.p("first-start.env").exists();
    let st = cx.load_state();
    let hubs = Hubs::load();
    let saved = hubs.hubs.get(&cx.name).cloned();

    let desired_bind = if o.lan {
        "0.0.0.0"
    } else {
        st.as_ref().map_or("127.0.0.1", |s| s.bind.as_str())
    }
    .to_string();
    let healthy = st.as_ref().is_some_and(|s| health_ok(s.port));
    let upgrade = st
        .as_ref()
        .and_then(|s| s.version.as_deref())
        .is_some_and(|v| needs_upgrade(v, &cx.version));
    let reconfigure = st
        .as_ref()
        .is_some_and(|s| o.port.is_some_and(|p| p != s.port) || s.bind != desired_bind);
    let linked_ok = saved
        .as_ref()
        .is_some_and(|h| st.as_ref().is_some_and(|s| h.url == s.url()))
        && crate::hub_cmd::connection_running(&cx.name);

    // Fast path: nothing to do.
    if !first_run
        && healthy
        && !upgrade
        && !reconfigure
        && st.as_ref().is_some_and(|s| s.version.is_some())
    {
        let s = st.clone().unwrap();
        let hook_ok = std::fs::read_to_string(config_path())
            .map(|t| {
                has_block(
                    &t,
                    &cx.name,
                    &hook_block(&cx.name, &cx.p("run.sh").to_string_lossy()),
                )
            })
            .unwrap_or(false);
        if hook_ok && saved.as_ref().is_some_and(|h| h.url == s.url()) {
            if !linked_ok && !crate::hub_cmd::other_connection_running(&cx.name) {
                crate::hub_cmd::start_background(&cx.name, true);
            }
            let linked = if crate::hub_cmd::connection_running(&cx.name) {
                "this machine linked".to_string()
            } else {
                format!("not connected: klark hub connect {}", cx.name)
            };
            rep.say(&format!(
                "klark hub: {:?} already running at {} ({}), {linked}",
                cx.name,
                s.url(),
                s.version.clone().unwrap_or_default()
            ));
            let pw = creds_hint(&cx, false, rep);
            return Ok(
                json!({"name": cx.name, "url": s.url(), "version": s.version, "first_run": false, "mode": "reuse", "credentials": pw}),
            );
        }
    }

    let old_version = st.as_ref().and_then(|s| s.version.clone());
    let mode = if first_run {
        "install"
    } else if upgrade {
        "upgrade"
    } else if reconfigure {
        "reconfigure"
    } else {
        "start"
    };
    match mode {
        "install" => rep.say(&format!(
            "klark hub: no hub {:?} yet, installing ({})",
            cx.name, cx.version
        )),
        "upgrade" => rep.say(&format!(
            "klark hub: {:?} is {}, klark is {}: upgrading",
            cx.name,
            old_version.clone().unwrap_or_default(),
            cx.version
        )),
        "reconfigure" => rep.say(&format!(
            "klark hub: {:?} settings changed, restarting",
            cx.name
        )),
        _ => rep.say(&format!(
            "klark hub: starting {:?} ({})",
            cx.name, cx.version
        )),
    }

    // 1. the binary
    let (bin, how) = ensure_binary(&cx.root, &cx.version).inspect_err(|e| rep.note(e))?;
    rep.ok("binary", &how);

    // 2. port and bind
    let bind = desired_bind;
    let want_port = o
        .port
        .or(st.as_ref().map(|s| s.port))
        .unwrap_or(DEFAULT_PORT);
    let ours_up = st.as_ref().is_some_and(|s| s.port == want_port) && healthy;
    if !ours_up && st.is_some() && !port_free(&bind, want_port) {
        // Probably this hub's own previous process (restarting or not yet answering): stop it, wait for the port.
        let _ = apply_stop(&cx.name);
        let end = Instant::now() + Duration::from_secs(8);
        while !port_free(&bind, want_port) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    let port = if ours_up || port_free(&bind, want_port) {
        want_port
    } else {
        let p = pick_port(want_port.saturating_add(1), |p| port_free(&bind, p)).ok_or(format!(
            "ports {want_port}-{} are all taken: free one or pass --port",
            want_port.saturating_add(100)
        ))?;
        rep.ok("port", &format!("port {want_port} is taken, using {p}"));
        p
    };
    let machine = st
        .as_ref()
        .map(|s| s.machine.clone())
        .unwrap_or_else(|| sanitize_machine(&crate::hub_cmd::machine_name()));
    let new_state = State {
        port,
        bind: bind.clone(),
        machine: machine.clone(),
        version: old_version.clone(),
    };
    cx.save_state(&new_state)?;
    let url = new_state.url();

    // 3. credentials, created once
    let token = match (&saved, first_run) {
        (Some(h), false) if !h.token.is_empty() => h.token.clone(),
        (Some(h), true)
            if !h.token.is_empty()
                && h.url.starts_with("http://127.0.0.1:")
                && cx.p("first-start.env").exists() =>
        {
            h.token.clone()
        }
        _ => hex(&random_bytes(32)?),
    };
    if first_run {
        let pw = password_from(&random_bytes(25)?);
        write_atomic(
            &cx.p("first-start.env"),
            &format!("HUB_ADMIN_PASSWORD={}\n", shq(&pw)),
            0o600,
        )?;
        write_creds(
            &creds_path,
            &Creds {
                user: "admin".into(),
                password: pw,
            },
        )?;
        rep.ok(
            "credentials",
            "credentials created      admin password, this machine's token",
        );
    }
    // hubs.json gets the token right away: an interrupted run keeps it
    let mut hubs = Hubs::load();
    let entry = SavedHub {
        url: url.clone(),
        token: token.clone(),
        machine: machine.clone(),
    };
    if hubs.hubs.get(&cx.name) != Some(&entry) {
        hubs.add(&cx.name, entry.clone());
        hubs.save_to(&Hubs::path())?;
    }
    write_atomic(
        &cx.p("hub.env"),
        &hub_env(
            &cx.dir,
            &new_state.addr(),
            &machines_entry(&machine, &token),
        ),
        0o600,
    )?;

    // 4. the hook; upgrades swap the script after the old hub is stopped
    let script = cx.p("run.sh");
    let backup_note;
    let mut rolled_back = false;
    if mode == "upgrade" && std::fs::metadata(&script).is_ok() {
        let _ = apply_stop(&cx.name);
        let old = old_version.clone().unwrap_or_else(|| "unknown".into());
        let _ = std::fs::create_dir_all(cx.p("data/backup"));
        let dbf = cx.p("data/hub.db");
        let bak = cx.p(&format!("data/backup/pre-upgrade-{old}.db"));
        backup_note = if dbf.exists() {
            std::fs::copy(&dbf, &bak).map_err(|e| {
                format!("could not back up hub.db ({e}): free some disk space; nothing was changed")
            })?;
            Some(bak)
        } else {
            None
        };
        if let Some(b) = &backup_note {
            rep.ok(
                "backup",
                &format!("hub.db backed up        {}", b.display()),
            );
        }
    } else {
        backup_note = None;
    }
    let old_script = std::fs::read_to_string(&script).ok();
    write_atomic(&script, &run_script(&cx.dir, &bin), 0o700)?;
    let changed = ensure_hook(&cx.name, &script)?;
    rep.ok(
        "hook",
        &format!("supervised by klark     hook {hub}, restarts on failure"),
    );

    // 5. start (or restart) and wait
    let restart = mode != "install" && (healthy || mode == "upgrade" || mode == "reconfigure");
    let started = apply_hook(&cx.name, restart && !changed).map_err(|e| {
        rep.note(&e);
        format!(
            "could not start the hub hook ({}): see {}",
            e.lines().next().unwrap_or(""),
            cx.p("serve.log").display()
        )
    })?;
    rep.note(&started);
    let t0 = Instant::now();
    if !wait_healthy(port, HEALTH_WAIT) {
        let tail = last_lines(&hook_log(&cx.name), 20);
        rep.note(&format!("hub log tail:\n{tail}"));
        if mode == "upgrade" {
            // roll back: old script and hub.db, then start again
            let _ = apply_stop(&cx.name);
            if let Some(b) = &backup_note {
                let _ = std::fs::copy(b, cx.p("data/hub.db"));
                let _ = std::fs::remove_file(cx.p("data/hub.db-wal"));
                let _ = std::fs::remove_file(cx.p("data/hub.db-shm"));
            }
            if let Some(s) = &old_script {
                let _ = write_atomic(&script, s, 0o700);
            }
            let _ = apply_hook(&cx.name, false);
            rolled_back = wait_healthy(port, HEALTH_WAIT);
            return Err(format!(
                "hub {} did not start{}: see {} and the log {}",
                cx.version,
                if rolled_back {
                    format!(
                        "; rolled back to {}, still running",
                        old_version.unwrap_or_default()
                    )
                } else {
                    "; rollback failed too".to_string()
                },
                cx.p("serve.log").display(),
                hook_log(&cx.name).display()
            ));
        }
        return Err(format!(
            "the hub did not answer on port {port} within 60 s: last log line {:?}; full log {}",
            tail.lines().last().unwrap_or("(empty)"),
            hook_log(&cx.name).display()
        ));
    }
    let _ = rolled_back;
    rep.ok(
        "start",
        &format!(
            "hub started             {url}   (healthy in {} s)",
            t0.elapsed().as_secs().max(1)
        ),
    );

    // 6. first run: prove the admin password works, then stop passing it
    if seeding {
        if let Some(c) = read_creds(&creds_path) {
            let r = klark_link::http::request(
                "POST",
                &format!("{url}/api/auth/login"),
                None,
                Some(&json!({"username": c.user, "password": c.password})),
                HTTP_TIMEOUT,
            );
            match r {
                Ok(r) if r.ok() => rep.ok("admin", "admin sign-in verified"),
                _ => rep.warn(
                    "admin",
                    &format!("{} already had an admin with another password: sign in with that one, or remove the data folder to start clean", cx.p("data").display()),
                ),
            }
        }
        let _ = std::fs::remove_file(cx.p("first-start.env"));
    }
    cx.save_state(&State {
        version: Some(cx.version.clone()),
        ..new_state.clone()
    })?;
    prune_binaries(&cx.root, &cx.version);

    // 7. link this machine
    let linked;
    if crate::hub_cmd::other_connection_running(&cx.name) {
        linked = false;
        rep.warn(
            "link",
            &format!(
                "this machine is saved but you are connected to another hub: klark hub connect {}",
                cx.name
            ),
        );
    } else {
        crate::hub_cmd::start_background(&cx.name, true);
        linked = true;
        rep.ok("link", "this machine linked      no approval needed");
    }
    if mode == "upgrade" {
        rep.ok("upgrade", &format!("hub is now {}", cx.version));
    }
    if bind != "127.0.0.1" {
        rep.warn("lan", "the hub speaks plain HTTP on every network interface: put TLS in front before others use it");
    }

    let pw = creds_hint(&cx, seeding, rep);
    if !(o.no_browser || o.json || !std::io::stdout().is_terminal() || no_display()) {
        open_browser(&url);
        rep.say(&format!("Opening {url}"));
    } else if !o.json {
        rep.say(&format!("Open {url} and sign in as admin"));
    }
    Ok(
        json!({"name": cx.name, "url": url, "version": cx.version, "first_run": first_run, "mode": mode, "linked": linked,
              "bind": bind, "admin_user": "admin", "credentials": pw}),
    )
}

/// Stop the hub hook, ignoring a supervisor that is not running.
fn apply_stop(hub: &str) -> bool {
    if !crate::hooks::is_running() {
        return false;
    }
    klark_cmd(&["hooks", "stop", &hook_name(hub)]).0
}

/// What the credentials line says, and whether the password may be printed here.
pub fn may_show_password(is_tty: bool, in_pane: bool) -> bool {
    is_tty && !in_pane
}

/// Prints the admin line on the first run (when allowed); returns how the password was handled.
fn creds_hint(cx: &Ctx, first_run: bool, rep: &mut Report) -> &'static str {
    let show = may_show_password(std::io::stdout().is_terminal(), in_klark_pane()) && !rep.json;
    if first_run {
        if show {
            if let Some(c) = read_creds(&cx.p("credentials.json")) {
                rep.say_private(&format!(
                    "  sign in as {} / {}   (later: klark hub creds {})",
                    c.user, c.password, cx.name
                ));
                return "shown";
            }
        }
        rep.say(&format!(
            "  sign in as admin: run `klark hub creds {}` in your own terminal for the password",
            cx.name
        ));
        return "hidden";
    }
    "hidden"
}

fn no_display() -> bool {
    cfg!(all(unix, not(target_os = "macos")))
        && std::env::var_os("DISPLAY").is_none_or(|v| v.is_empty())
        && std::env::var_os("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty())
}

fn open_browser(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = Command::new(opener)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

// ------------------------------------------------------------------ creds and stop-server

fn name_arg(args: &[String]) -> Result<String, String> {
    match args {
        [] => Ok("local".into()),
        [n] if !n.starts_with('-') => valid_hub_name(n).map(|_| n.clone()),
        _ => Err("expected at most one hub name".into()),
    }
}

pub fn creds(args: &[String]) -> ! {
    let name = match name_arg(args) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("klark hub: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    let Ok(root) = hubs_root() else {
        eprintln!("klark hub: no home folder");
        std::process::exit(1);
    };
    let path = root.join(&name).join("credentials.json");
    let Some(c) = read_creds(&path) else {
        eprintln!("klark hub: no credentials for {name:?}: run klark hub serve {name} first (only a hub that serve installed has them)");
        std::process::exit(1);
    };
    if !may_show_password(std::io::stdout().is_terminal(), in_klark_pane()) {
        eprintln!(
            "klark hub: the password is not printed here (pipe, script or klark pane): run klark hub creds {name} in your own terminal, or read {}",
            path.display()
        );
        std::process::exit(1);
    }
    println!("{} / {}", c.user, c.password);
    eprintln!("(the first-run password; if you changed it in the hub, use the new one)");
    std::process::exit(0)
}

pub fn stop_server(args: &[String]) -> ! {
    let name = match name_arg(args) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("klark hub: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    if !crate::hooks::is_running() {
        println!("klark hub: the hooks supervisor is not running, so {name:?} is not running");
        std::process::exit(0);
    }
    let (ok, out) = klark_cmd(&["hooks", "stop", &hook_name(&name)]);
    if ok {
        println!("klark hub: stopped {name:?} (data kept; klark hub serve {name} starts it again)");
        std::process::exit(0);
    }
    eprintln!("klark hub: {out}");
    std::process::exit(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("klark-hubserve-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parses_serve_args() {
        let o = parse_serve(&[]).unwrap();
        assert_eq!(o.name, "local");
        let o = parse_serve(&s(&[
            "lab",
            "--port",
            "7590",
            "--lan",
            "--no-browser",
            "--json",
        ]))
        .unwrap();
        assert_eq!(
            (o.name.as_str(), o.port, o.lan, o.no_browser, o.json),
            ("lab", Some(7590), true, true, true)
        );
        assert!(parse_serve(&s(&["--port", "0"])).is_err());
        assert!(parse_serve(&s(&["--port", "x"])).is_err());
        assert!(parse_serve(&s(&["a", "b"])).is_err());
        assert!(parse_serve(&s(&["--bogus"])).is_err());
        assert!(parse_serve(&s(&["bad name"])).is_err());
        assert!(parse_serve(&s(&["bin"])).is_err());
    }

    #[test]
    fn version_compare() {
        assert_eq!(parse_version("0.13.5"), Some((0, 13, 5)));
        assert_eq!(parse_version("v0.13.5-preview.2"), Some((0, 13, 5)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("dev"), None);
        assert!(needs_upgrade("0.13.4", "0.13.5"));
        assert!(needs_upgrade("0.9.9", "0.13.0"), "numeric, not lexical");
        assert!(!needs_upgrade("0.13.5", "0.13.5"));
        assert!(
            !needs_upgrade("0.14.0", "0.13.5"),
            "a newer hub is left alone"
        );
        assert!(needs_upgrade("dev", "0.13.5"));
    }

    #[test]
    fn port_choice() {
        assert_eq!(pick_port(7470, |_| true), Some(7470));
        assert_eq!(pick_port(7470, |p| p >= 7472), Some(7472));
        assert_eq!(pick_port(7470, |_| false), None);
        assert_eq!(pick_port(65500, |p| p == 65535), Some(65535));
        // against real sockets: a held port is skipped
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let held = l.local_addr().unwrap().port();
        assert!(!port_free("127.0.0.1", held));
        let next = pick_port(held, |p| port_free("127.0.0.1", p)).unwrap();
        assert_ne!(next, held);
    }

    #[test]
    fn hook_block_is_replaced_not_duplicated() {
        let block = hook_block("local", "/h/.klark/hubs/local/run.sh");
        assert!(block.contains("name = \"klarkhub-local\""));
        assert!(block.contains("restart = \"on-failure\""));
        let user =
            "[ui]\nfoo = 1\n\n[[hooks.start]]\nname = \"dmcp\"\nrun = \"dmcp terminal serve\"\n";
        let once = upsert_block(user, "local", &block);
        assert!(once.starts_with(user), "the user's text is untouched");
        assert!(has_block(&once, "local", &block));
        assert!(once.parse::<toml::Value>().is_ok());
        // same block again: no change
        assert_eq!(upsert_block(&once, "local", &block), once);
        // a different script path replaces in place
        let other = hook_block("local", "/elsewhere/run.sh");
        let twice = upsert_block(&once, "local", &other);
        assert_eq!(twice.matches("klarkhub-local").count(), 1);
        assert!(twice.contains("/elsewhere/run.sh") && !twice.contains("/h/.klark"));
        assert!(twice.starts_with(user));
        // another hub gets its own block
        let both = upsert_block(&twice, "lab", &hook_block("lab", "/x/run.sh"));
        assert!(both.contains("klarkhub-local") && both.contains("klarkhub-lab"));
        let v: toml::Value = both.parse().unwrap();
        assert_eq!(v["hooks"]["start"].as_array().unwrap().len(), 3);
        // a file that does not end in a newline
        let t = upsert_block("a = 1", "local", &block);
        assert!(t.starts_with("a = 1\n\n# >>>"));
        // the block survives an odd path
        let odd = hook_block("local", "/home/o'brien/run.sh");
        let v: toml::Value = odd.parse().unwrap();
        let run = v["hooks"]["start"][0]["run"].as_str().unwrap();
        assert_eq!(run, "'/home/o'\\''brien/run.sh'");
    }

    #[test]
    fn creds_file_is_private_and_roundtrips() {
        let d = tmp("creds");
        let p = d.join("credentials.json");
        let c = Creds {
            user: "admin".into(),
            password: "abcde-fghjk".into(),
        };
        write_creds(&p, &c).unwrap();
        assert_eq!(read_creds(&p), Some(c.clone()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        // rewriting keeps 0600 and leaves no temp file
        write_creds(&p, &c).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert!(!d.join("credentials.json.tmp").exists());
        assert_eq!(read_creds(&d.join("none.json")), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn password_machine_and_assets() {
        let pw = password_from(&[0u8; 25]);
        assert_eq!(pw.len(), 29);
        assert_eq!(pw.matches('-').count(), 4);
        let a = password_from(&(0u8..25).collect::<Vec<_>>());
        assert_ne!(a, pw);
        assert!(!a.contains(['0', 'o', 'l', '1', 'i']));
        assert_eq!(sanitize_machine("Muthu's Mac.local"), "Muthu-s-Mac.local");
        assert_eq!(sanitize_machine(" "), "this-machine");
        assert_eq!(
            asset_name("macos", "aarch64").as_deref(),
            Some("klarkhub-darwin-arm64.gz")
        );
        assert_eq!(
            asset_name("linux", "x86_64").as_deref(),
            Some("klarkhub-linux-x64.gz")
        );
        assert_eq!(
            asset_name("windows", "x86_64").as_deref(),
            Some("klarkhub-windows-x64.exe.gz")
        );
        assert_eq!(asset_name("freebsd", "x86_64"), None);
        let h = "a".repeat(64);
        assert_eq!(
            parse_sha256_file(&format!("{h}  klarkhub-linux-x64.gz\n")),
            Some(h.clone())
        );
        assert_eq!(parse_sha256_file("nope"), None);
        // sha256("abc")
        assert_eq!(
            machines_entry("box", "abc"),
            "box=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn scripts_quote_paths_and_gate_the_password() {
        let sc = run_script(
            Path::new("/h/it's/local"),
            Path::new("/h/bin/klarkhub-0.13.5"),
        );
        assert!(sc.contains("/h/it'\\''s/local/hub.env"));
        assert!(sc.contains("if [ -f "), "the password file is optional");
        assert!(sc.ends_with("exec '/h/bin/klarkhub-0.13.5'\n"));
        let env = hub_env(Path::new("/d"), "127.0.0.1:7470", "box=abc");
        assert!(
            env.contains("HUB_ADDR='127.0.0.1:7470'") && env.contains("HUB_DATA_DIR='/d/data'")
        );
        assert!(
            !env.contains("PASSWORD"),
            "hub.env never holds the admin password"
        );
        assert!(may_show_password(true, false));
        assert!(!may_show_password(false, false));
        assert!(!may_show_password(true, true));
    }
}
