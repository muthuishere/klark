//! `klark doctor`: whether klark itself has the macOS permissions that programs
//! in its panes need, and a guided fix when it does not.
//!
//! All good is one line. Otherwise a page on 127.0.0.1 shows one button per
//! missing permission, re-checks every 2 seconds and turns each card green. Its
//! server lives inside this command and always ends by itself: when everything is
//! granted, after 4 minutes without activity, or when it cannot go on.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::platform::{self, PrivacyGrants, PrivacyPermission};

const PAGE: &str = include_str!("doctor/page.html");
const PERMISSIONS: [PrivacyPermission; 3] = [
    PrivacyPermission::ScreenRecording,
    PrivacyPermission::Accessibility,
    PrivacyPermission::FullDiskAccess,
];
/// Internal: klark runs itself with these to be judged as klark (see
/// `platform::macos::privacy`).
const PROBE_FLAG: &str = "--privacy-probe";
const REQUEST_FLAG: &str = "--privacy-request";
const MAX_REQUEST_BYTES: usize = 8 * 1024;

const USAGE: &str = "\
klark doctor [--json] [--no-browser]

Checks that klark itself has Screen Recording, Accessibility and Full Disk Access on macOS.
Programs in klark panes are judged by klark's permissions, not by your terminal app's. When one
is missing, opens a local page with a button to the right System Settings list, and waits until
it is on. klark points here once after an update or a new build that is missing one.

  --json        print the result as JSON; never opens the page
  --no-browser  print what is missing and how to fix it; never opens the page

Exit status: 0 all good, 1 something is missing or could not be checked.";

fn id(permission: PrivacyPermission) -> &'static str {
    match permission {
        PrivacyPermission::ScreenRecording => "screen-recording",
        PrivacyPermission::Accessibility => "accessibility",
        PrivacyPermission::FullDiskAccess => "full-disk-access",
    }
}

fn name(permission: PrivacyPermission) -> &'static str {
    match permission {
        PrivacyPermission::ScreenRecording => "Screen Recording",
        PrivacyPermission::Accessibility => "Accessibility",
        PrivacyPermission::FullDiskAccess => "Full Disk Access",
    }
}

fn purpose(permission: PrivacyPermission) -> &'static str {
    match permission {
        PrivacyPermission::ScreenRecording => {
            "Screenshots, screen video and window titles from programs in klark panes."
        }
        PrivacyPermission::Accessibility => {
            "Moving windows, clicking and typing from programs in klark panes."
        }
        PrivacyPermission::FullDiskAccess => {
            "Files in Documents, Desktop, Downloads and other apps' folders, without a question for each."
        }
    }
}

fn from_id(value: &str) -> Option<PrivacyPermission> {
    PERMISSIONS.into_iter().find(|p| id(*p) == value)
}

fn granted(grants: PrivacyGrants, permission: PrivacyPermission) -> bool {
    match permission {
        PrivacyPermission::ScreenRecording => grants.screen_recording,
        PrivacyPermission::Accessibility => grants.accessibility,
        PrivacyPermission::FullDiskAccess => grants.full_disk_access,
    }
}

fn all_granted(grants: PrivacyGrants) -> bool {
    PERMISSIONS.into_iter().all(|p| granted(grants, p))
}

fn missing(grants: PrivacyGrants) -> impl Iterator<Item = PrivacyPermission> {
    PERMISSIONS
        .into_iter()
        .filter(move |p| !granted(grants, *p))
}

fn missing_names(grants: PrivacyGrants) -> String {
    missing(grants).map(name).collect::<Vec<_>>().join(", ")
}

/// How many permissions the klark binary at `exe` is missing; 0 off macOS.
pub(crate) fn missing_count(exe: &Path) -> io::Result<usize> {
    let grants = platform::klark_privacy_grants(exe, &[COMMAND, PROBE_FLAG])?;
    Ok(grants.map_or(0, |grants| missing(grants).count()))
}

pub(crate) fn run(args: &[String]) -> io::Result<i32> {
    let mut json = false;
    let mut browser = true;
    match args {
        [flag] if flag == PROBE_FLAG => return Ok(platform::privacy_probe_exit_code()),
        [flag, permission] if flag == REQUEST_FLAG => {
            let Some(permission) = from_id(permission) else {
                return Ok(2);
            };
            platform::request_privacy_permission(permission);
            return Ok(0);
        }
        _ => {}
    }
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--no-browser" => browser = false,
            "-h" | "--help" | "help" => {
                println!("{USAGE}");
                return Ok(0);
            }
            other => {
                eprintln!("klark doctor: unknown {other:?}\n\n{USAGE}");
                return Ok(2);
            }
        }
    }

    // macOS stores the grant for the real file, not for a link to it.
    let binary = std::env::current_exe().and_then(std::fs::canonicalize)?;
    let grants = match platform::klark_privacy_grants(&binary, &[COMMAND, PROBE_FLAG]) {
        Ok(Some(grants)) => grants,
        Ok(None) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({"all_granted": true, "permissions": []})
                );
            } else {
                println!("klark doctor: all good (only macOS has permissions to check)");
            }
            return Ok(0);
        }
        Err(err) => {
            eprintln!("klark doctor: {err}");
            return Ok(1);
        }
    };
    if json {
        println!("{}", state_json(&binary, grants));
        return Ok(i32::from(!all_granted(grants)));
    }
    if let Some(server) = other_server_binary(&binary) {
        println!(
            "Note: the klark server was last started from {}. This checks {}.",
            server.display(),
            binary.display()
        );
    }
    if all_granted(grants) {
        println!("{}", all_good());
        return Ok(0);
    }

    println!("klark doctor: klark is missing {}.", missing_names(grants));
    println!("  Binary to add: {}", binary.display());
    // Over SSH there is no desktop here to show a page on.
    if !browser || std::env::var_os("SSH_CONNECTION").is_some() {
        println!("  Switch it on in System Settings > Privacy & Security, under each name above.");
        println!("  Not listed? Press +, then Cmd-Shift-G, and paste the path.");
        println!("  Already on? That is an older klark: remove it with - and add it again.");
        return Ok(1);
    }
    fix_with_page(&binary, grants)
}

/// This command's name, for the child processes.
const COMMAND: &str = "doctor";

fn all_good() -> String {
    format!(
        "klark doctor: all good ({})",
        PERMISSIONS.map(name).join(", ")
    )
}

/// The server's binary when it is not the one checked: grants are per binary.
fn other_server_binary(binary: &Path) -> Option<PathBuf> {
    let server = crate::permissions::read_status().binary;
    let server = std::fs::canonicalize(server).ok()?;
    (server != binary).then_some(server)
}

fn fix_with_page(binary: &Path, grants: PrivacyGrants) -> io::Result<i32> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let token = random_token()?;
    let url = format!("http://{}/{token}/", listener.local_addr()?);
    println!("  Fix page: {url}");
    let opened = std::process::Command::new("/usr/bin/open")
        .arg(&url)
        .status()
        .is_ok_and(|status| status.success());
    if !opened {
        println!("  Open that address in a browser on this Mac.");
    }
    println!("Waiting for the switches (Ctrl-C to stop)...");

    let (outcome, grants) = FixServer {
        token,
        binary,
        grants,
        timing: Timing::DEFAULT,
        check: || {
            platform::klark_privacy_grants(binary, &[COMMAND, PROBE_FLAG])?
                .ok_or_else(|| io::Error::other("no permissions to check"))
        },
        open: |permission| {
            // The request puts klark in the list; Settings is what the button promises.
            let _ =
                platform::request_klark_privacy(binary, &[COMMAND, REQUEST_FLAG, id(permission)]);
            platform::open_privacy_settings(permission)
        },
    }
    .serve(&listener);
    match outcome {
        Outcome::AllGranted => {
            println!("{}", all_good());
            Ok(0)
        }
        Outcome::Idle => {
            println!(
                "klark doctor: stopped after {} minutes without activity. Still missing {}.",
                Timing::DEFAULT.idle.as_secs() / 60,
                missing_names(grants)
            );
            Ok(1)
        }
        Outcome::Broken(err) => {
            eprintln!(
                "klark doctor: stopped: {err}. Last known missing: {}.",
                missing_names(grants)
            );
            Ok(1)
        }
    }
}

/// Keeps other local users and web pages from reaching the page's buttons.
fn random_token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn state_json(binary: &Path, grants: PrivacyGrants) -> serde_json::Value {
    serde_json::json!({
        "all_granted": all_granted(grants),
        "binary": binary.display().to_string(),
        "permissions": PERMISSIONS.map(|p| serde_json::json!({
            "id": id(p),
            "name": name(p),
            "granted": granted(grants, p),
        })),
    })
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// One card per permission that was missing when the page was opened or since.
fn page_html(binary: &Path, grants: PrivacyGrants) -> String {
    let cards: String = PERMISSIONS
        .into_iter()
        .map(|p| {
            let (id, name, purpose) = (id(p), name(p), purpose(p));
            let class = if granted(grants, p) { "granted" } else { "" };
            format!(
                "<section id=\"{id}\" class=\"{class}\"><h2>{name}</h2><p>{purpose}</p>\
                 <button data-id=\"{id}\">Open {name} settings</button></section>"
            )
        })
        .collect();
    PAGE.replace("{{CARDS}}", &cards)
        .replace("{{BINARY}}", &escape_html(&binary.display().to_string()))
}

#[derive(Debug, Clone, Copy)]
struct Timing {
    /// Between two checks of the permissions.
    recheck: Duration,
    /// Without a page load, a button press or a changed permission.
    idle: Duration,
    /// How long the page may take to pick up "all good".
    farewell: Duration,
}

impl Timing {
    const DEFAULT: Self = Self {
        recheck: Duration::from_secs(2),
        idle: Duration::from_secs(4 * 60),
        farewell: Duration::from_secs(5),
    };
    /// Failed checks in a row before giving up.
    const MAX_FAILED_CHECKS: u32 = 3;
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    AllGranted,
    Idle,
    Broken(String),
}

/// What a request did, for the serving loop.
#[derive(Debug, PartialEq, Eq)]
enum Served {
    /// The page was loaded or a button pressed: someone is here.
    Activity,
    /// The page's own polling, which goes on in a forgotten tab.
    State,
    Other,
}

struct FixServer<'a, Check, Open> {
    token: String,
    binary: &'a Path,
    grants: PrivacyGrants,
    timing: Timing,
    check: Check,
    open: Open,
}

impl<Check, Open> FixServer<'_, Check, Open>
where
    Check: FnMut() -> io::Result<PrivacyGrants>,
    Open: FnMut(PrivacyPermission) -> io::Result<()>,
{
    /// Serves the page until an [`Outcome`]; also returns the last known grants.
    fn serve(mut self, listener: &TcpListener) -> (Outcome, PrivacyGrants) {
        let outcome = self
            .run(listener)
            .unwrap_or_else(|err| Outcome::Broken(err.to_string()));
        (outcome, self.grants)
    }

    fn run(&mut self, listener: &TcpListener) -> io::Result<Outcome> {
        listener.set_nonblocking(true)?;
        let host = listener.local_addr()?.to_string();
        let mut last_activity = Instant::now();
        let mut last_check = Instant::now();
        let mut failed_checks = 0;
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    // A connection that breaks concerns only that connection.
                    if matches!(self.answer(stream, &host), Ok(Served::Activity)) {
                        last_activity = Instant::now();
                    }
                    continue;
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {}
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::ConnectionAborted
                    ) => {}
                Err(err) => return Err(err),
            }
            if last_check.elapsed() >= self.timing.recheck {
                match (self.check)() {
                    Ok(grants) => {
                        failed_checks = 0;
                        if grants != self.grants {
                            self.grants = grants;
                            last_activity = Instant::now();
                        }
                    }
                    Err(err) => {
                        failed_checks += 1;
                        if failed_checks >= Timing::MAX_FAILED_CHECKS {
                            return Err(err);
                        }
                    }
                }
                last_check = Instant::now();
                if all_granted(self.grants) {
                    self.say_farewell(listener, &host);
                    return Ok(Outcome::AllGranted);
                }
            }
            if last_activity.elapsed() >= self.timing.idle {
                return Ok(Outcome::Idle);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Stays until the page has heard that all is good, or nobody asks.
    fn say_farewell(&mut self, listener: &TcpListener, host: &str) {
        let deadline = Instant::now() + self.timing.farewell;
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((stream, _)) => {
                    if matches!(self.answer(stream, host), Ok(Served::State)) {
                        return;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    fn answer(&mut self, mut stream: TcpStream, host: &str) -> io::Result<Served> {
        stream.set_nonblocking(false)?;
        // Browsers open spare connections and send nothing on them.
        stream.set_read_timeout(Some(Duration::from_millis(300)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let request = read_head(&mut stream)?;
        let mut lines = request.split("\r\n");
        let mut start = lines.next().unwrap_or_default().split(' ');
        let (method, path) = (
            start.next().unwrap_or_default(),
            start.next().unwrap_or_default(),
        );
        // A web page that points its own name at 127.0.0.1 sends that name here.
        let right_host = lines
            .filter_map(|line| line.split_once(':'))
            .any(|(key, value)| key.eq_ignore_ascii_case("host") && value.trim() == host);
        let route = path
            .strip_prefix('/')
            .and_then(|path| path.strip_prefix(self.token.as_str()))
            .and_then(|path| path.strip_prefix('/'))
            .filter(|_| right_host);
        match (method, route) {
            ("GET", Some("")) => {
                let page = page_html(self.binary, self.grants);
                respond(&mut stream, "200 OK", "text/html; charset=utf-8", &page)?;
                Ok(Served::Activity)
            }
            ("GET", Some("state")) => {
                let state = state_json(self.binary, self.grants).to_string();
                respond(&mut stream, "200 OK", "application/json", &state)?;
                Ok(Served::State)
            }
            ("POST", Some(route)) if route.strip_prefix("open/").and_then(from_id).is_some() => {
                let opened = route
                    .strip_prefix("open/")
                    .and_then(from_id)
                    .is_some_and(|permission| (self.open)(permission).is_ok());
                let status = if opened {
                    "200 OK"
                } else {
                    "500 Internal Server Error"
                };
                respond(&mut stream, status, "text/plain", "")?;
                Ok(Served::Activity)
            }
            _ => {
                respond(&mut stream, "404 Not Found", "text/plain", "not found")?;
                Ok(Served::Other)
            }
        }
    }
}

fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut chunk)?;
        if read == 0 || head.len() + read > MAX_REQUEST_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        head.extend_from_slice(&chunk[..read]);
    }
    String::from_utf8(head).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

#[cfg(test)]
mod tests;
