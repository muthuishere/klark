//! The message queue and broadcast filters (klark#34, #71), end to end: one
//! headless server and a stand-in agent whose state (idle, working, blocked)
//! the test flips through a file.

#![cfg(unix)]

pub mod support;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_klark");

struct Env {
    base: PathBuf,
    config: PathBuf,
    runtime: PathBuf,
    servers: Vec<Child>,
}

impl Drop for Env {
    fn drop(&mut self) {
        for s in &mut self.servers {
            let _ = s.kill();
            let _ = s.wait();
        }
        support::cleanup_test_base(&self.base);
    }
}

impl Env {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = PathBuf::from(format!(
            "/tmp/klark-msg-test-{}-{nanos}",
            std::process::id()
        ));
        let config = base.join("config");
        let runtime = base.join("runtime");
        for app in ["klark", "klark-dev"] {
            fs::create_dir_all(config.join(app)).unwrap();
            fs::write(config.join(app).join("config.toml"), "onboarding = false\n").unwrap();
        }
        fs::create_dir_all(&runtime).unwrap();
        support::register_runtime_dir(&runtime);
        Env {
            base,
            config,
            runtime,
            servers: Vec::new(),
        }
    }

    fn cmd(&self, session: Option<&str>) -> Command {
        let mut c = Command::new(BIN);
        c.env("XDG_STATE_HOME", &self.config).env("XDG_CONFIG_HOME", &self.config)
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("SHELL", "/bin/sh")
            .env("KLARK_MACHINE_NAME", "testbox")
            .env_remove("KLARK_SOCKET_PATH")
            .env_remove("KLARK_PANE_ID")
            .env_remove("KLARK_HUB_URL")
            .env_remove("KLARK_HUB_JWT")
            .env_remove("KLARK_HUB_TOKEN");
        match session {
            Some(s) => c.env("KLARK_SESSION", s),
            None => c.env_remove("KLARK_SESSION"),
        };
        c
    }

    fn start_server(&mut self, session: Option<&str>) {
        let child = self
            .cmd(session)
            .arg("server")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn klark server");
        support::register_spawned_klark_pid(Some(child.id()));
        self.servers.push(child);
    }

    /// The API socket of a session, in whichever app dir this build uses.
    fn socket(&self, session: &str) -> PathBuf {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            for app in ["klark", "klark-dev"] {
                let dir = self.config.join(app);
                let dir = if session == "default" {
                    dir
                } else {
                    dir.join("sessions").join(session)
                };
                let sock = dir.join("klark.sock");
                if UnixStream::connect(&sock).is_ok() {
                    return sock;
                }
            }
            assert!(
                Instant::now() < deadline,
                "socket for session {session} never appeared"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn msg(&self, session: Option<&str>, pane: Option<&str>, args: &[&str]) -> Output {
        let mut c = self.cmd(session);
        if let Some(p) = pane {
            c.env("KLARK_PANE_ID", p);
        }
        c.arg("msg").args(args).output().expect("run klark msg")
    }
}

fn call(socket: &Path, method: &str, params: Value) -> Value {
    let mut s = UnixStream::connect(socket).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut line = json!({"id": "t", "method": method, "params": params}).to_string();
    line.push('\n');
    s.write_all(line.as_bytes()).unwrap();
    let mut out = String::new();
    BufReader::new(s).read_line(&mut out).unwrap();
    serde_json::from_str(&out).unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "status={:?}\nstdout={}\nstderr={}",
        o.status.code(),
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn wait_for<T>(what: &str, timeout: Duration, mut f: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(100));
    }
}


const FAKE: &str = r#"#!/bin/bash
last=""
while true; do
  cur=$(cat "$1" 2>/dev/null)
  if [ "$cur" != "$last" ]; then
    case "$cur" in
      working) printf '\033]0;\xe2\xa0\x8b busy\007' ;;
      blocked) printf '\033]0;ready\007\n----\n'; printf '\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\n Enter to confirm \xc2\xb7 Esc to cancel\n' ;;
      *) printf '\033[2J\033[H\033]0;ready\007' ;;
    esac
    last="$cur"
  fi
  sleep 0.2
done
"#;

fn pane_text(sock: &Path, pane: &str) -> String {
    let read = call(
        sock,
        "pane.read",
        json!({"pane_id": pane, "source": "recent", "lines": 200}),
    );
    read["result"]["read"]["text"].as_str().unwrap_or("").to_string()
}

fn agent_status(sock: &Path, pane: &str) -> String {
    let list = call(sock, "agent.list", json!({}));
    list["result"]["agents"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["pane_id"] == json!(pane)))
        .and_then(|a| a["agent_status"].as_str())
        .unwrap_or("none")
        .to_string()
}

#[test]
fn working_claude_gets_messages_typed_at_once_but_when_idle_still_waits() {
    let mut env = Env::new();
    env.start_server(None);
    let sock = env.socket("default");
    let state = env.base.join("state");
    fs::write(&state, "idle").unwrap();
    let bin_dir = env.base.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let fake = bin_dir.join("claude");
    fs::write(&fake, FAKE).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let created = call(&sock, "workspace.create", json!({"cwd": env.base, "focus": true}));
    let pane = created["result"]["root_pane"]["pane_id"]
        .as_str()
        .unwrap_or_else(|| panic!("workspace.create: {created}"))
        .to_string();
    call(
        &sock,
        "pane.send_text",
        json!({"pane_id": pane, "text": format!("{} {}", fake.display(), state.display())}),
    );
    call(&sock, "pane.send_keys", json!({"pane_id": pane, "keys": ["Enter"]}));
    wait_for("the stand-in agent to be listed idle", Duration::from_secs(45), || {
        (agent_status(&sock, &pane) == "idle").then_some(())
    });
    let set = |s: &str| fs::write(&state, s).unwrap();
    set("working");
    wait_for("working", Duration::from_secs(20), || {
        (agent_status(&sock, &pane) == "working").then_some(())
    });
    // A working Claude takes typed input mid-turn: delivered, not queued.
    let one = env.msg(None, None, &["send", "--json", &pane, "mid-turn-one"]);
    assert!(one.status.success(), "{}", text(&one));
    let one: Value = serde_json::from_slice(&one.stdout).unwrap();
    assert_ne!(one["queued"], true, "{one}");
    wait_for("mid-turn text", Duration::from_secs(20), || {
        pane_text(&sock, &pane).contains("mid-turn-one").then_some(())
    });
    // --when-idle asks for idle explicitly: queued until the agent is idle.
    let all = env.msg(None, Some("w9:p9"), &["send", "--all", "--when-idle", "--json", "idle-only-two"]);
    assert!(all.status.success(), "{}", text(&all));
    thread::sleep(Duration::from_secs(5));
    assert!(!pane_text(&sock, &pane).contains("idle-only-two"), "--when-idle typed into a working agent");
    set("idle");
    wait_for("the --when-idle message", Duration::from_secs(30), || {
        pane_text(&sock, &pane).contains("idle-only-two").then_some(())
    });
}

#[test]
fn busy_agents_get_messages_queued_and_delivered_when_idle() {
    let mut env = Env::new();
    // The stand-in is detected as Claude; make it a kind that does not take
    // input mid-turn, which is what the queue is for.
    for app in ["klark", "klark-dev"] {
        fs::write(
            env.config.join(app).join("config.toml"),
            "onboarding = false\n[msg]\ndeliver_while_working = []\n",
        )
        .unwrap();
    }
    env.start_server(None);
    let sock = env.socket("default");
    let state = env.base.join("state");
    fs::write(&state, "idle").unwrap();
    let bin_dir = env.base.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let fake = bin_dir.join("claude");
    fs::write(&fake, FAKE).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let created = call(&sock, "workspace.create", json!({"cwd": env.base, "focus": true}));
    let pane = created["result"]["root_pane"]["pane_id"]
        .as_str()
        .unwrap_or_else(|| panic!("workspace.create: {created}"))
        .to_string();
    call(
        &sock,
        "pane.send_text",
        json!({"pane_id": pane, "text": format!("{} {}", fake.display(), state.display())}),
    );
    call(&sock, "pane.send_keys", json!({"pane_id": pane, "keys": ["Enter"]}));
    wait_for("the stand-in agent to be listed idle", Duration::from_secs(45), || {
        (agent_status(&sock, &pane) == "idle").then_some(())
    });
    let set = |s: &str| fs::write(&state, s).unwrap();
    let queue = |env: &Env| -> Vec<Value> {
        let q = env.msg(None, None, &["queue", "--json"]);
        assert!(q.status.success(), "{}", text(&q));
        serde_json::from_slice(&q.stdout).unwrap()
    };

    // Working: queued, with an id, not typed.
    set("working");
    wait_for("working", Duration::from_secs(20), || {
        (agent_status(&sock, &pane) == "working").then_some(())
    });
    let one = env.msg(None, None, &["send", "--json", &pane, "queued-one"]);
    assert!(one.status.success(), "{}", text(&one));
    let one: Value = serde_json::from_slice(&one.stdout).unwrap();
    assert_eq!(one["queued"], true, "{one}");
    let one_id = one["id"].as_str().unwrap().to_string();
    let two = env.msg(None, None, &["send", "--json", &pane, "queued-two"]);
    let two: Value = serde_json::from_slice(&two.stdout).unwrap();
    let two_id = two["id"].as_str().unwrap().to_string();
    let q = queue(&env);
    assert_eq!(q.len(), 2, "{q:?}");
    assert_eq!(q[0]["id"], json!(one_id));
    assert_eq!(q[1]["id"], json!(two_id));
    let human = env.msg(None, None, &["send", &pane, "queued-three"]);
    assert!(String::from_utf8_lossy(&human.stdout).starts_with("queued "), "{}", text(&human));
    thread::sleep(Duration::from_secs(1));
    assert!(!pane_text(&sock, &pane).contains("queued-one"), "typed into a working agent");

    // Cancel, and --now types at once.
    let c = env.msg(None, None, &["queue", "cancel", &two_id]);
    assert!(c.status.success(), "{}", text(&c));
    assert!(!env.msg(None, None, &["queue", "cancel", &two_id]).status.success());
    // The third is cancelled by id from the list.
    let third = queue(&env)[1]["id"].as_str().unwrap().to_string();
    assert!(env.msg(None, None, &["queue", "cancel", &third]).status.success());
    let now = env.msg(None, None, &["send", "--now", &pane, "typed-now"]);
    assert!(now.status.success(), "{}", text(&now));
    wait_for("--now text", Duration::from_secs(20), || {
        pane_text(&sock, &pane).contains("typed-now").then_some(())
    });

    // Recipient selection by status: the only agent is working.
    let none = env.msg(None, None, &["send", "--all", "--status", "idle", "x"]);
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("no other idle agents"), "{}", text(&none));
    let queued_all = env.msg(None, Some("w9:p9"), &["send", "--all", "--status", "working", "--when-idle", "--fyi", "--json", "broadcast-fyi"]);
    assert!(queued_all.status.success(), "{}", text(&queued_all));
    assert_eq!(queue(&env).len(), 2, "queued-one and the broadcast");

    // Idle: delivered in order, never two at once.
    set("idle");
    wait_for("queued-one", Duration::from_secs(30), || {
        pane_text(&sock, &pane).contains("queued-one").then_some(())
    });
    wait_for("the broadcast", Duration::from_secs(30), || {
        let t = pane_text(&sock, &pane);
        t.contains("broadcast-fyi").then_some(t)
    });
    let t = pane_text(&sock, &pane);
    assert!(t.find("queued-one").unwrap() < t.find("broadcast-fyi").unwrap());
    assert!(t.contains("(FYI, no reply needed)"));
    assert!(!t.contains("queued-two") && !t.contains("queued-three"));
    wait_for("the queue to empty", Duration::from_secs(20), || queue(&env).is_empty().then_some(()));

    // Blocked on a dialog: queued too, delivered after.
    set("blocked");
    wait_for("blocked", Duration::from_secs(20), || {
        (agent_status(&sock, &pane) == "blocked").then_some(())
    });
    let b = env.msg(None, None, &["send", "--json", &pane, "after-dialog"]);
    let b: Value = serde_json::from_slice(&b.stdout).unwrap();
    assert_eq!(b["queued"], true, "{b}");
    set("idle");
    wait_for("after-dialog", Duration::from_secs(30), || {
        pane_text(&sock, &pane).contains("after-dialog").then_some(())
    });
    let log = env.msg(None, None, &["log", "-n", "50"]);
    assert!(String::from_utf8_lossy(&log.stdout).contains("queued"), "{}", text(&log));
}
