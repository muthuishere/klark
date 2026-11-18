//! What a feed does when its target agent goes away (klark#27).
//!
//! - **Stable binding:** a subscription is bound to the agent's conversation
//!   id (`agent_session.value` in `agent.list`), learned the first time it
//!   resolves. A name now held by an agent with another id is never
//!   delivered to; the bound id found under another name or pane is rebound.
//! - **Gone vs down:** an agent missing from a *running* session starts the
//!   orphan clock. A session that isn't running (crash, restart) never
//!   counts. After the grace period the subscription is dead-lettered.
//! - **TTL:** lines pending longer than the TTL are dropped with a notice.

use serde_json::Value;

/// Default grace before a missing agent's subscription is dead-lettered.
pub const ORPHAN_AFTER_SECS: u64 = 24 * 3600;
/// Default life of a pending line.
pub const TTL_SECS: u64 = 24 * 3600;

/// One agent in `agent.list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub name: Option<String>,
    pub pane: String,
    pub status: Option<String>,
    pub id: Option<String>,
}

impl Seen {
    /// How a subscription names it: its name, else its pane id.
    pub fn handle(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.pane)
    }
}

pub fn agents(list: &Value) -> Vec<Seen> {
    let s = |a: &Value, k: &str| {
        a.get(k)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    list.get("agents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Seen {
                name: s(a, "name"),
                pane: s(a, "pane_id")?,
                status: s(a, "agent_status"),
                id: a
                    .pointer("/agent_session/value")
                    .and_then(Value::as_str)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string),
            })
        })
        .collect()
}

/// The outcome of looking a subscription's agent up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// This agent: deliver to it.
    Agent(Seen),
    /// Not deliverable, and why.
    Missing(String),
}

/// Look up `agent` (a name or pane id), bound to `bound` when known.
pub fn resolve(list: &[Seen], agent: &str, bound: Option<&str>) -> Found {
    if let Some(id) = bound {
        // The bound conversation, wherever it is now (renamed, new pane).
        if let Some(a) = list.iter().find(|a| a.id.as_deref() == Some(id)) {
            return Found::Agent(a.clone());
        }
        return match by_handle(list, agent) {
            Ok(Some(other)) => Found::Missing(format!(
                "{agent} is now another agent ({}); not delivering to it",
                other.id.as_deref().unwrap_or("conversation unknown")
            )),
            Ok(None) => Found::Missing("agent not found".into()),
            Err(why) => Found::Missing(why),
        };
    }
    match by_handle(list, agent) {
        Ok(Some(a)) => Found::Agent(a.clone()),
        Ok(None) => Found::Missing("agent not found".into()),
        Err(why) => Found::Missing(why),
    }
}

fn by_handle<'a>(list: &'a [Seen], agent: &str) -> Result<Option<&'a Seen>, String> {
    let named: Vec<&Seen> = list
        .iter()
        .filter(|a| a.name.as_deref() == Some(agent))
        .collect();
    match named.as_slice() {
        [one] => Ok(Some(one)),
        [] => Ok(list.iter().find(|a| a.pane == agent)),
        many => Err(format!(
            "{} agents are named {agent}; rename one",
            many.len()
        )),
    }
}

/// Since when a subscription's agent has been missing from a running session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Orphan {
    pub missing_since: Option<u64>,
}

/// What the check saw for one subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen3 {
    /// The agent is there (idle or busy).
    Present,
    /// The session runs, the agent is not there (or is someone else).
    Missing,
    /// The session is not running: a crash or restart, never an orphan.
    SessionDown,
}

impl Orphan {
    pub fn observe(&mut self, seen: Seen3, t: u64) {
        self.missing_since = match seen {
            Seen3::Missing => Some(self.missing_since.unwrap_or(t)),
            Seen3::Present | Seen3::SessionDown => None,
        };
    }

    pub fn expired(&self, t: u64, grace_ms: u64) -> bool {
        self.missing_since
            .is_some_and(|m| t.saturating_sub(m) >= grace_ms)
    }
}

/// Lines pending since `oldest` have outlived `ttl_ms`.
pub fn lines_expired(oldest: Option<u64>, t: u64, ttl_ms: u64) -> bool {
    ttl_ms > 0 && oldest.is_some_and(|o| t.saturating_sub(o) >= ttl_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list(v: Value) -> Vec<Seen> {
        agents(&json!({ "agents": v }))
    }

    #[test]
    fn a_bound_subscription_follows_its_conversation_not_its_name() {
        let now = list(json!([
            {"name": "klark", "pane_id": "w2:p1", "agent_status": "idle",
             "agent_session": {"value": "conv-NEW"}},
            {"name": "klark-2", "pane_id": "w3:p1", "agent_status": "working",
             "agent_session": {"value": "conv-OLD"}},
        ]));
        // The name was taken by another agent: the old conversation is found
        // under its new name, so it is delivered there, never to the impostor.
        match resolve(&now, "klark", Some("conv-OLD")) {
            Found::Agent(a) => assert_eq!(a.handle(), "klark-2"),
            other => panic!("{other:?}"),
        }
        // The old conversation is gone and the name is someone else's.
        let gone = list(json!([
            {"name": "klark", "pane_id": "w2:p1", "agent_session": {"value": "conv-NEW"}}
        ]));
        match resolve(&gone, "klark", Some("conv-OLD")) {
            Found::Missing(why) => assert!(why.contains("now another agent"), "{why}"),
            other => panic!("{other:?}"),
        }
        // Gone, with nobody holding the name.
        assert_eq!(
            resolve(&list(json!([])), "klark", Some("conv-OLD")),
            Found::Missing("agent not found".into())
        );
        // A restart: same conversation, new pane id, no name: rebound.
        let restarted = list(json!([
            {"pane_id": "w9:p4", "agent_session": {"value": "conv-OLD"}}
        ]));
        match resolve(&restarted, "w1:p1", Some("conv-OLD")) {
            Found::Agent(a) => assert_eq!(a.pane, "w9:p4"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_unbound_subscription_resolves_by_name_then_pane() {
        let l = list(json!([
            {"name": "rev", "pane_id": "p1", "agent_session": {"value": "c1"}},
            {"pane_id": "p2"},
        ]));
        match resolve(&l, "rev", None) {
            Found::Agent(a) => assert_eq!(a.id.as_deref(), Some("c1"), "learns the id"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(resolve(&l, "p2", None), Found::Agent(_)));
        let dup = list(json!([
            {"name": "rev", "pane_id": "p1"}, {"name": "rev", "pane_id": "p2"}
        ]));
        match resolve(&dup, "rev", None) {
            Found::Missing(why) => assert!(why.contains("2 agents"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn only_a_missing_agent_in_a_running_session_becomes_an_orphan() {
        let mut o = Orphan::default();
        o.observe(Seen3::Missing, 1_000);
        o.observe(Seen3::Missing, 5_000);
        assert_eq!(o.missing_since, Some(1_000), "the clock starts once");
        assert!(!o.expired(5_000, 10_000));
        assert!(o.expired(11_000, 10_000));
        o.observe(Seen3::SessionDown, 12_000);
        assert!(
            !o.expired(1_000_000, 10_000),
            "a crash or restart never counts"
        );
        o.observe(Seen3::Missing, 20_000);
        o.observe(Seen3::Present, 21_000);
        assert_eq!(o.missing_since, None, "came back");
    }

    #[test]
    fn pending_lines_expire_after_the_ttl() {
        assert!(!lines_expired(None, 10, 5));
        assert!(!lines_expired(Some(8), 10, 5));
        assert!(lines_expired(Some(4), 10, 5));
        assert!(!lines_expired(Some(0), 10, 0), "0 = never");
    }
}
