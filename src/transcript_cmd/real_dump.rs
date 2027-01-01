//! Dev helper for the hub chat preview harness (hub-go/ui/scripts/real-dump.sh): prints what
//! `klark transcript --json` would for a real session, read straight from its store. Ignored test, read-only.
//!
//! KLARK_DUMP_KIND=claude|devin|opencode|agy  KLARK_DUMP_SRC=<jsonl path | session id>  KLARK_DUMP_OUT=<file>
//! [KLARK_DUMP_LIMIT=300] [KLARK_DUMP_BEFORE=<cursor>]
//! cargo test dump_real_session -- --ignored

use std::path::PathBuf;

use serde_json::json;

use super::{agy, devin, opencode, read_page, LogFormat, Page, Query};

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} not set"))
}

#[test]
#[ignore]
fn dump_real_session() {
    let kind = env("KLARK_DUMP_KIND");
    let src = env("KLARK_DUMP_SRC");
    let out = env("KLARK_DUMP_OUT");
    let limit = std::env::var("KLARK_DUMP_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let query = || match std::env::var("KLARK_DUMP_BEFORE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        Some(c) => Query::Before(c),
        None => Query::Tail,
    };
    let (page, source): (Page, &str) = match kind.as_str() {
        "claude" => (
            read_page(&PathBuf::from(&src), LogFormat::ClaudeJsonl, query(), limit).unwrap(),
            "jsonl",
        ),
        "devin" => (
            devin::read_page(&devin::db_path().unwrap(), &src, query(), limit).unwrap(),
            "db",
        ),
        "opencode" => (
            opencode::read_page(&opencode::db_path().unwrap(), &src, query(), limit).unwrap(),
            "db",
        ),
        "agy" => {
            let log = agy::find_log(&agy::brain_root().unwrap(), &src).unwrap();
            (agy::read_page(&log, &src, query(), limit).unwrap(), "jsonl")
        }
        other => panic!("unknown KLARK_DUMP_KIND {other}"),
    };
    let v = json!({"agent": kind, "cursor": page.cursor.to_string(), "items": page.items,
        "has_more": page.has_more, "source": source});
    std::fs::write(out, serde_json::to_vec(&v).unwrap()).unwrap();
}
