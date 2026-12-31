//! Antigravity CLI (`agy`) transcripts, read from its JSONL step log
//! (`~/.gemini/antigravity-cli/brain/<conversation>/.system_generated/logs/`):
//! `transcript_full.jsonl`, or `transcript.jsonl` (long fields cut) without it.
//!
//! One step per line, written when the step finishes. Tool calls have no id, but
//! call `k` of the planner line at step `s` is answered by the `GENERIC` line at
//! step `s+1+k`, so both sides of a pair are computed from their own line.
//! Cursors are byte offsets, as for Claude Code.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::{opencode, scoped, truncate, LogFormat, Page, Query, TOOL_RESULT_CAP};

/// Arguments that only steer agy's own harness.
const HARNESS_ARGS: [&str; 6] = [
    "WaitMsBeforeAsync",
    "NotificationTimeoutSeconds",
    "BypassSandbox",
    "IsDaemon",
    "Overwrite",
    "ArtifactMetadata",
];

/// The directory holding one subdirectory per conversation.
pub fn brain_root() -> Option<PathBuf> {
    super::home().map(|h| h.join(".gemini/antigravity-cli/brain"))
}

/// The log of conversation `id`. Never guesses another conversation.
pub fn find_log(root: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.contains(['/', '\\']) || id.contains("..") {
        return None;
    }
    let logs = root.join(id).join(".system_generated/logs");
    ["transcript_full.jsonl", "transcript.jsonl"]
        .iter()
        .find_map(|name| scoped(root, &logs.join(name)))
}

/// A page of the log, with ids made unique across conversations: the hub drops
/// ids it has seen, and a pane can switch conversation.
pub fn read_page(
    path: &Path,
    conversation: &str,
    query: Query,
    limit: usize,
) -> std::io::Result<Page> {
    let mut page = super::read_page(path, LogFormat::AgyJsonl, query, limit)?;
    let short: String = conversation.chars().take(8).collect();
    for item in &mut page.items {
        for key in ["id", "tool_use_id"] {
            if let Some(v) = item.get(key).and_then(Value::as_str) {
                item[key] = json!(format!("agy:{short}:{v}"));
            }
        }
    }
    Ok(page)
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Removes every `<tag>...</tag>` block.
fn without_block(text: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut out = text.to_string();
    while let Some(start) = out.find(&open) {
        let Some(len) = out[start..].find(&close) else {
            break;
        };
        out.replace_range(start..start + len + close.len(), "");
    }
    out
}

/// What the person typed, without what agy adds around it.
fn user_text(v: &Value) -> String {
    let content = str_of(v, "content");
    let request = content.split_once("<USER_REQUEST>").and_then(|(_, rest)| {
        // The last closing tag: the person's own text may contain tags.
        rest.rfind("</USER_REQUEST>").map(|end| &rest[..end])
    });
    let mut text = match request {
        Some(r) => r.trim().to_string(),
        None => without_block(
            &without_block(content, "ADDITIONAL_METADATA"),
            "USER_SETTINGS_CHANGE",
        )
        .trim()
        .to_string(),
    };
    for m in v
        .get("media")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = str_of(m, "uri")
            .rsplit(['/', '\\'])
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("file");
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&format!("[{name}]"));
    }
    text
}

/// A tool result without agy's header lines, and a command's exit code. Only the
/// header is searched: command output may hold the same sentences.
fn clean_result(content: &str) -> (String, Option<i64>) {
    let content = content.replace("\r\n", "\n");
    let mut lines: Vec<&str> = content.lines().collect();
    // Timestamps repeat, also after the note on a cut output.
    let mut n = 0;
    lines.retain(|l| {
        n += 1;
        n > 12 || !(l.starts_with("Created At:") || l.starts_with("Completed At:"))
    });
    let output_at = lines.iter().take(12).position(|l| *l == "Command output:");
    let header = output_at.unwrap_or(lines.len().min(8));
    let exit = lines[..header].iter().enumerate().find_map(|(i, l)| {
        let code = l.strip_prefix("Command exited with code ")?;
        Some((i, code.strip_suffix('.')?.parse::<i64>().ok()?))
    });
    if let Some(i) = output_at {
        lines.remove(i);
    }
    if let Some((i, 0)) = exit {
        lines.remove(i);
    }
    let text = lines.join("\n").trim_matches('\n').trim_end().to_string();
    (text, exit.map(|e| e.1))
}

/// The `tool_result` item of a `GENERIC` line.
fn tool_result(v: &Value, step: u64) -> Value {
    let status = str_of(v, "status");
    let (mut text, exit) = clean_result(str_of(v, "content"));
    let mut item = json!({"role": "tool", "kind": "tool_result", "tool_use_id": step.to_string()});
    if status == "RUNNING" {
        // The rest is instructions to the model about the background task.
        if let Some((_, rest)) = text.split_once("Task Description: ") {
            let task = rest
                .split_once("\nTask logs are available at:")
                .map_or_else(|| rest.lines().next().unwrap_or(""), |(task, _)| task);
            text = format!("Running in the background: {}", task.trim());
        }
    } else {
        let error = str_of(v, "error").trim();
        let wrapped = text
            .strip_prefix("Encountered error in step execution:")
            .is_some_and(|rest| rest.trim() == error);
        if !error.is_empty() && (wrapped || text.is_empty()) {
            text = error.to_string();
        }
        let failed = matches!(status, "ERROR" | "CANCELED" | "INVALID")
            || v.get("exit_code")
                .and_then(Value::as_i64)
                .is_some_and(|c| c != 0)
            || exit.is_some_and(|c| c != 0);
        item["ok"] = json!(!failed);
    }
    item["text"] = json!(truncate(&text, TOOL_RESULT_CAP));
    item
}

/// The end of a background task, told to the model in a `SYSTEM_MESSAGE`: shown
/// as a call with its result. Other system messages are not conversation.
fn task_end(content: &str, step: u64) -> Option<[Value; 2]> {
    let content = content.replace("\r\n", "\n");
    let (_, rest) = content.split_once("content=Task id \"")?;
    let (task, rest) = rest.split_once('"')?;
    let (how, body) = if let Some(body) = rest.strip_prefix(" finished with result:") {
        ("finished", body)
    } else {
        ("canceled", rest.strip_prefix(" was canceled with result:")?)
    };
    let body = body
        .rfind("</SYSTEM_MESSAGE>")
        .map_or(body, |end| &body[..end]);
    let body = body.rfind("\nLog: file:").map_or(body, |end| &body[..end]);
    let (text, exit) = clean_result(body.trim_start_matches('\n'));
    let number = task.rsplit("task-").next().unwrap_or(task);
    let id = format!("{step}:task");
    Some([
        json!({
            "role": "assistant",
            "kind": "tool_use",
            "tool": "Background task",
            "tool_use_id": id,
            "input": {"description": format!("task {number} {how}")},
        }),
        json!({
            "role": "tool",
            "kind": "tool_result",
            "tool_use_id": id,
            "text": truncate(&text, TOOL_RESULT_CAP),
            "ok": how == "finished" && exit.unwrap_or(0) == 0,
        }),
    ])
}

/// `key` as the hub knows it: renamed, else with its first letter lowercased.
fn arg_key(key: &str, renames: &[(&str, &str)]) -> String {
    if let Some((_, to)) = renames.iter().find(|(from, _)| *from == key) {
        return to.to_string();
    }
    let mut chars = key.chars();
    chars
        .next()
        .map(|c| c.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

fn rename_args(args: &Map<String, Value>, renames: &[(&str, &str)]) -> Map<String, Value> {
    args.iter()
        .filter(|(k, _)| !HARNESS_ARGS.contains(&k.as_str()))
        .map(|(k, v)| {
            let v = match v {
                // The entries of these two lists need the same renaming.
                Value::Array(list) if k == "Edits" || k == "steps" => Value::Array(
                    list.iter()
                        .map(|e| match e {
                            Value::Object(m) => Value::Object(rename_args(m, renames)),
                            other => other.clone(),
                        })
                        .collect(),
                ),
                other => other.clone(),
            };
            (arg_key(k, renames), v)
        })
        .collect()
}

/// agy's tool name and arguments as the names the hub draws (hub-go/chat/tools.go).
fn tool_call(name: &str, args: &Value) -> (String, Value) {
    let (tool, renames): (&str, &[(&str, &str)]) = match name {
        "run_command" => (
            "shell",
            &[("CommandLine", "command"), ("toolSummary", "description")],
        ),
        "read_file" => (
            "read",
            &[("StartLine", "start_line"), ("EndLine", "end_line")],
        ),
        "edit_file" => (
            "edit",
            &[("Target", "old_string"), ("Replacement", "new_string")],
        ),
        "write_file" => ("write", &[]),
        "search_web" => ("websearch", &[]),
        "update_steps" => ("todowrite", &[("steps", "todos"), ("title", "content")]),
        "invoke_subagent" => ("subagent", &[("Role", "description"), ("TypeName", "type")]),
        "ask_question" => ("question", &[]),
        "send_message" => ("SendMessage", &[("Recipient", "to")]),
        other => (other, &[]),
    };
    let input = match args {
        Value::Object(m) => Value::Object(rename_args(m, renames)),
        other => other.clone(),
    };
    (tool.to_string(), opencode::short_input(&input))
}

/// Items from one step line. Ids are the step (with `#n` for the n-th item after
/// the first); `read_page` puts the conversation in front.
pub fn agy_items(line: &str, offset: u64) -> Vec<Value> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    let Some(step) = v.get("step_index").and_then(Value::as_u64) else {
        return vec![];
    };
    let mut out: Vec<Value> = Vec::new();
    let mut push = |mut item: Value| {
        let id = if out.is_empty() {
            step.to_string()
        } else {
            format!("{step}#{}", out.len())
        };
        item["id"] = json!(id);
        item["cursor"] = json!(offset.to_string());
        if let Some(ts) = v.get("created_at") {
            item["ts"] = ts.clone();
        }
        out.push(item);
    };
    let text = |k: &str| str_of(&v, k).trim().to_string();
    let say = |t: String| json!({"role": "assistant", "kind": "text", "text": t});
    match str_of(&v, "type") {
        "USER_INPUT" => {
            let t = user_text(&v);
            if !t.is_empty() {
                push(json!({"role": "user", "kind": "text", "text": t}));
            }
        }
        "PLANNER_RESPONSE" => {
            let thinking = text("thinking");
            if !thinking.is_empty() {
                push(json!({"role": "assistant", "kind": "thinking", "text": thinking}));
            }
            let content = text("content");
            if !content.is_empty() {
                push(say(content));
            }
            let calls = v.get("tool_calls").and_then(Value::as_array);
            for (k, call) in calls.into_iter().flatten().enumerate() {
                let (tool, input) = tool_call(
                    str_of(call, "name"),
                    call.get("args").unwrap_or(&Value::Null),
                );
                push(json!({
                    "role": "assistant",
                    "kind": "tool_use",
                    "tool": tool,
                    "tool_use_id": (step + 1 + k as u64).to_string(),
                    "input": input,
                }));
            }
        }
        "GENERIC" => push(tool_result(&v, step)),
        "SYSTEM_MESSAGE" => {
            for item in task_end(str_of(&v, "content"), step).into_iter().flatten() {
                push(item);
            }
        }
        "ERROR_MESSAGE" => {
            let mut e = text("error");
            if e.is_empty() {
                e = text("content");
            }
            if !e.is_empty() {
                push(say(format!("Error: {e}")));
            }
        }
        "CHECKPOINT" => push(say("_Conversation compacted._".into())),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONV: &str = "abcd1234-0000-4000-8000-000000000001";

    fn step(n: u64, ty: &str, extra: Value) -> Value {
        let mut v = json!({"step_index": n, "type": ty, "status": "DONE",
            "created_at": "2026-01-02T03:04:05Z"});
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    }

    fn items(v: Value) -> Vec<Value> {
        agy_items(&v.to_string(), 0)
    }

    fn result(status: &str, content: &str) -> Value {
        items(step(
            3,
            "GENERIC",
            json!({"status": status, "content": content}),
        ))
        .remove(0)
    }

    fn call(name: &str, args: Value) -> (String, Value) {
        tool_call(name, &args)
    }

    /// A brain root with one conversation log per (id, file name, lines).
    fn brain(tag: &str, logs: &[(&str, &str, Vec<Value>)]) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("klark-transcript-agy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        for (id, name, lines) in logs {
            let dir = root.join(id).join(".system_generated/logs");
            std::fs::create_dir_all(&dir).unwrap();
            let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
            std::fs::write(dir.join(name), body).unwrap();
        }
        root
    }

    fn conversation() -> Vec<Value> {
        vec![
            step(
                0,
                "USER_INPUT",
                json!({"content": "<USER_REQUEST>\nrun it\n</USER_REQUEST>"}),
            ),
            step(
                1,
                "PLANNER_RESPONSE",
                json!({"thinking": "plan", "content": "Running.", "tool_calls": [
                    {"name": "run_command", "args": {"CommandLine": "make"}},
                    {"name": "read_file", "args": {"Path": "/w/a.txt"}},
                ]}),
            ),
            step(
                2,
                "GENERIC",
                json!({"content": "Command exited with code 0.\n\nCommand output:\nok"}),
            ),
            step(3, "GENERIC", json!({"content": "1: hello"})),
            step(4, "PLANNER_RESPONSE", json!({"content": "Done."})),
        ]
    }

    fn ids(items: &[Value]) -> Vec<&str> {
        items.iter().map(|i| i["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn transcript_agy_maps_user_input() {
        let wrapped = "<USER_REQUEST>\nfix </USER_REQUEST> in <b>x</b>\n</USER_REQUEST>\n\
                       <ADDITIONAL_METADATA>\nm\n</ADDITIONAL_METADATA>";
        let it = items(step(
            0,
            "USER_INPUT",
            json!({"content": wrapped,
            "media": [{"mime_type": "image/png", "uri": "file:///w/shot.png"}]}),
        ));
        assert_eq!(it[0]["role"], "user");
        assert_eq!(it[0]["text"], "fix </USER_REQUEST> in <b>x</b>\n[shot.png]");
        assert_eq!(it[0]["ts"], "2026-01-02T03:04:05Z");
        let bare = "<USER_SETTINGS_CHANGE>s</USER_SETTINGS_CHANGE>hi<ADDITIONAL_METADATA>m</ADDITIONAL_METADATA>";
        assert_eq!(
            items(step(0, "USER_INPUT", json!({"content": bare})))[0]["text"],
            "hi"
        );
        let empty = "<ADDITIONAL_METADATA>m</ADDITIONAL_METADATA>";
        assert!(items(step(0, "USER_INPUT", json!({"content": empty}))).is_empty());
    }

    #[test]
    fn transcript_agy_maps_other_lines() {
        let it = items(step(
            1,
            "PLANNER_RESPONSE",
            json!({"thinking": " t ", "content": "c",
            "tool_calls": [{"name": "x", "args": {}}, {"name": "y", "args": {}}]}),
        ));
        assert_eq!(ids(&it), ["1", "1#1", "1#2", "1#3"]);
        assert_eq!(it[0]["kind"], "thinking");
        assert_eq!(it[0]["text"], "t");
        assert_eq!(it[2]["tool_use_id"], "2");
        assert_eq!(it[3]["tool_use_id"], "3");
        let canceled = json!({"status": "CANCELED", "content": " "});
        assert!(items(step(1, "PLANNER_RESPONSE", canceled)).is_empty());
        let e = items(step(
            2,
            "ERROR_MESSAGE",
            json!({"error": "boom", "content": "long"}),
        ));
        assert_eq!(e[0]["text"], "Error: boom");
        let c = items(step(3, "CHECKPOINT", json!({"content": "summary"})));
        assert_eq!(c[0]["text"], "_Conversation compacted._");
        assert!(items(step(4, "SYSTEM_MESSAGE", json!({"content": "note"}))).is_empty());
        assert!(agy_items("not json", 0).is_empty());
    }

    #[test]
    fn transcript_agy_cleans_results() {
        let head = "Created At: a\nCompleted At: b\nCreated At: a\nCompleted At: b\n";
        let ok = result(
            "DONE",
            &format!(
                "{head}Command exited with code 0.\r\n\r\nCommand output:\r\n  one\r\ntwo\r\n"
            ),
        );
        assert_eq!(ok["text"], "  one\ntwo");
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["tool_use_id"], "3");
        let bad = result(
            "DONE",
            &format!("{head}Command exited with code 2.\n\nCommand output:\nno"),
        );
        assert_eq!(bad["text"], "Command exited with code 2.\n\nno");
        assert_eq!(bad["ok"], false);
        // The sentence in a command's output is not its exit code.
        let echo = result(
            "DONE",
            "Command exited with code 0.\n\nCommand output:\nCommand exited with code 1.",
        );
        assert_eq!(echo["ok"], true);
        assert_eq!(echo["text"], "Command exited with code 1.");
        let cut = result("DONE", &format!("{head}The output was too large. Here is a preview:\n{head}Command exited with code 0.\n\nCommand output:\nok"));
        assert_eq!(
            cut["text"],
            "The output was too large. Here is a preview:\n\nok"
        );
        let field = items(step(3, "GENERIC", json!({"content": "x", "exit_code": 1})));
        assert_eq!(field[0]["ok"], false);
        let run = result("RUNNING", "Created At: a\nTool is running as a background task with task id: c/task-3\nTask Description: set -e\nmake\nTask logs are available at: file:///w/log\nDO NOTHING ELSE.");
        assert_eq!(run["text"], "Running in the background: set -e\nmake");
        assert!(run.get("ok").is_none());
        let err = items(step(
            3,
            "GENERIC",
            json!({"status": "ERROR", "error": "no such file",
            "content": "Created At: a\nEncountered error in step execution: no such file"}),
        ));
        assert_eq!(err[0]["text"], "no such file");
        assert_eq!(err[0]["ok"], false);
        assert_eq!(result("CANCELED", "")["ok"], false);
        assert_eq!(result("INVALID", "")["ok"], false);
        assert!(
            result("DONE", &"x".repeat(10_000))["text"]
                .as_str()
                .unwrap()
                .len()
                < 4200
        );
    }

    #[test]
    fn transcript_agy_maps_task_end() {
        let message = |how: &str, code: u8| {
            format!("The following is a <SYSTEM_MESSAGE> not actually sent by the user.\n\n<SYSTEM_MESSAGE>\n[Message] timestamp=t sender=c/task-77 priority=p content=Task id \"c/task-77\" {how} with result:\nDuration: 1m2s\nCommand exited with code {code}.\n\nCommand output:\nok\n\nLog: file:///w/log\n</SYSTEM_MESSAGE>")
        };
        let it = items(step(
            9,
            "SYSTEM_MESSAGE",
            json!({"content": message("finished", 0)}),
        ));
        assert_eq!(ids(&it), ["9", "9#1"]);
        assert_eq!(it[0]["tool"], "Background task");
        assert_eq!(it[0]["input"]["description"], "task 77 finished");
        assert_eq!(it[0]["tool_use_id"], "9:task");
        assert_eq!(it[1]["tool_use_id"], "9:task");
        assert_eq!(it[1]["text"], "Duration: 1m2s\n\nok");
        assert_eq!(it[1]["ok"], true);
        let failed = items(step(
            9,
            "SYSTEM_MESSAGE",
            json!({"content": message("finished", 1)}),
        ));
        assert_eq!(failed[1]["ok"], false);
        let gone = items(step(
            9,
            "SYSTEM_MESSAGE",
            json!({"content": message("was canceled", 0)}),
        ));
        assert_eq!(gone[0]["input"]["description"], "task 77 canceled");
        assert_eq!(gone[1]["ok"], false);
    }

    #[test]
    fn transcript_agy_maps_tool_names_and_args() {
        assert_eq!(
            call(
                "run_command",
                json!({"CommandLine": "ls", "toolSummary": "list",
                "WaitMsBeforeAsync": 1, "NotificationTimeoutSeconds": 1, "BypassSandbox": true, "IsDaemon": true})
            ),
            (
                "shell".into(),
                json!({"command": "ls", "description": "list"})
            )
        );
        assert_eq!(
            call(
                "read_file",
                json!({"Path": "a", "StartLine": 1, "EndLine": 2})
            ),
            (
                "read".into(),
                json!({"path": "a", "start_line": 1, "end_line": 2})
            )
        );
        assert_eq!(
            call(
                "edit_file",
                json!({"Path": "a", "Target": "o", "Replacement": "n"})
            ),
            (
                "edit".into(),
                json!({"path": "a", "old_string": "o", "new_string": "n"})
            )
        );
        assert_eq!(
            call(
                "edit_file",
                json!({"Path": "a", "Edits": [{"Target": "o", "Replacement": "n"}]})
            ),
            (
                "edit".into(),
                json!({"path": "a", "edits": [{"old_string": "o", "new_string": "n"}]})
            )
        );
        assert_eq!(
            call(
                "write_file",
                json!({"Path": "a", "Content": "c", "Overwrite": true, "ArtifactMetadata": {}})
            ),
            ("write".into(), json!({"path": "a", "content": "c"}))
        );
        assert_eq!(
            call("search_web", json!({"query": "q", "domain": "d"})),
            ("websearch".into(), json!({"query": "q", "domain": "d"}))
        );
        assert_eq!(
            call(
                "update_steps",
                json!({"steps": [{"title": "t", "status": "done"}]})
            ),
            (
                "todowrite".into(),
                json!({"todos": [{"content": "t", "status": "done"}]})
            )
        );
        assert_eq!(
            call(
                "invoke_subagent",
                json!({"Role": "r", "TypeName": "t", "Prompt": "p"})
            ),
            (
                "subagent".into(),
                json!({"description": "r", "type": "t", "prompt": "p"})
            )
        );
        let questions =
            json!({"questions": [{"question": "q", "options": ["a"], "is_multi_select": false}]});
        assert_eq!(
            call("ask_question", questions.clone()),
            ("question".into(), questions)
        );
        assert_eq!(
            call("send_message", json!({"Recipient": "r", "Message": "m"})),
            ("SendMessage".into(), json!({"to": "r", "message": "m"}))
        );
        assert_eq!(
            call("manage_task", json!({"Action": "list", "TaskId": "1"})),
            (
                "manage_task".into(),
                json!({"action": "list", "taskId": "1"})
            )
        );
        let (_, long) = call(
            "write_file",
            json!({"Path": "a", "Content": "x".repeat(100_000)}),
        );
        assert!(long.to_string().len() < 10_000);
        assert_eq!(long["path"], "a");
    }

    #[test]
    fn transcript_agy_pages_and_pairs_across_a_page_boundary() {
        let root = brain("page", &[(CONV, "transcript_full.jsonl", conversation())]);
        let log = find_log(&root, CONV).unwrap();
        let all = read_page(&log, CONV, Query::Tail, 200).unwrap();
        assert_eq!(all.items.len(), 8);
        assert!(!all.has_more);
        assert_eq!(all.items[3]["tool_use_id"], all.items[5]["tool_use_id"]);
        assert_eq!(all.items[4]["tool_use_id"], all.items[6]["tool_use_id"]);
        // The calls and their results on different pages still pair.
        let tail = read_page(&log, CONV, Query::Tail, 3).unwrap();
        assert_eq!(
            ids(&tail.items),
            ["agy:abcd1234:2", "agy:abcd1234:3", "agy:abcd1234:4"]
        );
        assert!(tail.has_more);
        let first: u64 = tail.items[0]["cursor"].as_str().unwrap().parse().unwrap();
        let older = read_page(&log, CONV, Query::Before(first), 4).unwrap();
        assert_eq!(older.items[2]["tool_use_id"], "agy:abcd1234:2");
        assert_eq!(tail.items[0]["tool_use_id"], "agy:abcd1234:2");
        assert!(older.has_more);
        let none = read_page(&log, CONV, Query::After(all.cursor), 200).unwrap();
        assert!(none.items.is_empty());
        let newer = read_page(&log, CONV, Query::After(first), 200).unwrap();
        assert_eq!(newer.items.len(), 3);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn transcript_agy_ids_are_unique_across_conversations() {
        let other = "ffff9999-0000-4000-8000-000000000002";
        let root = brain(
            "ids",
            &[
                (CONV, "transcript_full.jsonl", conversation()),
                (other, "transcript.jsonl", conversation()),
            ],
        );
        let page =
            |id: &str| read_page(&find_log(&root, id).unwrap(), id, Query::Tail, 200).unwrap();
        let (a, b) = (page(CONV), page(other));
        let seen = ids(&a.items);
        assert!(ids(&b.items).iter().all(|id| !seen.contains(id)));
        assert_ne!(a.items[3]["tool_use_id"], b.items[3]["tool_use_id"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn transcript_agy_locates_only_the_named_log() {
        let root = brain("locate", &[(CONV, "transcript.jsonl", conversation())]);
        assert!(find_log(&root, CONV).unwrap().ends_with("transcript.jsonl"));
        let full = root
            .join(CONV)
            .join(".system_generated/logs/transcript_full.jsonl");
        std::fs::write(full, "").unwrap();
        assert!(find_log(&root, CONV)
            .unwrap()
            .ends_with("transcript_full.jsonl"));
        for bad in ["", "..", "../x", "a/b", "a\\b", "missing"] {
            assert!(find_log(&root, bad).is_none(), "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Read-only smoke run against the real logs: prints counts only.
    /// `KLARK_AGY_SMOKE=1 cargo test --bin klark agy_smoke -- --nocapture`
    #[test]
    fn transcript_agy_smoke() {
        if std::env::var_os("KLARK_AGY_SMOKE").is_none() {
            return;
        }
        let root = brain_root().unwrap();
        let mut logs: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let id = e.file_name().into_string().ok()?;
                let log = find_log(&root, &id)?;
                Some((log.metadata().ok()?.modified().ok()?, id, log))
            })
            .collect();
        logs.sort();
        for (n, (_, id, log)) in logs.iter().rev().take(5).enumerate() {
            let page = read_page(log, id, Query::Tail, 1000).unwrap();
            let mut counts = std::collections::BTreeMap::new();
            for i in &page.items {
                let mut kind = i["kind"].as_str().unwrap().to_string();
                if let Some(tool) = i["tool"].as_str() {
                    kind = format!("{kind}:{tool}");
                }
                if i["ok"] == false {
                    kind.push_str(":failed");
                }
                *counts.entry(kind).or_insert(0) += 1;
            }
            println!(
                "SMOKE recent#{n} items={} has_more={} counts={counts:?}",
                page.items.len(),
                page.has_more
            );
        }
    }
}
