//! One task per worktree checkout (`agent.start` with `checkout`): a second
//! start answers with the checkout's live agent, and the task is submitted once.
//! Only a hash of the task is recorded, before any of it is typed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::agents::normalize_agent_name;
use super::App;
use crate::api::schema::{
    AgentCheckoutStart, AgentInfo, AgentPromptParams, AgentStartParams, AgentStartupTask,
    AgentTaskReport, AgentTaskStatus, ResponseResult,
};
use crate::detect::Agent;
use crate::events::AppEvent;
use crate::pane::{HeldInput, HeldTask};
use crate::terminal::TerminalId;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CheckoutRecord {
    pub(crate) agent_name: String,
    pub(crate) kind: String,
    /// Where the agent was started. Terminal ids change on a restore, so the
    /// pane id is kept too.
    pub(crate) terminal_id: String,
    pub(crate) pane_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) task: Option<TaskRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TaskRecord {
    pub(crate) sha256: String,
    pub(crate) state: AgentStartupTask,
    /// Unix seconds of the last change of `state`.
    pub(crate) at: u64,
}

/// The records by checkout, in a file so they outlive the server. Without a
/// path (tests, `--no-session`) they live in memory.
#[derive(Default)]
pub(crate) struct CheckoutRecords {
    path: Option<PathBuf>,
    memory: BTreeMap<String, CheckoutRecord>,
}

/// The canonical checkout path, also once the folder itself has been removed.
fn record_key(checkout: &Path) -> String {
    let canonical = std::fs::canonicalize(checkout).ok().or_else(|| {
        let parent = std::fs::canonicalize(checkout.parent()?).ok()?;
        Some(parent.join(checkout.file_name()?))
    });
    canonical
        .unwrap_or_else(|| checkout.to_path_buf())
        .display()
        .to_string()
}

impl CheckoutRecords {
    pub(crate) fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            memory: BTreeMap::new(),
        }
    }

    fn load(&self) -> std::io::Result<BTreeMap<String, CheckoutRecord>> {
        let Some(path) = &self.path else {
            return Ok(self.memory.clone());
        };
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(err) => Err(err),
        }
    }

    fn save(&mut self, records: BTreeMap<String, CheckoutRecord>) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            self.memory = records;
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec(&records).map_err(std::io::Error::other)?;
        let temp = path.with_extension("json.tmp");
        let mut file = std::fs::File::create(&temp)?;
        std::io::Write::write_all(&mut file, &bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, path)
    }

    pub(crate) fn get(&self, checkout: &Path) -> std::io::Result<Option<CheckoutRecord>> {
        Ok(self.load()?.remove(&record_key(checkout)))
    }

    pub(crate) fn put(&mut self, checkout: &Path, record: CheckoutRecord) -> std::io::Result<()> {
        let mut records = self.load()?;
        records.insert(record_key(checkout), record);
        self.save(records)
    }

    pub(crate) fn remove(&mut self, checkout: &Path) {
        let result = self.load().and_then(|mut records| {
            if records.remove(&record_key(checkout)).is_none() {
                return Ok(());
            }
            self.save(records)
        });
        if let Err(err) = result {
            tracing::warn!(err = %err, "could not remove a worktree task record");
        }
    }

    /// The terminal is gone and its held task was never submitted.
    pub(crate) fn fail_held(&mut self, terminal_id: &str) {
        let result = self.load().and_then(|mut records| {
            let mut changed = false;
            for record in records.values_mut() {
                let Some(task) = &mut record.task else {
                    continue;
                };
                if record.terminal_id == terminal_id && task.state == AgentStartupTask::Held {
                    task.state = AgentStartupTask::Failed;
                    changed = true;
                }
            }
            if changed {
                self.save(records)?;
            }
            Ok(())
        });
        if let Err(err) = result {
            tracing::warn!(err = %err, "could not update a worktree task record");
        }
    }

    /// Settles the held record of this task made for this terminal or pane.
    fn settle(
        &mut self,
        terminal_id: &str,
        pane_id: Option<&str>,
        sha256: &str,
        state: AgentStartupTask,
    ) {
        let result = self.load().and_then(|mut records| {
            let mut changed = false;
            for record in records.values_mut() {
                if record.terminal_id != terminal_id && Some(record.pane_id.as_str()) != pane_id {
                    continue;
                }
                if let Some(task) = &mut record.task {
                    if task.state == AgentStartupTask::Held && task.sha256 == sha256 {
                        task.state = state;
                        task.at = crate::agent_lifecycle::now_secs();
                        changed = true;
                    }
                }
            }
            if changed {
                self.save(records)?;
            }
            Ok(())
        });
        if let Err(err) = result {
            tracing::warn!(err = %err, "could not update a worktree task record");
        }
    }
}

fn task_hash(text: &str) -> String {
    crate::hub_serve::sha256_hex(text.as_bytes())
}

/// A live agent of a checkout.
struct CheckoutAgent {
    info: AgentInfo,
    /// `None` while a restored agent has not been detected again.
    kind: Option<Agent>,
}

enum TaskPlan {
    Send,
    Report(AgentTaskStatus),
}

/// Whether the task goes to the agent. `pending`: this server still holds the
/// recorded task. `recorded_alive`: an agent of the recorded kind is live.
fn plan_task(
    recorded: Option<&TaskRecord>,
    sha256: &str,
    pending: bool,
    recorded_alive: bool,
) -> TaskPlan {
    let Some(task) = recorded else {
        return TaskPlan::Send;
    };
    if task.state == AgentStartupTask::Failed {
        return TaskPlan::Send;
    }
    if task.sha256 != sha256 {
        return if recorded_alive {
            TaskPlan::Report(AgentTaskStatus::Different)
        } else {
            TaskPlan::Send
        };
    }
    match task.state {
        AgentStartupTask::Held if pending => TaskPlan::Report(AgentTaskStatus::Held),
        // The server stopped between recording and sending: never typed again.
        AgentStartupTask::Held => TaskPlan::Report(AgentTaskStatus::Unknown),
        _ if recorded_alive => TaskPlan::Report(AgentTaskStatus::Sent),
        _ => TaskPlan::Send,
    }
}

impl App {
    fn checkout_of_pane(&self, ws_idx: usize) -> Option<PathBuf> {
        let space = self.state.workspaces.get(ws_idx)?.worktree_space()?;
        space
            .is_linked_worktree
            .then(|| space.checkout_path.clone())
    }

    fn checkout_agents(&self, checkout: &Path) -> Vec<CheckoutAgent> {
        let key = record_key(checkout);
        let mut agents = Vec::new();
        for (ws_idx, workspace) in self.state.workspaces.iter().enumerate() {
            if workspace
                .worktree_space()
                .is_none_or(|space| record_key(&space.checkout_path) != key)
            {
                continue;
            }
            for tab in &workspace.tabs {
                for (pane_id, pane) in &tab.panes {
                    let Some(info) = self.agent_info(ws_idx, *pane_id) else {
                        continue;
                    };
                    let kind = self
                        .state
                        .terminals
                        .get(&pane.attached_terminal_id)
                        .and_then(|terminal| {
                            terminal
                                .managed_agent_kind()
                                .or_else(|| terminal.effective_known_agent())
                        });
                    agents.push(CheckoutAgent { info, kind });
                }
            }
        }
        agents.sort_by(|a, b| a.info.pane_id.cmp(&b.info.pane_id));
        agents
    }

    /// Whether this server still has the checkout's task to send.
    fn checkout_task_pending(&self, checkout: &Path, sha256: &str) -> bool {
        let key = record_key(checkout);
        let in_checkout = |terminal_id: &TerminalId| {
            self.terminal_location(terminal_id)
                .and_then(|(ws_idx, _)| self.checkout_of_pane(ws_idx))
                .is_some_and(|checkout| record_key(&checkout) == key)
        };
        self.direct_checkout_tasks
            .iter()
            .any(|(terminal_id, hash)| hash == sha256 && in_checkout(terminal_id))
            || self
                .startup_task_texts()
                .iter()
                .any(|(terminal_id, text)| task_hash(text) == sha256 && in_checkout(terminal_id))
    }

    /// Records the outcome of a task this server was holding.
    pub(crate) fn settle_checkout_task(
        &mut self,
        terminal_id: &TerminalId,
        text: &str,
        state: AgentStartupTask,
    ) {
        let pane_id = self
            .terminal_location(terminal_id)
            .and_then(|(ws_idx, pane_id)| self.public_pane_id(ws_idx, pane_id));
        self.checkout_records.settle(
            &terminal_id.to_string(),
            pane_id.as_deref(),
            &task_hash(text),
            state,
        );
    }

    pub(crate) fn finish_direct_checkout_task(
        &mut self,
        terminal_id: &TerminalId,
        sha256: &str,
        sent: bool,
        in_doubt: bool,
    ) {
        self.direct_checkout_tasks
            .remove(&(terminal_id.clone(), sha256.to_owned()));
        let state = if sent {
            AgentStartupTask::Sent
        } else {
            AgentStartupTask::Failed
        };
        let pane_id = self
            .terminal_location(terminal_id)
            .and_then(|(ws_idx, pane_id)| self.public_pane_id(ws_idx, pane_id));
        if !in_doubt {
            self.checkout_records.settle(
                &terminal_id.to_string(),
                pane_id.as_deref(),
                sha256,
                state,
            );
        }
        self.set_startup_task(terminal_id, state);
    }

    /// Gives a task to an agent that is already there.
    fn send_to_live_agent(
        &mut self,
        terminal_id: &TerminalId,
        pane_id: String,
        text: String,
    ) -> AgentTaskStatus {
        let starting = self.startup_launches.contains_key(terminal_id)
            || self
                .state
                .terminals
                .get(terminal_id)
                .is_some_and(|terminal| terminal.managed_agent_launch_pending());
        if starting {
            self.hold_startup_input(terminal_id, None);
            return self.queue_checkout_task(terminal_id, text);
        }
        let sha256 = task_hash(&text);
        let params = AgentPromptParams {
            target: pane_id,
            text,
            wait: None,
            hold_until_ready: false,
        };
        self.set_startup_task(terminal_id, AgentStartupTask::Held);
        match self.submit_checkout_task(terminal_id, &sha256, &params) {
            Ok(()) => {
                self.direct_checkout_tasks
                    .insert((terminal_id.clone(), sha256));
                AgentTaskStatus::Held
            }
            Err(response) => {
                // Only the code: the body can carry the person's draft.
                let code = serde_json::from_str::<crate::api::schema::ErrorResponse>(&response)
                    .map(|response| response.error.code)
                    .unwrap_or_default();
                tracing::warn!(code, "a worktree task was not submitted");
                self.finish_direct_checkout_task(terminal_id, &sha256, false, false);
                AgentTaskStatus::Failed
            }
        }
    }

    fn submit_checkout_task(
        &mut self,
        terminal_id: &TerminalId,
        sha256: &str,
        params: &AgentPromptParams,
    ) -> Result<(), String> {
        let validated = self.validate_agent_prompt("checkout-task".into(), params)?;
        // The waiter first, so a refused thread fails before anything is sent.
        let (handoff_tx, handoff_rx) = std::sync::mpsc::channel::<super::api::PromptSubmission>();
        let event_tx = self.event_tx.clone();
        let terminal_id = terminal_id.clone();
        let sha256 = sha256.to_owned();
        crate::thread_spawn::spawn_named("klark-checkout-task", move || {
            let Ok(submission) = handoff_rx.recv() else {
                return;
            };
            let result = submission.completion.recv().ok();
            // Text typed and Enter withheld is neither sent nor safe to repeat.
            let in_doubt = result.as_ref().is_some_and(|result| {
                result
                    .as_ref()
                    .is_err_and(crate::pty::enter_guard::is_agent_became_blocked)
            });
            let response = submission.complete(result, "checkout agent");
            let sent =
                serde_json::from_str::<crate::api::schema::ErrorResponse>(&response).is_err();
            let _ = event_tx.blocking_send(AppEvent::CheckoutTaskSubmitted {
                terminal_id,
                sha256,
                sent,
                in_doubt,
            });
        })
        .map_err(|err| err.to_string())?;
        let submission = self.submit_agent_prompt(validated, params, false)?;
        handoff_tx.send(submission).map_err(|err| err.to_string())
    }

    fn queue_checkout_task(&mut self, terminal_id: &TerminalId, text: String) -> AgentTaskStatus {
        let task = HeldTask { text, reply: None };
        let text = task.text.clone();
        if self.hold_startup_task(terminal_id, task) {
            return AgentTaskStatus::Held;
        }
        self.settle_checkout_task(terminal_id, &text, AgentStartupTask::Failed);
        self.set_startup_task(terminal_id, AgentStartupTask::Failed);
        AgentTaskStatus::Failed
    }

    pub(super) fn handle_checkout_agent_start(
        &mut self,
        id: String,
        mut params: AgentStartParams,
        mode: AgentCheckoutStart,
    ) -> String {
        // Settle launches whose pane or process has gone before looking.
        self.advance_startups(Instant::now());
        let Some((ws_idx, _)) = self.parse_current_public_pane_id(&params.pane_id) else {
            return super::api::encode_error(
                id,
                "agent_pane_not_found",
                format!("agent target pane {} not found", params.pane_id),
            );
        };
        let Some(checkout) = self.checkout_of_pane(ws_idx) else {
            return super::api::encode_error(
                id,
                "agent_pane_not_worktree",
                "a checkout start needs a pane of a linked worktree workspace",
            );
        };
        let Some(kind) = crate::detect::parse_agent_label(&params.kind) else {
            return super::api::encode_error(
                id,
                "unsupported_agent_kind",
                format!("unsupported interactive agent kind {}", params.kind),
            );
        };
        let record = match self.checkout_records.get(&checkout) {
            Ok(record) => record,
            Err(err) => {
                return super::api::encode_error(
                    id,
                    "checkout_record_failed",
                    format!("cannot read the worktree task records: {err}"),
                )
            }
        };
        let name = normalize_agent_name(&params.name);
        let agents = self.checkout_agents(&checkout);
        let recorded_alive = record.as_ref().is_some_and(|record| {
            let recorded = crate::detect::parse_agent_label(&record.kind);
            agents.iter().any(|agent| {
                agent.kind == recorded
                    || agent.kind.is_none()
                        && agent.info.name.as_deref() == Some(record.agent_name.as_str())
            })
        });
        let same_kind = |agent: &&CheckoutAgent| {
            agent.kind == Some(kind)
                || agent.kind.is_none() && agent.info.name.as_deref() == Some(name.as_str())
        };
        let recorded_pane = record.as_ref().map(|record| record.pane_id.as_str());
        let reuse = agents
            .iter()
            .filter(same_kind)
            .find(|agent| agent.info.name.as_deref() == Some(name.as_str()))
            .or_else(|| {
                // A renamed agent is still the one this name was started as.
                let renamed = record
                    .as_ref()
                    .is_some_and(|record| record.agent_name == name);
                if !mode.any_name && !renamed {
                    return None;
                }
                agents
                    .iter()
                    .filter(same_kind)
                    .find(|agent| Some(agent.info.pane_id.as_str()) == recorded_pane)
                    .or_else(|| agents.iter().find(same_kind))
            })
            .map(|agent| agent.info.clone());

        let prompt = params.prompt.take().filter(|prompt| !prompt.is_empty());
        if prompt
            .as_ref()
            .is_some_and(|prompt| prompt.len() > crate::pane::MAX_HELD_BYTES)
        {
            return super::api::encode_error(id, "agent_start_input_failed", "prompt is too long");
        }
        let recorded_task = record.as_ref().and_then(|record| record.task.clone());
        let plan = prompt.as_ref().map(|prompt| {
            let sha256 = task_hash(prompt);
            let pending = recorded_task
                .as_ref()
                .is_some_and(|task| self.checkout_task_pending(&checkout, &task.sha256));
            plan_task(recorded_task.as_ref(), &sha256, pending, recorded_alive)
        });

        let reused = reuse.is_some();
        let trust = params.trust;
        let (agent, argv) = match reuse {
            Some(agent) => (
                agent,
                vec![crate::detect::interactive_agent_executable(kind).to_string()],
            ),
            None => match self.start_agent(params) {
                Ok(started) => started,
                Err(err) => {
                    return super::api::encode_error_body(id, self.agent_start_error_body(err))
                }
            },
        };
        let Some(terminal_id) =
            self.parse_current_public_pane_id(&agent.pane_id)
                .and_then(|(ws_idx, pane_id)| {
                    self.state
                        .workspaces
                        .get(ws_idx)?
                        .terminal_id(pane_id)
                        .cloned()
                })
        else {
            return super::api::encode_error(id, "agent_not_found", "the agent's pane is gone");
        };

        if reused && trust {
            self.force_trust(&terminal_id);
        }
        let send = matches!(plan, Some(TaskPlan::Send));
        // A new agent replaces the record, unless the recorded one still lives
        // or its task is in doubt.
        let replace = !reused && !recorded_alive;
        if send || replace {
            let kept_task = recorded_task.filter(|_| !send);
            // The name this checkout's agent was started as survives a rename.
            let agent_name = match &record {
                Some(record) if reused && recorded_alive => record.agent_name.clone(),
                _ if reused => agent.name.clone().unwrap_or_else(|| name.clone()),
                _ => name.clone(),
            };
            let task = match prompt.as_ref().filter(|_| send) {
                Some(prompt) => Some(TaskRecord {
                    sha256: task_hash(prompt),
                    state: AgentStartupTask::Held,
                    at: crate::agent_lifecycle::now_secs(),
                }),
                // An unsent doubt stays; a delivered task left with its agent.
                None => kept_task.filter(|task| task.state == AgentStartupTask::Held),
            };
            let written = self.checkout_records.put(
                &checkout,
                CheckoutRecord {
                    agent_name,
                    kind: crate::detect::agent_label(kind).to_string(),
                    terminal_id: terminal_id.to_string(),
                    pane_id: agent.pane_id.clone(),
                    task,
                },
            );
            if let Err(err) = written {
                return super::api::encode_error(
                    id,
                    "checkout_record_failed",
                    format!(
                        "agent {name} runs in pane {} but the task was not sent: \
                         cannot write the record: {err}",
                        agent.pane_id
                    ),
                );
            }
        }

        let task = plan.map(|plan| {
            let status = match plan {
                TaskPlan::Report(status) => status,
                TaskPlan::Send => {
                    let text = prompt.unwrap_or_default();
                    if reused {
                        self.send_to_live_agent(&terminal_id, agent.pane_id.clone(), text)
                    } else {
                        self.queue_checkout_task(&terminal_id, text)
                    }
                }
            };
            AgentTaskReport {
                status,
                sent_at: record
                    .as_ref()
                    .and_then(|record| record.task.as_ref())
                    .filter(|_| status == AgentTaskStatus::Sent)
                    .map(|task| task.at),
            }
        });
        let agent = self
            .parse_current_public_pane_id(&agent.pane_id)
            .and_then(|(ws_idx, pane_id)| self.agent_info(ws_idx, pane_id))
            .unwrap_or(agent);
        super::api::encode_success(
            id,
            ResponseResult::AgentStarted {
                agent,
                argv,
                reused,
                task,
            },
        )
    }

    /// A second `agent.start` with a task or `trust` for the launch already
    /// pending in this pane, with the same name and kind, is answered with that
    /// agent. `None`: not one. Without either it stays `agent_name_taken`, as
    /// callers have always been told.
    pub(super) fn repeated_pending_start(
        &mut self,
        id: &str,
        params: &AgentStartParams,
    ) -> Option<String> {
        if params.prompt.is_none() && !params.trust {
            return None;
        }
        let (ws_idx, pane_id) = self.parse_current_public_pane_id(&params.pane_id)?;
        let terminal_id = self
            .state
            .workspaces
            .get(ws_idx)?
            .terminal_id(pane_id)?
            .clone();
        let terminal = self.state.terminals.get(&terminal_id)?;
        let kind = crate::detect::parse_agent_label(&params.kind)?;
        if !terminal.managed_agent_launch_pending()
            || terminal.managed_agent_kind() != Some(kind)
            || terminal.agent_name.as_deref() != Some(normalize_agent_name(&params.name).as_str())
        {
            return None;
        }
        if params.trust {
            self.force_trust(&terminal_id);
        }
        if let Some(prompt) = params.prompt.as_ref().filter(|prompt| !prompt.is_empty()) {
            let held = self.terminal_runtimes.get(&terminal_id).map(|runtime| {
                runtime
                    .startup_hold()
                    .iter()
                    .filter_map(|item| match item {
                        HeldInput::Task(task) => Some(task.text == *prompt),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })?;
            if held.is_empty() {
                self.hold_startup_input(&terminal_id, None);
                self.hold_startup_task(
                    &terminal_id,
                    HeldTask {
                        text: prompt.clone(),
                        reply: None,
                    },
                );
            } else if !held.contains(&true) {
                return Some(super::api::encode_error(
                    id.to_owned(),
                    "agent_start_prompt_differs",
                    "this agent is already starting with another prompt; use agent.prompt",
                ));
            }
        }
        let agent = self.agent_info(ws_idx, pane_id)?;
        let mut argv = vec![crate::detect::interactive_agent_executable(kind).to_string()];
        argv.extend(params.args.iter().cloned());
        Some(super::api::encode_success(
            id.to_owned(),
            ResponseResult::AgentStarted {
                agent,
                argv,
                reused: true,
                task: None,
            },
        ))
    }
}

#[cfg(test)]
mod tests;
