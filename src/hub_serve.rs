//! `klark hub serve`: install, start and keep a local klark hub in one line.
//!
//! The hub (klarkhub) is not bundled: the first run downloads the binary that matches klark's
//! own version from the GitHub release, checks its sha256 and runs it as a supervised klark
//! start hook (`[[hooks.start]]`, restart on-failure). The hook runs `klark hub _run <name>`,
//! which loads the env files below and starts the pinned klarkhub (exec on unix, a waiting child
//! on Windows), so the same hook works on every platform. Everything for one hub lives in
//! `~/.klark/hubs/<name>/` (under the user profile on Windows):
//!
//! ```text
//! hub.env            0600  HUB_ADDR, HUB_DATA_DIR, HUB_MACHINES (the sha256 of this machine's token)
//! credentials.json   0600  who signs in, and the generated password for `klark hub creds`
//! run.json           0600  {"bin": the pinned klarkhub}; an upgrade or rollback rewrites it
//! state.json               port, bind address, machine name, installed version
//! data/                    HUB_DATA_DIR (hub.db, session.key, backup/, builtin-user, login-once)
//! serve.log                what each run did, never a secret
//! ```
//!
//! The account is made once, before the hub first starts, by `klarkhub seed`, which gets the
//! password in its own environment (from KLARKHUB_ADMIN_PWD, from sec, or generated here). The
//! supervised hub never gets it, so a password changed on the settings page stays changed, and a
//! password from the environment or sec is written to no file. File modes
//! (0600, 0700) apply on unix; on Windows the files are in the user's own profile folder.

use std::ffi::OsString;
use std::io::{IsTerminal, Write};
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
const LOGIN_ONCE_SECS: u64 = 60;
const SEC_TIMEOUT: Duration = Duration::from_secs(20);
const SEED_TIMEOUT: Duration = Duration::from_secs(60);

pub const USER_VAR: &str = "KLARKHUB_ADMIN_USER";
pub const PASSWORD_VAR: &str = "KLARKHUB_ADMIN_PWD";

pub const USAGE: &str = "usage: klark hub serve [<name>] [--port 7470] [--lan] [--no-browser] [--json]
       klark hub open [<name>]           open the hub in the browser, signed in
       klark hub creds [<name>] [--show] copy the password to the clipboard (--show prints it, on a terminal only)
       klark hub creds [<name>] --reset [--yes]
                                         forgotten password: set a new one on this machine's hub and copy it
       klark hub stop-server [<name>]    stops the hub process, keeps its data (serve starts it again)
       serve installs the hub the first time (downloads klarkhub for this klark version), runs it as
       a klark start hook, links this machine and opens the browser (set BROWSER to choose which). Later runs reuse it, and after a
       klark update they upgrade it (hub.db is backed up first). <name> defaults to local; the files
       are in ~/.klark/hubs/<name>/. KLARK_HUB_BINARY=/path/to/klarkhub skips the download.
       A new hub's account is your OS username with a generated password, unless KLARKHUB_ADMIN_USER
       or KLARKHUB_ADMIN_PWD is set, or sec holds them. An existing hub keeps its account: change it
       on the settings page.";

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

/// Quote one argument of the hook command for the shell that runs it: `sh` on unix, `cmd` on Windows.
pub fn quote_arg(s: &str, windows: bool) -> String {
    if windows {
        format!("\"{}\"", s.replace('"', ""))
    } else {
        shq(s)
    }
}

/// The hook's command: `klark hub _run <name> --dir <hub folder>`.
pub fn hook_command(exe: &str, name: &str, dir: &str, windows: bool) -> String {
    format!(
        "{} hub _run {name} --dir {}",
        quote_arg(exe, windows),
        quote_arg(dir, windows)
    )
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

/// The managed config.toml block: one start hook that runs `command`.
pub fn hook_block(hub: &str, command: &str) -> String {
    let (open, close) = markers(hub);
    format!(
        "{open}\n[[hooks.start]]\nname = {}\nrun = {}\nrestart = \"on-failure\"\n{close}\n",
        toml::Value::String(hook_name(hub)),
        toml::Value::String(command.to_string()),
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
            } else if text[end..].starts_with("\r\n") {
                end + 2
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

/// `text` without the managed block for `hub` (and the blank line that separated it), or None
/// when there is no such block. Everything else is untouched.
pub fn remove_block(text: &str, hub: &str) -> Option<String> {
    let (open, close) = markers(hub);
    let a = text.find(&open)?;
    let b = a + text[a..].find(&close)?;
    let mut end = b + close.len();
    if text[end..].starts_with("\r\n") {
        end += 2;
    } else if text[end..].starts_with('\n') {
        end += 1;
    }
    let mut head = &text[..a];
    // block at the end: also drop the blank line upsert_block put before it
    if text[end..].is_empty() {
        for blank in ["\r\n\r\n", "\n\n"] {
            if let Some(h) = head.strip_suffix(blank) {
                head = &text[..h.len() + blank.len() / 2];
                break;
            }
        }
    }
    Some(format!("{head}{}", &text[end..]))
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
    hex(&Sha256::digest(bytes))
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

/// `klarkhub-<os>-<arch>[.exe].gz` for a platform; None when no hub is published for it.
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

#[cfg(unix)]
fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buf))
        .map_err(|e| format!("no random source (/dev/urandom): {e}"))
}

#[cfg(windows)]
fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    use windows_sys::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };
    // SAFETY: the buffer is valid for buf.len() bytes; a null algorithm handle with the
    // system-preferred flag is the documented way to ask for the system RNG.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("no random source (BCryptGenRandom 0x{status:x})"))
    }
}

fn random_bytes(n: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; n];
    fill_random(&mut buf)?;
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

/// `hub.env`: plain KEY=value lines (read by `klark hub _run`, never by a shell).
pub fn hub_env(dir: &Path, addr: &str, machines: &str) -> String {
    format!(
        "HUB_ADDR={addr}\nHUB_DATA_DIR={}\nHUB_MACHINES={machines}\n",
        dir.join("data").to_string_lossy()
    )
}

/// KEY=value lines; blank lines and `#` comments are skipped, values are taken as written.
pub fn parse_env_file(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| !k.trim().is_empty())
        .map(|(k, v)| (k.trim().to_string(), v.to_string()))
        .collect()
}

/// Where a password that klark does not keep came from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Env,
    Sec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Creds {
    pub user: String,
    /// Empty when the password came from the environment or sec: it is in no file of ours.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

// ------------------------------------------------------------------ the account

/// The OS username reduced to what the hub accepts (letters, digits, `.`, `_`, `-`, `@`, starting
/// with a letter or digit, at most 64), or "admin" when nothing is left.
pub fn username_from(os: Option<&str>) -> String {
    let last = os.unwrap_or("").rsplit(['\\', '/']).next().unwrap_or("");
    let kept: String = last
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
        .skip_while(|c| !c.is_ascii_alphanumeric())
        .take(64)
        .collect();
    if kept.is_empty() {
        "admin".into()
    } else {
        kept
    }
}

fn os_username() -> Option<String> {
    let vars: [&str; 3] = if cfg!(windows) {
        ["USERNAME", "USER", "LOGNAME"]
    } else {
        ["USER", "LOGNAME", "USERNAME"]
    };
    vars.iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.trim().is_empty()))
}

/// The account's name now: what the hub noted (it follows renames), else what serve saved.
pub fn account_name(dir: &Path, creds: Option<&Creds>) -> String {
    std::fs::read_to_string(dir.join("data").join("builtin-user"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| creds.map(|c| c.user.clone()))
        .unwrap_or_else(|| "admin".into())
}

/// The two variables, taken out of this process's environment so that nothing started from here
/// inherits them.
#[derive(Default)]
struct Given {
    user: Option<OsString>,
    password: Option<OsString>,
}

impl Given {
    fn take() -> Given {
        let take = |name: &str| {
            let v = std::env::var_os(name).filter(|v| !v.is_empty());
            std::env::remove_var(name);
            v
        };
        Given {
            user: take(USER_VAR),
            password: take(PASSWORD_VAR),
        }
    }

    fn names(&self) -> Vec<&'static str> {
        [
            self.user.is_some().then_some(USER_VAR),
            self.password.is_some().then_some(PASSWORD_VAR),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// Called first thing by every klark command but `klark hub serve`, which reads the variables.
pub fn scrub_account_env(args: &[String]) {
    let serve =
        args.get(1).is_some_and(|a| a == "hub") && args.get(2).is_some_and(|a| a == "serve");
    if !serve {
        std::env::remove_var(USER_VAR);
        std::env::remove_var(PASSWORD_VAR);
    }
}

fn find_in(paths: Option<OsString>, program: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        [".exe", ".cmd", ".bat"]
            .iter()
            .map(|e| format!("{program}{e}"))
            .collect()
    } else {
        vec![program.to_string()]
    };
    std::env::split_paths(&paths?)
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// Run to the end with no terminal input, or kill it after `within` (a prompt must not hang us).
fn run_bounded(cmd: Command, within: Duration) -> Result<std::process::Output, String> {
    run_piped(cmd, None, within)
}

/// The same, with `input` written to its stdin and nothing else to read.
fn run_piped(
    mut cmd: Command,
    input: Option<&str>,
    within: Duration,
) -> Result<std::process::Output, String> {
    let mut child = cmd
        .stdin(match input {
            Some(_) => Stdio::piped(),
            None => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let (Some(text), Some(mut pipe)) = (input, child.stdin.take()) {
        // a child that exits before reading is reported by its status
        let _ = std::io::Write::write_all(&mut pipe, text.as_bytes());
    }
    let end = Instant::now() + within;
    // Both commands run here print a few lines at most, so the pipes cannot fill up.
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("no answer within {} s", within.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().map_err(|e| e.to_string())
}

/// Whether this klarkhub has a subcommand. An older one takes an unknown command as "start
/// serving", so ask first: it ignores `--commands` and only prints its version.
fn hub_has(bin: &Path, command: &str) -> bool {
    let mut cmd = Command::new(bin);
    cmd.args(["version", "--commands"])
        .current_dir(std::env::temp_dir());
    run_bounded(cmd, SEC_TIMEOUT).is_ok_and(|o| {
        o.status.success()
            && String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.trim() == command)
    })
}

fn first_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .to_string()
}

/// Which of the two names sec holds. `sec ls` lists names only, never a value.
fn sec_holds(sec: &Path, cwd: &Path) -> Result<(bool, bool), String> {
    let mut cmd = Command::new(sec);
    cmd.args(["ls", "--json"]).current_dir(cwd);
    let failed = |why: String| {
        format!("sec could not list its names ({why}): unlock it (or `sec init`), or set {USER_VAR} and {PASSWORD_VAR}; nothing was generated")
    };
    let out = run_bounded(cmd, SEC_TIMEOUT).map_err(failed)?;
    if !out.status.success() {
        return Err(failed(first_line(&out.stderr)));
    }
    let list: Vec<Value> = serde_json::from_slice::<Option<Vec<Value>>>(&out.stdout)
        .map_err(|_| failed("unexpected output".into()))?
        .unwrap_or_default();
    let has = |name: &str| list.iter().any(|s| s["name"] == name);
    Ok((has(USER_VAR), has(PASSWORD_VAR)))
}

/// Who a new hub's account will be and where its password comes from.
struct Plan {
    /// The names sec injects into `klarkhub seed`; klark never sees their values.
    sec: Option<(PathBuf, Vec<&'static str>)>,
    /// USER_VAR for the seed, unless sec provides it.
    user: Option<OsString>,
    /// PASSWORD_VAR for the seed, unless sec provides it.
    password: Option<OsString>,
    /// None: klark generated the password and keeps it in credentials.json.
    source: Option<Source>,
}

/// Each of the two, in this order: the environment, sec when it holds the name, then the OS
/// username and a generated password (`saved` is one from an interrupted run).
fn plan_account(
    cx: &Ctx,
    given: &Given,
    saved: Option<&Creds>,
    sec_program: Option<PathBuf>,
) -> Result<Plan, String> {
    let mut user = given.user.clone();
    let mut password = given.password.clone();
    let mut source = password.is_some().then_some(Source::Env);
    let mut names = Vec::new();
    let mut sec = None;
    if user.is_none() || password.is_none() {
        if let Some(path) = sec_program {
            let (has_user, has_password) = sec_holds(&path, &cx.dir)?;
            if user.is_none() && has_user {
                names.push(USER_VAR);
            }
            if password.is_none() && has_password {
                names.push(PASSWORD_VAR);
                source = Some(Source::Sec);
            }
            if !names.is_empty() {
                sec = Some((path, names.clone()));
            }
        }
    }
    if user.is_none() && !names.contains(&USER_VAR) {
        let name = saved.map(|c| c.user.clone());
        user = Some(
            name.unwrap_or_else(|| username_from(os_username().as_deref()))
                .into(),
        );
    }
    if source.is_none() {
        password = Some(match saved.filter(|c| !c.password.is_empty()) {
            Some(c) => c.password.clone().into(),
            None => password_from(&random_bytes(25)?).into(),
        });
    }
    Ok(Plan {
        sec,
        user,
        password,
        source,
    })
}

/// `klarkhub seed` creates the account in the data folder and exits.
fn seed_account(bin: &Path, cx: &Ctx, plan: &Plan) -> Result<(), String> {
    if !hub_has(bin, "seed") {
        return Err(format!(
            "{} is too old to create the account: update the hub (klark update, or point KLARK_HUB_BINARY at a newer klarkhub)",
            bin.display()
        ));
    }
    let mut cmd = match &plan.sec {
        Some((sec, names)) => {
            let mut c = Command::new(sec);
            c.arg("run").arg(names.join(",")).arg("--").arg(bin);
            c
        }
        None => Command::new(bin),
    };
    cmd.arg("seed")
        .current_dir(&cx.dir)
        .env_remove("HUB_ADMIN_PASSWORD")
        .env_remove("HUB_USERS")
        .env("HUB_DATA_DIR", cx.dir.join("data"));
    if let Some(u) = &plan.user {
        cmd.env(USER_VAR, u);
    }
    if let Some(p) = &plan.password {
        cmd.env(PASSWORD_VAR, p);
    }
    let who = if plan.sec.is_some() {
        "sec run klarkhub seed"
    } else {
        "klarkhub seed"
    };
    let out = run_bounded(cmd, SEED_TIMEOUT)
        .map_err(|e| format!("could not create the account ({who}: {e})"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "could not create the account ({who}): {}",
            said.trim()
        ));
    }
    Ok(())
}

/// The password row of the first-run box. It never holds the value.
pub fn password_row(name: &str, creds: Option<&Creds>) -> String {
    match creds {
        Some(Creds {
            source: Some(Source::Env),
            ..
        }) => format!("from {PASSWORD_VAR}"),
        Some(Creds {
            source: Some(Source::Sec),
            ..
        }) => format!("from sec ({PASSWORD_VAR})"),
        Some(c) if !c.password.is_empty() => format!("saved · klark hub creds {name}"),
        _ => "not saved by klark".into(),
    }
}

/// Where `klark hub creds` put the password.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Copied {
    Clipboard,
    /// Sent to the terminal with OSC 52, which cannot confirm it.
    Terminal,
    Nowhere,
}

fn copy_to_clipboard(password: &str, is_tty: bool) -> Copied {
    // OSC 52 writes the value (encoded) to stdout, so only to a terminal.
    if is_tty && crate::selection::should_prefer_osc52() {
        if crate::selection::write_osc52_bytes(password.as_bytes()) {
            return Copied::Terminal;
        }
    } else if crate::platform::write_clipboard(password.as_bytes()) {
        return Copied::Clipboard;
    }
    Copied::Nowhere
}

#[derive(Debug, PartialEq)]
pub struct CredsReply {
    pub out: Vec<String>,
    pub err: Vec<String>,
    pub code: i32,
}

/// What `klark hub creds` says. `user` is the account's name now; `path` is credentials.json.
pub fn creds_reply(
    hub: &str,
    user: &str,
    creds: &Creds,
    path: &Path,
    show: bool,
    is_tty: bool,
    copy: impl FnOnce(&str) -> Copied,
) -> CredsReply {
    let mut r = CredsReply {
        out: Vec::new(),
        err: Vec::new(),
        code: 0,
    };
    let elsewhere = match creds.source {
        Some(Source::Env) => Some(format!(
            "set by {PASSWORD_VAR} when the hub was made; klark did not save it"
        )),
        Some(Source::Sec) => Some(format!("in sec as {PASSWORD_VAR}")),
        None => None,
    };
    if let Some(place) = elsewhere {
        r.out.push(format!("username: {user}"));
        r.out.push(format!("password: {place}"));
        return r;
    }
    let caveat =
        "(the password klark saved; if you changed it on the settings page, use the new one)";
    if show {
        if !may_show_password(is_tty) {
            r.err.push(format!(
                "klark hub: the password is not printed here (not a terminal): run klark hub creds {hub} --show in a terminal, or read {}",
                path.display()
            ));
            r.code = 1;
            return r;
        }
        r.out.push(format!("{user} / {}", creds.password));
        r.err.push(caveat.into());
        return r;
    }
    r.out.push(format!("username: {user}"));
    match copy(&creds.password) {
        Copied::Clipboard => r.out.push("password copied".into()),
        Copied::Terminal => r
            .out
            .push("password copied (sent to your terminal's clipboard)".into()),
        Copied::Nowhere => {
            r.err.push(format!(
                "klark hub: there is no clipboard here: read the file below, or run klark hub creds {hub} --show in a terminal"
            ));
            r.code = 1;
        }
    }
    r.out.push(format!("file: {}", path.display()));
    r.err.push(caveat.into());
    r
}

/// `klark hub creds <name> --reset`: a new password for the hub's account, on the machine the hub
/// runs on. `klarkhub reset-password` takes it on stdin and ends the account's sessions.
pub fn reset_password(
    hub: &str,
    dir: &Path,
    yes: bool,
    is_tty: bool,
    confirm: impl FnOnce(&str) -> bool,
    copy: impl FnOnce(&str) -> Copied,
) -> CredsReply {
    let fail = |why: String| CredsReply {
        out: Vec::new(),
        err: vec![format!("klark hub: {why}")],
        code: 1,
    };
    let path = dir.join("credentials.json");
    let run: Option<RunConf> = std::fs::read_to_string(dir.join("run.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let (Some(old), Some(run), true) = (read_creds(&path), run, dir.join("data/hub.db").exists())
    else {
        return fail(format!(
            "--reset works only for a hub that klark hub serve installed on this machine, and {hub:?} is not one"
        ));
    };
    let bin = PathBuf::from(run.bin);
    if !hub_has(&bin, "reset-password") {
        return fail(format!(
            "this hub's klarkhub is too old to reset a password: update the hub (klark update, then klark hub serve {hub})"
        ));
    }
    let user = account_name(dir, Some(&old));
    if !yes {
        if !is_tty {
            return fail(format!(
                "not a terminal, so nothing was changed: run klark hub creds {hub} --reset in a terminal, or add --yes"
            ));
        }
        if !confirm(&user) {
            return fail("nothing was changed".into());
        }
    }
    let password = match random_bytes(25) {
        Ok(b) => password_from(&b),
        Err(e) => return fail(e),
    };
    let mut cmd = Command::new(&bin);
    cmd.arg("reset-password").current_dir(dir);
    for var in [USER_VAR, PASSWORD_VAR, "HUB_ADMIN_PASSWORD", "HUB_USERS"] {
        cmd.env_remove(var);
    }
    cmd.env("HUB_DATA_DIR", dir.join("data"));
    let done = match run_piped(cmd, Some(&format!("{password}\n")), SEED_TIMEOUT) {
        Ok(o) if o.status.success() => o,
        Ok(o) => {
            return fail(format!(
                "the password was not reset: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ))
        }
        Err(e) => return fail(format!("the password was not reset: {e}")),
    };
    let name = Some(first_line(&done.stdout).trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or(user);
    let creds = Creds {
        user: name.clone(),
        password,
        source: None,
    };
    if let Err(e) = write_creds(&path, &creds) {
        return fail(format!(
            "the password was reset but could not be saved ({e}): run --reset again"
        ));
    }
    let mut r = CredsReply {
        out: vec![
            format!("username: {name}"),
            "password reset; other sign-ins of this account have ended".into(),
        ],
        err: Vec::new(),
        code: 0,
    };
    match copy(&creds.password) {
        Copied::Clipboard => r.out.push("password copied".into()),
        Copied::Terminal => r
            .out
            .push("password copied (sent to your terminal's clipboard)".into()),
        Copied::Nowhere => r.err.push(format!(
            "klark hub: there is no clipboard here: read the file below, or run klark hub creds {hub} --show in a terminal"
        )),
    }
    r.out.push(format!("file: {}", path.display()));
    match old.source {
        Some(Source::Sec) => r.err.push(format!(
            "note: the value in sec as {PASSWORD_VAR} is no longer this hub's password"
        )),
        Some(Source::Env) => r.err.push(format!(
            "note: the {PASSWORD_VAR} used when the hub was made is no longer its password"
        )),
        None => {}
    }
    r.err.push(format!(
        "if sign-in says there were too many attempts, use klark hub open {hub}"
    ));
    r
}

/// `credentials.json`, 0600 on unix.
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

/// The one-time sign-in file the hub reads (`data/login-once`): {"code","expires"}.
pub fn login_once_body(code: &str, now_secs: u64) -> String {
    json!({"code": code, "expires": now_secs + LOGIN_ONCE_SECS}).to_string()
}

pub fn login_once_url(base: &str, code: &str) -> String {
    format!("{base}/login/once?code={code}")
}

fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Writes `data/login-once` and returns the sign-in URL.
fn make_login_url(dir: &Path, base: &str) -> Result<String, String> {
    let code = hex(&random_bytes(24)?);
    write_atomic(
        &dir.join("data").join("login-once"),
        &login_once_body(&code, unix_secs()),
        0o600,
    )?;
    Ok(login_once_url(base, &code))
}

// ------------------------------------------------------------------ looks

/// Colour only on a terminal that wants it (NO_COLOR and TERM=dumb switch it off).
pub fn want_color(is_tty: bool, no_color: Option<&str>, term: Option<&str>) -> bool {
    is_tty && no_color.is_none_or(str::is_empty) && term != Some("dumb")
}

struct Style {
    color: bool,
}

impl Style {
    fn detect() -> Style {
        let tty = std::io::stdout().is_terminal();
        #[cfg(windows)]
        let tty = tty && crossterm::ansi_support::supports_ansi();
        Style {
            color: want_color(
                tty,
                std::env::var("NO_COLOR").ok().as_deref(),
                std::env::var("TERM").ok().as_deref(),
            ),
        }
    }
    fn paint(&self, code: &str, s: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn green(&self, s: &str) -> String {
        self.paint("32", s)
    }
    fn yellow(&self, s: &str) -> String {
        self.paint("33", s)
    }
    fn red(&self, s: &str) -> String {
        self.paint("31", s)
    }
    fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }
}

/// A rounded box around `rows` (label, value, value is emphasised), each padded to one width.
/// Pure text; `paint` styles the value after padding so colour codes never skew the width.
pub fn boxed(rows: &[(String, String)], paint: impl Fn(&str, &str) -> String) -> Vec<String> {
    let label_w = rows
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0);
    let inner: Vec<String> = rows
        .iter()
        .map(|(l, v)| format!("{l:<label_w$}  {v}"))
        .collect();
    let width = inner.iter().map(|s| s.chars().count()).max().unwrap_or(0) + 4;
    let mut out = vec![format!("╭{}╮", "─".repeat(width))];
    for ((l, v), line) in rows.iter().zip(&inner) {
        let pad = width - 3 - line.chars().count();
        out.push(format!(
            "│  {}  {}{} │",
            paint("dim", &format!("{l:<label_w$}")),
            paint("bold", v),
            " ".repeat(pad)
        ));
    }
    out.push(format!("╰{}╯", "─".repeat(width)));
    out
}

const LABEL_W: usize = 14;

struct Report {
    json: bool,
    style: Style,
    steps: Vec<Value>,
    log: Option<std::fs::File>,
}

impl Report {
    fn note(&mut self, line: &str) {
        if let Some(f) = self.log.as_mut() {
            let _ = writeln!(f, "{} {line}", unix_secs());
        }
    }
    fn out(&mut self, line: &str) {
        if !self.json {
            println!("{line}");
        }
    }
    fn line(&mut self, mark: &str, step: &str, label: &str, detail: &str) {
        self.note(&format!("{mark} {step}: {label} {detail}"));
        self.steps
            .push(json!({"step": step, "ok": mark != "✗", "message": detail}));
        let m = match mark {
            "✓" => self.style.green(mark),
            "!" => self.style.yellow(mark),
            _ => self.style.red(mark),
        };
        let l = format!("{label:<LABEL_W$}");
        let l = if mark == "✗" { self.style.red(&l) } else { l };
        self.out(&format!("  {m} {l} {detail}"));
    }
    fn ok(&mut self, step: &str, label: &str, detail: &str) {
        self.line("✓", step, label, detail);
    }
    fn warn(&mut self, step: &str, label: &str, detail: &str) {
        self.line("!", step, label, detail);
    }
    fn say(&mut self, msg: &str) {
        self.note(msg);
        self.out(msg);
    }
    /// Terminal only: never in serve.log, --json or the step list.
    fn say_private(&mut self, msg: &str) {
        self.out(msg);
    }
}

// ------------------------------------------------------------------ environment

fn home_dir() -> Result<PathBuf, String> {
    let vars: [&str; 2] = if cfg!(windows) {
        ["USERPROFILE", "HOME"]
    } else {
        ["HOME", "USERPROFILE"]
    };
    vars.iter()
        .find_map(|v| std::env::var_os(v).filter(|h| !h.is_empty()))
        .map(PathBuf::from)
        .ok_or_else(|| "no home folder (HOME is not set)".to_string())
}

fn hubs_root() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".klark").join("hubs"))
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

fn no_display() -> bool {
    cfg!(all(unix, not(target_os = "macos")))
        && std::env::var_os("DISPLAY").is_none_or(|v| v.is_empty())
        && std::env::var_os("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty())
}

/// The program that opens the browser: $BROWSER (a program path, not split) when set and non-empty.
fn browser_override() -> Option<std::ffi::OsString> {
    browser_from(std::env::var_os("BROWSER"))
}

fn browser_from(v: Option<std::ffi::OsString>) -> Option<std::ffi::OsString> {
    v.filter(|v| !v.is_empty())
}

fn open_browser(url: &str) {
    let mut cmd = if let Some(b) = browser_override() {
        let mut c = Command::new(b);
        c.arg(url);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

// ------------------------------------------------------------------ the binary

fn exe_suffix() -> &'static str {
    if cfg!(windows) {
        ".exe"
    } else {
        ""
    }
}

fn bin_path(root: &Path, version: &str) -> PathBuf {
    root.join("bin")
        .join(format!("klarkhub-{version}{}", exe_suffix()))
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

fn gunzip(gz: &Path, out: &Path) -> Result<(), String> {
    let f = std::fs::File::open(gz).map_err(|e| e.to_string())?;
    let mut dec = flate2::read::GzDecoder::new(f);
    let mut o = std::fs::File::create(out).map_err(|e| e.to_string())?;
    std::io::copy(&mut dec, &mut o)
        .map(|_| ())
        .map_err(|e| format!("could not unpack the klarkhub download ({e}): try again"))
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
        return Ok((dest, format!("klarkhub {version} (already downloaded)")));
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
        let out = work.join(format!("klarkhub{}", exe_suffix()));
        gunzip(&gz, &out)?;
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
            let v = name.strip_prefix("klarkhub-")?;
            let v = v.strip_suffix(".exe").unwrap_or(v).to_string();
            (v != current).then(|| (parse_version(&v).unwrap_or((0, 0, 0)), e.path()))
        })
        .collect();
    old.sort();
    old.pop(); // the previous version stays, for a rollback
    for (_, p) in old {
        let _ = std::fs::remove_file(p);
    }
}

// ------------------------------------------------------------------ run.json and the runner

#[derive(Debug, Serialize, Deserialize)]
struct RunConf {
    bin: String,
}

fn write_run_conf(dir: &Path, bin: &Path) -> Result<(), String> {
    write_atomic(
        &dir.join("run.json"),
        &serde_json::to_string(&RunConf {
            bin: bin.to_string_lossy().to_string(),
        })
        .map_err(|e| e.to_string())?,
        0o600,
    )
}

/// `klark hub _run <name> [--dir <folder>]`: what the hook runs. Loads hub.env into the
/// environment and runs the pinned klarkhub, with no password in it. On unix it replaces this
/// process; on Windows it waits for the child and returns its exit code (the supervisor's job
/// object ends both together).
pub fn run_hub(args: &[String]) -> ! {
    let mut name = None;
    let mut dir = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dir" => dir = it.next().map(PathBuf::from),
            n if name.is_none() && !n.starts_with('-') => name = Some(n.to_string()),
            _ => {}
        }
    }
    let dir = match (dir, name) {
        (Some(d), _) => d,
        (None, Some(n)) => match hubs_root() {
            Ok(r) => r.join(n),
            Err(e) => die(&e),
        },
        _ => die("usage: klark hub _run <name> [--dir <folder>]"),
    };
    let conf: RunConf = std::fs::read_to_string(dir.join("run.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| {
            die(&format!(
                "{}: no run.json: run klark hub serve again",
                dir.display()
            ))
        });
    let mut cmd = Command::new(&conf.bin);
    for var in [USER_VAR, PASSWORD_VAR, "HUB_ADMIN_PASSWORD"] {
        cmd.env_remove(var);
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("hub.env")) {
        for (k, v) in parse_env_file(&text) {
            cmd.env(k, v);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = cmd.exec();
        die(&format!("cannot run {}: {e}", conf.bin))
    }
    #[cfg(not(unix))]
    {
        match cmd.status() {
            Ok(st) => std::process::exit(st.code().unwrap_or(1)),
            Err(e) => die(&format!("cannot run {}: {e}", conf.bin)),
        }
    }
}

fn die(msg: &str) -> ! {
    eprintln!("klark hub: {msg}");
    std::process::exit(1)
}

// ------------------------------------------------------------------ config.toml hook

fn config_path() -> PathBuf {
    crate::config::config_dir().join("config.toml")
}

fn hook_cmd_for(cx: &Ctx) -> String {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "klark".into());
    hook_command(&exe, &cx.name, &cx.dir.to_string_lossy(), cfg!(windows))
}

/// Add or update the hub's managed hook block. Returns true when config.toml changed.
fn ensure_hook(cx: &Ctx) -> Result<bool, String> {
    let hub = cx.name.as_str();
    let path = config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let block = hook_block(hub, &hook_cmd_for(cx));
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
    write_atomic(&path, &new, 0o600)?;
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

/// Stop the hub hook, ignoring a supervisor that is not running.
fn apply_stop(hub: &str) -> bool {
    if !crate::hooks::is_running() {
        return false;
    }
    klark_cmd(&["hooks", "stop", &hook_name(hub)]).0
}

/// Part of `klark hub rm <name>`: when `serve` set the hub up, stop its hook and remove its managed
/// block from config.toml. The hub's folder (data, credentials, backups) is kept. Returns the
/// lines to print, or None when this hub has no managed block.
pub fn forget_served(name: &str) -> Result<Option<Vec<String>>, String> {
    let path = config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let Some(new) = remove_block(&text, name) else {
        return Ok(None);
    };
    let mut out = Vec::new();
    if apply_stop(name) {
        out.push(format!("stopped the hub {name:?}"));
    }
    if new.trim().is_empty() {
        write_atomic(&path, "", 0o600)?;
    } else {
        new.parse::<toml::Value>().map_err(|e| {
            format!("config.toml would not be valid TOML without the hub block ({e}): remove the klarkhub-{name} block by hand")
        })?;
        write_atomic(&path, &new, 0o600)?;
    }
    out.push(format!(
        "removed the {} hook from config.toml",
        hook_name(name)
    ));
    // The running server holds the old hook list until it reloads; no server running is fine.
    if klark_cmd(&["server", "reload-config"]).0 {
        out.push("reloaded the running server's config".to_string());
    }
    if let Ok(root) = hubs_root() {
        let dir = root.join(name);
        if dir.exists() {
            out.push(format!(
                "data kept in {} (delete the folder to remove it)",
                dir.display()
            ));
        }
    }
    Ok(Some(out))
}

// ------------------------------------------------------------------ serve

struct Ctx {
    root: PathBuf,
    dir: PathBuf,
    name: String,
    version: String,
}

impl Ctx {
    fn new(name: &str) -> Result<Ctx, String> {
        let root = hubs_root()?;
        Ok(Ctx {
            dir: root.join(name),
            root,
            name: name.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }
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

/// Windows: CreateProcess hands a child every inheritable handle, so a hub process started
/// by serve (the hooks supervisor, the hub connection) would keep this process's stdout pipe
/// open, and whoever reads `klark hub serve` output (a script, an agent) would wait for EOF
/// forever. Mark our own std handles non-inheritable; children that need them get duplicates.
#[cfg(windows)]
fn keep_std_handles_home() {
    use windows_sys::Win32::Foundation::{
        SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle has no preconditions; a null or invalid handle just makes
        // SetHandleInformation fail, which is ignored.
        unsafe {
            let h = GetStdHandle(which);
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}
#[cfg(not(windows))]
fn keep_std_handles_home() {}

pub fn run(args: &[String]) -> ! {
    keep_std_handles_home();
    let given = Given::take();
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
        style: Style::detect(),
        steps: Vec::new(),
        log: None,
    };
    let code = match serve(&o, &given, &mut rep) {
        Ok(mut v) => {
            v["ok"] = json!(true);
            v["steps"] = json!(rep.steps);
            if json {
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            0
        }
        Err(msg) => {
            rep.line("✗", "failed", "Failed", &msg);
            if json {
                println!("{}", json!({"ok": false, "error": msg, "steps": rep.steps}));
            }
            1
        }
    };
    std::process::exit(code)
}

/// The value itself may be printed only when stdout is a terminal (`creds --show`).
pub fn may_show_password(is_tty: bool) -> bool {
    is_tty
}

/// The rows of the result block. They are built from the username and where the password is,
/// never from the value.
pub fn access_rows(url: &str, user: &str, password_row: &str) -> Vec<(String, String)> {
    vec![
        ("Open".to_string(), url.to_string()),
        ("Sign in".to_string(), user.to_string()),
        ("Password".to_string(), password_row.to_string()),
    ]
}

fn show_access(rep: &mut Report, rows: &[(String, String)]) {
    if rep.json {
        return;
    }
    rep.say_private("");
    if std::io::stdout().is_terminal() {
        let style = Style {
            color: rep.style.color,
        };
        let lines = boxed(rows, |kind, s| match kind {
            "dim" => style.dim(s),
            _ => style.bold(s),
        });
        for l in lines {
            rep.say_private(&format!("  {l}"));
        }
        rep.say_private(&format!(
            "  {}",
            rep.style.dim("later: klark hub open  ·  klark hub creds")
        ));
    } else {
        for (l, v) in rows {
            rep.say_private(&format!("  {l:<9} {v}"));
        }
    }
}

fn serve(o: &ServeOptions, given: &Given, rep: &mut Report) -> Result<Value, String> {
    let cx = Ctx::new(&o.name)?;
    mkdir_private(&cx.root)?;
    mkdir_private(&cx.dir)?;
    mkdir_private(&cx.dir.join("data"))?;
    rep.log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(cx.p("serve.log"))
        .ok();
    let hub = hook_name(&cx.name);
    let creds_path = cx.p("credentials.json");
    // A hub with a database has its account; only a new one takes the variables or sec.
    let new_account = !cx.p("data").join("hub.db").exists();
    let first_run = new_account && read_creds(&creds_path).is_none_or(|c| c.source.is_none());
    // Left by an older klark whose first run did not finish: its password still has to reach the hub.
    let old_seed = std::fs::read_to_string(cx.p("first-start.env"))
        .ok()
        .and_then(|t| {
            parse_env_file(&t)
                .into_iter()
                .find(|(k, _)| k == "HUB_ADMIN_PASSWORD")
        });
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

    if !new_account && !given.names().is_empty() {
        rep.warn(
            "account",
            "Account",
            &format!(
                "{} ignored: this hub already has its account (change it at /settings/account)",
                given.names().join(" and ")
            ),
        );
    }

    // Fast path: nothing to do.
    if !new_account
        && old_seed.is_none()
        && healthy
        && !upgrade
        && !reconfigure
        && st.as_ref().is_some_and(|s| s.version.is_some())
    {
        let s = st.clone().unwrap();
        let want = hook_block(&cx.name, &hook_cmd_for(&cx));
        let hook_ok = std::fs::read_to_string(config_path())
            .map(|t| has_block(&t, &cx.name, &want))
            .unwrap_or(false);
        if hook_ok && saved.as_ref().is_some_and(|h| h.url == s.url()) {
            if !crate::hub_cmd::connection_running(&cx.name) {
                crate::hub_cmd::start_background(&cx.name, true);
            }
            let linked = if crate::hub_cmd::connection_running(&cx.name) {
                "this machine linked".to_string()
            } else {
                format!("not connected: klark hub connect {}", cx.name)
            };
            let ver = s.version.clone().unwrap_or_default();
            let line = format!(
                "  {} {:<LABEL_W$} {}  {}",
                rep.style.green("✓"),
                format!("{} is up", cx.name),
                rep.style.bold(&s.url()),
                rep.style.dim(&format!("{ver} · {linked}"))
            );
            rep.note(&format!(
                "{} already running at {} ({ver})",
                cx.name,
                s.url()
            ));
            rep.out(&line);
            rep.steps.push(json!({"step": "running", "ok": true, "message": format!("{} at {}", cx.name, s.url())}));
            return Ok(
                json!({"name": cx.name, "url": s.url(), "version": s.version, "first_run": false, "mode": "reuse", "credentials": "hidden"}),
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
    let verb = match mode {
        "install" => "installing".to_string(),
        "upgrade" => format!("upgrading from {}", old_version.clone().unwrap_or_default()),
        "reconfigure" => "restarting with new settings".to_string(),
        _ => "starting".to_string(),
    };
    rep.say("");
    let head = format!(
        "  {}  {}  {}",
        rep.style.bold("klark hub"),
        rep.style.dim(&format!("· {} · {} ·", cx.name, cx.version)),
        verb
    );
    rep.say(&head);
    rep.say("");

    // 1. the binary
    let (bin, how) = ensure_binary(&cx.root, &cx.version).inspect_err(|e| rep.note(e))?;
    rep.ok("binary", "Hub binary", &how);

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
        rep.ok("port", "Port", &format!("{want_port} is taken, using {p}"));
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

    // 3. this machine's token, and the account of a new hub
    let token = match &saved {
        Some(h) if !h.token.is_empty() && h.url.starts_with("http://127.0.0.1:") => h.token.clone(),
        Some(h) if !h.token.is_empty() && !first_run => h.token.clone(),
        _ => hex(&random_bytes(32)?),
    };
    let before = read_creds(&creds_path);
    let plan = if new_account {
        let sec = find_in(std::env::var_os("PATH"), "sec");
        Some(plan_account(&cx, given, before.as_ref(), sec)?)
    } else {
        old_seed.as_ref().map(|(_, pw)| Plan {
            sec: None,
            user: None,
            password: Some(pw.into()),
            source: None,
        })
    };
    if let Some(plan) = &plan {
        // Written before the seed, so that an interrupted run finds the same password; a password
        // that is not ours is never written.
        let creds = Creds {
            user: plan
                .user
                .as_ref()
                .map(|u| u.to_string_lossy().to_string())
                .or_else(|| before.as_ref().map(|c| c.user.clone()))
                .unwrap_or_else(|| "admin".into()),
            password: match (plan.source, &plan.password) {
                (None, Some(p)) => p.to_string_lossy().to_string(),
                _ => String::new(),
            },
            source: plan.source,
        };
        write_creds(&creds_path, &creds)?;
        if let Err(e) = seed_account(&bin, &cx, plan) {
            if plan.source.is_some() {
                let _ = std::fs::remove_file(&creds_path);
            }
            return Err(e);
        }
        let user = account_name(&cx.dir, Some(&creds));
        write_creds(
            &creds_path,
            &Creds {
                user: user.clone(),
                ..creds
            },
        )?;
        let _ = std::fs::remove_file(cx.p("first-start.env"));
        rep.ok(
            "credentials",
            "Credentials",
            &format!("account {user} and this machine's token created"),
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

    // 4. the hook; upgrades swap run.json after the old hub is stopped
    let backup_note;
    if mode == "upgrade" && cx.p("run.json").exists() {
        let _ = apply_stop(&cx.name);
        let old = old_version.clone().unwrap_or_else(|| "unknown".into());
        let _ = std::fs::create_dir_all(cx.p("data").join("backup"));
        let dbf = cx.p("data").join("hub.db");
        let bak = cx
            .p("data")
            .join("backup")
            .join(format!("pre-upgrade-{old}.db"));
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
                "Backup",
                &format!("hub.db saved to {}", b.display()),
            );
        }
    } else {
        backup_note = None;
    }
    let old_run = std::fs::read_to_string(cx.p("run.json")).ok();
    write_run_conf(&cx.dir, &bin)?;
    let changed = ensure_hook(&cx)?;
    rep.ok(
        "hook",
        "Supervised",
        &format!("klark hook {hub}, restarts on failure"),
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
            // roll back: old run.json and hub.db, then start again
            let _ = apply_stop(&cx.name);
            if let Some(b) = &backup_note {
                let db = cx.p("data").join("hub.db");
                let _ = std::fs::copy(b, &db);
                let _ = std::fs::remove_file(cx.p("data").join("hub.db-wal"));
                let _ = std::fs::remove_file(cx.p("data").join("hub.db-shm"));
            }
            if let Some(s) = &old_run {
                let _ = write_atomic(&cx.p("run.json"), s, 0o600);
            }
            let _ = apply_hook(&cx.name, false);
            let rolled_back = wait_healthy(port, HEALTH_WAIT);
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
    rep.ok(
        "start",
        "Started",
        &format!("healthy in {} s", t0.elapsed().as_secs().max(1)),
    );

    // 6. a password we hold: prove it signs in
    if plan.as_ref().is_some_and(|p| p.source.is_none()) {
        if let Some(c) = read_creds(&creds_path) {
            let r = klark_link::http::request(
                "POST",
                &format!("{url}/api/auth/login"),
                None,
                Some(&json!({"username": c.user, "password": c.password})),
                HTTP_TIMEOUT,
            );
            match r {
                Ok(r) if r.ok() => rep.ok("account", "Account", "sign-in verified"),
                _ => rep.warn(
                    "account",
                    "Account",
                    &format!(
                        "the saved password did not sign in: see {}",
                        cx.p("serve.log").display()
                    ),
                ),
            }
        }
    }
    cx.save_state(&State {
        version: Some(cx.version.clone()),
        ..new_state.clone()
    })?;
    prune_binaries(&cx.root, &cx.version);

    // 7. link this machine
    // In addition to any other connection (a team hub): those keep running, and the default hub
    // stays as it was (Hubs::add only sets one when there was none).
    let others = crate::hub_cmd::other_connections(&cx.name);
    crate::hub_cmd::start_background(&cx.name, true);
    let linked = true;
    let also = if others.is_empty() {
        String::new()
    } else {
        format!(" (also connected to {})", others.join(", "))
    };
    rep.ok(
        "link",
        "This machine",
        &format!(
            "linked{also}{}",
            if others.is_empty() {
                ", no approval needed"
            } else {
                ""
            }
        ),
    );
    if mode == "upgrade" {
        rep.ok("upgrade", "Upgraded", &format!("hub is now {}", cx.version));
    }
    if bind != "127.0.0.1" {
        rep.warn(
            "lan",
            "LAN",
            "plain HTTP on every network interface: put TLS in front before others use it",
        );
    }

    // 8. the way in
    let tty = std::io::stdout().is_terminal();
    let creds = read_creds(&creds_path);
    let user = account_name(&cx.dir, creds.as_ref());
    show_access(
        rep,
        &access_rows(&url, &user, &password_row(&cx.name, creds.as_ref())),
    );
    let mut opened = false;
    if !(o.no_browser || o.json || !tty || no_display()) {
        match make_login_url(&cx.dir, &url) {
            Ok(u) => {
                open_browser(&u);
                opened = true;
                rep.say_private(&format!(
                    "\n  {}",
                    rep.style
                        .dim(&format!("opening your browser, signed in as {user}"))
                ));
            }
            Err(e) => rep.note(&e),
        }
    }
    rep.say_private("");
    Ok(
        json!({"name": cx.name, "url": url, "version": cx.version, "first_run": first_run, "mode": mode,
              "linked": linked, "bind": bind, "admin_user": user, "credentials": "hidden", "browser_opened": opened}),
    )
}

// ------------------------------------------------------------------ open, creds, stop-server

fn name_arg(args: &[String]) -> Result<String, String> {
    match args {
        [] => Ok("local".into()),
        [n] if !n.starts_with('-') => valid_hub_name(n).map(|_| n.clone()),
        _ => Err("expected at most one hub name".into()),
    }
}

fn name_or_exit(args: &[String]) -> String {
    name_arg(args).unwrap_or_else(|e| {
        eprintln!("klark hub: {e}\n{USAGE}");
        std::process::exit(2)
    })
}

/// `klark hub open [<name>]`: the browser, signed in through a one-time link.
pub fn open(args: &[String]) -> ! {
    keep_std_handles_home();
    let name = name_or_exit(args);
    let cx = Ctx::new(&name).unwrap_or_else(|e| die(&e));
    let Some(st) = cx.load_state() else {
        die(&format!(
            "no hub {name:?} here: run klark hub serve {name} first"
        ))
    };
    if !health_ok(st.port) {
        die(&format!(
            "the hub {name:?} is not running at {}: run klark hub serve {name}",
            st.url()
        ));
    }
    let style = Style::detect();
    let url = make_login_url(&cx.dir, &st.url()).unwrap_or_else(|e| die(&e));
    if no_display() {
        println!(
            "  {} {:<LABEL_W$} {}",
            style.yellow("!"),
            "No display",
            "open this link within 60 s (single use):"
        );
        println!("    {url}");
    } else {
        open_browser(&url);
        println!(
            "  {} {:<LABEL_W$} {}  {}",
            style.green("✓"),
            "Browser",
            style.bold(&st.url()),
            style.dim(&format!(
                "signed in as {}",
                account_name(&cx.dir, read_creds(&cx.p("credentials.json")).as_ref())
            ))
        );
    }
    std::process::exit(0)
}

pub fn creds(args: &[String]) -> ! {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let (show, reset, yes) = (has("--show"), has("--reset"), has("--yes"));
    let rest: Vec<String> = args
        .iter()
        .filter(|a| !["--show", "--reset", "--yes"].contains(&a.as_str()))
        .cloned()
        .collect();
    let name = name_or_exit(&rest);
    if (reset && show) || (yes && !reset) {
        eprintln!(
            "klark hub: --show and --reset do not go together, and --yes is for --reset\n{USAGE}"
        );
        std::process::exit(2);
    }
    let Ok(root) = hubs_root() else {
        die("no home folder");
    };
    let dir = root.join(&name);
    if reset {
        let out_tty = std::io::stdout().is_terminal();
        finish(reset_password(
            &name,
            &dir,
            yes,
            std::io::stdin().is_terminal(),
            |user| {
                eprint!("Reset the password of {user} on hub {name:?}? [y/N] ");
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).is_ok()
                    && matches!(line.trim(), "y" | "Y" | "yes")
            },
            |pw| copy_to_clipboard(pw, out_tty),
        ));
    }
    let path = dir.join("credentials.json");
    let Some(c) = read_creds(&path) else {
        die(&format!("no credentials for {name:?}: run klark hub serve {name} first (only a hub that serve installed has them)"))
    };
    let tty = std::io::stdout().is_terminal();
    let reply = creds_reply(
        &name,
        &account_name(&dir, Some(&c)),
        &c,
        &path,
        show,
        tty,
        |pw| copy_to_clipboard(pw, tty),
    );
    finish(reply)
}

fn finish(reply: CredsReply) -> ! {
    for l in &reply.out {
        println!("{l}");
    }
    for l in &reply.err {
        eprintln!("{l}");
    }
    std::process::exit(reply.code)
}

pub fn stop_server(args: &[String]) -> ! {
    keep_std_handles_home();
    let name = name_or_exit(args);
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
    #[test]
    fn browser_variable_is_used_only_when_non_empty() {
        use std::ffi::OsString;
        assert_eq!(super::browser_from(None), None);
        assert_eq!(super::browser_from(Some(OsString::new())), None);
        let p = OsString::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
        assert_eq!(super::browser_from(Some(p.clone())), Some(p));
    }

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
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let held = l.local_addr().unwrap().port();
        assert!(!port_free("127.0.0.1", held));
        let next = pick_port(held, |p| port_free("127.0.0.1", p)).unwrap();
        assert_ne!(next, held);
    }

    #[test]
    fn hook_block_is_replaced_not_duplicated() {
        let cmd = hook_command("/h/bin/klark", "local", "/h/.klark/hubs/local", false);
        let block = hook_block("local", &cmd);
        assert!(block.contains("name = \"klarkhub-local\""));
        assert!(block.contains("restart = \"on-failure\""));
        let user =
            "[ui]\nfoo = 1\n\n[[hooks.start]]\nname = \"dmcp\"\nrun = \"dmcp terminal serve\"\n";
        let once = upsert_block(user, "local", &block);
        assert!(once.starts_with(user), "the user's text is untouched");
        assert!(has_block(&once, "local", &block));
        assert!(once.parse::<toml::Value>().is_ok());
        assert_eq!(upsert_block(&once, "local", &block), once);
        let other = hook_block(
            "local",
            &hook_command("/elsewhere/klark", "local", "/d", false),
        );
        let twice = upsert_block(&once, "local", &other);
        assert_eq!(twice.matches("klarkhub-local").count(), 1);
        assert!(twice.contains("/elsewhere/klark") && !twice.contains("/h/bin/klark"));
        assert!(twice.starts_with(user));
        let both = upsert_block(&twice, "lab", &hook_block("lab", "x"));
        let v: toml::Value = both.parse().unwrap();
        assert_eq!(v["hooks"]["start"].as_array().unwrap().len(), 3);
        let t = upsert_block("a = 1", "local", &block);
        assert!(t.starts_with("a = 1\n\n# >>>"));
        // CRLF files (Windows) keep working
        let crlf = upsert_block("a = 1\r\n", "local", &block).replace('\n', "\r\n");
        let swapped = upsert_block(&crlf, "local", &other);
        assert_eq!(swapped.matches("klarkhub-local").count(), 1);
    }

    #[test]
    fn remove_block_takes_only_its_own_block() {
        let block = hook_block("local", "run-local");
        let user = "[ui]\nfoo = 1\n\n[[hooks.start]]\nname = \"dmcp\"\nrun = \"x\"\n";
        // appended: the file is back to what the user wrote
        let with = upsert_block(user, "local", &block);
        assert_eq!(remove_block(&with, "local").as_deref(), Some(user));
        // two hubs: only the named one goes
        let two = upsert_block(&with, "lab", &hook_block("lab", "run-lab"));
        let only_lab = remove_block(&two, "local").unwrap();
        assert!(!only_lab.contains("klarkhub-local") && only_lab.contains("klarkhub-lab"));
        assert!(only_lab.parse::<toml::Value>().is_ok());
        // block in the middle, user text after it
        let mid = format!("a = 1\n\n{block}\n[ui]\nb = 2\n");
        let cut = remove_block(&mid, "local").unwrap();
        assert!(cut.contains("a = 1") && cut.contains("b = 2") && !cut.contains("klarkhub"));
        // only block: empty file
        assert_eq!(remove_block(&block, "local").as_deref(), Some(""));
        // no block, or another hub's block: None
        assert_eq!(remove_block(user, "local"), None);
        assert_eq!(remove_block(&with, "lab"), None);
        // CRLF
        let crlf = with.replace('\n', "\r\n");
        let back = remove_block(&crlf, "local").unwrap();
        assert_eq!(back, user.replace('\n', "\r\n"));
    }

    #[test]
    fn hook_command_quotes_for_each_shell() {
        assert_eq!(
            hook_command("/h/o'brien/klark", "local", "/h/.klark/hubs/local", false),
            "'/h/o'\\''brien/klark' hub _run local --dir '/h/.klark/hubs/local'"
        );
        let w = hook_command(
            r"C:\Program Files\klark\klark.exe",
            "local",
            r"C:\Users\A B\.klark\hubs\local",
            true,
        );
        assert_eq!(
            w,
            r#""C:\Program Files\klark\klark.exe" hub _run local --dir "C:\Users\A B\.klark\hubs\local""#
        );
        // and it survives TOML
        let v: toml::Value = hook_block("local", &w).parse().unwrap();
        assert_eq!(v["hooks"]["start"][0]["run"].as_str().unwrap(), w);
    }

    #[test]
    fn env_files_are_plain_and_hold_no_password() {
        let env = hub_env(Path::new("/d e"), "127.0.0.1:7470", "box=abc");
        assert!(!env.contains("PASSWORD"));
        let kv = parse_env_file(&format!("# c\r\n{env}\r\nHUB_ADMIN_PASSWORD=a=b-c\n\n"));
        assert!(kv.contains(&("HUB_ADDR".into(), "127.0.0.1:7470".into())));
        assert!(kv
            .iter()
            .any(|(k, v)| k == "HUB_DATA_DIR" && v.ends_with("data") && v.contains("d e")));
        assert!(kv.contains(&("HUB_MACHINES".into(), "box=abc".into())));
        assert!(
            kv.contains(&("HUB_ADMIN_PASSWORD".into(), "a=b-c".into())),
            "values keep '='"
        );
        assert_eq!(parse_env_file("\n#x\nnoequals\n=v\n"), vec![]);
    }

    #[test]
    fn creds_file_is_private_and_roundtrips() {
        let d = tmp("creds");
        let p = d.join("credentials.json");
        let c = Creds {
            user: "admin".into(),
            password: "abcde-fghjk".into(),
            source: None,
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
        assert_eq!(
            machines_entry("box", "abc"),
            "box=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(random_bytes(32).unwrap().len(), 32);
        assert_ne!(random_bytes(16).unwrap(), random_bytes(16).unwrap());
    }

    #[test]
    fn password_shows_only_on_a_terminal() {
        assert!(may_show_password(true));
        assert!(!may_show_password(false));
    }

    #[test]
    fn login_once_file_and_url() {
        let body: Value = serde_json::from_str(&login_once_body("abc", 1000)).unwrap();
        assert_eq!(body, json!({"code": "abc", "expires": 1060}));
        assert_eq!(
            login_once_url("http://127.0.0.1:7470", "abc"),
            "http://127.0.0.1:7470/login/once?code=abc"
        );
        let d = tmp("once");
        let u = make_login_url(&d, "http://x").unwrap();
        let code = u.rsplit('=').next().unwrap().to_string();
        assert_eq!(code.len(), 48);
        let text = std::fs::read_to_string(d.join("data").join("login-once")).unwrap();
        assert!(text.contains(&code));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(d.join("data").join("login-once"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(m & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn colour_and_box() {
        assert!(want_color(true, None, Some("xterm")));
        assert!(!want_color(false, None, Some("xterm")), "not a terminal");
        assert!(!want_color(true, Some("1"), Some("xterm")), "NO_COLOR");
        assert!(
            want_color(true, Some(""), Some("xterm")),
            "empty NO_COLOR is unset"
        );
        assert!(!want_color(true, None, Some("dumb")));
        let rows = vec![
            ("Open".to_string(), "http://127.0.0.1:7470".to_string()),
            ("Password".to_string(), "abc".to_string()),
        ];
        let plain = boxed(&rows, |_, s| s.to_string());
        let widths: Vec<usize> = plain.iter().map(|l| l.chars().count()).collect();
        assert!(
            widths.iter().all(|w| *w == widths[0]),
            "every row is as wide as the frame: {plain:?}"
        );
        // colour codes do not change the visible width
        let styled = boxed(&rows, |k, s| {
            format!("\x1b[{}m{s}\x1b[0m", if k == "dim" { 2 } else { 1 })
        });
        let strip = |l: &str| {
            let mut out = String::new();
            let mut skip = false;
            for c in l.chars() {
                match (skip, c) {
                    (_, '\x1b') => skip = true,
                    (true, 'm') => skip = false,
                    (false, c) => out.push(c),
                    _ => {}
                }
            }
            out
        };
        assert_eq!(styled.iter().map(|l| strip(l)).collect::<Vec<_>>(), plain);
    }

    #[test]
    fn usernames_are_reduced_to_what_the_hub_accepts() {
        for (os, want) in [
            (Some("pat"), "pat"),
            (Some("Pat.Doe-2@x_y"), "Pat.Doe-2@x_y"),
            (Some("EXAMPLE\\Pat Doe"), "PatDoe"),
            (Some("_-.pat"), "pat"),
            (Some("zoë"), "zo"),
            (Some("  "), "admin"),
            (Some("---"), "admin"),
            (None, "admin"),
        ] {
            assert_eq!(username_from(os), want, "{os:?}");
        }
        assert_eq!(username_from(Some(&"a".repeat(80))).len(), 64);
    }

    fn saved(password: &str, source: Option<Source>) -> Creds {
        Creds {
            user: "pat".into(),
            password: password.into(),
            source,
        }
    }

    #[test]
    fn the_box_never_holds_a_password() {
        let secret = "fake-password-value";
        for creds in [
            Some(saved(secret, None)),
            Some(saved("", Some(Source::Env))),
            Some(saved("", Some(Source::Sec))),
            None,
        ] {
            let rows = access_rows(
                "http://127.0.0.1:7470",
                "pat",
                &password_row("local", creds.as_ref()),
            );
            let text = boxed(&rows, |_, s| s.to_string()).join("\n");
            assert!(!text.contains(secret), "{text}");
            assert!(text.contains("pat") && !text.contains("admin"), "{text}");
        }
        assert_eq!(
            password_row("local", Some(&saved(secret, None))),
            "saved · klark hub creds local"
        );
        assert_eq!(
            password_row("local", Some(&saved("", Some(Source::Env)))),
            "from KLARKHUB_ADMIN_PWD"
        );
        assert_eq!(
            password_row("local", Some(&saved("", Some(Source::Sec)))),
            "from sec (KLARKHUB_ADMIN_PWD)"
        );
    }

    #[test]
    fn creds_copies_and_shows_only_on_a_terminal() {
        let secret = "fake-password-value";
        let c = saved(secret, None);
        let path = Path::new("/h/credentials.json");
        let mut copied = String::new();
        let r = creds_reply("local", "paul", &c, path, false, false, |p| {
            copied = p.to_string();
            Copied::Clipboard
        });
        assert_eq!(copied, secret);
        assert_eq!(r.code, 0);
        assert_eq!(
            r.out,
            [
                "username: paul",
                "password copied",
                "file: /h/credentials.json"
            ]
        );
        assert!(!format!("{r:?}").contains(secret));

        let r = creds_reply("local", "paul", &c, path, false, true, |_| Copied::Nowhere);
        assert_eq!(r.code, 1);
        assert!(r.err[0].contains("no clipboard") && r.err[0].contains("--show"));
        assert!(!format!("{r:?}").contains(secret));

        let r = creds_reply("local", "paul", &c, path, true, false, |_| {
            panic!("--show copies nothing")
        });
        assert_eq!(r.code, 1);
        assert!(!format!("{r:?}").contains(secret));
        let r = creds_reply("local", "paul", &c, path, true, true, |_| {
            panic!("--show copies nothing")
        });
        assert_eq!(r.out, [format!("paul / {secret}")]);

        for (source, place) in [
            (Source::Sec, "in sec as KLARKHUB_ADMIN_PWD"),
            (Source::Env, "KLARKHUB_ADMIN_PWD"),
        ] {
            for show in [false, true] {
                let r = creds_reply(
                    "local",
                    "paul",
                    &saved("", Some(source)),
                    path,
                    show,
                    true,
                    |_| panic!("nothing to copy"),
                );
                assert!(r.out[1].contains(place), "{r:?}");
                assert_eq!(r.code, 0);
            }
        }
    }

    #[test]
    fn a_password_that_is_not_ours_is_not_written() {
        let d = tmp("nopw");
        let p = d.join("credentials.json");
        write_creds(&p, &saved("", Some(Source::Sec))).unwrap();
        assert!(!std::fs::read_to_string(&p).unwrap().contains("password"));
        assert_eq!(read_creds(&p), Some(saved("", Some(Source::Sec))));
        // a file written by an older klark
        std::fs::write(&p, r#"{"user":"admin","password":"old-fake-password"}"#).unwrap();
        assert_eq!(read_creds(&p).unwrap().source, None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_name_follows_what_the_hub_noted() {
        let d = tmp("name");
        assert_eq!(account_name(&d, None), "admin");
        assert_eq!(account_name(&d, Some(&saved("x", None))), "pat");
        std::fs::create_dir_all(d.join("data")).unwrap();
        std::fs::write(d.join("data").join("builtin-user"), "paul\n").unwrap();
        assert_eq!(account_name(&d, Some(&saved("x", None))), "paul");
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    fn ctx(dir: &Path) -> Ctx {
        Ctx {
            root: dir.to_path_buf(),
            dir: dir.to_path_buf(),
            name: "local".into(),
            version: "0.0.0".into(),
        }
    }

    #[cfg(unix)]
    fn script(path: &Path, body: &str) {
        std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        make_executable(path).unwrap();
    }

    /// A stand-in for sec: `ls --json` lists `names`; `run A,B -- cmd` sets them to fake values.
    #[cfg(unix)]
    fn fake_sec(dir: &Path, names: &[&str]) -> PathBuf {
        let list: Vec<String> = names
            .iter()
            .map(|n| format!("{{\"name\":\"{n}\"}}"))
            .collect();
        script(
            &dir.join("sec"),
            &format!(
                "if [ \"$1\" = ls ]; then echo '[{}]'; exit 0; fi\n\
                 for n in $(echo \"$2\" | tr , ' '); do\n\
                 case $n in KLARKHUB_ADMIN_USER) export $n=secuser;; *) export $n=sec-fake-password;; esac\n\
                 done\nshift 3\nexec \"$@\"",
                list.join(",")
            ),
        );
        find_in(Some(dir.into()), "sec").expect("the fake sec is on the path")
    }

    #[cfg(unix)]
    #[test]
    fn the_account_comes_from_env_then_sec_then_klark() {
        let d = tmp("plan");
        let cx = ctx(&d);
        let env = |user: Option<&str>, password: Option<&str>| Given {
            user: user.map(Into::into),
            password: password.map(Into::into),
        };
        let both = fake_sec(&d, &[USER_VAR, PASSWORD_VAR]);

        // the environment wins, and sec is not asked
        let p = plan_account(
            &cx,
            &env(Some("pat"), Some("env-fake-password")),
            None,
            Some(d.join("no-such-sec")),
        )
        .unwrap();
        assert_eq!(p.source, Some(Source::Env));
        assert!(p.sec.is_none());

        // sec holds both: klark has neither value
        let p = plan_account(&cx, &env(None, None), None, Some(both.clone())).unwrap();
        assert_eq!(p.source, Some(Source::Sec));
        assert!(p.user.is_none() && p.password.is_none());
        assert_eq!(p.sec.unwrap().1, [USER_VAR, PASSWORD_VAR]);

        // each on its own
        let p = plan_account(&cx, &env(Some("pat"), None), None, Some(both)).unwrap();
        assert_eq!(p.sec.unwrap().1, [PASSWORD_VAR]);

        // neither: the OS username and a generated password
        let none = fake_sec(&d, &["SOMETHING_ELSE"]);
        for sec in [Some(none), None] {
            let p = plan_account(&cx, &env(None, None), None, sec).unwrap();
            assert_eq!(p.source, None);
            assert!(p.sec.is_none() && p.user.is_some());
            assert_eq!(p.password.unwrap().len(), 29);
        }

        // a locked or broken sec stops; nothing is generated
        script(&d.join("sec"), "echo 'sec: locked' >&2; exit 1");
        let e = plan_account(&cx, &env(None, None), None, Some(d.join("sec")))
            .err()
            .unwrap();
        assert!(e.contains("sec: locked") && e.contains(PASSWORD_VAR), "{e}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    #[test]
    fn the_seed_gets_the_password_in_its_environment_only() {
        let d = tmp("seed");
        let cx = ctx(&d);
        let sec = fake_sec(&d, &[PASSWORD_VAR]);
        let hub = d.join("klarkhub");
        script(
            &hub,
            "[ \"$1\" = version ] && { echo seed; exit 0; }\nprintf '%s %s %s\\n' \"$1\" \"$KLARKHUB_ADMIN_USER\" \"$KLARKHUB_ADMIN_PWD\" > seen",
        );
        let given = Given {
            user: Some("pat".into()),
            password: None,
        };
        let plan = plan_account(&cx, &given, None, Some(sec)).unwrap();
        seed_account(&hub, &cx, &plan).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.join("seen")).unwrap(),
            "seed pat sec-fake-password\n"
        );
        // what the hub refuses is reported in its words
        script(
            &hub,
            "[ \"$1\" = version ] && { echo seed; exit 0; }\necho 'KLARKHUB_ADMIN_PWD: a password is 8 to 72 characters' >&2; exit 1",
        );
        let e = seed_account(&hub, &cx, &plan).unwrap_err();
        assert!(e.contains("8 to 72"), "{e}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    #[test]
    fn a_klarkhub_too_old_for_a_command_is_never_run_with_it() {
        let d = tmp("oldhub");
        let cx = ctx(&d);
        let hub = d.join("klarkhub");
        // like 0.14.0: `version` ignores what follows, anything unknown starts serving
        script(
            &hub,
            &format!(
                "[ \"$1\" = version ] && {{ echo 0.14.0; exit 0; }}\ntouch {}",
                d.join("served").display()
            ),
        );
        let plan = plan_account(
            &cx,
            &Given {
                user: None,
                password: None,
            },
            None,
            None,
        )
        .unwrap();
        assert!(seed_account(&hub, &cx, &plan)
            .unwrap_err()
            .contains("too old"));
        installed(&d, &hub, None);
        let r = reset_password("t", &d, true, false, |_| true, |_| Copied::Clipboard);
        assert!(r.code == 1 && r.err[0].contains("update the hub"), "{r:?}");
        assert!(!d.join("served").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    /// A hub folder as serve leaves it, with `hub` as its pinned klarkhub.
    #[cfg(unix)]
    fn installed(d: &Path, hub: &Path, source: Option<Source>) {
        std::fs::create_dir_all(d.join("data")).unwrap();
        std::fs::write(d.join("data/hub.db"), "").unwrap();
        write_run_conf(d, hub).unwrap();
        let password = if source.is_none() {
            "old-fake-password"
        } else {
            ""
        };
        write_creds(
            &d.join("credentials.json"),
            &Creds {
                user: "pat".into(),
                password: password.into(),
                source,
            },
        )
        .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn reset_sends_the_new_password_on_stdin_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("reset");
        let hub = d.join("klarkhub");
        script(
            &hub,
            "[ \"$1\" = version ] && { echo reset-password; exit 0; }\necho \"$@\" > args\ncat > stdin\nenv > env\necho pat",
        );
        installed(&d, &hub, Some(Source::Sec));
        let mut copied = String::new();
        let r = reset_password(
            "t",
            &d,
            true,
            false,
            |_| panic!("asked"),
            |pw| {
                copied = pw.to_string();
                Copied::Clipboard
            },
        );
        assert_eq!(r.code, 0, "{r:?}");
        let c = read_creds(&d.join("credentials.json")).unwrap();
        assert_eq!((c.user.as_str(), c.source), ("pat", None));
        assert_eq!(c.password.len(), 29);
        assert_eq!(c.password, copied);
        let read = |f: &str| std::fs::read_to_string(d.join(f)).unwrap();
        assert_eq!(read("stdin"), format!("{}\n", c.password));
        assert_eq!(read("args"), "reset-password\n");
        assert!(!read("env").contains(&c.password));
        let said = format!("{:?}", r);
        assert!(!said.contains(&c.password), "{said}");
        assert!(said.contains("no longer this hub's password"), "{said}");
        let mode = std::fs::metadata(d.join("credentials.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    #[test]
    fn reset_asks_first_and_changes_nothing_otherwise() {
        let d = tmp("reset-ask");
        let hub = d.join("klarkhub");
        script(
            &hub,
            "[ \"$1\" = version ] && { echo reset-password; exit 0; }\necho 'reset-password: no built-in account' >&2; exit 1",
        );
        let never = |_: &str| Copied::Clipboard;
        // not installed by klark
        let r = reset_password("t", &d, true, true, |_| true, never);
        assert!(
            r.code == 1 && r.err[0].contains("installed on this machine"),
            "{r:?}"
        );
        installed(&d, &hub, None);
        let r = reset_password("t", &d, false, false, |_| panic!("asked"), never);
        assert!(r.code == 1 && r.err[0].contains("--yes"), "{r:?}");
        let r = reset_password("t", &d, false, true, |u| u != "pat", never);
        assert!(
            r.code == 1 && r.err[0].contains("nothing was changed"),
            "{r:?}"
        );
        // the hub refuses: the saved password stays
        let r = reset_password("t", &d, true, false, |_| true, never);
        assert!(r.err[0].contains("no built-in account"), "{r:?}");
        let c = read_creds(&d.join("credentials.json")).unwrap();
        assert_eq!(c.password, "old-fake-password");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_command_that_waits_for_input_is_stopped() {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        };
        cmd.current_dir(std::env::temp_dir());
        let e = run_bounded(cmd, Duration::from_millis(200)).unwrap_err();
        assert!(e.contains("no answer"), "{e}");
    }
}
