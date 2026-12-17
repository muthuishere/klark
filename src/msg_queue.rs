//! The message queue (klark#34): `klark msg send` to a blocked agent, or to a
//! working one whose kind does not take typed input mid-turn (anything but the
//! `[msg] deliver_while_working` kinds, Claude Code and Codex by default), queues
//! the message instead of typing it onto a dialog or into a turn. The
//! queue is durable (one JSON file per message under
//! `<state dir>/msg-queue/<session>/<pane>/`, named so that a plain sort is the
//! delivery order) and the session's server delivers each target's messages,
//! oldest first and one at a time, when that agent is idle (or working, for
//! the kinds that take input mid-turn). A message older
//! than 24 hours expires, with a note in the sender's message log.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::config::MsgConfig;

/// A queued message that was not delivered after this long is dropped.
pub(crate) const EXPIRY_SECS: u64 = 24 * 3600;
/// After a delivery the agent gets this long to show it is working before the
/// next queued message may follow, so two messages never land in one turn.
const SETTLE_MS: u64 = 4_000;
const TICK: std::time::Duration = std::time::Duration::from_secs(2);

/// How a queued message is framed when it is finally typed.
pub(crate) const FRAME_MSG: &str = "msg";
pub(crate) const FRAME_FYI: &str = "fyi";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Item {
    pub id: String,
    /// The addressee as shown (`machine/session/agent`).
    pub to: String,
    pub session: String,
    pub pane: String,
    pub from: String,
    pub text: String,
    /// `msg` or `fyi`.
    pub frame: String,
    /// Unix milliseconds.
    pub queued_ms: u64,
    /// Typed only when the agent is idle, even for kinds that take input
    /// mid-turn (`klark msg send --all --when-idle`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub idle_only: bool,
}

pub(crate) fn queue_dir() -> PathBuf {
    crate::config::state_dir().join("msg-queue")
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn safe(part: &str) -> String {
    part.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .collect()
}

fn target_dir(root: &Path, session: &str, pane: &str) -> PathBuf {
    root.join(safe(session)).join(safe(pane))
}

fn file_name(item: &Item) -> String {
    // Millisecond stamp first: sorting names is delivery order.
    format!("{:016}-{}.json", item.queued_ms, safe(&item.id))
}

static SEQ: AtomicU64 = AtomicU64::new(0);

fn new_id(now: u64) -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("q{:x}{:03x}{:x}", now, std::process::id() & 0xfff, n & 0xf)
}

/// Queue a message; returns the stored item (with its id).
pub(crate) fn enqueue(
    root: &Path,
    now_ms: u64,
    to: &str,
    session: &str,
    pane: &str,
    from: &str,
    text: &str,
    frame: &str,
    idle_only: bool,
) -> Result<Item, String> {
    let item = Item {
        id: new_id(now_ms),
        to: to.to_string(),
        session: session.to_string(),
        pane: pane.to_string(),
        from: from.to_string(),
        text: text.to_string(),
        frame: frame.to_string(),
        queued_ms: now_ms,
        idle_only,
    };
    let dir = target_dir(root, session, pane);
    std::fs::create_dir_all(&dir).map_err(|e| format!("queue {}: {e}", dir.display()))?;
    let path = dir.join(file_name(&item));
    let tmp = dir.join(format!(".{}.tmp", item.id));
    let body = serde_json::to_vec(&item).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, body)
        .and_then(|_| std::fs::rename(&tmp, &path))
        .map_err(|e| format!("queue {}: {e}", path.display()))?;
    Ok(item)
}

fn read_dir_items(dir: &Path) -> Vec<(PathBuf, Item)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, Item)> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            Some((e.path(), serde_json::from_str::<Item>(&text).ok()?))
        })
        .collect();
    out.sort_by(|a, b| a.0.file_name().cmp(&b.0.file_name()));
    out
}

/// Every queued message, oldest first.
pub(crate) fn list(root: &Path) -> Vec<Item> {
    let mut all: Vec<Item> = Vec::new();
    if let Ok(sessions) = std::fs::read_dir(root) {
        for s in sessions.flatten() {
            if let Ok(panes) = std::fs::read_dir(s.path()) {
                for p in panes.flatten() {
                    all.extend(read_dir_items(&p.path()).into_iter().map(|(_, i)| i));
                }
            }
        }
    }
    all.sort_by(|a, b| (a.queued_ms, &a.id).cmp(&(b.queued_ms, &b.id)));
    all
}

/// The queued messages of one session, grouped by pane, each group oldest first.
fn for_session(root: &Path, session: &str) -> Vec<(PathBuf, Item)> {
    let mut out = Vec::new();
    if let Ok(panes) = std::fs::read_dir(root.join(safe(session))) {
        for p in panes.flatten() {
            out.extend(read_dir_items(&p.path()));
        }
    }
    out
}

/// Remove a queued message; returns it, or None when no such id is queued.
pub(crate) fn cancel(root: &Path, id: &str) -> Option<Item> {
    if let Ok(sessions) = std::fs::read_dir(root) {
        for s in sessions.flatten() {
            if let Ok(panes) = std::fs::read_dir(s.path()) {
                for p in panes.flatten() {
                    for (path, item) in read_dir_items(&p.path()) {
                        if item.id == id {
                            return std::fs::remove_file(&path).ok().map(|_| item);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Which statuses a `--status` filter admits. `idle` takes `done` too (a
/// finished agent waits for input), as `--wait` does.
pub(crate) fn status_matches(filter: &str, status: &str) -> bool {
    match filter {
        "any" => true,
        "idle" => matches!(status, "idle" | "done"),
        other => status == other,
    }
}

/// Whether a message to an agent in this state must wait. A blocked agent
/// always waits (Enter would answer its dialog); a working one waits unless its
/// kind takes typed input mid-turn (`[msg] deliver_while_working`).
pub(crate) fn must_wait(status: &str, agent: Option<&str>, cfg: &MsgConfig) -> bool {
    match status {
        "blocked" => true,
        "working" => !cfg.delivers_while_working(agent),
        _ => false,
    }
}

/// What one drain pass did, for the caller to log.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Delivered(Item),
    /// Dropped without delivery, with the reason.
    Dropped(Item, String),
}

/// A pane's agent status and kind, as `status_of` reports them.
pub(crate) type PaneState = (String, Option<String>);

/// Delivers a session's queue. `status_of` gives a pane's agent status and kind (None:
/// no such agent); `deliver` types one message and returns the server's error
/// text on failure.
#[derive(Default)]
pub(crate) struct Drainer {
    last_delivery_ms: HashMap<String, u64>,
}

impl Drainer {
    #[cfg(test)]
    pub(crate) fn pass(
        &mut self,
        root: &Path,
        session: &str,
        now_ms: u64,
        status_of: &dyn Fn(&str) -> Option<PaneState>,
        deliver: &mut dyn FnMut(&Item) -> Result<(), String>,
    ) -> Vec<Event> {
        self.pass_with_settle(root, session, now_ms, SETTLE_MS, &MsgConfig::default(), status_of, deliver)
    }

    pub(crate) fn pass_with_settle(
        &mut self,
        root: &Path,
        session: &str,
        now_ms: u64,
        settle_ms: u64,
        cfg: &MsgConfig,
        status_of: &dyn Fn(&str) -> Option<PaneState>,
        deliver: &mut dyn FnMut(&Item) -> Result<(), String>,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut blocked_panes: Vec<String> = Vec::new();
        for (path, item) in for_session(root, session) {
            if now_ms.saturating_sub(item.queued_ms) >= EXPIRY_SECS * 1000 {
                let _ = std::fs::remove_file(&path);
                events.push(Event::Dropped(item, "expired after 24h, not delivered".into()));
                continue;
            }
            // In order: once a pane's oldest message waits, the rest wait too.
            if blocked_panes.contains(&item.pane) {
                continue;
            }
            let state = status_of(&item.pane);
            let Some((status, agent)) = state else {
                let _ = std::fs::remove_file(&path);
                events.push(Event::Dropped(item, "the agent is gone".into()));
                continue;
            };
            let settled = self
                .last_delivery_ms
                .get(&item.pane)
                .is_none_or(|t| now_ms.saturating_sub(*t) >= settle_ms);
            // Idle agents take the next message; so do working ones whose kind
            // accepts typed input mid-turn. Blocked ones never do.
            let ready = status_matches("idle", &status)
                || (status == "working"
                    && !item.idle_only
                    && !must_wait(&status, agent.as_deref(), cfg));
            if !(ready && settled) {
                blocked_panes.push(item.pane.clone());
                continue;
            }
            match deliver(&item) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&path);
                    self.last_delivery_ms.insert(item.pane.clone(), now_ms);
                    blocked_panes.push(item.pane.clone());
                    events.push(Event::Delivered(item));
                }
                Err(e) if e.contains("agent_not_found") => {
                    let _ = std::fs::remove_file(&path);
                    events.push(Event::Dropped(item, format!("the agent is gone: {e}")));
                }
                // Blocked, typing, a hiccup: keep it and try again next pass.
                Err(_) => blocked_panes.push(item.pane.clone()),
            }
        }
        events
    }
}

/// The server's delivery loop for one session. Never returns. The same tick
/// also feeds the usage-limit handler (klark#84) the agents' states; it reads
/// a screen only when an agent has just gone idle, done or blocked.
pub(crate) fn run_drainer(session: String) -> ! {
    let mut drainer = Drainer::default();
    let mut watcher = crate::limit_handler::Watcher::default();
    let ops: std::sync::Arc<dyn crate::limit_handler::Ops> =
        std::sync::Arc::new(crate::cli::agent::limit_ops::RealOps);
    let machine = crate::msg_cmd::my_machine();
    let loaded_cfg = crate::config::Config::load().config;
    let mut limit_cfg = loaded_cfg.limit_handler;
    let mut msg_cfg = loaded_cfg.msg.with_env_override();
    let mut cfg_loaded = std::time::Instant::now();
    loop {
        std::thread::sleep(TICK);
        if cfg_loaded.elapsed() >= std::time::Duration::from_secs(10) {
            let loaded_cfg = crate::config::Config::load().config;
            limit_cfg = loaded_cfg.limit_handler;
            msg_cfg = loaded_cfg.msg.with_env_override();
            cfg_loaded = std::time::Instant::now();
        }
        let root = queue_dir();
        let queued = !for_session(&root, &session).is_empty();
        if !queued && !limit_cfg.enabled {
            continue;
        }
        let socket = crate::agent_index::session_socket(&session);
        let Ok(listed) = crate::agent_index::call(&socket, "agent.list", serde_json::json!({}))
        else {
            continue;
        };
        let agents = crate::agent_index::agents_from_list(&session, &machine, &listed);
        if limit_cfg.enabled {
            watcher.observe(&limit_cfg, &ops, now_ms(), &agents);
        }
        if !queued {
            continue;
        }
        let status_of = |pane: &str| {
            agents
                .iter()
                .find(|a| a.pane_id == pane)
                .map(|a| (a.status.clone(), a.agent.clone()))
        };
        let settle_ms = msg_cfg.min_gap_secs.saturating_mul(1000).max(SETTLE_MS);
        let events = drainer.pass_with_settle(
            &root,
            &session,
            now_ms(),
            settle_ms,
            &msg_cfg,
            &status_of,
            &mut |item| crate::msg_cmd::deliver_queued(item),
        );
        for e in events {
            crate::msg_cmd::note_queue_event(&e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "klark-msgq-{tag}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn st(status: &str, agent: Option<&str>) -> Option<PaneState> {
        Some((status.to_string(), agent.map(str::to_string)))
    }

    fn put(root: &Path, ms: u64, pane: &str, text: &str) -> Item {
        enqueue(root, ms, &format!("m/s/{pane}"), "s", pane, "m/s/me", text, FRAME_MSG, false).unwrap()
    }

    #[test]
    fn queue_persists_and_lists_in_order() {
        let root = scratch("order");
        put(&root, 2_000, "p1", "second");
        put(&root, 1_000, "p1", "first");
        put(&root, 1_500, "p2", "other");
        let texts: Vec<String> = list(&root).into_iter().map(|i| i.text).collect();
        assert_eq!(texts, ["first", "other", "second"]);
        // A new reader (another process) sees the same files.
        assert_eq!(list(&root).len(), 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ids_are_unique_even_in_one_millisecond() {
        let root = scratch("ids");
        let a = put(&root, 5, "p1", "a");
        let b = put(&root, 5, "p1", "b");
        assert_ne!(a.id, b.id);
        assert_eq!(list(&root).len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_removes_only_that_message() {
        let root = scratch("cancel");
        let a = put(&root, 1, "p1", "a");
        put(&root, 2, "p1", "b");
        assert_eq!(cancel(&root, &a.id).unwrap().text, "a");
        assert!(cancel(&root, &a.id).is_none());
        assert!(cancel(&root, "nope").is_none());
        assert_eq!(list(&root).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delivers_in_order_one_at_a_time_only_when_idle() {
        let root = scratch("drain");
        put(&root, 1_000, "p1", "one");
        put(&root, 1_001, "p1", "two");
        put(&root, 1_002, "p2", "busy-one");
        let mut d = Drainer::default();
        let sent: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let status = |pane: &str| st(if pane == "p1" { "idle" } else { "working" }, None);
        let mut deliver = |i: &Item| {
            sent.borrow_mut().push(i.text.clone());
            Ok(())
        };
        let ev = d.pass(&root, "s", 10_000, &status, &mut deliver);
        assert_eq!(*sent.borrow(), ["one"], "p2 is working, p1 gets one at a time");
        assert_eq!(ev.len(), 1);
        // Right after, p1 has had no time to start working: still held.
        d.pass(&root, "s", 10_500, &status, &mut deliver);
        assert_eq!(sent.borrow().len(), 1);
        // Settled and idle again: the next one.
        d.pass(&root, "s", 20_000, &status, &mut deliver);
        assert_eq!(*sent.borrow(), ["one", "two"]);
        assert_eq!(list(&root).len(), 1, "only the working agent's message is left");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failed_delivery_stays_queued_and_keeps_order() {
        let root = scratch("retry");
        put(&root, 1_000, "p1", "one");
        put(&root, 1_001, "p1", "two");
        let mut d = Drainer::default();
        let status = |_: &str| st("idle", None);
        let mut fail = |_: &Item| Err("agent_blocked dialog".to_string());
        assert!(d.pass(&root, "s", 5_000, &status, &mut fail).is_empty());
        assert_eq!(list(&root).len(), 2);
        let sent: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let mut ok = |i: &Item| {
            sent.borrow_mut().push(i.text.clone());
            Ok(())
        };
        d.pass(&root, "s", 6_000, &status, &mut ok);
        assert_eq!(*sent.borrow(), ["one"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn expired_messages_are_dropped_with_a_note() {
        let root = scratch("expire");
        put(&root, 1_000, "p1", "old");
        let fresh = EXPIRY_SECS * 1000 + 1_000;
        put(&root, fresh, "p1", "new");
        let mut d = Drainer::default();
        let status = |_: &str| st("working", None);
        let mut never = |_: &Item| -> Result<(), String> { panic!("working agent") };
        let ev = d.pass(&root, "s", fresh + 1, &status, &mut never);
        assert_eq!(ev.len(), 1);
        match &ev[0] {
            Event::Dropped(item, why) => {
                assert_eq!(item.text, "old");
                assert!(why.contains("expired"), "{why}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(list(&root).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn working_agents_get_messages_only_for_kinds_that_take_input() {
        let cfg = MsgConfig::default();
        let run = |status: &'static str, agent: Option<&'static str>| {
            let root = scratch("working");
            put(&root, 1_000, "p1", "hi");
            let mut d = Drainer::default();
            let sent = RefCell::new(0);
            let mut deliver = |_: &Item| {
                *sent.borrow_mut() += 1;
                Ok(())
            };
            let status_of = move |_: &str| st(status, agent);
            d.pass_with_settle(&root, "s", 50_000, 10_000, &cfg, &status_of, &mut deliver);
            let _ = std::fs::remove_dir_all(&root);
            sent.into_inner()
        };
        assert_eq!(run("working", Some("claude")), 1);
        assert_eq!(run("working", Some("codex")), 1);
        assert_eq!(run("working", Some("devin")), 0);
        assert_eq!(run("working", None), 0);
        assert_eq!(run("blocked", Some("claude")), 0);
        assert_eq!(run("idle", Some("devin")), 1);
    }

    #[test]
    fn idle_only_messages_wait_for_idle_even_for_claude() {
        let root = scratch("idle-only");
        enqueue(&root, 1_000, "m/s/p1", "s", "p1", "m/s/me", "hi", FRAME_MSG, true).unwrap();
        let cfg = MsgConfig::default();
        let mut d = Drainer::default();
        let sent = RefCell::new(0);
        let mut deliver = |_: &Item| {
            *sent.borrow_mut() += 1;
            Ok(())
        };
        let working = |_: &str| st("working", Some("claude"));
        d.pass_with_settle(&root, "s", 50_000, 10_000, &cfg, &working, &mut deliver);
        assert_eq!(*sent.borrow(), 0, "working: held");
        let idle = |_: &str| st("idle", Some("claude"));
        d.pass_with_settle(&root, "s", 60_000, 10_000, &cfg, &idle, &mut deliver);
        assert_eq!(*sent.borrow(), 1, "idle: delivered");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn working_delivery_still_respects_the_settle_window() {
        let root = scratch("working-settle");
        put(&root, 1_000, "p1", "one");
        put(&root, 1_001, "p1", "two");
        let cfg = MsgConfig::default();
        let mut d = Drainer::default();
        let sent: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let mut deliver = |i: &Item| {
            sent.borrow_mut().push(i.text.clone());
            Ok(())
        };
        let status_of = |_: &str| st("working", Some("claude"));
        d.pass_with_settle(&root, "s", 10_000, 10_000, &cfg, &status_of, &mut deliver);
        d.pass_with_settle(&root, "s", 12_000, 10_000, &cfg, &status_of, &mut deliver);
        assert_eq!(*sent.borrow(), ["one"], "one message per settle window");
        d.pass_with_settle(&root, "s", 21_000, 10_000, &cfg, &status_of, &mut deliver);
        assert_eq!(*sent.borrow(), ["one", "two"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_vanished_agent_drops_its_messages() {
        let root = scratch("gone");
        put(&root, 1_000, "p1", "x");
        let mut d = Drainer::default();
        let ev = d.pass(&root, "s", 2_000, &|_: &str| None, &mut |_| Ok(()));
        assert!(matches!(&ev[0], Event::Dropped(_, w) if w.contains("gone")));
        assert!(list(&root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn status_filter_selects_by_state() {
        assert!(status_matches("idle", "idle"));
        assert!(status_matches("idle", "done"));
        assert!(!status_matches("idle", "working"));
        assert!(status_matches("working", "working"));
        assert!(status_matches("blocked", "blocked"));
        assert!(!status_matches("blocked", "idle"));
        assert!(status_matches("any", "unknown"));
        let cfg = MsgConfig::default();
        assert!(must_wait("working", Some("devin"), &cfg));
        assert!(must_wait("working", None, &cfg));
        assert!(!must_wait("working", Some("claude"), &cfg));
        assert!(!must_wait("working", Some("Codex"), &cfg));
        assert!(must_wait("blocked", Some("claude"), &cfg));
        assert!(!must_wait("idle", Some("devin"), &cfg));
        let none = MsgConfig { deliver_while_working: vec![], ..MsgConfig::default() };
        assert!(must_wait("working", Some("claude"), &none));
    }
}
