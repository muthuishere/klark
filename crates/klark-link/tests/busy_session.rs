#![cfg(unix)]
//! A session that does not answer neither delays the tree nor empties it.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use klark_link::protocol::AgentMessage;
use klark_link::sessions::SessionSource;
use klark_link::upstream::Upstream;
use klark_link::Session;
use serde_json::{json, Value};

/// A session's API socket: one pane, and no answer while `busy`.
fn session(dir: &Path, name: &str, busy: Arc<AtomicBool>) -> PathBuf {
    let sock = dir.join(format!("{name}.sock"));
    let api = UnixListener::bind(&sock).unwrap();
    let pane = format!("p-{name}");
    thread::spawn(move || {
        let mut held = Vec::new();
        for conn in api.incoming().flatten() {
            if busy.load(Ordering::SeqCst) {
                held.push(conn); // connected, never answered
                continue;
            }
            let mut line = String::new();
            let mut reader = BufReader::new(conn);
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let req: Value = serde_json::from_str(&line).unwrap();
            let snapshot = json!({"workspaces": [], "tabs": [], "panes": [{"pane_id": pane}]});
            let answer = json!({"id": req["id"], "result": {"snapshot": snapshot}});
            let _ = writeln!(reader.get_mut(), "{answer}");
        }
    });
    sock
}

fn panes(s: &mut Session) -> Vec<String> {
    let AgentMessage::Tree { snapshot, .. } = s.tree(None) else {
        panic!("no tree")
    };
    snapshot["panes"]
        .as_array()
        .map(|p| {
            p.iter()
                .filter_map(|p| p["pane_id"].as_str())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_busy_session_keeps_its_agents_and_does_not_hold_back_the_rest() {
    let dir = std::env::temp_dir().join(format!("klk-busy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let busy: Vec<_> = (0..3).map(|_| Arc::new(AtomicBool::new(false))).collect();
    let running = vec![
        ("a".to_string(), session(&dir, "a", busy[0].clone())),
        ("b".to_string(), session(&dir, "b", busy[1].clone())),
        ("c".to_string(), session(&dir, "c", busy[2].clone())),
    ];
    // The default session is not running, as on a machine that uses only named ones.
    let mut s = Session::new(Upstream::new(
        dir.join("none.sock"),
        "/nonexistent/klark".into(),
    ));
    s.sessions = Some(SessionSource::new(move || running.clone()));
    let all = ["a/p-a", "b/p-b", "c/p-c"];
    assert_eq!(panes(&mut s), all);

    busy[0].store(true, Ordering::SeqCst);
    busy[1].store(true, Ordering::SeqCst);
    let started = Instant::now();
    assert_eq!(panes(&mut s), all, "busy sessions keep their last agents");
    let took = started.elapsed();
    assert!(
        took < Duration::from_millis(4500),
        "the hub waits 5 s, this took {took:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
