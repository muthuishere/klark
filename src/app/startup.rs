//! Agents klark is starting: waits for the shell, types the command, keeps
//! input typed or sent early (`pane/startup_hold.rs`) and delivers it in order
//! once the launch is ready. Nothing here runs unless a launch is pending.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};

use super::agents::AGENT_START_SETTLE_DELAY;
use super::api::{PromptSubmission, ValidatedAgentPrompt};
use super::api_helpers::{encode_api_keys, encode_api_submission, encode_api_text};
use super::startup_trust::TrustLaunch;
use super::App;
use crate::api::schema::{AgentPromptParams, AgentStartupTask, ResponseResult};
use crate::detect::AgentState;
#[cfg(unix)]
use crate::handoff_runtime::HandoffStartup;
use crate::input::TerminalKey;
#[cfg(unix)]
use crate::pane::HandoffHeld;
use crate::pane::{HeldInput, HeldTask, HoldMode, TaskReply};
use crate::terminal::{TerminalId, TerminalRuntime};

/// How often a shell is asked whether it is at its prompt, and an in-flight
/// submission whether it is done.
const FAST_TICK: Duration = Duration::from_millis(20);
const TICK: Duration = Duration::from_millis(100);
/// A caller that asked to be told the task is held, not to wait for it, is
/// answered before its client gives up reading (klark-link waits 10 s).
const HELD_ANSWER_AFTER: Duration = Duration::from_secs(8);
/// Spacing and count of the idle samples that stand in for a line editor.
const IDLE_SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const IDLE_SAMPLES: u32 = 10;
/// How often a failed launch looks for somewhere safe to return its input.
const RETURN_CHECK: Duration = Duration::from_secs(1);
/// After a live handoff, the time for panes to be redrawn and read again before
/// their screens are trusted with held input.
#[cfg(unix)]
const HANDOFF_SETTLE: Duration = Duration::from_secs(3);

/// Decides from successive samples whether a new shell is ready.
#[derive(Default)]
pub(crate) struct ShellReadiness {
    idle_samples: u32,
    last_sample: Option<Instant>,
}

impl ShellReadiness {
    /// `idle`: the shell is alone in the foreground. `at_prompt`: its line
    /// editor has the terminal. A shell without one (dash) needs the samples.
    fn observe(&mut self, idle: bool, at_prompt: bool, now: Instant) -> bool {
        if !idle {
            *self = Self::default();
            return false;
        }
        if at_prompt {
            return true;
        }
        if self
            .last_sample
            .is_none_or(|last| now.duration_since(last) >= IDLE_SAMPLE_INTERVAL)
        {
            self.idle_samples += 1;
            self.last_sample = Some(now);
        }
        self.idle_samples >= IDLE_SAMPLES
    }
}

/// Whether the shell owns the foreground group alone, and whether it is at its
/// prompt.
fn sample_shell(runtime: &TerminalRuntime) -> (bool, bool) {
    let Some(shell_pid) = runtime.child_pid() else {
        // A test runtime has no process; its samples stand in for one.
        return (cfg!(test), false);
    };
    #[cfg(unix)]
    {
        let Some(job) = crate::detect::foreground_job(shell_pid) else {
            return (false, false);
        };
        let members: Vec<u32> = job.processes.iter().map(|process| process.pid).collect();
        let idle = shell_is_alone(shell_pid, job.process_group_id, &members);
        (idle, idle && runtime.pty_canonical_input() == Some(false))
    }
    #[cfg(not(unix))]
    {
        let _ = shell_pid;
        (true, false)
    }
}

/// The shell owns the foreground process group and is the only process in it.
#[cfg(unix)]
fn shell_is_alone(shell_pid: u32, foreground_group: u32, members: &[u32]) -> bool {
    foreground_group == shell_pid
        && !members.is_empty()
        && members.iter().all(|pid| *pid == shell_pid)
}

/// One launch being started, or still delivering what was held for it.
#[derive(Default)]
pub(crate) struct StartupLaunch {
    /// The command line, until it is typed.
    command: Option<Vec<String>>,
    shell: ShellReadiness,
    in_flight: Option<InFlight>,
    /// The queue starts with the line kept from a launch that failed earlier.
    kept_line: bool,
    /// Nothing is moved before this.
    not_before: Option<Instant>,
    /// Carried over a handoff with the agent already in the foreground.
    agent_ran: bool,
    /// The folder trust prompt klark may answer. Not carried over a handoff.
    pub(crate) trust: Option<TrustLaunch>,
}

impl StartupLaunch {
    pub(super) fn awaits_command(&self) -> bool {
        self.command.is_some()
    }
}

/// The input of a failed launch, one line at the front of the pane's queue,
/// until there is somewhere safe to paste it.
pub(crate) struct StartupReturn {
    shell: ShellReadiness,
    next_check: Instant,
    /// Stands in for the foreground process a test runtime does not have.
    #[cfg(test)]
    shell_sample: Option<(bool, bool)>,
}

impl StartupReturn {
    fn new(next_check: Instant) -> Self {
        Self {
            shell: ShellReadiness::default(),
            next_check,
            #[cfg(test)]
            shell_sample: None,
        }
    }

    fn sample(&self, runtime: &TerminalRuntime) -> (bool, bool) {
        #[cfg(test)]
        if let Some(sample) = self.shell_sample {
            return sample;
        }
        sample_shell(runtime)
    }
}

enum InFlight {
    /// Held input ending in Enter.
    Typed {
        completion: Receiver<std::io::Result<()>>,
        items: Vec<(Instant, HeldInput)>,
    },
    Task {
        submission: Box<PromptSubmission>,
        task: HeldTask,
    },
}

fn is_enter(input: &HeldInput) -> bool {
    match input {
        HeldInput::Key(key) => {
            key.code == KeyCode::Enter
                && key.modifiers.is_empty()
                && key.kind != KeyEventKind::Release
        }
        HeldInput::ApiKey(name) => {
            crate::config::parse_key_combo(name.trim())
                == Some((KeyCode::Enter, KeyModifiers::NONE))
        }
        HeldInput::Text(text) | HeldInput::ApiText(text) => text == "\r",
        HeldInput::Raw(bytes) => bytes == b"\r",
        HeldInput::Paste(_) | HeldInput::ApiPaste(_) | HeldInput::Task(_) => false,
    }
}

/// Encodes for the terminal modes of now.
fn encode_held(runtime: &TerminalRuntime, input: &HeldInput) -> Vec<u8> {
    match input {
        HeldInput::Key(key) => runtime.encode_terminal_key(key.clone()),
        HeldInput::Text(text) | HeldInput::ApiText(text) => text.as_bytes().to_vec(),
        HeldInput::Paste(text) => runtime.paste_payload(text.clone()).to_vec(),
        HeldInput::Raw(bytes) => bytes.clone(),
        HeldInput::ApiPaste(text) => encode_api_text(runtime, text),
        // Validated when it was held.
        HeldInput::ApiKey(name) => encode_api_keys(runtime, std::slice::from_ref(name))
            .map(|keys| keys.concat())
            .unwrap_or_default(),
        HeldInput::Task(_) => Vec::new(),
    }
}

/// Tracks the draft for input that has reached the PTY.
fn note_written(runtime: &TerminalRuntime, at: Instant, input: &HeldInput) {
    let mut draft = runtime.input_draft();
    match input {
        HeldInput::Key(key) => {
            if key.kind == KeyEventKind::Release {
                return;
            }
            let plain = key.modifiers.difference(KeyModifiers::SHIFT).is_empty();
            let ch = match key.code {
                KeyCode::Char(c) if plain => Some(c),
                _ => None,
            };
            draft.note_key(
                key.code == KeyCode::Enter,
                key.code == KeyCode::Backspace,
                ch,
            );
            draft.last_input = Some(at);
        }
        HeldInput::Text(text) | HeldInput::Paste(text) => {
            draft.note_text(text);
            draft.last_input = Some(at);
        }
        HeldInput::ApiText(text) | HeldInput::ApiPaste(text) => draft.note_programmatic_text(text),
        HeldInput::ApiKey(name) => draft.note_programmatic_keys(std::slice::from_ref(name)),
        HeldInput::Raw(_) | HeldInput::Task(_) => {}
    }
}

fn typed_char(key: &TerminalKey) -> Option<char> {
    let KeyCode::Char(c) = key.code else {
        return None;
    };
    if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty() {
        return None;
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) {
        if let Some(shifted) = key.shifted_codepoint.and_then(char::from_u32) {
            return Some(shifted);
        }
    }
    Some(c)
}

/// The held input as the text it would have left on a line.
fn append_to_line(line: &mut String, input: &HeldInput) {
    match input {
        HeldInput::Key(key) if key.kind != KeyEventKind::Release => match key.code {
            KeyCode::Enter => line.push(' '),
            KeyCode::Backspace => {
                line.pop();
            }
            _ => line.extend(typed_char(key)),
        },
        HeldInput::Key(_) => {}
        HeldInput::ApiKey(name) => match crate::config::parse_key_combo(name.trim()) {
            Some((KeyCode::Enter, _)) => line.push(' '),
            Some((KeyCode::Backspace, _)) => {
                line.pop();
            }
            Some((code, modifiers)) => line.extend(typed_char(&TerminalKey::new(code, modifiers))),
            None => {}
        },
        HeldInput::Text(text)
        | HeldInput::Paste(text)
        | HeldInput::ApiText(text)
        | HeldInput::ApiPaste(text) => line.push_str(text),
        HeldInput::Raw(bytes) => line.push_str(&String::from_utf8_lossy(bytes)),
        HeldInput::Task(task) => {
            if !line.is_empty() && !line.ends_with(' ') {
                line.push(' ');
            }
            line.push_str(&task.text);
            line.push(' ');
        }
    }
}

/// One line with nothing that could run it: newlines become spaces, escape
/// sequences and control bytes are removed.
fn inert_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    let mut chars = text
        .replace("\r\n", "\n")
        .chars()
        .collect::<Vec<_>>()
        .into_iter();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                if chars.next() == Some('[') {
                    for c in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            break;
                        }
                    }
                }
            }
            '\r' | '\n' | '\t' => line.push(' '),
            c if c.is_control() => {}
            c => line.push(c),
        }
    }
    line.trim_end().to_owned()
}

fn answer(reply: TaskReply, response: String) {
    // The caller may have gone; the task is the server's now.
    let _ = reply.respond_to.send(response);
}

fn error_code(response: &str) -> Option<String> {
    serde_json::from_str::<crate::api::schema::ErrorResponse>(response)
        .ok()
        .map(|response| response.error.code)
}

impl App {
    /// Starts holding input for the launch in `terminal_id`.
    pub(crate) fn hold_startup_input(
        &mut self,
        terminal_id: &TerminalId,
        command: Option<Vec<String>>,
    ) {
        // What a failed launch kept stays in the queue, ahead of anything new.
        let kept = self.startup_returns.remove(terminal_id).is_some();
        if let (true, Some(runtime)) = (kept, self.terminal_runtimes.get(terminal_id)) {
            let mut hold = runtime.startup_hold();
            if let Some((at, item)) = hold.pop() {
                // Set apart from what is typed next.
                let item = match item {
                    HeldInput::Paste(line) => HeldInput::Paste(line + " "),
                    item => item,
                };
                hold.push_front(item, at);
            }
        }
        // A launch already tracked keeps its mode: a dialog may be up.
        if !self.startup_launches.contains_key(terminal_id) {
            if let Some(runtime) = self.terminal_runtimes.get(terminal_id) {
                runtime.startup_hold().mode = HoldMode::Hold;
            }
        }
        let launch = self
            .startup_launches
            .entry(terminal_id.clone())
            .or_default();
        launch.kept_line |= kept;
        if command.is_some() {
            launch.command = command;
        }
        self.startup_deadline = Some(Instant::now());
    }

    /// Queues a task for a launch; `false` when the pane holds too much.
    pub(crate) fn hold_startup_task(&mut self, terminal_id: &TerminalId, task: HeldTask) -> bool {
        let Some(runtime) = self.terminal_runtimes.get(terminal_id) else {
            return false;
        };
        let held = runtime
            .startup_hold()
            .push(HeldInput::Task(task), Instant::now())
            .is_ok();
        if held {
            self.set_startup_task(terminal_id, AgentStartupTask::Held);
        }
        held
    }

    /// Takes an `agent.prompt` for an agent that is still starting. `false`
    /// means the agent is not starting and the prompt goes the usual way.
    pub(crate) fn hold_startup_prompt(
        &mut self,
        id: &str,
        params: &AgentPromptParams,
        respond_to: &std::sync::mpsc::Sender<String>,
    ) -> bool {
        if params.text.is_empty() {
            return false;
        }
        let Ok(resolved) = self.resolve_agent_target(&params.target) else {
            return false;
        };
        let Some(terminal_id) = self
            .state
            .workspaces
            .get(resolved.ws_idx)
            .and_then(|workspace| workspace.terminal_id(resolved.pane_id))
            .cloned()
        else {
            return false;
        };
        let Some(terminal) = self.state.terminals.get(&terminal_id) else {
            return false;
        };
        if !terminal.managed_agent_launch_pending()
            && !self.startup_launches.contains_key(&terminal_id)
        {
            return false;
        }
        // A trust prompt klark is about to answer does not block the caller.
        let blocked = terminal.state == AgentState::Blocked && !self.trust_pending(&terminal_id);
        if blocked && !params.hold_until_ready {
            let _ = respond_to.send(super::api::agent_blocked_up_front(
                id.to_owned(),
                &params.target,
            ));
            return true;
        }
        self.hold_startup_input(&terminal_id, None);
        let reply = (!blocked).then(|| TaskReply {
            id: id.to_owned(),
            respond_to: respond_to.clone(),
            hold_until_ready: params.hold_until_ready,
            waits: params.wait.is_some(),
            since: Instant::now(),
        });
        let task = HeldTask {
            text: params.text.clone(),
            reply,
        };
        let response = if !self.hold_startup_task(&terminal_id, task) {
            Some(super::api::encode_error(
                id.to_owned(),
                "agent_prompt_failed",
                "too much input is already held for this agent",
            ))
        } else {
            blocked.then(|| self.held_response(id.to_owned(), &terminal_id))
        };
        if let Some(response) = response {
            let _ = respond_to.send(response);
        }
        true
    }

    pub(super) fn terminal_location(
        &self,
        terminal_id: &TerminalId,
    ) -> Option<(usize, crate::layout::PaneId)> {
        self.state
            .workspaces
            .iter()
            .enumerate()
            .find_map(|(ws_idx, workspace)| {
                workspace.tabs.iter().find_map(|tab| {
                    tab.panes
                        .iter()
                        .find(|(_, pane)| &pane.attached_terminal_id == terminal_id)
                        .map(|(pane_id, _)| (ws_idx, *pane_id))
                })
            })
    }

    fn held_response(&self, id: String, terminal_id: &TerminalId) -> String {
        match self
            .terminal_location(terminal_id)
            .and_then(|(ws_idx, pane_id)| self.agent_info(ws_idx, pane_id))
        {
            Some(agent) => super::api::encode_success(
                id,
                ResponseResult::AgentPrompted {
                    agent,
                    draft: None,
                    held: true,
                },
            ),
            None => super::api::encode_error(id, "agent_not_found", "the agent's pane is gone"),
        }
    }

    /// The texts of the tasks this server has yet to submit.
    pub(super) fn startup_task_texts(&self) -> Vec<(TerminalId, String)> {
        let mut texts = Vec::new();
        for (terminal_id, launch) in &self.startup_launches {
            if let Some(InFlight::Task { task, .. }) = &launch.in_flight {
                texts.push((terminal_id.clone(), task.text.clone()));
            }
            texts.extend(
                self.queued_task_texts(terminal_id)
                    .into_iter()
                    .map(|text| (terminal_id.clone(), text)),
            );
        }
        texts
    }

    /// Tasks still in the pane's queue, none of them typed yet.
    pub(super) fn queued_task_texts(&self, terminal_id: &TerminalId) -> Vec<String> {
        let Some(runtime) = self.terminal_runtimes.get(terminal_id) else {
            return Vec::new();
        };
        runtime
            .startup_hold()
            .iter()
            .filter_map(|item| match item {
                HeldInput::Task(task) => Some(task.text.clone()),
                _ => None,
            })
            .collect()
    }

    pub(super) fn set_startup_task(&mut self, terminal_id: &TerminalId, status: AgentStartupTask) {
        let Some(terminal) = self.state.terminals.get_mut(terminal_id) else {
            return;
        };
        if terminal.startup_task == Some(status) {
            return;
        }
        terminal.startup_task = Some(status);
        if let Some((ws_idx, pane_id)) = self.terminal_location(terminal_id) {
            self.emit_pane_updated(ws_idx, pane_id);
        }
    }

    pub(crate) fn sync_managed_launch_signal(&self, terminal_id: &TerminalId) {
        if let (Some(terminal), Some(runtime)) = (
            self.state.terminals.get(terminal_id),
            self.terminal_runtimes.get(terminal_id),
        ) {
            runtime.set_managed_launch_deadline(terminal.managed_startup_deadline());
            runtime.set_managed_startup_observing(terminal.managed_startup_blocked_observing());
        }
    }

    /// Moves every pending launch on. Returns whether anything visible changed.
    pub(crate) fn advance_startups(&mut self, now: Instant) -> bool {
        if self.startup_launches.is_empty() && self.startup_returns.is_empty() {
            self.startup_deadline = None;
            return false;
        }
        let mut changed = false;
        let terminals: Vec<TerminalId> = self.startup_launches.keys().cloned().collect();
        for terminal_id in terminals {
            changed |= self.advance_startup(&terminal_id, now);
        }
        let fast = self.startup_launches.iter().any(|(terminal_id, launch)| {
            launch.in_flight.is_some()
                || launch.trust.as_ref().is_some_and(TrustLaunch::busy)
                || self
                    .state
                    .terminals
                    .get(terminal_id)
                    .is_some_and(|terminal| terminal.managed_agent_awaiting_shell())
        });
        let returning: Vec<TerminalId> = self.startup_returns.keys().cloned().collect();
        for terminal_id in returning {
            self.return_held(&terminal_id, now);
        }
        let next_launch =
            (!self.startup_launches.is_empty()).then(|| now + if fast { FAST_TICK } else { TICK });
        let next_return = self
            .startup_returns
            .values()
            .map(|held| held.next_check)
            .min();
        self.startup_deadline = next_launch.into_iter().chain(next_return).min();
        changed
    }

    fn advance_startup(&mut self, terminal_id: &TerminalId, now: Instant) -> bool {
        if self.terminal_runtimes.get(terminal_id).is_none()
            || self.terminal_location(terminal_id).is_none()
        {
            self.drop_startup(terminal_id);
            return true;
        }
        let mut departed = false;
        if let Some(launch) = self.startup_launches.get_mut(terminal_id) {
            if launch.not_before.is_some_and(|at| now < at) {
                // Screens are not trusted yet; processes are. The last server
                // may have gone before it saw the agent, so look here too:
                // input typed after the agent is gone belongs to the shell.
                let shell_alone = self
                    .terminal_runtimes
                    .get(terminal_id)
                    .filter(|runtime| launch.command.is_none() && runtime.child_pid().is_some())
                    .map(|runtime| sample_shell(runtime).0);
                departed = launch.agent_ran && shell_alone == Some(true);
                launch.agent_ran |= shell_alone == Some(false);
                if !departed {
                    return false;
                }
                launch.not_before = None;
            }
        }
        if departed {
            if let Some(terminal) = self.state.terminals.get_mut(terminal_id) {
                terminal.end_departed_launch();
            }
        }
        let mut changed = departed
            || self
                .state
                .terminals
                .get_mut(terminal_id)
                .is_some_and(|terminal| terminal.reconcile_managed_agent_at(now, false));
        changed |= self.type_launch_command(terminal_id, now);
        if changed {
            self.sync_managed_launch_signal(terminal_id);
            self.state.mark_session_dirty();
            self.schedule_session_save();
            if let Some((ws_idx, pane_id)) = self.terminal_location(terminal_id) {
                self.emit_pane_updated(ws_idx, pane_id);
            }
        }
        self.finish_in_flight(terminal_id);

        let (Some(terminal), Some(runtime)) = (
            self.state.terminals.get(terminal_id),
            self.terminal_runtimes.get(terminal_id),
        ) else {
            return changed;
        };
        let Some(kind) = terminal.managed_agent_kind() else {
            // Wait for a submission first: it decides what is still held.
            if self
                .startup_launches
                .get(terminal_id)
                .is_some_and(|launch| launch.in_flight.is_none())
            {
                self.fail_startup(terminal_id, now);
                return true;
            }
            return changed;
        };
        let pending = terminal.managed_agent_launch_pending();
        let dialog = terminal.state == AgentState::Blocked;
        let dialog_on_screen = dialog
            || terminal.detected_agent == Some(kind) && runtime.screen_shows_agent_blocked(kind);
        if pending {
            runtime.startup_hold().mode = if dialog_on_screen {
                HoldMode::PassNew
            } else {
                HoldMode::Hold
            };
            changed |= self.advance_trust(terminal_id, pending, now);
            let refuse = dialog && !self.trust_pending(terminal_id);
            self.answer_waiting_tasks(terminal_id, refuse, now);
        } else if dialog_on_screen {
            runtime.startup_hold().mode = HoldMode::PassNew;
            changed |= self.advance_trust(terminal_id, pending, now);
            self.answer_waiting_tasks(terminal_id, dialog, now);
        } else {
            changed |= self.advance_trust(terminal_id, pending, now);
            changed |= self.drain_startup(terminal_id);
            // A task still waiting out the message gap must not leave its
            // caller waiting past what its client will read.
            if self.startup_launches.contains_key(terminal_id) {
                self.answer_waiting_tasks(terminal_id, false, now);
            }
        }
        changed
    }

    /// Answers the callers that should not wait for the launch any longer.
    fn answer_waiting_tasks(&mut self, terminal_id: &TerminalId, dialog: bool, now: Instant) {
        let Some(runtime) = self.terminal_runtimes.get(terminal_id) else {
            return;
        };
        let mut blocked = Vec::new();
        let mut held = Vec::new();
        runtime.startup_hold().retain_tasks(|task| {
            let Some(reply) = &task.reply else {
                return true;
            };
            if dialog && !reply.hold_until_ready {
                blocked.extend(task.reply.take());
                return false;
            }
            let waited_long =
                !reply.waits && now.saturating_duration_since(reply.since) >= HELD_ANSWER_AFTER;
            if reply.hold_until_ready && (dialog || waited_long) {
                held.extend(task.reply.take());
            }
            true
        });
        for reply in blocked {
            let response = super::api::agent_blocked_up_front(reply.id.clone(), "starting agent");
            answer(reply, response);
        }
        for reply in held {
            let response = self.held_response(reply.id.clone(), terminal_id);
            answer(reply, response);
        }
    }

    /// Types the command of a launch whose shell is now ready.
    fn type_launch_command(&mut self, terminal_id: &TerminalId, now: Instant) -> bool {
        let (Some(launch), Some(terminal), Some(runtime)) = (
            self.startup_launches.get_mut(terminal_id),
            self.state.terminals.get_mut(terminal_id),
            self.terminal_runtimes.get(terminal_id),
        ) else {
            return false;
        };
        if !terminal.managed_agent_awaiting_shell() || launch.command.is_none() {
            return false;
        }
        let (idle, at_prompt) = sample_shell(runtime);
        if !launch.shell.observe(idle, at_prompt, now) {
            return false;
        }
        let (Some(shell_name), Some(kind)) = (
            super::agents::available_shell_name(runtime),
            terminal.managed_agent_kind(),
        ) else {
            return false;
        };
        let argv = launch.command.take().unwrap_or_default();
        let Some(command) = crate::platform::interactive_shell_command(&argv, &shell_name) else {
            tracing::warn!("agent arguments cannot be encoded for the pane's shell");
            terminal.clear_agent_name();
            return true;
        };
        let (draft, typed_at) = {
            let draft = runtime.input_draft();
            let text = (!draft.unknown).then(|| draft.text.clone());
            (text.filter(|text| !text.is_empty()), draft.last_input)
        };
        let mut bytes = vec![0x7f; draft.as_ref().map_or(0, |draft| draft.chars().count())];
        bytes.extend_from_slice(&encode_api_submission(runtime, &command));

        terminal.managed_shell_ready(now, AGENT_START_SETTLE_DELAY);
        if crate::detect::manifest::has_startup(kind) {
            terminal.require_managed_startup_evidence();
        }
        // Set before the command is typed, so the detector sees the process start.
        runtime.set_managed_launch_deadline(terminal.managed_startup_deadline());
        if let Err(err) = runtime.try_send_bytes(Bytes::from(bytes)) {
            tracing::warn!(err = %err, "failed to type the agent command");
            terminal.clear_agent_name();
            return true;
        }
        if let Some(trust) = &mut launch.trust {
            trust.command_typed(runtime);
        }
        if let Some(draft) = draft {
            runtime.input_draft().text.clear();
            // Behind a kept line, which is older.
            runtime.startup_hold().insert(
                usize::from(launch.kept_line),
                HeldInput::Text(draft),
                typed_at.unwrap_or(now),
            );
        }
        true
    }

    fn finish_in_flight(&mut self, terminal_id: &TerminalId) {
        let Some(launch) = self.startup_launches.get_mut(terminal_id) else {
            return;
        };
        let result = match &launch.in_flight {
            None => return,
            Some(InFlight::Typed { completion, .. }) => completion.try_recv(),
            Some(InFlight::Task { submission, .. }) => submission.completion.try_recv(),
        };
        let result = match result {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(std::io::Error::other("pty actor closed")),
        };
        let Some(in_flight) = launch.in_flight.take() else {
            return;
        };
        let Some(runtime) = self.terminal_runtimes.get(terminal_id) else {
            return;
        };
        let became_blocked = result
            .as_ref()
            .is_err_and(crate::pty::enter_guard::is_agent_became_blocked);
        let nothing_typed = result
            .as_ref()
            .is_err_and(crate::pty::enter_guard::is_agent_blocked_before_typing);
        match in_flight {
            InFlight::Typed { mut items, .. } => {
                // Enter is the last item; it waits for the dialog to be answered.
                let enter = became_blocked.then(|| items.pop()).flatten();
                if nothing_typed {
                    let mut hold = runtime.startup_hold();
                    for (at, item) in items.into_iter().rev() {
                        hold.push_front(item, at);
                    }
                    return;
                }
                if let Err(err) = &result {
                    tracing::warn!(err = %err, "held input was not submitted");
                }
                for (at, item) in &items {
                    note_written(runtime, *at, item);
                }
                if let Some((at, enter)) = enter {
                    runtime.startup_hold().push_front(enter, at);
                }
            }
            InFlight::Task {
                mut submission,
                mut task,
            } => {
                // The task sits unsent in the input and Enter was withheld. The
                // person's draft, lifted for it, is typed back once the dialog
                // is gone; the next prompt lifts both.
                if became_blocked {
                    if let Some(draft) = submission.draft.take() {
                        runtime
                            .startup_hold()
                            .push_front(HeldInput::Text(draft), Instant::now());
                    }
                }
                let draft = submission.draft.clone();
                let failed = result.is_err();
                let response = submission.complete(Some(result), "starting agent");
                if nothing_typed {
                    runtime
                        .startup_hold()
                        .push_front(HeldInput::Task(task), Instant::now());
                    return;
                }
                if let (false, Some(draft)) = (failed, draft) {
                    // The person's draft goes back, unsent.
                    match runtime.try_send_bytes(Bytes::from(draft.clone())) {
                        Ok(()) => runtime.input_draft().note_programmatic_text(&draft),
                        Err(err) => tracing::warn!(err = %err, "could not restore a draft"),
                    }
                }
                let more = runtime.startup_hold().has_tasks();
                let text = task.text.clone();
                if let Some(reply) = task.reply.take() {
                    let response = if failed {
                        response
                    } else {
                        self.submitted_response(reply.id.clone(), terminal_id, response)
                    };
                    answer(reply, response);
                }
                // With Enter withheld the text is in the input: the record
                // stays held, which reads as in doubt, and is not typed again.
                if !became_blocked {
                    let state = if failed {
                        AgentStartupTask::Failed
                    } else {
                        AgentStartupTask::Sent
                    };
                    self.settle_checkout_task(terminal_id, &text, state);
                }
                if failed {
                    self.set_startup_task(terminal_id, AgentStartupTask::Failed);
                } else if !more {
                    self.set_startup_task(terminal_id, AgentStartupTask::Sent);
                }
            }
        }
    }

    /// The success answer of a held task: the server restored the draft itself.
    fn submitted_response(&self, id: String, terminal_id: &TerminalId, fallback: String) -> String {
        match self
            .terminal_location(terminal_id)
            .and_then(|(ws_idx, pane_id)| self.agent_info(ws_idx, pane_id))
        {
            Some(agent) => super::api::encode_success(
                id,
                ResponseResult::AgentPrompted {
                    agent,
                    draft: None,
                    held: false,
                },
            ),
            None => fallback,
        }
    }

    /// Writes what is held, in order, then lets input through again.
    fn drain_startup(&mut self, terminal_id: &TerminalId) -> bool {
        let mut changed = false;
        loop {
            if self
                .startup_launches
                .get(terminal_id)
                .is_none_or(|launch| launch.in_flight.is_some())
            {
                return changed;
            }
            let Some(runtime) = self.terminal_runtimes.get(terminal_id) else {
                return changed;
            };
            let front_is_task = {
                let mut hold = runtime.startup_hold();
                if hold.is_empty() {
                    // Decided and switched under one lock.
                    hold.mode = HoldMode::Direct;
                    drop(hold);
                    self.startup_launches.remove(terminal_id);
                    return changed;
                }
                matches!(hold.front(), Some(HeldInput::Task(_)))
            };
            let progressed = if front_is_task {
                self.submit_held_task(terminal_id)
            } else {
                self.write_held_input(terminal_id)
            };
            if !progressed {
                return changed;
            }
            changed = true;
        }
    }

    /// Writes held input up to the next task or Enter. `false` to retry later.
    fn write_held_input(&mut self, terminal_id: &TerminalId) -> bool {
        let (Some(launch), Some(terminal), Some(runtime)) = (
            self.startup_launches.get_mut(terminal_id),
            self.state.terminals.get(terminal_id),
            self.terminal_runtimes.get(terminal_id),
        ) else {
            return false;
        };
        let mut items = Vec::new();
        let mut bytes = Vec::new();
        let mut enter = None;
        {
            let mut hold = runtime.startup_hold();
            while !matches!(hold.front(), Some(HeldInput::Task(_)) | None) {
                let Some((at, item)) = hold.pop() else {
                    break;
                };
                let encoded = encode_held(runtime, &item);
                let submits = is_enter(&item);
                items.push((at, item));
                if submits {
                    enter = Some(encoded);
                    break;
                }
                bytes.extend_from_slice(&encoded);
            }
        }
        // Text and its Enter go as one submission: an agent reads an Enter that
        // arrives with the text as part of a paste.
        let submission = match (enter, terminal.managed_agent_kind()) {
            (Some(enter), Some(kind)) if !bytes.is_empty() => {
                let guard = runtime.agent_prompt_enter_guard(kind, terminal.blocked_signal());
                let delay = super::api::submit_delay(bytes.len());
                runtime
                    .queue_user_input_submission(
                        Bytes::from(bytes),
                        Bytes::from(enter),
                        delay,
                        None,
                        Some(guard),
                    )
                    .map(Some)
                    .map_err(|err| err.to_string())
            }
            (enter, _) => {
                bytes.extend(enter.into_iter().flatten());
                if bytes.is_empty() {
                    Ok(None)
                } else {
                    runtime
                        .try_send_bytes(Bytes::from(bytes))
                        .map(|()| None)
                        .map_err(|err| err.to_string())
                }
            }
        };
        match submission {
            Ok(Some(completion)) => {
                launch.in_flight = Some(InFlight::Typed { completion, items });
                true
            }
            Ok(None) => {
                for (at, item) in &items {
                    note_written(runtime, *at, item);
                }
                true
            }
            Err(err) => {
                tracing::debug!(err = %err, "held input waits for the pty");
                let mut hold = runtime.startup_hold();
                for (at, item) in items.into_iter().rev() {
                    hold.push_front(item, at);
                }
                false
            }
        }
    }

    /// Submits the task at the front through the `agent.prompt` path. `false`
    /// to retry later.
    fn submit_held_task(&mut self, terminal_id: &TerminalId) -> bool {
        let Some(pane_id) = self
            .terminal_location(terminal_id)
            .and_then(|(ws_idx, pane_id)| self.public_pane_id(ws_idx, pane_id))
        else {
            return false;
        };
        let Some(runtime) = self.terminal_runtimes.get(terminal_id) else {
            return false;
        };
        let Some((at, HeldInput::Task(mut task))) = runtime.startup_hold().pop() else {
            return false;
        };
        let params = AgentPromptParams {
            target: pane_id,
            text: task.text.clone(),
            wait: None,
            hold_until_ready: false,
        };
        let id = task
            .reply
            .as_ref()
            .map_or_else(|| "startup-task".to_owned(), |reply| reply.id.clone());
        let submitted =
            self.validate_agent_prompt(id, &params)
                .and_then(|validated: ValidatedAgentPrompt| {
                    self.submit_agent_prompt(validated, &params, true)
                });
        let response = match submitted {
            Ok(submission) => {
                if let Some(launch) = self.startup_launches.get_mut(terminal_id) {
                    launch.in_flight = Some(InFlight::Task {
                        submission: Box::new(submission),
                        task,
                    });
                }
                return true;
            }
            Err(response) => response,
        };
        let Some(runtime) = self.terminal_runtimes.get(terminal_id) else {
            return false;
        };
        match error_code(&response).as_deref() {
            Some(
                "agent_prompt_busy" | "agent_prompt_cooldown" | "agent_blocked" | "agent_not_ready",
            ) => {
                runtime.startup_hold().push_front(HeldInput::Task(task), at);
                false
            }
            Some("agent_user_typing") => {
                let mut hold = runtime.startup_hold();
                hold.push_front(HeldInput::Task(task), at);
                if hold.has_typed() {
                    hold.typed_first();
                    true
                } else {
                    // The person's draft is in the way: they type, the task waits.
                    hold.mode = HoldMode::Direct;
                    false
                }
            }
            _ => {
                if let Some(reply) = task.reply.take() {
                    answer(reply, response);
                }
                self.settle_checkout_task(terminal_id, &task.text, AgentStartupTask::Failed);
                self.set_startup_task(terminal_id, AgentStartupTask::Failed);
                true
            }
        }
    }

    /// The launch failed: nothing held is lost and nothing runs by itself.
    /// Waiting callers hear it now; the rest becomes one line, kept until it
    /// can be pasted without reaching a dialog, while new input passes.
    fn fail_startup(&mut self, terminal_id: &TerminalId, now: Instant) {
        self.startup_launches.remove(terminal_id);
        let mut line = String::new();
        let mut waiting = Vec::new();
        let mut had_task = false;
        let mut unsent = Vec::new();
        if let Some(runtime) = self.terminal_runtimes.get(terminal_id) {
            let mut hold = runtime.startup_hold();
            hold.mode = HoldMode::Direct;
            while let Some((_, mut item)) = hold.pop() {
                if let HeldInput::Task(task) = &mut item {
                    had_task = true;
                    unsent.push(task.text.clone());
                    // A caller still waiting keeps its text and hears why.
                    if let Some(reply) = task.reply.take() {
                        waiting.push(reply);
                        continue;
                    }
                }
                append_to_line(&mut line, &item);
            }
            let line = inert_line(&line);
            if !line.is_empty() {
                hold.push_front(HeldInput::Paste(line), now);
                self.startup_returns
                    .insert(terminal_id.clone(), StartupReturn::new(now));
            }
            drop(hold);
            runtime.set_managed_launch_deadline(None);
            runtime.set_managed_startup_observing(false);
        }
        for reply in waiting {
            let response = super::api::encode_error(
                reply.id.clone(),
                "agent_not_ready",
                "the agent did not start; the prompt was not sent",
            );
            answer(reply, response);
        }
        for text in unsent {
            self.settle_checkout_task(terminal_id, &text, AgentStartupTask::Failed);
        }
        if had_task {
            self.set_startup_task(terminal_id, AgentStartupTask::Failed);
        }
    }

    /// Pastes the kept line, without Enter, once the shell is back at its
    /// prompt or the pane's agent shows its input screen.
    fn return_held(&mut self, terminal_id: &TerminalId, now: Instant) {
        if self.terminal_location(terminal_id).is_none() {
            self.startup_returns.remove(terminal_id);
            return;
        }
        let (Some(held), Some(terminal), Some(runtime)) = (
            self.startup_returns.get_mut(terminal_id),
            self.state.terminals.get(terminal_id),
            self.terminal_runtimes.get(terminal_id),
        ) else {
            self.startup_returns.remove(terminal_id);
            return;
        };
        if now < held.next_check {
            return;
        }
        held.next_check = now + RETURN_CHECK;
        let (idle, at_prompt) = held.sample(runtime);
        // Without a foreground process group, a detected agent says it is busy.
        let shell_ready = held.shell.observe(idle, at_prompt, now)
            && (cfg!(unix) || terminal.detected_agent.is_none());
        let agent_ready = terminal.detected_agent.is_some_and(|agent| {
            terminal.state == AgentState::Idle
                && !runtime.screen_shows_agent_blocked(agent)
                // Without startup evidence an unknown dialog can look idle.
                && crate::detect::manifest::has_startup(agent)
                && runtime.screen_shows_startup(agent)
        });
        if !shell_ready && !agent_ready {
            return;
        }
        let item = runtime.startup_hold().pop();
        if let Some((at, HeldInput::Paste(line))) = item {
            if let Err(err) = runtime.try_send_paste(line.clone()) {
                tracing::warn!(err = %err, "could not return held input yet");
                runtime
                    .startup_hold()
                    .push_front(HeldInput::Paste(line), at);
                return;
            }
            runtime.input_draft().note_programmatic_text(&line);
        }
        self.startup_returns.remove(terminal_id);
    }

    /// Before a live handoff: callers cannot be answered by the next server.
    #[cfg(unix)]
    pub(crate) fn release_startup_callers(&mut self) {
        let terminals: Vec<TerminalId> = self.startup_launches.keys().cloned().collect();
        for terminal_id in terminals {
            let Some(runtime) = self.terminal_runtimes.get(&terminal_id) else {
                continue;
            };
            let held: Vec<TaskReply> = runtime
                .startup_hold()
                .waiting_tasks()
                .filter_map(|task| task.reply.take())
                .collect();
            for reply in held {
                let response = self.held_response(reply.id.clone(), &terminal_id);
                answer(reply, response);
            }
            let submitting = match self
                .startup_launches
                .get_mut(&terminal_id)
                .and_then(|launch| launch.in_flight.as_mut())
            {
                Some(InFlight::Task { task, .. }) => task.reply.take(),
                _ => None,
            };
            if let Some(reply) = submitting {
                let response = super::api::encode_error(
                    reply.id.clone(),
                    "agent_prompt_failed",
                    "the server was replaced while the prompt was being submitted",
                );
                answer(reply, response);
            }
        }
    }

    /// What the next server needs for this pane. Nothing is taken: the handoff
    /// may still be rolled back.
    #[cfg(unix)]
    pub(crate) fn handoff_startup(&self, terminal_id: &TerminalId) -> Option<HandoffStartup> {
        let terminal = self.state.terminals.get(terminal_id)?;
        let launch = self.startup_launches.get(terminal_id);
        let returning = self.startup_returns.contains_key(terminal_id);
        if launch.is_none() && !returning && terminal.startup_task.is_none() {
            return None;
        }
        let mut state = HandoffStartup {
            launch: terminal.handoff_launch(Instant::now()),
            command: launch.and_then(|launch| launch.command.clone()),
            returning,
            startup_task: terminal.startup_task,
            ..Default::default()
        };
        // A submission under way is not carried: it must not be typed twice.
        if let Some(InFlight::Task { submission, .. }) =
            launch.and_then(|launch| launch.in_flight.as_ref())
        {
            state.startup_task = Some(AgentStartupTask::Failed);
            state
                .items
                .extend(submission.draft.clone().map(HandoffHeld::Text));
        }
        if let Some(runtime) = self.terminal_runtimes.get(terminal_id) {
            let hold = runtime.startup_hold();
            state.mode = hold.mode;
            state
                .items
                .extend(hold.iter().filter_map(HeldInput::to_handoff));
        }
        Some(state)
    }

    #[cfg(unix)]
    pub(crate) fn adopt_handoff_startup(
        &mut self,
        terminal_id: &TerminalId,
        state: HandoffStartup,
        now: Instant,
    ) {
        let (Some(terminal), Some(runtime)) = (
            self.state.terminals.get_mut(terminal_id),
            self.terminal_runtimes.get(terminal_id),
        ) else {
            return;
        };
        let agent_ran = state
            .launch
            .as_ref()
            .is_some_and(crate::terminal::state::HandoffLaunch::agent_ran);
        if let Some(launch) = state.launch {
            terminal.restore_handoff_launch(launch, now, AGENT_START_SETTLE_DELAY);
        }
        terminal.startup_task = state.startup_task;
        let pending = terminal.managed_agent_launch_pending();
        let held = {
            let mut hold = runtime.startup_hold();
            for item in state.items.into_iter().filter_map(HeldInput::from_handoff) {
                if hold.push(item, now).is_err() {
                    tracing::warn!("held input over the limit was not carried");
                }
            }
            !hold.is_empty()
        };
        if state.returning {
            if held {
                self.startup_returns.insert(
                    terminal_id.clone(),
                    StartupReturn::new(now + HANDOFF_SETTLE),
                );
            }
        } else if pending || held {
            // Only a tracked launch may hold input: nothing else would let go.
            runtime.startup_hold().mode = state.mode;
            self.startup_launches.insert(
                terminal_id.clone(),
                StartupLaunch {
                    command: state.command,
                    not_before: Some(now + HANDOFF_SETTLE),
                    agent_ran,
                    ..Default::default()
                },
            );
        } else {
            return;
        }
        self.startup_deadline = Some(now);
        self.sync_managed_launch_signal(terminal_id);
    }

    /// The pane is gone, and with it what was held.
    fn drop_startup(&mut self, terminal_id: &TerminalId) {
        // A task of this launch that is not being submitted never reached an
        // agent that still exists, so it can be sent again. The queue itself
        // may be gone with the pane's runtime.
        if self
            .startup_launches
            .get(terminal_id)
            .is_some_and(|launch| !matches!(launch.in_flight, Some(InFlight::Task { .. })))
        {
            self.checkout_records.fail_held(&terminal_id.to_string());
        }
        self.startup_returns.remove(terminal_id);
        let launch = self.startup_launches.remove(terminal_id);
        let mut waiting = Vec::new();
        if let Some(StartupLaunch {
            in_flight: Some(InFlight::Task { mut task, .. }),
            ..
        }) = launch
        {
            waiting.extend(task.reply.take());
        }
        if let Some(runtime) = self.terminal_runtimes.get(terminal_id) {
            waiting.extend(
                runtime
                    .startup_hold()
                    .waiting_tasks()
                    .filter_map(|task| task.reply.take()),
            );
        }
        for reply in waiting {
            let response = super::api::encode_error(
                reply.id.clone(),
                "agent_not_found",
                "the agent's pane is gone",
            );
            answer(reply, response);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::api::schema::{
        AgentSendKeysParams, AgentStartParams, ErrorResponse, Method, PaneSendKeysParams,
        PaneSendTextParams, Request, SuccessResponse,
    };
    use crate::detect::Agent;
    use tokio::sync::mpsc::Receiver as PtyReceiver;

    /// One pane with a channel in place of its PTY.
    pub(crate) struct Fixture {
        pub(crate) app: App,
        pub(crate) rx: PtyReceiver<Bytes>,
        pub(crate) pane_id: String,
        pub(crate) terminal_id: TerminalId,
        pub(crate) written: Vec<u8>,
        pub(crate) started: Instant,
    }

    impl Fixture {
        pub(crate) fn new() -> Self {
            let (_api_tx, api_rx) = tokio::sync::mpsc::unbounded_channel();
            let mut app = App::new(
                &crate::config::Config::default(),
                crate::app::AppPolicy::TEST,
                None,
                api_rx,
                crate::api::EventHub::default(),
            );
            app.state.workspaces = vec![crate::workspace::Workspace::test_new("agent")];
            app.state.ensure_test_terminals();
            app.state.active = Some(0);
            app.state.selected = 0;
            app.state.msg_config.min_gap_secs = 0;
            let root = app.state.workspaces[0].tabs[0].root_pane;
            let terminal_id = app.state.workspaces[0].tabs[0].panes[&root]
                .attached_terminal_id
                .clone();
            let (runtime, rx) = TerminalRuntime::test_with_channel(80, 24);
            app.terminal_runtimes.insert(terminal_id.clone(), runtime);
            let pane_id = app.public_pane_id(0, root).expect("public pane id");
            Self {
                app,
                rx,
                pane_id,
                terminal_id,
                written: Vec::new(),
                started: Instant::now(),
            }
        }

        pub(crate) fn request(&mut self, method: Method) -> String {
            self.app.handle_api_request(Request {
                id: "t".into(),
                method,
            })
        }

        pub(crate) fn ok(&mut self, method: Method) {
            let response = self.request(method);
            serde_json::from_str::<SuccessResponse>(&response).expect(&response);
        }

        pub(crate) fn start(&mut self, kind: &str, wait_for_shell: bool, prompt: Option<&str>) {
            let pane_id = self.pane_id.clone();
            self.ok(Method::AgentStart(AgentStartParams {
                trust: false,
                name: "reviewer".into(),
                kind: kind.into(),
                pane_id,
                args: Vec::new(),
                timeout_ms: Some(60_000),
                wait_for_shell,
                prompt: prompt.map(str::to_owned),
                checkout: None,
            }));
            // Ticks count from the launch, however long a busy machine took.
            self.started = Instant::now();
        }

        pub(crate) fn send_text(&mut self, text: &str) {
            let pane_id = self.pane_id.clone();
            self.ok(Method::PaneSendText(PaneSendTextParams {
                pane_id,
                text: text.into(),
            }));
        }

        pub(crate) fn send_keys(&mut self, keys: &[&str]) {
            let pane_id = self.pane_id.clone();
            self.ok(Method::PaneSendKeys(PaneSendKeysParams {
                pane_id,
                keys: keys.iter().map(|key| (*key).to_owned()).collect(),
            }));
        }

        pub(crate) fn typed(&mut self, text: &str) {
            let runtime = self.runtime();
            let held = runtime
                .hold_input(|| HeldInput::Text(text.into()))
                .expect("room");
            if !held {
                runtime
                    .try_send_bytes(Bytes::copy_from_slice(text.as_bytes()))
                    .expect("write");
            }
        }

        pub(crate) fn prompt(
            &mut self,
            text: &str,
            hold_until_ready: bool,
        ) -> std::sync::mpsc::Receiver<String> {
            let (respond_to, response) = std::sync::mpsc::channel();
            assert!(self.app.handle_deferred_agent_api_request(
                Request {
                    id: "p".into(),
                    method: Method::AgentPrompt(AgentPromptParams {
                        target: "reviewer".into(),
                        text: text.into(),
                        wait: None,
                        hold_until_ready,
                    }),
                },
                respond_to,
            ));
            response
        }

        pub(crate) fn runtime(&self) -> &TerminalRuntime {
            self.app
                .terminal_runtimes
                .get(&self.terminal_id)
                .expect("runtime")
        }

        pub(crate) fn detect(&mut self, agent: Agent, state: AgentState) {
            self.app
                .state
                .terminals
                .get_mut(&self.terminal_id)
                .expect("terminal")
                .set_detected_state(Some(agent), state);
        }

        pub(crate) fn terminal(&self) -> &crate::terminal::TerminalState {
            &self.app.state.terminals[&self.terminal_id]
        }

        pub(crate) fn writes(&mut self) -> Vec<Bytes> {
            let writes: Vec<Bytes> = std::iter::from_fn(|| self.rx.try_recv().ok()).collect();
            for write in &writes {
                self.written.extend_from_slice(write);
            }
            writes
        }

        pub(crate) fn output(&mut self) -> String {
            self.writes();
            String::from_utf8_lossy(&std::mem::take(&mut self.written)).into_owned()
        }

        /// Runs the app's tick at `after` the start until everything held is out.
        pub(crate) fn deliver(&mut self, after: Duration) {
            let give_up = Instant::now() + Duration::from_secs(10);
            while !self.app.startup_launches.is_empty() {
                assert!(Instant::now() < give_up, "held input was never delivered");
                self.app.advance_startups(self.started + after);
                self.writes();
                std::thread::sleep(Duration::from_millis(10));
            }
            self.writes();
        }

        /// An agent without `[startup]` is ready once idle past the settle delay.
        pub(crate) fn become_ready(&mut self) {
            self.detect(Agent::OpenCode, AgentState::Idle);
            self.deliver(Duration::from_secs(4));
        }

        pub(crate) fn tick(&mut self, after: Duration) {
            self.app.advance_startups(self.started + after);
        }

        pub(crate) fn seconds(&mut self, range: std::ops::Range<u64>) {
            for second in range {
                self.tick(Duration::from_secs(second));
            }
        }

        pub(crate) fn shell_sample(&mut self, sample: (bool, bool)) {
            self.app
                .startup_returns
                .get_mut(&self.terminal_id)
                .expect("kept input")
                .shell_sample = Some(sample);
        }
    }

    const COMMAND: &str = "opencode\r";

    #[tokio::test]
    async fn typed_api_and_task_input_are_delivered_in_order() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        assert_eq!(pane.output(), COMMAND);

        pane.typed("ab");
        pane.send_text("cd");
        let response = pane.prompt("task", false);
        pane.typed("ef");
        pane.tick(Duration::from_secs(1));
        assert_eq!(pane.output(), "", "nothing reaches a starting agent");
        assert!(response.try_recv().is_err());

        pane.become_ready();
        // The draft is lifted for the task and typed back before what followed.
        assert_eq!(pane.output(), "abcd\x7f\x7f\x7f\x7ftask\rabcdef");
        let response: SuccessResponse =
            serde_json::from_str(&response.try_recv().expect("answered")).expect("success");
        assert!(matches!(
            response.result,
            ResponseResult::AgentPrompted {
                draft: None,
                held: false,
                ..
            }
        ));
        // Direct again.
        pane.typed("g");
        assert_eq!(pane.output(), "g");
    }

    #[tokio::test]
    async fn new_input_cannot_overtake_input_still_held_once_ready() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        pane.output();
        pane.typed("first");
        pane.send_keys(&["enter"]);
        pane.detect(Agent::OpenCode, AgentState::Idle);
        // Ready, with the submission of the first line still in flight.
        pane.tick(Duration::from_secs(4));
        assert!(pane.terminal().managed_agent_interactive_ready());
        pane.typed("second");
        pane.deliver(Duration::from_secs(4));
        assert_eq!(pane.output(), "first\rsecond");
    }

    #[tokio::test]
    async fn interrupts_pass_while_everything_else_is_held() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        pane.output();
        pane.send_keys(&["a", "ctrl+c", "b"]);
        assert_eq!(pane.output(), "\x03");
        pane.ok(Method::AgentSendKeys(AgentSendKeysParams {
            target: "reviewer".into(),
            keys: vec!["ctrl+d".into(), "z".into()],
        }));
        assert_eq!(pane.output(), "\x04");
        pane.become_ready();
        assert_eq!(pane.output(), "abz");
    }

    #[tokio::test]
    async fn a_dialog_takes_new_input_while_held_input_waits_for_ready() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        pane.output();
        pane.typed("held");
        let refused = pane.prompt("refused", false);
        let response = pane.prompt("waiting", false);
        assert!(refused.try_recv().is_err());

        pane.detect(Agent::OpenCode, AgentState::Blocked);
        pane.tick(Duration::from_secs(1));
        for waiting in [refused, response] {
            let error: ErrorResponse =
                serde_json::from_str(&waiting.try_recv().expect("answered")).expect("error");
            assert_eq!(error.error.code, "agent_blocked");
        }
        let error: ErrorResponse =
            serde_json::from_str(&pane.prompt("no", false).try_recv().expect("answered"))
                .expect("error");
        assert_eq!(error.error.code, "agent_blocked");
        let held: SuccessResponse =
            serde_json::from_str(&pane.prompt("later", true).try_recv().expect("answered"))
                .expect("success");
        assert!(matches!(
            held.result,
            ResponseResult::AgentPrompted { held: true, .. }
        ));
        pane.typed("1");
        pane.send_keys(&["enter"]);
        assert_eq!(pane.output(), "1\r", "the dialog gets new input only");

        pane.become_ready();
        assert_eq!(pane.output(), "held\x7f\x7f\x7f\x7flater\rheld");
        assert_eq!(pane.terminal().startup_task, Some(AgentStartupTask::Sent));
    }

    #[tokio::test]
    async fn a_failed_launch_leaves_held_input_on_the_line_without_running_it() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, Some("do it\nnow"));
        pane.output();
        pane.typed("echo one");
        pane.send_keys(&["enter"]);
        pane.send_text("two\nthree\r");
        let response = pane.prompt("mine", false);

        pane.tick(Duration::from_secs(61));
        let error: ErrorResponse =
            serde_json::from_str(&response.try_recv().expect("answered")).expect("error");
        assert_eq!(error.error.code, "agent_not_ready");
        assert!(pane.app.startup_launches.is_empty());
        assert_eq!(pane.terminal().agent_name, None);
        assert_eq!(pane.terminal().startup_task, Some(AgentStartupTask::Failed));
        pane.seconds(62..72);
        assert_eq!(pane.writes(), [Bytes::from("do it now echo one two three")]);
        assert!(pane.app.startup_returns.is_empty());
    }

    #[tokio::test]
    async fn a_failed_launch_with_its_process_running_returns_nothing_until_the_shell_is_back() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        pane.output();
        pane.typed("1");
        pane.tick(Duration::from_secs(61));
        // Something still owns the foreground and the screen says nothing.
        pane.shell_sample((false, false));
        pane.seconds(62..90);
        assert_eq!(pane.output(), "", "it could be a dialog");
        pane.typed("new");
        pane.send_keys(&["enter"]);
        assert_eq!(pane.output(), "new\r", "new input passes straight through");
        pane.shell_sample((true, true));
        pane.seconds(90..95);
        assert_eq!(pane.writes(), [Bytes::from("1")]);
        assert_eq!(pane.app.startup_deadline, None);
    }

    #[tokio::test]
    async fn kept_input_does_not_reach_an_agent_that_only_looks_idle() {
        for (kind, agent, returned) in [
            ("opencode", Agent::OpenCode, ""),
            ("claude", Agent::Claude, ""),
        ] {
            let mut pane = Fixture::new();
            pane.start(kind, false, None);
            pane.output();
            pane.typed("1");
            pane.tick(Duration::from_secs(61));
            pane.shell_sample((false, false));
            pane.output();
            pane.detect(agent, AgentState::Idle);
            pane.seconds(62..66);
            assert_eq!(pane.output(), returned, "{kind}");
        }
    }

    #[tokio::test]
    async fn a_second_start_puts_the_kept_line_first_and_does_not_submit_it() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        pane.typed("kept");
        pane.send_keys(&["enter"]);
        pane.tick(Duration::from_secs(61));
        pane.shell_sample((false, false));
        pane.tick(Duration::from_secs(62));
        pane.output();

        pane.start("opencode", false, Some("task"));
        assert!(pane.app.startup_returns.is_empty());
        assert_eq!(pane.output(), COMMAND);
        pane.become_ready();
        // Pasted as a draft, lifted for the task and typed back unsent.
        assert_eq!(pane.output(), "kept \x7f\x7f\x7f\x7f\x7ftask\rkept ");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_handoff_carries_held_input_and_delivers_it_once() {
        let mut old = Fixture::new();
        old.start("opencode", true, Some("task"));
        old.typed("hi");
        old.send_keys(&["enter"]);
        let waiting = old.prompt("more", false);
        old.app.release_startup_callers();
        let held: SuccessResponse =
            serde_json::from_str(&waiting.try_recv().expect("answered")).expect("success");
        assert!(matches!(
            held.result,
            ResponseResult::AgentPrompted { held: true, .. }
        ));
        let state = old
            .app
            .handoff_startup(&old.terminal_id)
            .expect("something to carry");
        let state = serde_json::from_value(serde_json::to_value(state).expect("serialize"))
            .expect("deserialize");

        let mut new = Fixture::new();
        new.app
            .adopt_handoff_startup(&new.terminal_id, state, new.started);
        assert!(new.terminal().managed_agent_awaiting_shell());
        assert_eq!(new.terminal().agent_name.as_deref(), Some("reviewer"));
        assert_eq!(new.terminal().startup_task, Some(AgentStartupTask::Held));
        new.tick(Duration::from_secs(1));
        assert_eq!(new.output(), "", "panes are redrawn first");
        for sample in 0..10 {
            new.tick(Duration::from_millis(4_000 + sample * 100));
        }
        assert_eq!(new.output(), COMMAND);
        new.detect(Agent::OpenCode, AgentState::Idle);
        new.deliver(Duration::from_secs(10));
        assert_eq!(new.output(), "task\rhi\rmore\r");
        assert_eq!(new.terminal().startup_task, Some(AgentStartupTask::Sent));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_handoff_at_a_startup_dialog_keeps_the_task_behind_it() {
        let mut old = Fixture::new();
        old.start("claude", false, Some("task"));
        old.detect(Agent::Claude, AgentState::Blocked);
        old.tick(Duration::from_secs(1));
        let state = old
            .app
            .handoff_startup(&old.terminal_id)
            .expect("something to carry");

        let mut new = Fixture::new();
        new.app
            .adopt_handoff_startup(&new.terminal_id, state, new.started);
        new.seconds(1..3600);
        assert_eq!(new.output(), "", "the dialog may stay up for hours");
        new.detect(Agent::Claude, AgentState::Idle);
        new.app
            .state
            .terminals
            .get_mut(&new.terminal_id)
            .expect("terminal")
            .observe_managed_startup(true);
        new.deliver(Duration::from_secs(3600));
        assert_eq!(new.output(), "task\r");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_handoff_with_nothing_left_to_hold_lets_input_through() {
        let mut new = Fixture::new();
        let state = HandoffStartup {
            mode: HoldMode::Hold,
            ..Default::default()
        };
        new.app
            .adopt_handoff_startup(&new.terminal_id, state, new.started);
        new.typed("x");
        assert_eq!(new.output(), "x");
    }

    #[tokio::test]
    async fn a_second_start_waiting_for_the_shell_keeps_the_kept_line_first() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        pane.typed("kept ");
        pane.tick(Duration::from_secs(61));
        pane.shell_sample((false, false));
        pane.output();
        // Typed at the shell since.
        pane.runtime().input_draft().note_text("ls");
        pane.start("opencode", true, None);
        for sample in 0..10 {
            pane.tick(Duration::from_millis(sample * 100));
        }
        assert_eq!(pane.output(), "\x7f\x7fopencode\r");
        pane.become_ready();
        assert_eq!(pane.output(), "kept ls");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_handoff_carries_the_line_of_a_failed_launch() {
        let mut old = Fixture::new();
        old.start("opencode", false, Some("do it"));
        old.tick(Duration::from_secs(61));
        let state = old
            .app
            .handoff_startup(&old.terminal_id)
            .expect("something to carry");

        let mut new = Fixture::new();
        new.app
            .adopt_handoff_startup(&new.terminal_id, state, new.started);
        assert_eq!(new.terminal().startup_task, Some(AgentStartupTask::Failed));
        new.seconds(1..15);
        assert_eq!(new.output(), "do it");
        assert!(new.app.startup_launches.is_empty());
    }

    #[tokio::test]
    async fn held_tasks_wait_out_the_message_gap_instead_of_being_refused() {
        let mut pane = Fixture::new();
        pane.app.state.msg_config.min_gap_secs = 1;
        pane.start("opencode", false, Some("one"));
        let second = pane.prompt("two", false);
        pane.output();
        pane.become_ready();
        assert_eq!(pane.output(), "one\rtwo\r");
        let response = second.try_recv().expect("answered");
        serde_json::from_str::<SuccessResponse>(&response).expect(&response);
    }

    #[tokio::test]
    async fn a_caller_is_answered_while_its_task_waits_out_the_gap() {
        let mut pane = Fixture::new();
        pane.app.state.msg_config.min_gap_secs = 60;
        pane.start("opencode", false, Some("one"));
        let second = pane.prompt("two", true);
        pane.detect(Agent::OpenCode, AgentState::Idle);
        let give_up = Instant::now() + Duration::from_secs(10);
        while pane.terminal().startup_task != Some(AgentStartupTask::Held)
            || pane.runtime().input_draft().last_prompt_at.is_none()
        {
            assert!(Instant::now() < give_up, "the first task was not sent");
            pane.tick(Duration::from_secs(4));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(second.try_recv().is_err());
        pane.tick(Duration::from_secs(20));
        let response: SuccessResponse =
            serde_json::from_str(&second.try_recv().expect("answered")).expect("success");
        assert!(matches!(
            response.result,
            ResponseResult::AgentPrompted { held: true, .. }
        ));
    }

    #[tokio::test]
    async fn keys_and_pastes_from_a_client_are_held_and_interrupts_pass() {
        use crate::protocol::ClientPaneInputEvent;
        let mut pane = Fixture::new();
        pane.start("opencode", false, None);
        pane.output();
        let key = |c, modifiers| {
            ClientPaneInputEvent::from_terminal_key(TerminalKey::new(KeyCode::Char(c), modifiers))
                .expect("pane input")
        };
        crate::server::pane_input::test_apply_client_pane_input_events(
            pane.runtime(),
            &[
                key('a', KeyModifiers::NONE),
                key('c', KeyModifiers::CONTROL),
                ClientPaneInputEvent::Paste("bc".into()),
            ],
        )
        .expect("input");
        assert_eq!(pane.output(), "\x03");
        assert_eq!(pane.runtime().input_draft().text, "");
        pane.become_ready();
        assert_eq!(pane.output(), "abc");
        assert_eq!(pane.runtime().input_draft().text, "abc");
    }

    #[tokio::test]
    async fn the_start_prompt_is_delivered_exactly_once() {
        let mut pane = Fixture::new();
        pane.start("opencode", false, Some("do it"));
        assert_eq!(pane.terminal().startup_task, Some(AgentStartupTask::Held));
        pane.become_ready();
        pane.tick(Duration::from_secs(5));
        assert_eq!(pane.output(), format!("{COMMAND}do it\r"));
        assert_eq!(pane.terminal().startup_task, Some(AgentStartupTask::Sent));
    }

    #[tokio::test]
    async fn a_start_waits_for_the_shell_and_lifts_what_was_typed_there() {
        let mut pane = Fixture::new();
        pane.runtime().input_draft().note_text("ls");
        pane.start("opencode", true, Some("task"));
        assert!(pane.terminal().managed_agent_awaiting_shell());
        pane.typed("x");
        assert_eq!(pane.output(), "", "the command waits for the shell");

        // A test runtime has no line editor: ten spaced idle samples.
        for sample in 0..10 {
            pane.tick(Duration::from_millis(sample * 100));
        }
        assert_eq!(pane.output(), "\x7f\x7fopencode\r");
        assert!(!pane.terminal().managed_agent_awaiting_shell());

        pane.become_ready();
        // The line typed early is still the person's unsent draft.
        assert_eq!(pane.output(), "ls\x7f\x7ftask\rlsx");
    }

    #[tokio::test]
    async fn an_agent_with_startup_evidence_holds_input_until_it_is_seen() {
        let mut pane = Fixture::new();
        pane.start("claude", false, None);
        pane.output();
        pane.typed("hi");
        pane.detect(Agent::Claude, AgentState::Idle);
        pane.tick(Duration::from_secs(5));
        assert_eq!(pane.output(), "");
        pane.app
            .state
            .terminals
            .get_mut(&pane.terminal_id)
            .expect("terminal")
            .observe_managed_startup(true);
        pane.deliver(Duration::from_secs(5));
        assert_eq!(pane.output(), "hi");
    }

    #[test]
    fn a_shell_at_its_prompt_is_ready_at_once() {
        assert!(ShellReadiness::default().observe(true, true, Instant::now()));
    }

    #[test]
    fn a_shell_without_a_line_editor_needs_spaced_idle_samples() {
        let start = Instant::now();
        let mut readiness = ShellReadiness::default();
        // Polls every 20 ms: the tenth sample 100 ms apart lands at 900 ms.
        let ready_at = (0..100)
            .map(|poll| Duration::from_millis(poll * 20))
            .find(|at| readiness.observe(true, false, start + *at));
        assert_eq!(ready_at, Some(Duration::from_millis(900)));

        // A busy poll starts the count again.
        assert!(!readiness.observe(false, false, start));
        assert!(!readiness.observe(true, false, start + Duration::from_secs(2)));
    }

    #[cfg(unix)]
    #[test]
    fn idle_shell_means_the_shell_alone_owns_the_foreground() {
        assert!(shell_is_alone(10, 10, &[10]));
        // rc files running a helper in its own process group (seen with zsh startup)
        assert!(!shell_is_alone(10, 20, &[20, 21]));
        // rc subshells in the shell's own group
        assert!(!shell_is_alone(10, 10, &[30, 10]));
        assert!(!shell_is_alone(10, 10, &[]));
    }

    #[test]
    fn returned_input_is_one_line_that_cannot_run() {
        assert_eq!(
            inert_line("echo a\r\necho\tb\n\x1b[Ac\x03\x7f\r"),
            "echo a echo b c"
        );
    }
}
