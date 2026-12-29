//! Answers the folder trust prompt of an agent klark is starting, when
//! `agent_trust` allows it. Only for a pending launch, for one dialog, never
//! after anything else was written to the pane, and only by reading: one key,
//! then the screen again. Only a new start with `--trust` begins anew.
//!
//! Claude builds its dialog twice: about 150 ms after it is first drawn the
//! marker is back on "No, exit", and an Enter in between is lost or taken for
//! that row. So a key is sent only to a dialog that has stopped changing, and
//! the marker going back is not the end.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use bytes::Bytes;

use super::api_helpers::encode_api_keys;
use super::App;
use crate::agent_trust::{AgentProcess, TrustDialog, TrustRequest};
use crate::api::schema::AgentTrustAnswer;
use crate::config::AutoTrust;
use crate::detect::manifest::{TrustDialogSpec, TrustPath};
use crate::detect::{Agent, AgentState};
use crate::terminal::{TerminalId, TerminalRuntime};

/// How long the dialog must look the same before it gets a key.
const SETTLE: Duration = Duration::from_millis(250);
/// How long a key may take to show on screen.
const KEY_TIMEOUT: Duration = Duration::from_secs(2);
/// Keys for one dialog, those the agent dropped included.
const MAX_KEYS: u8 = 6;
/// How long an accepted dialog may stay on screen and still count as ours.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

/// The trust prompt of one launch.
pub(crate) struct TrustLaunch {
    spec: TrustDialogSpec,
    kind: Agent,
    forced: bool,
    new_folder: Option<PathBuf>,
    /// The pane's write count after klark's last write; `None` until the launch
    /// command is typed. Any other write ends this.
    writes: Option<u64>,
    phase: Phase,
    /// Stands in for the process a test runtime does not have.
    #[cfg(test)]
    pub(crate) probe: Option<AgentProcess>,
}

enum Phase {
    Watching,
    /// Trust stores are read off the main loop.
    Deciding {
        answer: Receiver<Option<AgentTrustAnswer>>,
        dialog: TrustDialog,
    },
    /// Moving the marker to the accepting row, then Enter.
    Selecting(Selection),
    /// Enter was sent. The dialog comes back when the agent dropped it.
    Answered {
        selection: Selection,
        at: Instant,
    },
    Over,
}

struct Selection {
    answer: AgentTrustAnswer,
    /// The dialog as last seen, and since when it looks like that.
    dialog: TrustDialog,
    since: Instant,
    /// When a key was sent that does not show yet.
    sent: Option<Instant>,
    keys: u8,
}

impl Selection {
    /// Takes in what the screen shows; `false` when it is not this dialog.
    fn observe(&mut self, seen: Option<TrustDialog>, now: Instant) -> bool {
        let Some(seen) = seen else { return false };
        if seen.variant != self.dialog.variant || seen.paths != self.dialog.paths {
            return false;
        }
        if seen.highlighted != self.dialog.highlighted {
            self.dialog = seen;
            self.since = now;
            self.sent = None;
        }
        true
    }
}

impl TrustLaunch {
    /// `None` when this launch is never to be answered.
    pub(crate) fn new(
        kind: Agent,
        mode: AutoTrust,
        forced: bool,
        new_folder: Option<PathBuf>,
    ) -> Option<Self> {
        if mode == AutoTrust::Off && !forced {
            return None;
        }
        Some(Self {
            spec: crate::detect::manifest::trust_dialog(kind)?,
            kind,
            forced,
            new_folder,
            writes: None,
            phase: Phase::Watching,
            #[cfg(test)]
            probe: None,
        })
    }

    /// The launch command has just been typed.
    pub(crate) fn command_typed(&mut self, runtime: &TerminalRuntime) {
        self.writes = Some(runtime.user_writes());
    }

    fn undisturbed(&self, runtime: &TerminalRuntime) -> bool {
        self.writes == Some(runtime.user_writes())
    }

    fn read(&self, runtime: &TerminalRuntime) -> Option<TrustDialog> {
        crate::agent_trust::read_dialog(&self.spec, &runtime.detection_text())
    }

    /// Whether klark may still be about to answer a dialog that is up.
    pub(crate) fn pending(&self, runtime: &TerminalRuntime) -> bool {
        match self.phase {
            Phase::Watching => self.undisturbed(runtime) && self.read(runtime).is_some(),
            Phase::Deciding { .. } | Phase::Selecting(_) | Phase::Answered { .. } => true,
            Phase::Over => false,
        }
    }

    pub(crate) fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Deciding { .. } | Phase::Selecting(_) | Phase::Answered { .. }
        )
    }

    /// Whether Enter was sent and the dialog has yet to close.
    fn closing(&self) -> bool {
        matches!(self.phase, Phase::Answered { .. })
    }

    /// Sends one named key, if the agent still owns the pane.
    fn send(&mut self, runtime: &TerminalRuntime, key: &str) -> bool {
        if !self.undisturbed(runtime) || !super::agents::runtime_hosts_agent(runtime, self.kind) {
            return false;
        }
        let Ok(encoded) = encode_api_keys(runtime, &[key.to_owned()]) else {
            return false;
        };
        if let Err(err) = runtime.try_send_bytes(Bytes::from(encoded.concat())) {
            tracing::warn!(err = %err, "could not answer a trust prompt");
            return false;
        }
        // Counted, not read back: a key from the person since the check above
        // must still show.
        self.writes = self.writes.map(|writes| writes + 1);
        true
    }

    /// Starts reading whether the folder may be trusted.
    fn decide(
        &self,
        mode: AutoTrust,
        runtime: &TerminalRuntime,
        shown: Vec<(TrustPath, String)>,
    ) -> Option<Receiver<Option<AgentTrustAnswer>>> {
        let request = TrustRequest {
            store: self.spec.store,
            mode,
            forced: self.forced,
            new_folder: self.new_folder.clone(),
        };
        #[cfg(test)]
        let known = self.probe.clone();
        #[cfg(not(test))]
        let known: Option<AgentProcess> = None;
        let pid = if known.is_some() {
            None
        } else {
            Some(agent_pid(runtime, self.kind)?)
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = crate::thread_spawn::spawn_named("klark-agent-trust", move || {
            let answer = known
                .or_else(|| pid.and_then(crate::agent_trust::read_agent_process))
                .and_then(|process| crate::agent_trust::decide(&request, &process, &shown));
            let _ = tx.send(answer);
        });
        match spawned {
            Ok(_) => Some(rx),
            Err(err) => {
                tracing::warn!(err = %err, "could not check folder trust");
                None
            }
        }
    }

    /// One step. Returns the answer when the dialog has closed on it.
    fn advance(
        &mut self,
        mode: AutoTrust,
        runtime: &TerminalRuntime,
        blocked: bool,
        now: Instant,
    ) -> Option<AgentTrustAnswer> {
        if matches!(self.phase, Phase::Over) || self.writes.is_none() {
            return None;
        }
        if !self.undisturbed(runtime) {
            self.phase = Phase::Over;
            return None;
        }
        let mut answered = None;
        let phase = std::mem::replace(&mut self.phase, Phase::Over);
        self.phase = match phase {
            Phase::Watching => match self.read(runtime) {
                None => Phase::Watching,
                Some(dialog) => match self.decide(mode, runtime, dialog.paths.clone()) {
                    Some(answer) => Phase::Deciding { answer, dialog },
                    None => Phase::Over,
                },
            },
            Phase::Deciding { answer, dialog } => match answer.try_recv() {
                Err(TryRecvError::Empty) => Phase::Deciding { answer, dialog },
                Ok(Some(answer)) if self.read(runtime).as_ref() == Some(&dialog) => {
                    Phase::Selecting(Selection {
                        answer,
                        dialog,
                        since: now,
                        sent: None,
                        keys: 0,
                    })
                }
                _ => Phase::Over,
            },
            Phase::Selecting(mut selection) => {
                let accept = self.spec.variants.get(selection.dialog.variant)?.accept;
                let waited = |since| now.saturating_duration_since(since);
                if !selection.observe(self.read(runtime), now) {
                    Phase::Over
                } else if let Some(at) = selection.sent {
                    // The key has not shown yet.
                    if waited(at) < KEY_TIMEOUT {
                        Phase::Selecting(selection)
                    } else {
                        Phase::Over
                    }
                } else if waited(selection.since) < SETTLE {
                    Phase::Selecting(selection)
                } else if selection.keys >= MAX_KEYS {
                    Phase::Over
                } else {
                    let row = selection.dialog.highlighted;
                    let key = match row.cmp(&accept) {
                        std::cmp::Ordering::Less => "down",
                        std::cmp::Ordering::Greater => "up",
                        std::cmp::Ordering::Equal => "enter",
                    };
                    selection.keys += 1;
                    // Read once more: Enter on any other row could quit.
                    if self.read(runtime).as_ref() != Some(&selection.dialog)
                        || !self.send(runtime, key)
                    {
                        Phase::Over
                    } else if row == accept {
                        Phase::Answered { selection, at: now }
                    } else {
                        selection.sent = Some(now);
                        Phase::Selecting(selection)
                    }
                }
            }
            Phase::Answered { mut selection, at } => {
                let accept = self.spec.variants.get(selection.dialog.variant)?.accept;
                let seen = self.read(runtime);
                if selection.observe(seen.clone(), now) && selection.dialog.highlighted != accept {
                    // Built again before it took the Enter.
                    Phase::Selecting(selection)
                } else if seen.is_some() || blocked || runtime.screen_shows_agent_blocked(self.kind)
                {
                    if now.saturating_duration_since(at) < CLOSE_TIMEOUT {
                        Phase::Answered { selection, at }
                    } else {
                        Phase::Over
                    }
                } else {
                    // Gone. With the agent gone too, it was not accepted.
                    if super::agents::runtime_hosts_agent(runtime, self.kind) {
                        answered = Some(selection.answer);
                    }
                    Phase::Over
                }
            }
            Phase::Over => Phase::Over,
        };
        answered
    }
}

/// The pid of the foreground process that is this agent.
fn agent_pid(runtime: &TerminalRuntime, kind: Agent) -> Option<u32> {
    let job = crate::detect::foreground_job(runtime.child_pid()?)?;
    crate::detect::identify_agent_process_in_job(&job)
        .filter(|(agent, _, _)| *agent == kind)
        .map(|(_, _, pid)| pid)
        .or_else(|| {
            job.processes
                .iter()
                .find(|process| crate::platform::process_agent_hint(process.pid) == Some(kind))
                .map(|process| process.pid)
        })
}

impl App {
    /// Gives a launch that `agent.start` just registered its trust prompt. The
    /// first launch in a workspace takes the folder made for it.
    pub(super) fn arm_trust(
        &mut self,
        terminal_id: &TerminalId,
        ws_idx: usize,
        kind: Agent,
        forced: bool,
        command_typed: bool,
    ) {
        let new_folder = self
            .state
            .workspaces
            .get(ws_idx)
            .and_then(|workspace| self.new_folders.remove(&workspace.id));
        let mut trust = TrustLaunch::new(kind, self.state.auto_trust, forced, new_folder);
        if let (true, Some(trust), Some(runtime)) = (
            command_typed,
            trust.as_mut(),
            self.terminal_runtimes.get(terminal_id),
        ) {
            trust.command_typed(runtime);
        }
        if let Some(launch) = self.startup_launches.get_mut(terminal_id) {
            launch.trust = trust;
        }
    }

    /// `--trust` for an agent already started and still pending: a new decision
    /// of the caller, so a dialog left to the person is looked at again.
    pub(super) fn force_trust(&mut self, terminal_id: &TerminalId) {
        let mode = self.state.auto_trust;
        let (Some(launch), Some(kind), Some(runtime)) = (
            self.startup_launches.get_mut(terminal_id),
            self.state
                .terminals
                .get(terminal_id)
                .and_then(|terminal| terminal.managed_agent_kind()),
            self.terminal_runtimes.get(terminal_id),
        ) else {
            return;
        };
        if launch.trust.as_ref().is_some_and(TrustLaunch::busy) {
            return;
        }
        // Before the command is typed there is no count to compare with yet.
        let typed = !launch.awaits_command();
        let previous = launch.trust.take();
        let new_folder = previous.as_ref().and_then(|trust| trust.new_folder.clone());
        let mut trust = TrustLaunch::new(kind, mode, true, new_folder);
        if let Some(trust) = &mut trust {
            if typed {
                trust.command_typed(runtime);
            }
            #[cfg(test)]
            {
                trust.probe = previous.and_then(|trust| trust.probe);
            }
        }
        launch.trust = trust;
        self.startup_deadline = Some(Instant::now());
    }

    pub(crate) fn trust_pending(&self, terminal_id: &TerminalId) -> bool {
        let trust = self
            .startup_launches
            .get(terminal_id)
            .and_then(|launch| launch.trust.as_ref());
        match (trust, self.terminal_runtimes.get(terminal_id)) {
            (Some(trust), Some(runtime)) => trust.pending(runtime),
            _ => false,
        }
    }

    /// Moves the trust prompt of a launch on. Once the launch is no longer
    /// `pending`, only to see an accepted dialog close.
    pub(super) fn advance_trust(
        &mut self,
        terminal_id: &TerminalId,
        pending: bool,
        now: Instant,
    ) -> bool {
        let mode = self.state.auto_trust;
        let (Some(trust), Some(terminal), Some(runtime)) = (
            self.startup_launches
                .get_mut(terminal_id)
                .and_then(|launch| launch.trust.as_mut()),
            self.state.terminals.get_mut(terminal_id),
            self.terminal_runtimes.get(terminal_id),
        ) else {
            return false;
        };
        if !pending && !trust.closing() {
            return false;
        }
        let blocked = terminal.state == AgentState::Blocked;
        let Some(answer) = trust.advance(mode, runtime, blocked, now) else {
            return false;
        };
        tracing::info!(reason = ?answer, "answered an agent's folder trust prompt");
        terminal.trust_answered = Some(answer);
        if let Some((ws_idx, pane_id)) = self.terminal_location(terminal_id) {
            self.emit_pane_updated(ws_idx, pane_id);
        }
        true
    }
}

#[cfg(test)]
#[path = "startup_trust_tests.rs"]
mod tests;
