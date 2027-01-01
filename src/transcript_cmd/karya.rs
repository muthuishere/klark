//! Karya transcripts, read from its session log
//! (`<folder>/.karya/sessions/<session>.jsonl`): one `{"seq":n,"msg":...}` per
//! line, append-only, with messages in the OpenAI or the Anthropic shape. Karya
//! writes a turn when the turn ends.
//!
//! Which session a pane shows: every running Karya UI keeps
//! `~/.karya/run/ui-<pid>.json` with its folder and session, and the pane knows its
//! processes. Cursors are byte offsets, as for Claude Code.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::{
    claude_items, opencode, result_text, scoped, truncate, LogFormat, Page, Query, TOOL_RESULT_CAP,
};

pub fn run_dir() -> Option<PathBuf> {
    super::home().map(|h| h.join(".karya/run"))
}

/// The process ids in a `pane.process_info` answer.
pub fn pids(info: &Value) -> Vec<u64> {
    info.get("process_info")
        .unwrap_or(info)
        .get("foreground_processes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| p.get("pid").and_then(Value::as_u64))
        .collect()
}

/// A Karya UI's session: its id, and its log once Karya has written one.
#[derive(Debug, PartialEq)]
pub struct Session {
    pub id: String,
    pub log: Option<PathBuf>,
}

/// The session of the first of `pids` that is a Karya UI. Never guesses another.
pub fn find_session(run: &Path, pids: &[u64]) -> Option<Session> {
    let ui: Value = pids.iter().find_map(|pid| {
        let text = std::fs::read_to_string(run.join(format!("ui-{pid}.json"))).ok()?;
        serde_json::from_str(&text).ok()
    })?;
    let text = |k: &str| ui.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (folder, id) = (text("folder"), text("session"));
    if folder.is_empty() || id.contains(['/', '\\']) || id.contains("..") {
        return None;
    }
    let root = Path::new(&folder).join(".karya/sessions");
    let log = (!id.is_empty())
        .then(|| scoped(&root, &root.join(format!("{id}.jsonl"))))
        .flatten();
    Some(Session { id, log })
}

/// A page of the session. Without a log yet the chat is empty, not the screen.
pub fn read_page(session: &Session, query: Query, limit: usize) -> std::io::Result<Page> {
    let Some(log) = &session.log else {
        return Ok(Page {
            items: vec![],
            cursor: 0,
            has_more: false,
        });
    };
    let mut page = super::read_page(log, LogFormat::KaryaJsonl, query, limit)?;
    // Unique across sessions: the hub drops ids it has seen, and /resume switches.
    for item in &mut page.items {
        if let Some(id) = item.get("id").and_then(Value::as_str) {
            item["id"] = json!(format!("karya:{}:{id}", session.id));
        }
    }
    Ok(page)
}

/// `question` takes plain strings; the hub draws objects.
fn tool_input(name: &str, mut input: Value) -> Value {
    if name == "question" {
        for q in input
            .get_mut("questions")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(text) = q.as_str() {
                *q = json!({"question": text, "options": []});
            }
        }
    }
    opencode::short_input(&input)
}

/// The person's answer comes as `{"value":"yes"}`.
fn answer(text: String) -> String {
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) if m.len() == 1 => m
            .get("value")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or(text),
        _ => text,
    }
}

/// Items from one log line; ids are the line's `seq` (with `#n` for the n-th item
/// after the first).
pub fn karya_items(line: &str, offset: u64) -> Vec<Value> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    let (Some(seq), Some(msg)) = (v.get("seq").and_then(Value::as_u64), v.get("msg")) else {
        return vec![];
    };
    let role = msg.get("role").and_then(Value::as_str).unwrap_or("");
    let content = msg.get("content").unwrap_or(&Value::Null);
    if content.is_array() && role != "tool" {
        // The Anthropic shape: the same blocks as in Claude Code's log.
        let claude = json!({"type": role, "uuid": seq.to_string(), "message": msg});
        let mut items = claude_items(&claude.to_string(), offset);
        for item in &mut items {
            if item["kind"] == "tool_use" {
                let name = item["tool"].as_str().unwrap_or("").to_string();
                item["input"] = tool_input(&name, item["input"].take());
            }
        }
        return items;
    }
    let mut out: Vec<Value> = Vec::new();
    let mut push = |mut item: Value| {
        item["id"] = json!(match out.len() {
            0 => seq.to_string(),
            n => format!("{seq}#{n}"),
        });
        item["cursor"] = json!(offset.to_string());
        out.push(item);
    };
    let text = result_text(content);
    match role {
        "user" if !text.trim().is_empty() => {
            push(json!({"role": "user", "kind": "text", "text": text}));
        }
        "assistant" => {
            let thinking = msg
                .get("reasoning_content")
                .or_else(|| msg.get("reasoning"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !thinking.trim().is_empty() {
                push(json!({"role": "assistant", "kind": "thinking", "text": thinking.trim()}));
            }
            if !text.trim().is_empty() {
                push(json!({"role": "assistant", "kind": "text", "text": text.trim()}));
            }
            let calls = msg.get("tool_calls").and_then(Value::as_array);
            for call in calls.into_iter().flatten() {
                let f = call.get("function").unwrap_or(&Value::Null);
                let name = f.get("name").and_then(Value::as_str).unwrap_or("");
                let input = match f.get("arguments") {
                    Some(Value::String(s)) => {
                        serde_json::from_str(s).unwrap_or_else(|_| json!({"arguments": s}))
                    }
                    Some(other) => other.clone(),
                    None => Value::Null,
                };
                push(json!({
                    "role": "assistant",
                    "kind": "tool_use",
                    "tool": name,
                    "tool_use_id": call.get("id").cloned().unwrap_or(Value::Null),
                    "input": tool_input(name, input),
                }));
            }
        }
        "tool" => push(json!({
            "role": "tool",
            "kind": "tool_result",
            "tool_use_id": msg.get("tool_call_id").cloned().unwrap_or(Value::Null),
            "text": truncate(&answer(text), TOOL_RESULT_CAP),
            "ok": true,
        })),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(seq: u64, msg: Value) -> Vec<Value> {
        karya_items(&json!({"seq": seq, "msg": msg}).to_string(), 7)
    }

    #[test]
    fn transcript_karya_maps_openai_messages() {
        let u = items(0, json!({"role": "user", "content": "run it"}));
        assert_eq!(
            (&u[0]["role"], &u[0]["text"], &u[0]["id"], &u[0]["cursor"]),
            (&json!("user"), &json!("run it"), &json!("0"), &json!("7"))
        );
        let a = items(
            1,
            json!({"role": "assistant", "content": "# Hi\n", "reasoning_content": "plan",
            "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "bash", "arguments": "{\"command\": \"make\"}"}},
                {"id": "c2", "type": "function", "function": {"name": "question", "arguments": "{\"questions\": [\"Which?\"]}"}},
            ]}),
        );
        assert_eq!(
            a.iter()
                .map(|i| i["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["1", "1#1", "1#2", "1#3"]
        );
        assert_eq!(a[0]["kind"], "thinking");
        assert_eq!(a[1]["text"], "# Hi");
        assert_eq!(a[2]["input"], json!({"command": "make"}));
        assert_eq!(a[3]["input"]["questions"][0]["question"], "Which?");
        let t = items(
            2,
            json!({"role": "tool", "tool_call_id": "c1", "content": "ok"}),
        );
        assert_eq!(
            (&t[0]["kind"], &t[0]["tool_use_id"], &t[0]["text"]),
            (&json!("tool_result"), &json!("c1"), &json!("ok"))
        );
        let answered = items(
            2,
            json!({"role": "tool", "tool_call_id": "c2", "content": "{\"value\":\"yes\"}"}),
        );
        assert_eq!(answered[0]["text"], "yes");
        let silent = items(
            3,
            json!({"role": "assistant", "content": null, "tool_calls": [
            {"id": "c3", "function": {"name": "bash", "arguments": "{bad"}}]}),
        );
        assert_eq!(silent.len(), 1);
        assert_eq!(silent[0]["input"]["arguments"], "{bad");
        assert!(items(4, json!({"role": "system", "content": "rules"})).is_empty());
        assert!(karya_items("{\"seq\":1", 0).is_empty());
    }

    #[test]
    fn transcript_karya_maps_anthropic_messages() {
        let a = items(
            5,
            json!({"role": "assistant", "content": [
            {"type": "text", "text": "Reading."},
            {"type": "tool_use", "id": "t1", "name": "read", "input": {"path": "a.txt"}}]}),
        );
        assert_eq!(
            (&a[0]["id"], &a[1]["id"], &a[1]["tool"]),
            (&json!("5"), &json!("5#1"), &json!("read"))
        );
        let r = items(
            6,
            json!({"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "t1", "content": "no such file", "is_error": true}]}),
        );
        assert_eq!(
            (&r[0]["kind"], &r[0]["ok"]),
            (&json!("tool_result"), &json!(false))
        );
    }

    #[test]
    fn transcript_karya_finds_the_panes_own_session() {
        let dir =
            std::env::temp_dir().join(format!("klark-transcript-karya-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (run, work) = (dir.join("run"), dir.join("work"));
        let sessions = work.join(".karya/sessions");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::create_dir_all(&sessions).unwrap();
        let ui = |pid: u64, session: &str| {
            let body = json!({"pid": pid, "folder": work, "session": session}).to_string();
            std::fs::write(run.join(format!("ui-{pid}.json")), body).unwrap();
        };
        ui(11, "s-one");
        ui(12, "s-two");
        ui(13, "../../escape");
        let line = json!({"seq": 0, "msg": {"role": "user", "content": "hello"}});
        std::fs::write(sessions.join("s-one.jsonl"), format!("{line}\n")).unwrap();

        let info = json!({"process_info": {"foreground_processes": [{"pid": 10}, {"pid": 11}]}});
        let one = find_session(&run, &pids(&info)).unwrap();
        let page = read_page(&one, Query::Tail, 50).unwrap();
        assert_eq!(page.items[0]["id"], "karya:s-one:0");
        assert_eq!(page.items[0]["text"], "hello");
        // Nothing written yet: an empty chat.
        let two = find_session(&run, &[12]).unwrap();
        assert_eq!(two.log, None);
        assert_eq!(read_page(&two, Query::Tail, 50).unwrap().items.len(), 0);
        assert_eq!(find_session(&run, &[13]), None);
        assert_eq!(find_session(&run, &[99]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
