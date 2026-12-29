//! Starting an agent with a task: `--prompt`/`--prompt-file`, and the checkout
//! start of `worktree create`, which is safe to run again.

use std::io::Read;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::api::schema::{
    AgentCheckoutStart, AgentStartParams, AgentTaskStatus, Method, Request, TabCreateParams,
};

/// How often a started agent is asked whether it is ready.
const POLL_INTERVAL: Duration = Duration::from_millis(25);
/// How long a new pane's shell has to come up, and a started agent to be ready.
const START_TIMEOUT: Duration = Duration::from_secs(60);
const SHELL_TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) fn task_args() -> [clap::Arg; 2] {
    [
        clap::Arg::new("prompt")
            .long("prompt")
            .value_name("TEXT")
            .allow_hyphen_values(true)
            .conflicts_with("prompt_file")
            .help("A task for the agent, submitted once when it is ready"),
        clap::Arg::new("prompt_file")
            .long("prompt-file")
            .value_name("PATH|-")
            .allow_hyphen_values(true)
            .help("Read the task from a file, or from standard input with -"),
    ]
}

pub(crate) struct Task {
    pub(crate) text: String,
    /// The file it was read from, to repeat in a command.
    file: Option<String>,
}

/// Reads and checks the task before anything is created.
pub(crate) fn read_task(prompt: Option<&str>, file: Option<&str>) -> Result<Option<Task>, String> {
    let limit = crate::pane::MAX_HELD_BYTES;
    let (mut text, file) = match (prompt, file) {
        (Some(_), Some(_)) => return Err("use one of --prompt and --prompt-file".into()),
        (None, None) => return Ok(None),
        (Some(prompt), None) => (prompt.to_owned(), None),
        (None, Some(path)) => {
            let mut bytes = Vec::new();
            let read = if path == "-" {
                std::io::stdin()
                    .lock()
                    .take(limit as u64 + 1)
                    .read_to_end(&mut bytes)
            } else {
                std::fs::File::open(crate::worktree::expand_tilde_path(path))
                    .and_then(|file| file.take(limit as u64 + 1).read_to_end(&mut bytes))
            };
            read.map_err(|err| format!("cannot read the prompt file {path}: {err}"))?;
            if bytes.len() > limit {
                return Err(format!("the prompt is larger than {limit} bytes"));
            }
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("the prompt file {path} is not UTF-8"))?;
            (text, (path != "-").then(|| path.to_owned()))
        }
    };
    // Submitting adds the Enter.
    text.truncate(text.trim_end_matches(['\r', '\n']).len());
    if text.trim().is_empty() {
        return Err("the prompt is empty".into());
    }
    if text.len() > limit {
        return Err(format!("the prompt is larger than {limit} bytes"));
    }
    Ok(Some(Task { text, file }))
}

/// An older server would drop the task without a word.
pub(crate) fn require_task_support(request_id: &str) -> std::io::Result<Result<(), String>> {
    let capabilities = crate::cli::server_capabilities(request_id)?;
    Ok(if capabilities.is_some_and(|c| c.checkout_tasks) {
        Ok(())
    } else {
        Err(format!(
            "this server is too old for --prompt and --if-exists open. {}",
            crate::cli::target::restart_guidance()
        ))
    })
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The command that sends the task by hand.
fn send_command(agent: &str, task: &Task) -> String {
    let text = match &task.file {
        Some(file) => format!("\"$(cat {})\"", quoted(file)),
        None => quoted(&task.text),
    };
    match crate::cli::target::machine_label() {
        Some(machine) => format!(
            "klark --machine {} agent prompt {agent} {text}",
            quoted(&machine)
        ),
        None => format!("klark msg send {agent} {text}"),
    }
}

/// How waiting for a started agent ended.
pub(super) enum Waited {
    Ready(Value),
    /// At a startup prompt, or still not ready with the task held.
    Held(Value),
    Failed(Value),
    Error(Value),
}

/// Waits until the agent in `pane_id` is ready and, with `task`, until the held
/// task has been submitted or cannot be.
pub(super) fn wait_for_start(
    pane_id: &str,
    terminal_id: &str,
    task: bool,
    timeout: Duration,
) -> std::io::Result<Waited> {
    let deadline = Instant::now() + timeout;
    let mut last = Value::Null;
    loop {
        let response = super::resolve_agent_target_unchecked(pane_id, "cli:agent:start")?;
        let agent = &response["result"]["agent"];
        if response.get("error").is_some() || agent["terminal_id"].as_str() != Some(terminal_id) {
            return Ok(Waited::Error(super::cli_agent_error(
                "cli:agent:start",
                "agent_start_failed",
                "the agent exited before it was ready; the task was not sent",
            )));
        }
        last.clone_from(agent);
        let status = agent["agent_status"].as_str();
        let launching = agent["launch_pending"].as_bool().unwrap_or(false);
        let ready = agent["interactive_ready"].as_bool().unwrap_or(false);
        match agent["startup_task"].as_str() {
            Some("sent") if task => return Ok(Waited::Ready(last)),
            Some("failed") if task => return Ok(Waited::Failed(last)),
            _ => {}
        }
        // While klark is answering a folder trust prompt there is nothing to report.
        let answering = agent["trust_pending"].as_bool().unwrap_or(false);
        if status == Some("blocked") && !answering && (launching || task) {
            return Ok(Waited::Held(last));
        }
        if !task {
            if ready {
                return Ok(Waited::Ready(last));
            }
            if !launching && !ready && matches!(status, Some("idle" | "done")) {
                return Ok(Waited::Error(super::cli_agent_error(
                    "cli:agent:start",
                    "agent_start_failed",
                    "agent process exited before becoming interactive",
                )));
            }
        }
        if Instant::now() >= deadline {
            return Ok(if task {
                Waited::Held(last)
            } else {
                Waited::Error(super::agent_wait_timeout())
            });
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

pub(crate) struct CheckoutStart {
    pub(crate) name: String,
    /// The name came from the label, not from `--name`.
    pub(crate) any_name: bool,
    pub(crate) kind: String,
    pub(crate) pane_id: String,
    pub(crate) workspace_id: String,
    pub(crate) cwd: String,
    /// The pane was made by this request, so its shell may still be starting.
    pub(crate) new_pane: bool,
    pub(crate) task: Option<Task>,
    /// `--trust`: answer the folder trust prompt of this launch.
    pub(crate) trust: bool,
}

fn request(method: Method) -> std::io::Result<Value> {
    crate::cli::send_request(&Request {
        id: "cli:agent:start".into(),
        method,
    })
}

/// Asks for the checkout's agent. In a reused workspace whose pane is taken by
/// something else, a new tab is used.
fn request_start(start: &CheckoutStart) -> std::io::Result<Value> {
    let mut pane_id = start.pane_id.clone();
    let mut new_pane = start.new_pane;
    let mut asked_again = false;
    let deadline = Instant::now() + SHELL_TIMEOUT;
    loop {
        let response = request(Method::AgentStart(AgentStartParams {
            name: start.name.clone(),
            kind: start.kind.clone(),
            pane_id: pane_id.clone(),
            args: Vec::new(),
            timeout_ms: Some(START_TIMEOUT.as_millis() as u64),
            wait_for_shell: new_pane,
            prompt: start.task.as_ref().map(|task| task.text.clone()),
            checkout: Some(AgentCheckoutStart {
                any_name: start.any_name,
            }),
            trust: start.trust,
        }))?;
        if new_pane || response["error"]["code"].as_str() != Some("agent_pane_busy") {
            return Ok(response);
        }
        let initializing = super::pane_shell_is_initializing(&pane_id)?;
        if initializing && Instant::now() < deadline {
            std::thread::sleep(super::AGENT_START_POLL_INTERVAL);
            continue;
        }
        // Another start may have just taken the pane: ask once more.
        if !asked_again {
            asked_again = true;
            std::thread::sleep(super::AGENT_START_POLL_INTERVAL);
            continue;
        }
        let tab = request(Method::TabCreate(TabCreateParams {
            workspace_id: Some(start.workspace_id.clone()),
            cwd: Some(start.cwd.clone()),
            focus: false,
            label: None,
            env: Default::default(),
        }))?;
        let Some(new_id) = tab["result"]["root_pane"]["pane_id"].as_str() else {
            return Ok(tab);
        };
        pane_id = new_id.to_owned();
        new_pane = true;
    }
}

fn sent_at_text(seconds: Option<u64>) -> String {
    seconds
        .and_then(|seconds| time::OffsetDateTime::from_unix_timestamp(seconds as i64).ok())
        .map(|at| {
            format!(
                " at {:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
                at.year(),
                u8::from(at.month()),
                at.day(),
                at.hour(),
                at.minute(),
                at.second()
            )
        })
        .unwrap_or_default()
}

/// Starts or finds the checkout's agent, hands over the task once and reports it.
pub(crate) fn start_in_checkout(start: CheckoutStart) -> std::io::Result<i32> {
    super::warn_if_trust_has_no_effect(start.trust, &start.kind);
    let mut response = request_start(&start)?;
    if response.get("error").is_some() {
        return crate::cli::print_response(&response);
    }
    let result = &response["result"];
    let agent = result["agent"].clone();
    let (Some(pane_id), Some(terminal_id)) =
        (agent["pane_id"].as_str(), agent["terminal_id"].as_str())
    else {
        return crate::cli::print_response(&super::cli_agent_error(
            "cli:agent:start",
            "agent_start_failed",
            "agent start response did not include the agent",
        ));
    };
    let name = agent["name"].as_str().unwrap_or(pane_id).to_owned();
    let reused = result["reused"].as_bool().unwrap_or(false);
    let status: Option<AgentTaskStatus> =
        serde_json::from_value(result["task"]["status"].clone()).ok();
    let sent_at = result["task"]["sent_at"].as_u64();
    if reused {
        eprintln!("reusing agent {name} in pane {pane_id}; no second agent was started");
    }
    let launching = agent["launch_pending"].as_bool().unwrap_or(false);
    let held = status == Some(AgentTaskStatus::Held);
    let waited = if reused && !launching && !held {
        Waited::Ready(agent.clone())
    } else {
        wait_for_start(pane_id, terminal_id, held, START_TIMEOUT)?
    };

    let mut code = 0;
    let mut status = status;
    let current = match waited {
        Waited::Ready(agent) => {
            if held {
                status = Some(AgentTaskStatus::Sent);
            }
            agent
        }
        Waited::Held(agent) => {
            if agent["agent_status"].as_str() == Some("blocked") {
                let kept = if held {
                    "the task is held and is sent once the prompt is answered"
                } else {
                    "nothing else is needed from klark"
                };
                eprintln!(
                    "agent {name} is waiting on a startup prompt (usually whether to trust the \
                     new folder); {kept}. Answer it there: klark agent focus {name}; or run the same command \
                     with --trust (in a git worktree the agent then trusts the whole repository)"
                );
            } else {
                eprintln!("agent {name} is not ready yet; the task is held and is sent when it is");
            }
            agent
        }
        Waited::Failed(agent) => {
            status = Some(AgentTaskStatus::Failed);
            agent
        }
        Waited::Error(error) => return crate::cli::print_response(&error),
    };
    if let (Some(status), Some(task)) = (status, &start.task) {
        let command = send_command(&name, task);
        match status {
            AgentTaskStatus::Sent if !held => eprintln!(
                "this task was already sent{}; not sent again",
                sent_at_text(sent_at)
            ),
            AgentTaskStatus::Sent | AgentTaskStatus::Held => {}
            AgentTaskStatus::Failed => {
                code = 1;
                eprintln!("the task was not sent to agent {name}. To send it: {command}");
            }
            AgentTaskStatus::Unknown => {
                code = 1;
                eprintln!(
                    "the server stopped between recording and sending this task, so it may or \
                     may not have arrived; not sent again. Check with klark agent read {name}, \
                     then if needed: {command}"
                );
            }
            AgentTaskStatus::Different => {
                code = 1;
                eprintln!(
                    "agent {name} already has another task; this one was NOT sent. \
                     To send it: {command}"
                );
            }
        }
        response["result"]["task"]["status"] =
            serde_json::to_value(status).map_err(std::io::Error::other)?;
    }
    response["result"]["agent"] = current;
    crate::cli::print_response(&response)?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_read_and_checked() {
        fn text(prompt: Option<&str>, file: Option<&str>) -> Result<Option<String>, String> {
            read_task(prompt, file).map(|task| task.map(|task| task.text))
        }
        assert_eq!(text(None, None), Ok(None));
        assert_eq!(text(Some("do it\r\n\n"), None), Ok(Some("do it".into())));
        assert!(text(Some("a"), Some("b")).is_err());
        assert!(text(Some(" \n"), None).is_err());
        let large = "x".repeat(crate::pane::MAX_HELD_BYTES + 1);
        assert!(text(Some(&large), None).is_err());

        let dir = std::env::temp_dir().join(format!("klark-read-task-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = |name: &str| dir.join(name).display().to_string();
        std::fs::write(dir.join("task"), "line one\nline two\n").expect("file");
        std::fs::write(dir.join("binary"), [0xff, 0xfe]).expect("file");
        std::fs::write(dir.join("large"), &large).expect("file");
        assert_eq!(
            text(None, Some(&path("task"))),
            Ok(Some("line one\nline two".into()))
        );
        for bad in ["binary", "large", "missing"] {
            assert!(text(None, Some(&path(bad))).is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
