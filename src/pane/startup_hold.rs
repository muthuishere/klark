//! Input kept for an agent that is still starting, in order of arrival.
//!
//! The queue only stores and orders; the app decides when the launch is ready
//! and writes the items (`app/startup.rs`). Nothing is encoded here, so keys
//! follow the terminal modes of the moment they are written.

use std::collections::VecDeque;
use std::time::Instant;

#[cfg(unix)]
use crossterm::event::KeyEventKind;
use crossterm::event::{KeyCode, KeyModifiers};
use serde::{Deserialize, Serialize};

use crate::input::TerminalKey;

/// The most a pane keeps; more is refused like a full PTY queue.
pub(crate) const MAX_HELD_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HoldMode {
    /// New input goes to the PTY.
    #[default]
    Direct,
    /// New input waits behind what is already held.
    Hold,
    /// A dialog is on screen: new input answers it, held input keeps waiting.
    PassNew,
}

/// How the waiting `agent.prompt` request of a held task is answered.
pub(crate) struct TaskReply {
    pub(crate) id: String,
    pub(crate) respond_to: std::sync::mpsc::Sender<String>,
    /// Answer "held" rather than wait, when waiting would not help.
    pub(crate) hold_until_ready: bool,
    /// The caller also waits for the outcome, so "held" answers nothing.
    pub(crate) waits: bool,
    pub(crate) since: Instant,
}

/// A prompt for the agent, submitted through the `agent.prompt` path.
pub(crate) struct HeldTask {
    pub(crate) text: String,
    /// `None` once nobody is waiting: the server owns the task.
    pub(crate) reply: Option<TaskReply>,
}

pub(crate) enum HeldInput {
    /// A key the person pressed.
    Key(TerminalKey),
    /// Text the person typed.
    Text(String),
    /// Text the person pasted.
    Paste(String),
    /// Raw bytes from a direct terminal attach.
    Raw(Vec<u8>),
    /// `pane.send_text`, written as it is.
    ApiText(String),
    /// The text of `pane.send_input`, bracketed if the program asks for it.
    ApiPaste(String),
    /// A key named in an API request.
    ApiKey(String),
    Task(HeldTask),
}

impl HeldInput {
    fn size(&self) -> usize {
        match self {
            Self::Key(_) => 8,
            Self::Text(text)
            | Self::Paste(text)
            | Self::ApiText(text)
            | Self::ApiPaste(text)
            | Self::ApiKey(text) => text.len(),
            Self::Raw(bytes) => bytes.len(),
            Self::Task(task) => task.text.len(),
        }
    }

    /// Ctrl-C, Ctrl-D, Ctrl-Z, Ctrl-\ and what the terminal itself reports are
    /// never held.
    fn passes_through(&self) -> bool {
        fn interrupt(code: KeyCode, modifiers: KeyModifiers) -> bool {
            modifiers.contains(KeyModifiers::CONTROL)
                && !modifiers.contains(KeyModifiers::ALT)
                && matches!(code, KeyCode::Char('c' | 'd' | 'z' | '\\' | '4'))
        }
        fn interrupt_bytes(bytes: &[u8]) -> bool {
            matches!(bytes, [0x03 | 0x04 | 0x1a | 0x1c])
        }
        match self {
            Self::Key(key) => interrupt(key.code, key.modifiers),
            Self::ApiKey(name) => {
                let name = match name.trim() {
                    "C-c" | "c-c" => "ctrl+c",
                    name => name,
                };
                crate::config::parse_key_combo(name)
                    .is_some_and(|(code, modifiers)| interrupt(code, modifiers))
            }
            Self::Text(text) | Self::ApiText(text) => interrupt_bytes(text.as_bytes()),
            // Focus and SGR mouse reports.
            Self::Raw(bytes) => {
                interrupt_bytes(bytes)
                    || matches!(bytes.as_slice(), b"\x1b[I" | b"\x1b[O")
                    || bytes.starts_with(b"\x1b[<")
            }
            Self::Paste(_) | Self::ApiPaste(_) | Self::Task(_) => false,
        }
    }
}

/// A held item as a live handoff carries it. Keys stay keys, so they are
/// encoded for the terminal modes of the moment they are written.
#[cfg(unix)]
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HandoffHeld {
    Key {
        code: String,
        modifiers: u8,
        #[serde(default)]
        release: bool,
        #[serde(default)]
        repeat: bool,
        #[serde(default)]
        shifted: Option<u32>,
        #[serde(default)]
        text: Option<String>,
    },
    Text(String),
    Paste(String),
    Raw(Vec<u8>),
    ApiText(String),
    ApiPaste(String),
    ApiKey(String),
    /// A task nobody is waiting on any more.
    Task(String),
}

#[cfg(unix)]
const NAMED_KEYS: &[(&str, KeyCode)] = &[
    ("enter", KeyCode::Enter),
    ("backspace", KeyCode::Backspace),
    ("tab", KeyCode::Tab),
    ("backtab", KeyCode::BackTab),
    ("esc", KeyCode::Esc),
    ("left", KeyCode::Left),
    ("right", KeyCode::Right),
    ("up", KeyCode::Up),
    ("down", KeyCode::Down),
    ("home", KeyCode::Home),
    ("end", KeyCode::End),
    ("pageup", KeyCode::PageUp),
    ("pagedown", KeyCode::PageDown),
    ("delete", KeyCode::Delete),
    ("insert", KeyCode::Insert),
];

#[cfg(unix)]
impl HeldInput {
    /// `None` for a key with no portable name (media and bare modifier keys).
    pub(crate) fn to_handoff(&self) -> Option<HandoffHeld> {
        Some(match self {
            Self::Key(key) => HandoffHeld::Key {
                code: match key.code {
                    KeyCode::Char(c) => format!("char:{c}"),
                    KeyCode::F(n) => format!("f:{n}"),
                    code => NAMED_KEYS
                        .iter()
                        .find(|(_, named)| *named == code)
                        .map(|(name, _)| (*name).to_owned())?,
                },
                modifiers: key.modifiers.bits(),
                release: key.kind == KeyEventKind::Release,
                repeat: key.kind == KeyEventKind::Repeat,
                shifted: key.shifted_codepoint,
                text: key.generated_text.clone(),
            },
            Self::Text(text) => HandoffHeld::Text(text.clone()),
            Self::Paste(text) => HandoffHeld::Paste(text.clone()),
            Self::Raw(bytes) => HandoffHeld::Raw(bytes.clone()),
            Self::ApiText(text) => HandoffHeld::ApiText(text.clone()),
            Self::ApiPaste(text) => HandoffHeld::ApiPaste(text.clone()),
            Self::ApiKey(name) => HandoffHeld::ApiKey(name.clone()),
            Self::Task(task) => HandoffHeld::Task(task.text.clone()),
        })
    }

    pub(crate) fn from_handoff(item: HandoffHeld) -> Option<Self> {
        Some(match item {
            HandoffHeld::Key {
                code,
                modifiers,
                release,
                repeat,
                shifted,
                text,
            } => {
                let code = if let Some(c) = code.strip_prefix("char:") {
                    KeyCode::Char(c.chars().next()?)
                } else if let Some(n) = code.strip_prefix("f:") {
                    KeyCode::F(n.parse().ok()?)
                } else {
                    NAMED_KEYS.iter().find(|(name, _)| *name == code)?.1
                };
                let mut key = TerminalKey::new(code, KeyModifiers::from_bits_truncate(modifiers));
                key.kind = if release {
                    KeyEventKind::Release
                } else if repeat {
                    KeyEventKind::Repeat
                } else {
                    KeyEventKind::Press
                };
                key.shifted_codepoint = shifted;
                key.generated_text = text;
                Self::Key(key)
            }
            HandoffHeld::Text(text) => Self::Text(text),
            HandoffHeld::Paste(text) => Self::Paste(text),
            HandoffHeld::Raw(bytes) => Self::Raw(bytes),
            HandoffHeld::ApiText(text) => Self::ApiText(text),
            HandoffHeld::ApiPaste(text) => Self::ApiPaste(text),
            HandoffHeld::ApiKey(name) => Self::ApiKey(name),
            HandoffHeld::Task(text) => Self::Task(HeldTask { text, reply: None }),
        })
    }
}

/// The queue is full; nothing was taken.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct HoldFull;

#[derive(Default)]
pub(crate) struct StartupHold {
    pub(crate) mode: HoldMode,
    items: VecDeque<(Instant, HeldInput)>,
    bytes: usize,
}

impl StartupHold {
    /// `Ok(true)`: held. `Ok(false)`: write it now.
    pub(crate) fn offer(&mut self, input: HeldInput, at: Instant) -> Result<bool, HoldFull> {
        if self.mode != HoldMode::Hold || input.passes_through() {
            return Ok(false);
        }
        self.push(input, at)?;
        Ok(true)
    }

    /// Appends whatever the mode is (tasks are held even past a dialog).
    pub(crate) fn push(&mut self, input: HeldInput, at: Instant) -> Result<(), HoldFull> {
        let size = input.size();
        if self.bytes + size > MAX_HELD_BYTES {
            return Err(HoldFull);
        }
        self.bytes += size;
        self.items.push_back((at, input));
        Ok(())
    }

    /// Puts back an item that could not be written, or one typed before it.
    pub(crate) fn push_front(&mut self, input: HeldInput, at: Instant) {
        self.bytes += input.size();
        self.items.push_front((at, input));
    }

    /// Puts an item behind the first `index` ones.
    pub(crate) fn insert(&mut self, index: usize, input: HeldInput, at: Instant) {
        self.bytes += input.size();
        self.items.insert(index.min(self.items.len()), (at, input));
    }

    #[cfg(unix)]
    pub(crate) fn iter(&self) -> impl Iterator<Item = &HeldInput> {
        self.items.iter().map(|(_, input)| input)
    }

    pub(crate) fn pop(&mut self) -> Option<(Instant, HeldInput)> {
        let item = self.items.pop_front()?;
        self.bytes = self.bytes.saturating_sub(item.1.size());
        Some(item)
    }

    pub(crate) fn front(&self) -> Option<&HeldInput> {
        self.items.front().map(|(_, input)| input)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn has_tasks(&self) -> bool {
        self.items
            .iter()
            .any(|(_, input)| matches!(input, HeldInput::Task(_)))
    }

    pub(crate) fn has_typed(&self) -> bool {
        self.items
            .iter()
            .any(|(_, input)| !matches!(input, HeldInput::Task(_)))
    }

    /// Moves typed input ahead of the tasks, keeping each group's order: the
    /// person's own draft is in the way of a task, so they go first.
    pub(crate) fn typed_first(&mut self) {
        let (tasks, typed): (VecDeque<_>, VecDeque<_>) = self
            .items
            .drain(..)
            .partition(|(_, input)| matches!(input, HeldInput::Task(_)));
        self.items = typed;
        self.items.extend(tasks);
    }

    /// The tasks a caller is still waiting on.
    pub(crate) fn waiting_tasks(&mut self) -> impl Iterator<Item = &mut HeldTask> {
        self.items.iter_mut().filter_map(|(_, input)| match input {
            HeldInput::Task(task) if task.reply.is_some() => Some(task),
            _ => None,
        })
    }

    /// Drops the tasks `keep` rejects.
    pub(crate) fn retain_tasks(&mut self, mut keep: impl FnMut(&mut HeldTask) -> bool) {
        self.items.retain_mut(|(_, input)| match input {
            HeldInput::Task(task) => keep(task),
            _ => true,
        });
        self.bytes = self.items.iter().map(|(_, input)| input.size()).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> HeldInput {
        HeldInput::Text(text.into())
    }

    fn drain(hold: &mut StartupHold) -> Vec<String> {
        std::iter::from_fn(|| hold.pop())
            .map(|(_, input)| match input {
                HeldInput::Text(text) | HeldInput::ApiText(text) => text,
                HeldInput::Task(task) => format!("task:{}", task.text),
                _ => "other".into(),
            })
            .collect()
    }

    #[test]
    fn typed_api_and_task_input_keep_their_order_of_arrival() {
        let mut hold = StartupHold {
            mode: HoldMode::Hold,
            ..Default::default()
        };
        let now = Instant::now();
        assert_eq!(hold.offer(text("a"), now), Ok(true));
        assert_eq!(hold.offer(HeldInput::ApiText("b".into()), now), Ok(true));
        hold.push(
            HeldInput::Task(HeldTask {
                text: "c".into(),
                reply: None,
            }),
            now,
        )
        .expect("room");
        assert_eq!(hold.offer(text("d"), now), Ok(true));
        assert_eq!(drain(&mut hold), ["a", "b", "task:c", "d"]);
    }

    #[test]
    fn only_the_holding_mode_takes_new_input() {
        let now = Instant::now();
        let mut hold = StartupHold::default();
        assert_eq!(hold.offer(text("a"), now), Ok(false));
        hold.mode = HoldMode::Hold;
        assert_eq!(hold.offer(text("b"), now), Ok(true));
        hold.mode = HoldMode::PassNew;
        assert_eq!(hold.offer(text("dialog answer"), now), Ok(false));
        assert_eq!(drain(&mut hold), ["b"]);
    }

    #[test]
    fn interrupts_are_never_held() {
        let now = Instant::now();
        let mut hold = StartupHold {
            mode: HoldMode::Hold,
            ..Default::default()
        };
        for c in ['c', 'd', 'z', '\\'] {
            let key = TerminalKey::new(KeyCode::Char(c), KeyModifiers::CONTROL);
            assert_eq!(hold.offer(HeldInput::Key(key), now), Ok(false), "{c}");
        }
        for name in ["ctrl+c", "C-c", "ctrl+d"] {
            assert_eq!(
                hold.offer(HeldInput::ApiKey(name.into()), now),
                Ok(false),
                "{name}"
            );
        }
        assert_eq!(hold.offer(text("\x03"), now), Ok(false));
        assert!(hold.is_empty());
        assert_eq!(hold.offer(HeldInput::ApiKey("enter".into()), now), Ok(true));
    }

    #[cfg(unix)]
    #[test]
    fn keys_survive_a_handoff() {
        let mut shifted = TerminalKey::new(KeyCode::Char('1'), KeyModifiers::SHIFT);
        shifted.shifted_codepoint = Some(u32::from('!'));
        let mut release = TerminalKey::new(KeyCode::Char(':'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        for key in [
            TerminalKey::new(KeyCode::Enter, KeyModifiers::NONE),
            shifted,
            TerminalKey::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            TerminalKey::new(KeyCode::F(5), KeyModifiers::ALT),
            release,
        ] {
            let carried = HeldInput::Key(key.clone()).to_handoff().expect("portable");
            let json = serde_json::to_string(&carried).expect("serialize");
            let carried = serde_json::from_str(&json).expect("deserialize");
            let Some(HeldInput::Key(restored)) = HeldInput::from_handoff(carried) else {
                panic!("a key stays a key: {json}");
            };
            assert_eq!(restored, key);
        }
    }

    #[test]
    fn the_queue_is_bounded() {
        let mut hold = StartupHold {
            mode: HoldMode::Hold,
            ..Default::default()
        };
        let now = Instant::now();
        assert_eq!(hold.offer(text(&"x".repeat(MAX_HELD_BYTES)), now), Ok(true));
        assert_eq!(hold.offer(text("y"), now), Err(HoldFull));
    }
}
