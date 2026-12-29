use std::time::{Duration, Instant};

use crate::api::schema::{
    AgentPromptParams, AgentReadParams, AgentRenameParams, AgentSendKeysParams, AgentStartParams,
    AgentTarget, AgentWaitParams, EmptyParams, ErrorBody, ErrorResponse, Method,
    PaneProcessInfoParams, PaneTarget, Request,
};

const AGENT_START_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// How often a started agent is asked whether it is ready.
const NAMED_AGENT_POLL_INTERVAL: Duration = Duration::from_millis(25);
/// How often a new pane's shell is asked whether it is at its prompt.
const NEW_PANE_SHELL_POLL_INTERVAL: Duration = Duration::from_millis(20);
const PANE_SHELL_READINESS_RETRY_TIMEOUT: Duration = Duration::from_secs(2);
/// How long `start_in_pane` waits for a new pane's shell to finish starting up.
const NEW_PANE_SHELL_IDLE_TIMEOUT: Duration = Duration::from_secs(20);
/// Consecutive idle samples (AGENT_START_POLL_INTERVAL apart, so about a second) needed
/// before a shell that never reports being at its prompt counts as settled: a new shell
/// is briefly alone before its rc files start spawning helpers, so a short window passes
/// too early. Shells without a line editor (dash) rely on this.
const NEW_PANE_SHELL_IDLE_SAMPLES: u32 = 10;

pub(crate) mod bindings;
#[cfg(test)]
mod bindings_tests;
mod lifecycle;
pub(crate) mod limit_ops;
mod models;
mod restart;

pub(crate) fn command() -> clap::Command {
    bindings::command()
}

pub(super) fn run_agent_command(args: &[String]) -> std::io::Result<i32> {
    use super::projection::ParseError;
    use bindings::Operation;

    // `explain` and `wait` historically treat a bare `help` operand after the target as help.
    let help_args;
    let args = match args.first().map(String::as_str) {
        Some(leaf @ ("explain" | "wait")) => {
            let operands = super::projection::operands(&command(), args);
            let skip = usize::from(leaf == "wait");
            if operands.iter().skip(skip).any(|operand| *operand == "help") {
                help_args = [leaf.to_owned(), "--help".to_owned()];
                &help_args[..]
            } else {
                args
            }
        }
        _ => args,
    };
    let operation = match super::projection::parse(
        command().bin_name("klark agent"),
        args,
        bindings::from_matches,
    ) {
        Ok(operation) => operation,
        Err(ParseError::Clap(error)) => return super::print_clap_error(&error),
        Err(ParseError::Usage(message)) => {
            eprintln!("{message}");
            return Ok(2);
        }
        Err(ParseError::Io(error)) => return Err(error),
    };
    match operation {
        Operation::List(opts) => agent_list(opts),
        Operation::Find(opts) => crate::agent_find::run(&opts.query, opts.json, opts.local),
        Operation::Get(params) => agent_get(params),
        Operation::Focus(params) => agent_focus(params),
        Operation::Read(params) => agent_read(params),
        Operation::SendKeys(params) => agent_send_keys(params),
        Operation::Rename(params) => agent_rename(params),
        Operation::Wait(params) => agent_wait(params),
        Operation::Prompt(params) => agent_prompt(params),
        Operation::Start(params) => agent_start(params),
        Operation::Attach(params) => agent_attach(params),
        Operation::Explain(params) => agent_explain(params),
        Operation::Restart(params) => restart::run(params),
        Operation::Resume(target) => lifecycle::run_resume(&target),
        Operation::Pin(target, pin) => lifecycle::run_pin(&target, pin),
        Operation::Close(cmd) => lifecycle::run_close(cmd),
        Operation::Models(params) => models::run_models(params),
        Operation::Model(params) => models::run_model(params),
    }
}

fn agent_explain(params: bindings::Explain) -> std::io::Result<i32> {
    let bindings::Explain {
        file,
        agent,
        json,
        verbose,
        target,
    } = params;

    let explain = if let Some(path) = file {
        if target.is_some() {
            eprintln!("usage: klark agent explain --file PATH --agent LABEL [--json]");
            return Ok(2);
        }
        let Some(agent_label) = agent else {
            eprintln!("klark agent explain --file requires --agent LABEL");
            return Ok(2);
        };
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) => {
                let response = ErrorResponse {
                    id: "cli:agent:explain".into(),
                    error: ErrorBody {
                        code: "agent_explain_file_read_failed".into(),
                        message: format!("failed to read agent explain file {path}: {err}"),
                        unsent_draft: None,
                    },
                };
                let response = serde_json::to_string(&response).map_err(std::io::Error::other)?;
                eprintln!("{response}");
                return Ok(1);
            }
        };
        crate::detect::manifest::explain_to_json_value(&crate::detect::manifest::explain_for_label(
            &agent_label,
            &content,
        ))
    } else {
        let Some(target) = target else {
            eprintln!("usage: klark agent explain <target> [--json]");
            eprintln!("usage: klark agent explain --file PATH --agent LABEL [--json]");
            return Ok(2);
        };
        if agent.is_some() {
            eprintln!("--agent is only valid with --file");
            return Ok(2);
        }

        let response = super::send_request(&Request {
            id: "cli:agent:explain".into(),
            method: Method::AgentExplain(AgentTarget {
                target: target.to_owned(),
            }),
        })?;
        if response.get("error").is_some() {
            eprintln!("{}", serde_json::to_string(&response).unwrap());
            return Ok(1);
        }
        response["result"]["explain"].clone()
    };

    if json {
        println!("{explain}");
    } else {
        print_agent_explain_text(&explain, verbose);
    }
    Ok(0)
}

fn print_agent_explain_text(explain: &serde_json::Value, verbose: bool) {
    println!("agent: {}", explain["agent"].as_str().unwrap_or("unknown"));
    println!("state: {}", explain["state"].as_str().unwrap_or("unknown"));
    println!(
        "manifest: {} {}",
        explain["manifest_source"].as_str().unwrap_or("none"),
        explain["manifest_version"].as_str().unwrap_or("unknown")
    );
    if let Some(rule) = explain["matched_rule"].as_object() {
        let rule_id = rule
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("-");
        println!(
            "rule: {} (region={} priority={})",
            rule_id,
            rule.get("region")
                .and_then(|value| value.as_str())
                .unwrap_or("-"),
            rule.get("priority")
                .and_then(|value| value.as_i64())
                .unwrap_or(0),
        );
        if let Some(preview) = matched_rule_region_preview(explain, rule_id) {
            println!("evidence: {preview:?}");
        }
    } else {
        println!("rule: none");
    }
    if let Some(reason) = explain["fallback_reason"].as_str() {
        println!("fallback_reason: {reason}");
    }
    if let Some(reason) = explain["screen_detection_skip_reason"].as_str() {
        println!("screen_detection_skip_reason: {reason}");
    }
    if let Some(reason) = explain["skipped_update_reason"].as_str() {
        println!("skipped_update_reason: {reason}");
    }
    if let Some(warning) = explain["warning"].as_str() {
        println!("warning: {warning}");
    }

    if !verbose {
        return;
    }

    println!(
        "visible: idle={} blocker={} working={}",
        explain["visible_idle"].as_bool().unwrap_or(false),
        explain["visible_blocker"].as_bool().unwrap_or(false),
        explain["visible_working"].as_bool().unwrap_or(false)
    );
    println!(
        "cached_remote_version: {}",
        explain["cached_remote_version"].as_str().unwrap_or("none")
    );
    println!(
        "local_override_shadowing_remote: {}",
        explain["local_override_shadowing_remote"]
            .as_bool()
            .unwrap_or(false)
    );
    if let Some(status) = explain["remote_update_status"].as_str() {
        println!("remote_update_status: {status}");
    }
    if let Some(error) = explain["remote_update_error"].as_str() {
        println!("remote_update_error: {error}");
    }
    if let Some(evaluated_rules) = explain["evaluated_rules"]
        .as_array()
        .filter(|rules| !rules.is_empty())
    {
        println!("evaluated_rules:");
        for rule in evaluated_rules {
            println!(
                "  {} {} priority={} region={} state={}",
                if rule["matched"].as_bool().unwrap_or(false) {
                    "✓"
                } else {
                    "✗"
                },
                rule["id"].as_str().unwrap_or("-"),
                rule["priority"].as_i64().unwrap_or(0),
                rule["region"].as_str().unwrap_or("-"),
                rule["state"].as_str().unwrap_or("unknown")
            );
            let evidence = &rule["evidence"];
            println!(
                "    matchers: contains={:?} regex={:?} line_regex={:?} all={} any={} not={}",
                evidence["contains"],
                evidence["regex"],
                evidence["line_regex"],
                evidence["all_count"].as_u64().unwrap_or(0),
                evidence["any_count"].as_u64().unwrap_or(0),
                evidence["not_count"].as_u64().unwrap_or(0)
            );
            println!(
                "    region: bytes={} preview={:?}",
                evidence["region_bytes"].as_u64().unwrap_or(0),
                evidence["region_preview"].as_str().unwrap_or("")
            );
        }
    }
}

fn matched_rule_region_preview<'a>(
    explain: &'a serde_json::Value,
    rule_id: &str,
) -> Option<&'a str> {
    explain["evaluated_rules"]
        .as_array()?
        .iter()
        .find(|rule| rule["id"].as_str() == Some(rule_id))?["evidence"]["region_preview"]
        .as_str()
        .filter(|preview| !preview.is_empty())
}

/// Starts `kind` as agent `name` in `pane_id` (used by `worktree create`).
///
/// The pane is brand new, so its shell may still be running its rc files, which can put
/// other process groups (a `bash` helper, `git`) in the foreground for a moment. Wait
/// for the shell to be idle at its prompt first, or the start fails with `agent_pane_busy`.
pub(super) fn start_in_pane(name: String, kind: String, pane_id: String) -> std::io::Result<i32> {
    wait_for_idle_shell(&pane_id, NEW_PANE_SHELL_IDLE_TIMEOUT)?;
    agent_start_with(
        AgentStartParams {
            name,
            kind,
            pane_id,
            args: Vec::new(),
            timeout_ms: Some(60_000),
        },
        true,
    )
}

fn agent_start(params: AgentStartParams) -> std::io::Result<i32> {
    agent_start_with(params, false)
}

/// `startup_prompt_ok`: an agent that started but stopped at a startup prompt (a new
/// folder's trust question) is reported on stderr and counts as success. Klark never
/// answers that prompt itself.
fn agent_start_with(params: AgentStartParams, startup_prompt_ok: bool) -> std::io::Result<i32> {
    let AgentStartParams {
        name,
        kind,
        pane_id,
        args: agent_args,
        timeout_ms,
    } = params;
    let Some(expected_kind) = crate::detect::parse_agent_label(&kind) else {
        eprintln!("unsupported interactive agent kind: {kind}");
        return Ok(2);
    };
    let expected_kind = crate::detect::agent_label(expected_kind).to_string();
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(30_000));
    let retryable_timeout = timeout > crate::app::AGENT_START_SETTLE_DELAY
        && timeout <= crate::app::MAX_AGENT_START_TIMEOUT;
    let pinned_terminal_id = pane_terminal_id(&pane_id)?;
    let mut retry_deadline = None;
    let mut previous_busy_response = None;
    let mut response = loop {
        if let Some(previous_busy_response) = previous_busy_response.as_ref() {
            let retry_expired = retry_deadline.is_some_and(|deadline| Instant::now() >= deadline);
            if retry_expired
                || pane_terminal_id(&pane_id)? != pinned_terminal_id
                || !pane_shell_is_initializing(&pane_id)?
            {
                return super::print_response(previous_busy_response);
            }
        }

        let response = super::send_request(&Request {
            id: "cli:agent:start".into(),
            method: Method::AgentStart(AgentStartParams {
                name: name.clone(),
                kind: kind.clone(),
                pane_id: pane_id.clone(),
                args: agent_args.clone(),
                timeout_ms,
            }),
        })?;
        if response.get("error").is_none() {
            break response;
        }
        if response["error"]["code"].as_str() != Some("agent_pane_busy")
            || !retryable_timeout
            || pinned_terminal_id.is_none()
            || pane_terminal_id(&pane_id)? != pinned_terminal_id
            || !pane_shell_is_initializing(&pane_id)?
        {
            return super::print_response(&response);
        }

        let deadline = *retry_deadline
            .get_or_insert_with(|| Instant::now() + PANE_SHELL_READINESS_RETRY_TIMEOUT);
        previous_busy_response = Some(response);
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            if let Some(previous_busy_response) = previous_busy_response.as_ref() {
                return super::print_response(previous_busy_response);
            }
        }
        std::thread::sleep(AGENT_START_POLL_INTERVAL.min(remaining));
    };

    let Some(expected_terminal_id) = response["result"]["agent"]["terminal_id"].as_str() else {
        return super::print_response(&cli_agent_error(
            "cli:agent:start",
            "agent_start_failed",
            "agent start response did not include terminal_id",
        ));
    };
    if pinned_terminal_id
        .as_deref()
        .is_some_and(|pinned| pinned != expected_terminal_id)
    {
        return super::print_response(&agent_name_lost_error("cli:agent:start", &name));
    }
    let waited = wait_for_named_agent(
        &name,
        &pane_id,
        timeout,
        &expected_kind,
        expected_terminal_id,
    );
    match waited {
        Ok(Ok(agent)) => {
            response["result"]["agent"] = agent;
            super::print_response(&response)
        }
        Ok(Err(error))
            if startup_prompt_ok && error["error"]["code"].as_str() == Some("agent_not_ready") =>
        {
            eprintln!(
                "agent {name} started in pane {pane_id} and is waiting on a startup prompt \
                 (usually whether to trust the new folder); answer it there: klark agent focus {name}"
            );
            Ok(0)
        }
        Ok(Err(error)) => super::print_response(&error),
        Err(err) => {
            print_agent_transport_error(err, "cli:agent:start", "agent_start_transport_failed")
        }
    }
}

fn agent_list(opts: bindings::ListOpts) -> std::io::Result<i32> {
    crate::agent_lifecycle::load_keep_closed_from_config();
    if let Some(text) = &opts.idle_for {
        if let Err(message) = crate::agent_lifecycle::parse_duration(text) {
            eprintln!("--idle-for: {message}");
            return Ok(2);
        }
    }
    if opts.all_sessions {
        if super::target::is_remote() {
            eprintln!("--all-sessions lists the sessions of this machine; it cannot be combined with --machine");
            return Ok(2);
        }
        return agent_list_all_sessions(&opts);
    }
    let mut response = super::send_request(&Request {
        id: "cli:agent:list".into(),
        method: Method::AgentList(EmptyParams::default()),
    })?;
    if !super::target::is_remote() {
        if let Some(session) = current_session_name() {
            let machine = crate::msg_cmd::my_machine();
            if let Some(agents) = response["result"]["agents"].as_array_mut() {
                for agent in agents {
                    annotate_agent(agent, &machine, &session);
                }
            }
        }
    }
    print_agent_list(&response, &opts)
}

/// Closed rows are added by `--closed`, `--status closed` and `-a`.
fn wants_closed(opts: &bindings::ListOpts) -> bool {
    opts.closed || opts.all_sessions || opts.status.as_deref() == Some("closed")
}

/// Prints the list as JSON, or as a table on a terminal.
fn print_agent_list(response: &serde_json::Value, opts: &bindings::ListOpts) -> std::io::Result<i32> {
    use std::io::IsTerminal;
    let mut response = response.clone();
    if response.get("error").is_none() && wants_closed(opts) {
        let only_closed = opts.closed || opts.status.as_deref() == Some("closed");
        let now = crate::agent_lifecycle::now_secs();
        let session = current_session_name();
        let mut agents: Vec<serde_json::Value> = if only_closed {
            Vec::new()
        } else {
            response["result"]["agents"].as_array().cloned().unwrap_or_default()
        };
        agents.extend(
            crate::agent_lifecycle::read_closed(&crate::agent_lifecycle::closed_log_path(), now)
                .iter()
                .filter(|r| opts.all_sessions || session.as_deref() == Some(r.session.as_str()))
                .map(|r| {
                    let mut row = crate::agent_lifecycle::closed_row(r, now);
                    if let (Some(folder), Some(object)) = (&r.folder, row.as_object_mut()) {
                        annotate_checkout(object, folder);
                    }
                    row
                }),
        );
        response["result"]["agents"] = agents.into();
    }
    let pins = crate::agent_lifecycle::load_pins(&crate::agent_lifecycle::pins_path());
    if !pins.is_empty() {
        if let Some(agents) = response["result"]["agents"].as_array_mut() {
            for agent in agents {
                let key = match (agent["session"].as_str(), agent["name"].as_str()) {
                    (Some(session), Some(name)) => crate::agent_lifecycle::pin_key(session, name),
                    _ => continue,
                };
                if pins.contains(&key) {
                    agent["pinned"] = true.into();
                }
            }
        }
    }
    if opts.status.is_some() || opts.idle_for.is_some() {
        let idle_for = opts
            .idle_for
            .as_deref()
            .and_then(|t| crate::agent_lifecycle::parse_duration(t).ok());
        if let Some(agents) = response["result"]["agents"].as_array_mut() {
            agents.retain(|a| {
                crate::agent_lifecycle::matches_filter(a, opts.status.as_deref(), idle_for)
            });
        }
    }
    if !opts.json && response.get("error").is_none() && std::io::stdout().is_terminal() {
        let agents = response["result"]["agents"].as_array().cloned().unwrap_or_default();
        print!("{}", crate::agent_lifecycle::agent_table(&agents));
        return Ok(0);
    }
    super::print_response(&response)
}

/// `klark agent list -a`: the same JSON shape as `agent list`, with the agents
/// of every running session. A session that cannot answer is reported under
/// `result.errors` (and on stderr) instead of failing the whole list.
fn agent_list_all_sessions(opts: &bindings::ListOpts) -> std::io::Result<i32> {
    let machine = crate::msg_cmd::my_machine();
    let listed = crate::agent_index::list_running();
    if listed.is_empty() {
        return super::print_response(&cli_agent_error(
            "cli:agent:list",
            "server_not_running",
            "no klark session is running on this machine (see: klark session list)",
        ));
    }
    let mut agents = Vec::new();
    let mut sessions = Vec::new();
    let mut errors = Vec::new();
    for (session, result) in listed {
        match result {
            Ok(mut result) => {
                if let Some(list) = result["agents"].as_array_mut() {
                    for mut agent in list.drain(..) {
                        annotate_agent(&mut agent, &machine, &session);
                        agents.push(agent);
                    }
                }
                sessions.push(session);
            }
            Err(error) => {
                eprintln!("klark agent list: session {session}: {error}");
                errors.push(serde_json::json!({"session": session, "error": error}));
            }
        }
    }
    let mut result = serde_json::json!({"agents": agents, "sessions": sessions});
    if !errors.is_empty() {
        result["errors"] = serde_json::Value::Array(errors);
    }
    print_agent_list(&serde_json::json!({"id": "cli:agent:list", "result": result}), opts)
}

/// Adds `session` and `address` (machine/session/name-or-pane, the form every
/// TARGET and `klark msg send` accept) to one `agent.list` entry, and where its
/// folder sits in git: `checkout` (`main` or `worktree`), `worktree` (the
/// linked worktree's folder name) and `branch`, each only when known.
pub(super) fn annotate_agent(agent: &mut serde_json::Value, machine: &str, session: &str) {
    let Some(object) = agent.as_object_mut() else {
        return;
    };
    let handle = object
        .get("name")
        .and_then(serde_json::Value::as_str)
        .or_else(|| object.get("pane_id").and_then(serde_json::Value::as_str))
        .map(str::to_owned);
    object.insert("session".into(), session.into());
    let folder = ["foreground_cwd", "cwd"].into_iter().find_map(|key| {
        object
            .get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|cwd| !cwd.is_empty())
    });
    if let Some(folder) = folder.map(str::to_owned) {
        annotate_checkout(object, &folder);
    }
    if let Some(handle) = handle {
        object.insert(
            "address".into(),
            format!("{machine}/{session}/{handle}").into(),
        );
    }
}

/// Adds where `folder` sits in git to a list entry: `checkout`, `worktree`,
/// `branch`, `repo` (the main checkout's folder name) and `repo_root` (its
/// path), each only when known. A folder that is gone (a closed agent's
/// deleted worktree) adds nothing.
pub(super) fn annotate_checkout(
    object: &mut serde_json::Map<String, serde_json::Value>,
    folder: &str,
) {
    let path = std::path::Path::new(folder);
    if !path.exists() {
        return;
    }
    let Some(checkout) = crate::agent_index::checkout(path) else {
        return;
    };
    object.insert("checkout".into(), checkout.kind.into());
    if let Some(repo) = checkout.repo_name() {
        object.insert("repo".into(), repo.into());
        object.insert(
            "repo_root".into(),
            checkout.repo_root().to_string_lossy().into_owned().into(),
        );
    }
    if let Some(worktree) = checkout.worktree {
        object.insert("worktree".into(), worktree.into());
    }
    if let Some(branch) = checkout.branch {
        object.insert("branch".into(), branch.into());
    }
}

/// The name of the session this command talks to by default, when it is a
/// named session directory (not a raw `KLARK_SOCKET_PATH` override).
pub(super) fn current_session_name() -> Option<String> {
    let name = crate::session::active_name()
        .unwrap_or_else(|| crate::session::DEFAULT_SESSION_NAME.to_owned());
    (crate::agent_index::session_socket(&name) == crate::session::active_api_socket_path())
        .then_some(name)
}

/// Sends one targeted agent request, honouring cross-session targets:
///
/// - `session/agent` or `machine/session/agent` (machine = this one) goes to
///   that session's socket;
/// - a bare pane id or name goes to the current session exactly as before;
///   only if that session answers `agent_not_found` for a *name* is it looked
///   up in the other running sessions: one match is used, several are an
///   `agent_target_ambiguous` error listing every full address.
fn send_routed(
    target: &str,
    request_id: &str,
    send: impl Fn(String) -> std::io::Result<serde_json::Value>,
) -> std::io::Result<serde_json::Value> {
    if super::target::is_remote() {
        return send(target.to_owned());
    }
    let machine = crate::msg_cmd::my_machine();
    match crate::agent_index::split_agent_target(target, &machine) {
        Err(message) => return Ok(cli_agent_error(request_id, "invalid_agent_target", message)),
        Ok(Some((session, agent))) => return send_to_session(&session, agent, request_id, &send),
        Ok(None) => {}
    }
    let mut response = send(target.to_owned())?;
    if response["error"]["code"].as_str() != Some("agent_not_found") {
        return Ok(response);
    }
    let current = current_session_name();
    let agents: Vec<crate::agent_index::LocalAgent> = crate::agent_index::list_running()
        .into_iter()
        .filter_map(|(session, result)| {
            result
                .ok()
                .map(|r| crate::agent_index::agents_from_list(&session, &machine, &r))
        })
        .flatten()
        .collect();
    match crate::agent_index::find_elsewhere(target, &agents, current.as_deref()) {
        Ok(Some(found)) => {
            let (session, agent) = (found.session.clone(), found.handle().to_owned());
            send_to_session(&session, agent, request_id, &send)
        }
        Ok(None) => {
            if let Some(message) = response["error"]["message"].as_str() {
                let place = current
                    .map(|s| format!(" in session {s}"))
                    .unwrap_or_default();
                response["error"]["message"] = format!(
                    "{message}{place}, nor in any other running session (see: klark agent list -a)"
                )
                .into();
            }
            Ok(response)
        }
        Err(message) => Ok(cli_agent_error(
            request_id,
            "agent_target_ambiguous",
            message,
        )),
    }
}

pub(super) fn send_to_session(
    session: &str,
    agent: String,
    request_id: &str,
    send: &impl Fn(String) -> std::io::Result<serde_json::Value>,
) -> std::io::Result<serde_json::Value> {
    let name = match crate::session::parse_target_name(session) {
        Ok(name) => name,
        Err(message) => return Ok(cli_agent_error(request_id, "invalid_session_name", message)),
    };
    let socket = crate::session::api_socket_path_for(name.as_deref());
    if socket == crate::session::active_api_socket_path() {
        return send(agent);
    }
    if !crate::session::session_info(name.as_deref()).running {
        return Ok(cli_agent_error(
            request_id,
            "session_not_running",
            format!("session {session} is not running (see: klark session list)"),
        ));
    }
    super::target::with_session_socket(socket, || send(agent))
}

fn agent_get(params: AgentTarget) -> std::io::Result<i32> {
    super::print_response(&send_routed(&params.target, "cli:agent:get", |target| {
        super::send_request(&Request {
            id: "cli:agent:get".into(),
            method: Method::AgentGet(AgentTarget { target }),
        })
    })?)
}

fn agent_focus(params: AgentTarget) -> std::io::Result<i32> {
    super::print_response(&send_routed(&params.target, "cli:agent:focus", |target| {
        super::send_request(&Request {
            id: "cli:agent:focus".into(),
            method: Method::AgentFocus(AgentTarget { target }),
        })
    })?)
}

fn agent_attach(params: bindings::Attach) -> std::io::Result<i32> {
    let bindings::Attach { target, takeover } = params;
    if target.contains('/') && !super::target::is_remote() {
        if let Ok(Some((session, agent))) =
            crate::agent_index::split_agent_target(&target, &crate::msg_cmd::my_machine())
        {
            eprintln!(
                "klark agent attach works within one session; run: KLARK_SESSION={session} klark agent attach {agent}"
            );
            return Ok(2);
        }
    }

    let response = resolve_agent_target(&target, "cli:agent:attach:resolve")?;
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(&response).unwrap());
        return Ok(1);
    }
    let Some(terminal_id) = response["result"]["agent"]["terminal_id"].as_str() else {
        eprintln!("agent attach failed: response did not include terminal_id");
        return Ok(1);
    };
    crate::client::run_terminal_attach(terminal_id.to_owned(), takeover)?;
    Ok(0)
}

fn agent_wait(params: AgentWaitParams) -> std::io::Result<i32> {
    let target = params.target.clone();
    let response = send_routed(&target, "cli:agent:wait", |target| {
        super::send_request(&Request {
            id: "cli:agent:wait".into(),
            method: Method::AgentWait(AgentWaitParams {
                target,
                ..params.clone()
            }),
        })
    })?;
    super::print_response(&response)
}

fn wait_for_named_agent(
    name: &str,
    fallback_pane_id: &str,
    timeout: Duration,
    expected_kind: &str,
    expected_terminal_id: &str,
) -> std::io::Result<Result<serde_json::Value, serde_json::Value>> {
    let deadline = Instant::now().checked_add(timeout);
    let mut first_poll = true;
    loop {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            // Let the server reconcile its matching startup deadline before
            // returning so the pending name is immediately reusable.
            let _ = resolve_agent_target_unchecked(name, "cli:agent:start:timeout");
            return Ok(Err(agent_wait_timeout()));
        }
        let poll_id = "cli:agent:start";
        let mut response = if first_poll {
            first_poll = false;
            resolve_agent_target(name, poll_id)?
        } else {
            resolve_agent_target_unchecked(name, poll_id)?
        };
        if response.get("error").is_some() {
            response = resolve_agent_target_unchecked(fallback_pane_id, poll_id)?;
            if response.get("error").is_some() {
                std::thread::sleep(NAMED_AGENT_POLL_INTERVAL);
                continue;
            }
        }
        let agent = &response["result"]["agent"];
        let outcome = if agent["terminal_id"].as_str() != Some(expected_terminal_id) {
            Some(Err(agent_name_lost_error("cli:agent:start", name)))
        } else if let Some(actual) = agent["agent"]
            .as_str()
            .filter(|actual| *actual != expected_kind)
        {
            Some(Err(cli_agent_error(
                "cli:agent:start",
                "agent_kind_mismatch",
                format!("expected {expected_kind}, detected {actual}"),
            )))
        } else if agent["name"].as_str() != Some(name) {
            Some(Err(agent_name_lost_error("cli:agent:start", name)))
        } else {
            match agent["agent_status"].as_str() {
                Some("blocked") => Some(Err(cli_agent_error(
                    "cli:agent:start",
                    "agent_not_ready",
                    format!("agent {name} is blocked during startup and is not ready for prompts"),
                ))),
                Some("unknown")
                    if expected_kind == "codex"
                        && agent["interactive_ready"].as_bool() == Some(true) =>
                {
                    Some(Ok(agent.clone()))
                }
                Some("working" | "unknown") => None,
                Some("idle" | "done") if agent["interactive_ready"].as_bool() == Some(true) => {
                    Some(Ok(agent.clone()))
                }
                Some("idle" | "done") if !agent["launch_pending"].as_bool().unwrap_or(false) => {
                    Some(Err(cli_agent_error(
                        "cli:agent:start",
                        "agent_start_failed",
                        "agent process exited before becoming interactive",
                    )))
                }
                _ => None,
            }
        };
        if let Some(outcome) = outcome {
            return Ok(outcome);
        }
        std::thread::sleep(NAMED_AGENT_POLL_INTERVAL);
    }
}

fn pane_terminal_id(pane_id: &str) -> std::io::Result<Option<String>> {
    let response = super::send_request(&Request {
        id: "cli:agent:start:pane".into(),
        method: Method::PaneGet(PaneTarget {
            pane_id: pane_id.to_owned(),
        }),
    })?;
    Ok(response["result"]["pane"]["terminal_id"]
        .as_str()
        .map(str::to_owned))
}

fn pane_shell_is_initializing(pane_id: &str) -> std::io::Result<bool> {
    let response = super::send_request(&Request {
        id: "cli:agent:start:process_info".into(),
        method: Method::PaneProcessInfo(PaneProcessInfoParams {
            pane_id: Some(pane_id.to_owned()),
        }),
    })?;
    Ok(process_info_shows_shell_initialization(
        &response["result"]["process_info"],
    ))
}

/// Polls the pane until its shell is alone in the foreground for a few samples in a row,
/// or `timeout` passes. Returns whether it settled; on timeout the caller tries anyway.
fn wait_for_idle_shell(pane_id: &str, timeout: Duration) -> std::io::Result<bool> {
    let deadline = Instant::now() + timeout;
    let mut readiness = ShellReadiness::default();
    loop {
        let response = super::send_request(&Request {
            id: "cli:agent:start:idle_shell".into(),
            method: Method::PaneProcessInfo(PaneProcessInfoParams {
                pane_id: Some(pane_id.to_owned()),
            }),
        })?;
        let now = Instant::now();
        if readiness.observe(&response["result"]["process_info"], now) {
            return Ok(true);
        }
        if now >= deadline {
            return Ok(false);
        }
        std::thread::sleep(NEW_PANE_SHELL_POLL_INTERVAL);
    }
}

/// Decides from successive `pane.process_info` results whether a new shell is ready.
#[derive(Default)]
struct ShellReadiness {
    idle_samples: u32,
    last_sample: Option<Instant>,
}

impl ShellReadiness {
    fn observe(&mut self, process_info: &serde_json::Value, now: Instant) -> bool {
        if !process_info_shows_idle_shell(process_info) {
            *self = Self::default();
            return false;
        }
        if process_info["shell_at_prompt"].as_bool() == Some(true) {
            return true;
        }
        if self
            .last_sample
            .is_none_or(|last| now.duration_since(last) >= AGENT_START_POLL_INTERVAL)
        {
            self.idle_samples += 1;
            self.last_sample = Some(now);
        }
        self.idle_samples >= NEW_PANE_SHELL_IDLE_SAMPLES
    }
}

/// The shell owns the foreground process group and is the only process in it.
#[cfg(unix)]
fn process_info_shows_idle_shell(process_info: &serde_json::Value) -> bool {
    let Some(shell_pid) = process_info["shell_pid"].as_u64() else {
        return false;
    };
    process_info["foreground_process_group_id"].as_u64() == Some(shell_pid)
        && process_info["foreground_processes"]
            .as_array()
            .is_some_and(|processes| {
                !processes.is_empty()
                    && processes
                        .iter()
                        .all(|process| process["pid"].as_u64() == Some(shell_pid))
            })
}

#[cfg(not(unix))]
fn process_info_shows_idle_shell(_process_info: &serde_json::Value) -> bool {
    true
}

#[cfg(unix)]
fn process_info_shows_shell_initialization(process_info: &serde_json::Value) -> bool {
    let Some(shell_pid) = process_info["shell_pid"].as_u64() else {
        return false;
    };
    if process_info["foreground_process_group_id"].as_u64() != Some(shell_pid) {
        return false;
    }
    process_info["foreground_processes"]
        .as_array()
        .is_some_and(|processes| {
            processes.iter().any(|process| {
                process["pid"].as_u64() == Some(shell_pid)
                    && (process["name"]
                        .as_str()
                        .is_some_and(crate::platform::is_pane_shell_process_name)
                        || process["argv"]
                            .as_array()
                            .and_then(|argv| argv.first())
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(crate::platform::is_pane_shell_process_name))
            })
        })
}

// Windows exposes no foreground process group, so shell initialization is not
// observable and a busy `agent.start` is not retried there.
#[cfg(not(unix))]
fn process_info_shows_shell_initialization(_process_info: &serde_json::Value) -> bool {
    false
}

fn agent_name_lost_error(request_id: &str, expected_name: &str) -> serde_json::Value {
    cli_agent_error(
        request_id,
        "agent_name_not_found",
        format!("named agent {expected_name} no longer owns the target terminal"),
    )
}

fn print_agent_transport_error(
    err: std::io::Error,
    request_id: &str,
    code: &str,
) -> std::io::Result<i32> {
    if super::protocol_mismatch_was_reported(&err) {
        return Ok(1);
    }
    // A dead-server marker reaches here from `send_request` in the agent
    // startup path; surface its deferred response exactly once instead of
    // printing a second, generic transport-error line.
    if let Some(response) = super::server_not_running_reported_response(&err) {
        let value = serde_json::to_value(response).map_err(std::io::Error::other)?;
        return super::print_response(&value);
    }
    super::print_response(&cli_agent_error(request_id, code, err.to_string()))
}

fn agent_wait_timeout() -> serde_json::Value {
    cli_agent_error(
        "cli:agent:start",
        "timeout",
        "timed out waiting for agent startup",
    )
}

pub(super) fn cli_agent_error(id: &str, code: &str, message: impl Into<String>) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "error": { "code": code, "message": message.into() }
    })
}

fn resolve_agent_target(target: &str, request_id: &str) -> std::io::Result<serde_json::Value> {
    super::send_request(&agent_get_request(target, request_id))
}

fn resolve_agent_target_unchecked(
    target: &str,
    request_id: &str,
) -> std::io::Result<serde_json::Value> {
    super::send_request_unchecked(&agent_get_request(target, request_id))
}

fn agent_get_request(target: &str, request_id: &str) -> Request {
    Request {
        id: request_id.into(),
        method: Method::AgentGet(AgentTarget {
            target: target.to_owned(),
        }),
    }
}

fn agent_rename(params: AgentRenameParams) -> std::io::Result<i32> {
    let target = params.target.clone();
    let response = send_routed(&target, "cli:agent:rename", |target| {
        super::send_request(&Request {
            id: "cli:agent:rename".into(),
            method: Method::AgentRename(AgentRenameParams {
                target,
                ..params.clone()
            }),
        })
    })?;
    super::print_response(&response)
}

fn agent_prompt(params: AgentPromptParams) -> std::io::Result<i32> {
    let target = params.target.clone();
    let response = send_routed(&target, "cli:agent:prompt", |target| {
        super::send_request(&Request {
            id: "cli:agent:prompt".into(),
            method: Method::AgentPrompt(AgentPromptParams {
                target,
                ..params.clone()
            }),
        })
    })?;
    super::print_response(&response)
}

fn agent_send_keys(params: AgentSendKeysParams) -> std::io::Result<i32> {
    let target = params.target.clone();
    let response = send_routed(&target, "cli:agent:send-keys", |target| {
        super::send_request(&Request {
            id: "cli:agent:send-keys".into(),
            method: Method::AgentSendKeys(AgentSendKeysParams {
                target,
                ..params.clone()
            }),
        })
    })?;
    super::print_response(&response)
}

fn agent_read(params: AgentReadParams) -> std::io::Result<i32> {
    let target = params.target.clone();
    let response = send_routed(&target, "cli:agent:read", |target| {
        super::send_request(&Request {
            id: "cli:agent:read".into(),
            method: Method::AgentRead(AgentReadParams {
                target,
                ..params.clone()
            }),
        })
    })?;
    super::print_read_response(&response)
}

#[cfg(test)]
mod tests {
    use super::annotate_agent;

    #[cfg(unix)]
    #[test]
    fn idle_shell_means_the_shell_alone_owns_the_foreground() {
        use super::process_info_shows_idle_shell;
        let info = |fg: u64, pids: &[u64]| {
            serde_json::json!({
                "shell_pid": 10,
                "foreground_process_group_id": fg,
                "foreground_processes": pids.iter().map(|p| serde_json::json!({"pid": p, "name": "zsh"})).collect::<Vec<_>>(),
            })
        };
        assert!(process_info_shows_idle_shell(&info(10, &[10])));
        // rc files running a helper in its own process group (seen with zsh startup)
        assert!(!process_info_shows_idle_shell(&info(20, &[20, 21])));
        // rc subshells in the shell's own group
        assert!(!process_info_shows_idle_shell(&info(10, &[30, 10])));
        assert!(!process_info_shows_idle_shell(&info(10, &[])));
        assert!(!process_info_shows_idle_shell(&serde_json::json!({})));
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_at_its_prompt_is_ready_at_once() {
        let info = serde_json::json!({
            "shell_pid": 10,
            "foreground_process_group_id": 10,
            "foreground_processes": [{"pid": 10, "name": "zsh"}],
            "shell_at_prompt": true,
        });
        assert!(super::ShellReadiness::default().observe(&info, std::time::Instant::now()));
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_without_a_line_editor_needs_spaced_idle_samples() {
        use std::time::{Duration, Instant};
        // dash never leaves canonical mode; an older server sends no field at all.
        for at_prompt in [serde_json::json!(false), serde_json::Value::Null] {
            let info = serde_json::json!({
                "shell_pid": 10,
                "foreground_process_group_id": 10,
                "foreground_processes": [{"pid": 10, "name": "dash"}],
                "shell_at_prompt": at_prompt,
            });
            let start = Instant::now();
            let mut readiness = super::ShellReadiness::default();
            // Polls every 20 ms: the tenth sample 100 ms apart lands at 900 ms.
            let ready_at = (0..100)
                .map(|poll| Duration::from_millis(poll * 20))
                .find(|at| readiness.observe(&info, start + *at));
            assert_eq!(ready_at, Some(Duration::from_millis(900)));

            // A busy poll starts the count again.
            assert!(!readiness.observe(&serde_json::json!({}), start));
            assert!(!readiness.observe(&info, start + Duration::from_secs(2)));
        }
    }

    #[test]
    fn agent_list_entries_gain_address_and_checkout_fields_only() {
        let base = std::env::temp_dir().join(format!("klark-annotate-{}", std::process::id()));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        let mut agent = serde_json::json!({
            "name": "repo", "pane_id": "w1:p1", "agent": "claude",
            "cwd": repo.join("src").display().to_string(),
            "terminal_title_stripped": "Review"
        });
        let before = agent.as_object().unwrap().clone();
        annotate_agent(&mut agent, "m1", "work");
        assert_eq!(agent["address"], "m1/work/repo");
        assert_eq!(agent["session"], "work");
        assert_eq!(agent["checkout"], "main");
        assert_eq!(agent["branch"], "main");
        assert_eq!(agent["repo"], "repo");
        assert_eq!(
            std::path::Path::new(agent["repo_root"].as_str().unwrap())
                .file_name()
                .unwrap(),
            "repo"
        );
        assert!(agent.get("worktree").is_none());
        for (key, value) in before {
            assert_eq!(agent[&key], value, "{key} is kept as it was");
        }

        let mut unnamed = serde_json::json!({"pane_id": "w1:p2", "cwd": "/"});
        annotate_agent(&mut unnamed, "m1", "work");
        assert_eq!(
            unnamed["address"], "m1/work/w1:p2",
            "pane ids still address"
        );
        assert!(unnamed.get("checkout").is_none());
        assert!(unnamed.get("repo").is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn closed_rows_gain_repo_for_a_worktree_and_tolerate_a_deleted_folder() {
        let base = std::env::temp_dir().join(format!("klark-closed-{}", std::process::id()));
        let main = base.join("ctx-optimize");
        let wt = base.join("code-apply");
        std::fs::create_dir_all(main.join(".git/worktrees/code-apply")).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            main.join(".git/worktrees/code-apply/HEAD"),
            "ref: refs/heads/feat/apply\n",
        )
        .unwrap();
        std::fs::write(
            wt.join(".git"),
            format!(
                "gitdir: {}\n",
                main.join(".git/worktrees/code-apply").display()
            ),
        )
        .unwrap();

        let mut row = serde_json::json!({"name": "apply", "agent_status": "closed"});
        super::annotate_checkout(row.as_object_mut().unwrap(), &wt.display().to_string());
        assert_eq!(row["repo"], "ctx-optimize");
        assert_eq!(row["worktree"], "code-apply");
        assert_eq!(row["branch"], "feat/apply");
        assert_eq!(row["checkout"], "worktree");

        // A folder that no longer exists adds nothing (and does not borrow a parent's repo).
        let mut gone = serde_json::json!({"name": "secfix"});
        super::annotate_checkout(
            gone.as_object_mut().unwrap(),
            &base.join("deleted").display().to_string(),
        );
        assert_eq!(gone, serde_json::json!({"name": "secfix"}));
        let _ = std::fs::remove_dir_all(&base);
    }
}
