//! The usage-limit handler (klark#84). When an agent goes idle, done or
//! blocked, the bottom of its screen is checked for a usage or rate limit
//! (text such as "hit your limit", or a usage line such as
//! `Pro · 0% remaining (resets in 5d 13h)`). If one is showing, the pane is
//! moved on through the configured fallbacks, in order:
//!
//! - `kind:model` with the stopped agent's own kind: the same conversation is
//!   restarted with that model (`klark agent model --restart`), then told to
//!   continue.
//! - any other kind: a handoff file is written, the old agent is asked to exit
//!   until the pane is back at a shell prompt, the new agent is started in the
//!   same pane, and it is told to read the handoff file.
//!
//! Off by default (`[limit_handler] enabled`). The decision logic is pure and
//! driven through the [`Ops`] trait so it is tested with fake screens and fake
//! agents; the real implementation is `cli::agent::limit_ops`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::LimitHandlerConfig;

/// How many Ctrl-C rounds the old agent gets to reach a shell prompt.
const EXIT_ROUNDS: usize = 6;
const EXIT_POLLS_PER_ROUND: usize = 4;
const EXIT_POLL: Duration = Duration::from_millis(500);
/// Lines of recent screen text kept in the handoff file.
const HANDOFF_SCREEN_LINES: usize = 60;
/// The sender shown for messages the handler queues.
pub(crate) const FROM: &str = "klark/limit-handler";

// ---------------------------------------------------------------- detector

/// The percent in an `N% remaining` phrase on this (lowercased) line.
fn percent_remaining(line: &str) -> Option<f64> {
    let at = line.find("% remaining")?;
    let head = &line[..at];
    let start = head
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|i| i + 1)
        .unwrap_or(0);
    head[start..].parse::<f64>().ok()
}

/// Whether the bottom `lines` lines of `screen` show a limit, and which
/// pattern matched. Matching is case-insensitive. `N% remaining` with N = 0
/// always counts; a line that says some percent is still remaining never does
/// (a usage bar such as `40% remaining (resets in 5d)` is not a limit).
pub(crate) fn detect(screen: &str, cfg: &LimitHandlerConfig) -> Option<String> {
    let all: Vec<&str> = screen.lines().collect();
    let end = all.iter().rposition(|l| !l.trim().is_empty())? + 1;
    let start = end.saturating_sub(cfg.lines.max(1));
    for line in &all[start..end] {
        let lower = line.to_lowercase();
        match percent_remaining(&lower) {
            Some(p) if p <= 0.0 => return Some("0% remaining".to_string()),
            Some(_) => continue,
            None => {}
        }
        for pattern in &cfg.patterns {
            let p = pattern.trim().to_lowercase();
            if !p.is_empty() && lower.contains(&p) {
                return Some(pattern.clone());
            }
        }
    }
    None
}

// ----------------------------------------------------------------- entries

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub kind: String,
    pub model: Option<String>,
}

impl Entry {
    pub(crate) fn parse(text: &str) -> Option<Entry> {
        let text = text.trim();
        let (kind, model) = match text.split_once(':') {
            Some((k, m)) => (k.trim(), Some(m.trim().to_string()).filter(|m| !m.is_empty())),
            None => (text, None),
        };
        (!kind.is_empty()).then(|| Entry { kind: kind.to_string(), model })
    }

    /// The text as configured, the key of the pane's tried list.
    pub(crate) fn key(&self) -> String {
        match &self.model {
            Some(m) => format!("{}:{m}", self.kind),
            None => self.kind.clone(),
        }
    }
}

/// The flags that start an agent on a model, per kind (klark#84 table). One
/// place; a kind without a model flag starts on its own default model.
pub(crate) fn model_flags(kind: &str, model: &str) -> Option<Vec<String>> {
    let long = || Some(vec!["--model".to_string(), model.to_string()]);
    let short = || Some(vec!["-m".to_string(), model.to_string()]);
    match kind {
        "claude" | "devin" | "copilot" | "agy" => long(),
        "kimi" | "grok" | "codex" => short(),
        // opencode and karya take the model from their own config or UI.
        _ => None,
    }
}

/// The executable that starts `kind`, or None when klark does not know the kind.
pub(crate) fn executable(kind: &str) -> Option<&'static str> {
    crate::detect::parse_agent_label(kind).map(crate::detect::interactive_agent_executable)
}

pub(crate) fn binary_on_path(exe: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(exe);
        candidate.is_file()
    })
}

// ------------------------------------------------------------------ state

#[derive(Debug, Default)]
pub(crate) struct PaneState {
    /// Entries already attempted, in configured form. Never retried.
    pub tried: Vec<String>,
    pub last_attempt_ms: Option<u64>,
    exhausted_logged: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    /// A switch was attempted too recently.
    Cooldown,
    /// Nothing left to try. `first` is true only the first time, for logging.
    Exhausted { first: bool },
    /// Try this entry. `skipped` explains each entry passed over to reach it.
    Try { entry: Entry, skipped: Vec<String> },
}

impl PaneState {
    /// A healthy idle screen: the next limit is a new episode.
    pub(crate) fn reset(&mut self) {
        self.tried.clear();
        self.exhausted_logged = false;
    }

    /// Pick the next entry for a pane whose agent of kind `current_kind` has
    /// stopped at a limit. `on_path` says whether a kind's binary is installed.
    pub(crate) fn decide(
        &mut self,
        cfg: &LimitHandlerConfig,
        current_kind: &str,
        now_ms: u64,
        on_path: &dyn Fn(&str) -> bool,
    ) -> Decision {
        if let Some(last) = self.last_attempt_ms {
            if now_ms.saturating_sub(last) < cfg.cooldown_secs.saturating_mul(1000) {
                return Decision::Cooldown;
            }
        }
        let mut skipped = Vec::new();
        for text in &cfg.fallbacks {
            if self.tried.contains(text) {
                continue;
            }
            let Some(entry) = Entry::parse(text) else {
                continue;
            };
            let why = if entry.kind == current_kind && entry.model.is_none() {
                Some("same agent, no model to switch to")
            } else if entry.kind == current_kind && model_flags(&entry.kind, "m").is_none() {
                Some("this agent kind has no model flag")
            } else {
                match executable(&entry.kind) {
                    None => Some("unknown agent kind"),
                    Some(exe) if !on_path(exe) => Some("not installed (not on PATH)"),
                    Some(_) => None,
                }
            };
            self.tried.push(text.clone());
            match why {
                Some(why) => skipped.push(format!("{text}: skipped, {why}")),
                None => {
                    self.last_attempt_ms = Some(now_ms);
                    return Decision::Try { entry, skipped };
                }
            }
        }
        let first = !self.exhausted_logged;
        self.exhausted_logged = true;
        Decision::Exhausted { first }
    }
}

// -------------------------------------------------------------------- ops

/// The pane being handled.
#[derive(Debug, Clone)]
pub(crate) struct PaneCtx {
    pub session: String,
    pub pane: String,
    pub name: String,
    pub kind: String,
    pub cwd: Option<String>,
    pub branch: Option<String>,
}

/// Everything the runner does to the outside world.
pub(crate) trait Ops: Send + Sync {
    fn on_path(&self, exe: &str) -> bool;
    fn read_screen(&self, ctx: &PaneCtx) -> Result<String, String>;
    /// `klark agent model <agent> <model> --restart`.
    fn switch_model(&self, ctx: &PaneCtx, model: &str) -> Result<(), String>;
    fn interrupt(&self, ctx: &PaneCtx) -> Result<(), String>;
    fn at_shell(&self, ctx: &PaneCtx) -> bool;
    /// `klark agent start --kind <kind> --pane <id>` with these extra args.
    fn start_agent(&self, ctx: &PaneCtx, kind: &str, args: &[String]) -> Result<(), String>;
    fn queue(&self, ctx: &PaneCtx, text: &str) -> Result<(), String>;
    /// Texts still queued for the pane.
    fn queued_for(&self, ctx: &PaneCtx) -> Vec<String>;
    fn git_summary(&self, cwd: &str) -> String;
    fn write_handoff(&self, ctx: &PaneCtx, text: &str) -> Result<PathBuf, String>;
    fn log(&self, ctx: &PaneCtx, line: &str);
    fn sleep(&self, d: Duration);
}

/// The handoff file's text.
pub(crate) fn handoff_text(
    ctx: &PaneCtx,
    screen: &str,
    git: &str,
    queued: &[String],
    matched: &str,
    to: &Entry,
) -> String {
    let lines: Vec<&str> = screen.lines().collect();
    let tail = &lines[lines.len().saturating_sub(HANDOFF_SCREEN_LINES)..];
    let mut out = String::new();
    out.push_str("# Handoff: the previous agent hit a usage limit\n\n");
    out.push_str(&format!(
        "{} (pane {}) stopped at a limit (matched `{matched}`). klark started {} in the same pane.\n\
         You cannot continue the old conversation; use what is below and the repository.\n\n",
        ctx.kind,
        ctx.pane,
        to.key()
    ));
    out.push_str(&format!("Folder: {}\n", ctx.cwd.as_deref().unwrap_or("(unknown)")));
    out.push_str(&format!("Branch: {}\n\n", ctx.branch.as_deref().unwrap_or("(none or detached)")));
    out.push_str("## git status\n\n```\n");
    out.push_str(git.trim_end());
    out.push_str("\n```\n\n## Messages still queued for this pane\n\n");
    if queued.is_empty() {
        out.push_str("(none)\n");
    } else {
        for q in queued {
            out.push_str(&format!("- {q}\n"));
        }
        out.push_str("\nThese are still queued and will be typed to you when you are idle.\n");
    }
    out.push_str("\n## Recent screen of the previous agent\n\n```\n");
    out.push_str(&tail.join("\n"));
    out.push_str("\n```\n");
    out
}

/// Ask the agent to exit until the pane shows a shell prompt: some agents
/// need several Ctrl-C. Bounded; on failure nothing is typed into the pane.
pub(crate) fn exit_to_shell(ops: &dyn Ops, ctx: &PaneCtx) -> Result<usize, String> {
    for round in 1..=EXIT_ROUNDS {
        if let Err(e) = ops.interrupt(ctx) {
            // The agent may already be gone (the pane is a shell).
            if ops.at_shell(ctx) {
                return Ok(round);
            }
            return Err(format!("could not send Ctrl-C: {e}"));
        }
        for _ in 0..EXIT_POLLS_PER_ROUND {
            ops.sleep(EXIT_POLL);
            if ops.at_shell(ctx) {
                return Ok(round);
            }
        }
    }
    Err(format!(
        "{} did not exit to a shell prompt after {EXIT_ROUNDS} Ctrl-C; nothing was started",
        ctx.kind
    ))
}

/// Do one switch. Returns a one-line summary for the log.
pub(crate) fn execute(
    ops: &dyn Ops,
    ctx: &PaneCtx,
    entry: &Entry,
    matched: &str,
) -> Result<String, String> {
    if entry.kind == ctx.kind {
        let model = entry.model.as_deref().ok_or("same kind without a model")?;
        ops.log(ctx, &format!("restarting {} on model {model}", ctx.kind));
        ops.switch_model(ctx, model)?;
        ops.queue(ctx, "continue")?;
        return Ok(format!("{} restarted on {model}, told to continue", ctx.kind));
    }
    let screen = ops.read_screen(ctx).unwrap_or_default();
    let git = ctx.cwd.as_deref().map(|c| ops.git_summary(c)).unwrap_or_default();
    let queued = ops.queued_for(ctx);
    let text = handoff_text(ctx, &screen, &git, &queued, matched, entry);
    let path = ops.write_handoff(ctx, &text)?;
    ops.log(ctx, &format!("handoff written to {}", path.display()));
    let rounds = exit_to_shell(ops, ctx)?;
    ops.log(ctx, &format!("{} exited after {rounds} Ctrl-C", ctx.kind));
    let args = entry
        .model
        .as_deref()
        .and_then(|m| model_flags(&entry.kind, m))
        .unwrap_or_default();
    ops.start_agent(ctx, &entry.kind, &args)?;
    ops.queue(
        ctx,
        &format!(
            "The previous agent ({}) in this pane hit a usage limit. Read {} for the folder, branch, git status, queued messages and its last screen, then continue the work.",
            ctx.kind,
            path.display()
        ),
    )?;
    Ok(format!("{} replaced by {} (handoff {})", ctx.kind, entry.key(), path.display()))
}

// ---------------------------------------------------------------- watcher

pub(crate) fn is_stop_status(status: &str) -> bool {
    matches!(status, "idle" | "done" | "blocked")
}

/// Watches one session's agents for the moment they stop.
#[derive(Default)]
pub(crate) struct Watcher {
    prev: HashMap<String, String>,
    panes: Arc<Mutex<HashMap<String, PaneState>>>,
}

impl Watcher {
    /// One look at the session's agents. Only a pane that just entered idle,
    /// done or blocked has its screen read. A switch runs on its own thread.
    pub(crate) fn observe(
        &mut self,
        cfg: &LimitHandlerConfig,
        ops: &Arc<dyn Ops>,
        now_ms: u64,
        agents: &[crate::agent_index::LocalAgent],
    ) {
        let mut seen = Vec::new();
        for a in agents {
            seen.push(a.pane_id.clone());
            let before = self.prev.insert(a.pane_id.clone(), a.status.clone());
            let entered = before.as_deref().is_some_and(|b| b != a.status) && is_stop_status(&a.status);
            if !entered {
                continue;
            }
            let ctx = PaneCtx {
                session: a.session.clone(),
                pane: a.pane_id.clone(),
                name: a.name.clone().or_else(|| a.agent.clone()).unwrap_or_else(|| a.pane_id.clone()),
                kind: a.agent.clone().unwrap_or_default(),
                cwd: a.cwd.clone(),
                branch: a.branch.clone(),
            };
            let Ok(screen) = ops.read_screen(&ctx) else {
                continue;
            };
            let matched = detect(&screen, cfg);
            let decision = {
                let mut panes = self.panes.lock().unwrap_or_else(|e| e.into_inner());
                let state = panes.entry(a.pane_id.clone()).or_default();
                if matched.is_none() {
                    state.reset();
                    continue;
                }
                state.decide(cfg, &ctx.kind, now_ms, &|exe| ops.on_path(exe))
            };
            let matched = matched.unwrap_or_default();
            match decision {
                Decision::Cooldown => {}
                Decision::Exhausted { first } => {
                    if first {
                        ops.log(&ctx, &format!("limit seen (`{matched}`); every fallback has been tried or skipped, stopping"));
                    }
                }
                Decision::Try { entry, skipped } => {
                    ops.log(&ctx, &format!("limit seen (`{matched}`); trying {}", entry.key()));
                    for s in skipped {
                        ops.log(&ctx, &s);
                    }
                    let ops = Arc::clone(ops);
                    let _ = std::thread::Builder::new().name("limit-switch".into()).spawn(move || {
                        match execute(ops.as_ref(), &ctx, &entry, &matched) {
                            Ok(done) => ops.log(&ctx, &format!("switched: {done}")),
                            Err(e) => ops.log(&ctx, &format!("switch to {} failed: {e}", entry.key())),
                        }
                    });
                }
            }
        }
        self.prev.retain(|pane, _| seen.contains(pane));
        self.panes.lock().unwrap_or_else(|e| e.into_inner()).retain(|pane, _| seen.contains(pane));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn cfg() -> LimitHandlerConfig {
        LimitHandlerConfig { enabled: true, ..Default::default() }
    }

    fn screen(top: &[&str], bottom: &[&str]) -> String {
        let mut s: Vec<String> = top.iter().map(|l| l.to_string()).collect();
        s.extend((0..30).map(|i| format!("filler {i}")));
        s.extend(bottom.iter().map(|l| l.to_string()));
        s.push(String::new());
        s.push("   ".into());
        s.join("\n")
    }

    #[test]
    fn each_default_pattern_is_found_case_insensitively() {
        for (line, want) in [
            ("You've hit your limit - resets 5pm", "hit your limit"),
            ("Usage Limit reached", "usage limit"),
            ("Error: RATE LIMIT exceeded", "rate limit"),
            ("insufficient quota", "quota"),
            ("Limit resets at 14:00", "resets at"),
            ("Try again, resets in 3h", "resets in"),
        ] {
            assert_eq!(detect(&screen(&[], &[line]), &cfg()).as_deref(), Some(want), "{line}");
        }
    }

    #[test]
    fn zero_percent_remaining_is_a_limit_but_forty_is_not() {
        let devin0 = " Pro · 0% remaining (resets in 5d 13h)";
        assert_eq!(detect(&screen(&[], &[devin0]), &cfg()).as_deref(), Some("0% remaining"));
        // Even with an empty pattern list the zero rule holds.
        let none = LimitHandlerConfig { patterns: vec![], ..cfg() };
        assert!(detect(&screen(&[], &[devin0]), &none).is_some());
        assert_eq!(detect(&screen(&[], &["0.0% remaining"]), &none).as_deref(), Some("0% remaining"));
        let devin40 = " Pro · 40% remaining (resets in 5d 13h)";
        assert_eq!(detect(&screen(&[], &[devin40]), &cfg()), None);
        assert_eq!(detect(&screen(&[], &["10% remaining"]), &none), None, "10 is not 0");
        assert_eq!(detect(&screen(&[], &["100% remaining"]), &none), None);
    }

    #[test]
    fn only_the_bottom_lines_count() {
        let s = screen(&["you've hit your limit"], &["all good", "> "]);
        assert_eq!(detect(&s, &cfg()), None, "mid-screen text is ignored");
        let near = LimitHandlerConfig { lines: 2, ..cfg() };
        let s = screen(&[], &["usage limit reached", "x", "y"]);
        assert_eq!(detect(&s, &near), None, "outside the last 2 lines");
        assert!(detect(&s, &cfg()).is_some(), "inside the last 15");
        assert_eq!(detect("", &cfg()), None);
    }

    // ---- runner decisions

    fn fallbacks(list: &[&str]) -> LimitHandlerConfig {
        LimitHandlerConfig {
            enabled: true,
            fallbacks: list.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }
    fn all(_: &str) -> bool {
        true
    }

    #[test]
    fn entries_are_tried_in_order_once_each() {
        let c = fallbacks(&["claude:sonnet-5-5", "codex", "devin"]);
        let mut st = PaneState::default();
        let step = |st: &mut PaneState, t| st.decide(&c, "claude", t, &all);
        let Decision::Try { entry, .. } = step(&mut st, 0) else { panic!() };
        assert_eq!(entry.key(), "claude:sonnet-5-5");
        assert_eq!(step(&mut st, 1_000), Decision::Cooldown);
        let after = 601_000;
        let Decision::Try { entry, .. } = step(&mut st, after) else { panic!() };
        assert_eq!(entry.key(), "codex");
        let Decision::Try { entry, .. } = step(&mut st, after * 2) else { panic!() };
        assert_eq!(entry.key(), "devin");
        assert_eq!(step(&mut st, after * 3), Decision::Exhausted { first: true });
        assert_eq!(step(&mut st, after * 4), Decision::Exhausted { first: false });
        st.reset();
        assert!(matches!(step(&mut st, after * 5), Decision::Try { .. }), "a healthy screen starts a new episode");
    }

    #[test]
    fn missing_binaries_and_pointless_entries_are_skipped() {
        let c = fallbacks(&["claude", "opencode:x", "codex", "devin"]);
        let mut st = PaneState::default();
        let have = |exe: &str| exe == "devin";
        let Decision::Try { entry, skipped } = st.decide(&c, "claude", 0, &have) else { panic!() };
        assert_eq!(entry.key(), "devin");
        assert_eq!(skipped.len(), 3, "{skipped:?}");
        assert!(skipped[0].contains("same agent"));
        assert!(skipped[2].contains("not installed"));
        // Skipped entries are not retried either.
        assert_eq!(st.decide(&c, "claude", 10_000_000, &have), Decision::Exhausted { first: true });
    }

    #[test]
    fn unknown_kind_is_skipped() {
        let c = fallbacks(&["nonesuch"]);
        let mut st = PaneState::default();
        assert_eq!(st.decide(&c, "claude", 0, &all), Decision::Exhausted { first: true });
    }

    #[test]
    fn model_table_has_one_flag_per_kind() {
        assert_eq!(model_flags("claude", "m").unwrap(), ["--model", "m"]);
        assert_eq!(model_flags("kimi", "m").unwrap(), ["-m", "m"]);
        assert_eq!(model_flags("codex", "m").unwrap(), ["-m", "m"]);
        assert!(model_flags("opencode", "m").is_none());
        assert!(model_flags("karya", "m").is_none());
    }

    #[test]
    fn entry_parsing() {
        assert_eq!(Entry::parse(" claude:sonnet-5-5 ").unwrap().model.as_deref(), Some("sonnet-5-5"));
        assert_eq!(Entry::parse("karya").unwrap().model, None);
        assert_eq!(Entry::parse("codex:").unwrap().model, None);
        assert!(Entry::parse("  ").is_none());
    }

    // ---- execution against a fake agent

    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<String>>,
        /// Ctrl-C presses needed before the pane is at a shell.
        needs: usize,
        pressed: Mutex<usize>,
        fail_start: bool,
        reads: Mutex<usize>,
    }
    impl Fake {
        fn note(&self, s: impl Into<String>) {
            self.calls.lock().unwrap().push(s.into());
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }
    impl Ops for Fake {
        fn on_path(&self, _: &str) -> bool {
            true
        }
        fn read_screen(&self, _: &PaneCtx) -> Result<String, String> {
            *self.reads.lock().unwrap() += 1;
            Ok("old work\nyou've hit your limit".into())
        }
        fn switch_model(&self, _: &PaneCtx, m: &str) -> Result<(), String> {
            self.note(format!("model {m}"));
            Ok(())
        }
        fn interrupt(&self, _: &PaneCtx) -> Result<(), String> {
            *self.pressed.lock().unwrap() += 1;
            self.note("ctrl-c");
            Ok(())
        }
        fn at_shell(&self, _: &PaneCtx) -> bool {
            *self.pressed.lock().unwrap() >= self.needs
        }
        fn start_agent(&self, _: &PaneCtx, k: &str, a: &[String]) -> Result<(), String> {
            if self.fail_start {
                return Err("no start".into());
            }
            self.note(format!("start {k} {}", a.join(" ")));
            Ok(())
        }
        fn queue(&self, _: &PaneCtx, t: &str) -> Result<(), String> {
            self.note(format!("queue {}", t.chars().take(24).collect::<String>()));
            Ok(())
        }
        fn queued_for(&self, _: &PaneCtx) -> Vec<String> {
            vec!["please review".into()]
        }
        fn git_summary(&self, _: &str) -> String {
            " M src/a.rs".into()
        }
        fn write_handoff(&self, _: &PaneCtx, text: &str) -> Result<PathBuf, String> {
            assert!(text.contains("hit your limit") && text.contains("please review"));
            assert!(text.contains("src/a.rs") && text.contains("/work") && text.contains("feat"));
            self.note("handoff");
            Ok(PathBuf::from("/state/handoff.md"))
        }
        fn log(&self, _: &PaneCtx, _: &str) {}
        fn sleep(&self, _: Duration) {}
    }

    fn ctx() -> PaneCtx {
        PaneCtx {
            session: "s".into(),
            pane: "p1".into(),
            name: "worker".into(),
            kind: "claude".into(),
            cwd: Some("/work".into()),
            branch: Some("feat".into()),
        }
    }

    #[test]
    fn same_kind_restarts_with_the_model_then_says_continue() {
        let f = Fake::default();
        let e = Entry::parse("claude:sonnet-5-5").unwrap();
        execute(&f, &ctx(), &e, "hit your limit").unwrap();
        assert_eq!(f.calls(), ["model sonnet-5-5", "queue continue"]);
    }

    #[test]
    fn different_kind_hands_off_exits_then_starts_in_the_pane() {
        let f = Fake { needs: 3, ..Default::default() };
        let e = Entry::parse("devin:opus").unwrap();
        execute(&f, &ctx(), &e, "hit your limit").unwrap();
        assert_eq!(
            f.calls(),
            ["handoff", "ctrl-c", "ctrl-c", "ctrl-c", "start devin --model opus", "queue The previous agent (clau"]
        );
    }

    #[test]
    fn a_stuck_agent_fails_clearly_and_nothing_is_started() {
        let f = Fake { needs: 100, ..Default::default() };
        let e = Entry::parse("codex").unwrap();
        let err = execute(&f, &ctx(), &e, "x").unwrap_err();
        assert!(err.contains("did not exit") && err.contains("nothing was started"), "{err}");
        let calls = f.calls();
        assert_eq!(calls.iter().filter(|c| *c == "ctrl-c").count(), EXIT_ROUNDS);
        assert!(!calls.iter().any(|c| c.starts_with("start") || c.starts_with("queue")));
    }

    #[test]
    fn a_failed_start_queues_nothing() {
        let f = Fake { fail_start: true, ..Default::default() };
        let e = Entry::parse("codex").unwrap();
        assert!(execute(&f, &ctx(), &e, "x").is_err());
        assert!(!f.calls().iter().any(|c| c.starts_with("queue")));
    }

    #[test]
    fn handoff_without_queue_or_git_still_reads_well() {
        let c = PaneCtx { cwd: None, branch: None, ..ctx() };
        let t = handoff_text(&c, "a\nb", "", &[], "quota", &Entry::parse("codex").unwrap());
        assert!(t.contains("(unknown)") && t.contains("(none)") && t.contains("`quota`"));
    }

    #[test]
    fn the_screen_is_read_only_when_an_agent_enters_a_stopped_state() {
        let list = |status: &str| {
            let v = serde_json::json!({"agents": [{"pane_id": "p1", "agent": "claude", "name": "w", "agent_status": status}]});
            crate::agent_index::agents_from_list("s", "m", &v)
        };
        let fake = Arc::new(Fake::default());
        let ops: Arc<dyn Ops> = fake.clone();
        let mut w = Watcher::default();
        let c = cfg(); // no fallbacks: a limit is seen and logged, nothing runs
        let reads = || *fake.reads.lock().unwrap();
        w.observe(&c, &ops, 0, &list("idle"));
        assert_eq!(reads(), 0, "first sight of a pane is not a transition");
        w.observe(&c, &ops, 1, &list("working"));
        assert_eq!(reads(), 0, "working is not a stop");
        w.observe(&c, &ops, 2, &list("idle"));
        assert_eq!(reads(), 1, "working to idle reads the screen");
        w.observe(&c, &ops, 3, &list("idle"));
        w.observe(&c, &ops, 4, &list("idle"));
        assert_eq!(reads(), 1, "staying idle never polls the screen");
        w.observe(&c, &ops, 5, &list("blocked"));
        assert_eq!(reads(), 2, "idle to blocked is a transition too");
    }
}
