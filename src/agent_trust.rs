//! When klark may answer an agent's folder trust prompt, and what that prompt
//! looks like. A security boundary: anything unknown, unreadable or ambiguous
//! is `None`, and the dialog stays for the person.
//!
//! Only files are read; nothing is run in the folder and nothing is written.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::api::schema::AgentTrustAnswer;
use crate::config::AutoTrust;
use crate::detect::manifest::{TrustDialogSpec, TrustPath, TrustStore, TrustVariant};

/// The most read of a trust store; `~/.claude.json` grows with use.
const MAX_STORE_BYTES: u64 = 16 << 20;
const MAX_GIT_FILE_BYTES: u64 = 4096;
const ENV_NAMES: [&str; 3] = ["HOME", "CLAUDE_CONFIG_DIR", "CODEX_HOME"];

/// The variables of the agent process's own environment that matter here.
#[derive(Debug, Clone, Default)]
pub(crate) struct AgentEnv {
    pub(crate) home: Option<PathBuf>,
    pub(crate) claude_config_dir: Option<OsString>,
    pub(crate) codex_home: Option<OsString>,
}

/// What is known of the running agent.
#[derive(Debug, Clone)]
pub(crate) struct AgentProcess {
    pub(crate) cwd: PathBuf,
    /// `None` when its environment cannot be read.
    pub(crate) env: Option<AgentEnv>,
}

/// Reads the facts of process `pid`; `None` without a working folder.
pub(crate) fn read_agent_process(pid: u32) -> Option<AgentProcess> {
    let cwd = crate::platform::process_cwd(pid)?;
    let env = crate::platform::process_env_values(pid, &ENV_NAMES).map(|values| {
        let mut values = values.into_iter();
        let mut next = || values.next().flatten();
        AgentEnv {
            home: next().map(PathBuf::from).filter(|home| home.is_absolute()),
            claude_config_dir: next(),
            codex_home: next(),
        }
    });
    Some(AgentProcess { cwd, env })
}

/// One launch asking to be answered.
#[derive(Debug, Clone)]
pub(crate) struct TrustRequest {
    pub(crate) store: TrustStore,
    pub(crate) mode: AutoTrust,
    /// The launch had `--trust`.
    pub(crate) forced: bool,
    /// The folder klark created for this launch.
    pub(crate) new_folder: Option<PathBuf>,
}

/// Why `process` may be trusted, given the paths its dialog shows. Each must be
/// the folder it names, whatever the setting or `--trust` says, so that what is
/// accepted is never wider than the repository of the folder it works in.
pub(crate) fn decide(
    request: &TrustRequest,
    process: &AgentProcess,
    shown: &[(TrustPath, String)],
) -> Option<AgentTrustAnswer> {
    let folder = process.cwd.canonicalize().ok().filter(|dir| dir.is_dir())?;
    let home = process.env.as_ref().and_then(|env| env.home.as_deref());
    let main = main_checkout(&folder);
    for (slot, path) in shown {
        let expected = match slot {
            TrustPath::Folder => &folder,
            TrustPath::Repo => main.as_ref()?,
        };
        if !is_folder(path, home, expected) {
            return None;
        }
    }
    if request.forced {
        return Some(AgentTrustAnswer::Flag);
    }
    if request.mode == AutoTrust::Off {
        return None;
    }
    if request
        .new_folder
        .as_ref()
        .is_some_and(|new| *new == folder && is_still_new(&folder))
    {
        return Some(AgentTrustAnswer::NewFolder);
    }
    if request.mode == AutoTrust::All {
        return Some(AgentTrustAnswer::All);
    }
    let main = main?;
    is_trusted(request.store, process.env.as_ref()?, &main, &folder)
        .then_some(AgentTrustAnswer::KnownWorktree)
}

/// Whether the path a dialog shows names `folder`. A shortened path does not.
fn is_folder(shown: &str, home: Option<&Path>, folder: &Path) -> bool {
    let path = match (shown.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home.to_path_buf(),
        (Some(rest), Some(home)) => match rest.strip_prefix(['/', '\\']) {
            Some(rest) => home.join(rest),
            None => return false,
        },
        (Some(_), None) => return false,
        (None, _) => PathBuf::from(shown),
    };
    path.is_absolute() && path.canonicalize().is_ok_and(|path| path == folder)
}

fn read_small_file(path: &Path, limit: u64) -> Option<String> {
    // Checked first: opening a pipe would block.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= limit).then_some(text)
}

fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The main checkout of the git worktree whose root is `folder` (canonical),
/// when each side names the other.
fn main_checkout(folder: &Path) -> Option<PathBuf> {
    let dot_git = folder.join(".git");
    if !std::fs::symlink_metadata(&dot_git).ok()?.is_file() {
        return None;
    }
    let text = read_small_file(&dot_git, MAX_GIT_FILE_BYTES)?;
    let target = text
        .strip_prefix("gitdir: ")?
        .trim_end_matches(['\r', '\n']);
    let admin = folder.join(target).canonicalize().ok()?;
    let worktrees = admin.parent()?;
    let common = worktrees.parent()?;
    if worktrees.file_name()? != "worktrees" || common.file_name()? != ".git" {
        return None;
    }
    let main = common.parent()?;
    if !is_real_dir(common) || !is_real_dir(worktrees) || !is_real_dir(&admin) {
        return None;
    }
    let back = read_small_file(&admin.join("gitdir"), MAX_GIT_FILE_BYTES)?;
    let back = admin.join(back.trim_end_matches(['\r', '\n']));
    if back.file_name()? != ".git" || back.parent()?.canonicalize().ok()? != folder {
        return None;
    }
    let commondir = read_small_file(&admin.join("commondir"), MAX_GIT_FILE_BYTES)?;
    let named = admin
        .join(commondir.trim_end_matches(['\r', '\n']))
        .canonicalize()
        .ok()?;
    (named == common).then(|| main.to_path_buf())
}

/// Whether `folder` still holds nothing but, at most, an empty `git init`.
fn is_still_new(folder: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        if entry.file_name() != ".git" || !is_empty_git_dir(&entry.path()) {
            return false;
        }
    }
    true
}

fn is_empty_git_dir(git: &Path) -> bool {
    const ENTRIES: [&str; 8] = [
        "HEAD",
        "branches",
        "config",
        "description",
        "hooks",
        "info",
        "objects",
        "refs",
    ];
    // What `git init` itself writes; anything else could run a program.
    const CONFIG_KEYS: [&str; 7] = [
        "repositoryformatversion",
        "filemode",
        "bare",
        "logallrefupdates",
        "ignorecase",
        "precomposeunicode",
        "symlinks",
    ];
    if !is_real_dir(git) {
        return false;
    }
    let Ok(mut entries) = std::fs::read_dir(git) else {
        return false;
    };
    let known = entries.all(|entry| {
        entry.is_ok_and(|entry| ENTRIES.iter().any(|name| entry.file_name() == *name))
    });
    let plain_config =
        read_small_file(&git.join("config"), MAX_GIT_FILE_BYTES).is_some_and(|text| {
            text.lines().map(str::trim).all(|line| {
                line.is_empty()
                    || line == "[core]"
                    || line
                        .split_once('=')
                        .is_some_and(|(key, _)| CONFIG_KEYS.contains(&key.trim()))
            })
        });
    known
        && plain_config
        && holds_no_files(&git.join("objects"), 0)
        && holds_no_files(&git.join("refs"), 0)
        && only_sample_hooks(&git.join("hooks"))
}

fn holds_no_files(dir: &Path, depth: u8) -> bool {
    if depth > 3 || !is_real_dir(dir) {
        return false;
    }
    std::fs::read_dir(dir).is_ok_and(|mut entries| {
        entries.all(|entry| entry.is_ok_and(|entry| holds_no_files(&entry.path(), depth + 1)))
    })
}

fn only_sample_hooks(dir: &Path) -> bool {
    if std::fs::symlink_metadata(dir).is_err() {
        return true;
    }
    is_real_dir(dir)
        && std::fs::read_dir(dir).is_ok_and(|mut entries| {
            entries.all(|entry| {
                entry.is_ok_and(|entry| entry.file_name().to_string_lossy().ends_with(".sample"))
            })
        })
}

/// A config folder named by a variable: unset means the default, and a value
/// that is not an absolute path is not guessed at.
fn config_dir(variable: Option<&OsString>, default: PathBuf) -> Option<PathBuf> {
    match variable {
        None => Some(default),
        Some(value) => Some(PathBuf::from(value)).filter(|dir| dir.is_absolute()),
    }
}

/// Whether `key`, a path an agent recorded, is `folder` (canonical). Only paths
/// ending in the same name are resolved, so unrelated folders are not touched.
fn names_folder(key: &str, folder: &Path) -> bool {
    let key = Path::new(key);
    key.is_absolute()
        && key.file_name() == folder.file_name()
        && key.canonicalize().is_ok_and(|key| key == folder)
}

/// Whether the agent records `main` itself as trusted. A trusted parent folder
/// is not counted.
fn is_trusted(store: TrustStore, env: &AgentEnv, main: &Path, folder: &Path) -> bool {
    let Some(home) = env.home.as_deref() else {
        return false;
    };
    match store {
        TrustStore::Claude => claude_trusts(env, home, main),
        TrustStore::Codex => codex_trusts(env, home, main, folder),
        TrustStore::Agy => agy_trusts(home, main),
    }
}

fn claude_trusts(env: &AgentEnv, home: &Path, main: &Path) -> bool {
    let store = match &env.claude_config_dir {
        None => home.join(".claude.json"),
        Some(dir) => match config_dir(Some(dir), PathBuf::new()) {
            Some(dir) => dir.join(".claude.json"),
            None => return false,
        },
    };
    let Some(json) = read_small_file(&store, MAX_STORE_BYTES)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return false;
    };
    let Some(projects) = json["projects"].as_object() else {
        return false;
    };
    let mut entries = projects
        .iter()
        .filter(|(key, _)| names_folder(key, main))
        .map(|(_, project)| project["hasTrustDialogAccepted"].as_bool() == Some(true))
        .peekable();
    // Two spellings of the folder that disagree are not an answer.
    entries.peek().is_some() && entries.all(|trusted| trusted)
}

fn codex_trusts(env: &AgentEnv, home: &Path, main: &Path, folder: &Path) -> bool {
    let Some(dir) = config_dir(env.codex_home.as_ref(), home.join(".codex")) else {
        return false;
    };
    let Some(config) = read_small_file(&dir.join("config.toml"), MAX_STORE_BYTES)
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
    else {
        return false;
    };
    let Some(projects) = config.get("projects").and_then(toml::Value::as_table) else {
        return false;
    };
    let level = |project: &toml::Value| {
        project
            .get("trust_level")
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    // The worktree itself marked otherwise is the person's answer.
    if projects.iter().any(|(key, project)| {
        names_folder(key, folder) && level(project).is_some_and(|level| level != "trusted")
    }) {
        return false;
    }
    let mut entries = projects
        .iter()
        .filter(|(key, _)| names_folder(key, main))
        .map(|(_, project)| level(project).as_deref() == Some("trusted"))
        .peekable();
    entries.peek().is_some() && entries.all(|trusted| trusted)
}

fn agy_trusts(home: &Path, main: &Path) -> bool {
    let store = home.join(".gemini/antigravity-cli/settings.json");
    read_small_file(&store, MAX_STORE_BYTES)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|json| json["trustedWorkspaces"].as_array().cloned())
        .is_some_and(|folders| {
            folders
                .iter()
                .filter_map(serde_json::Value::as_str)
                .any(|folder| names_folder(folder, main))
        })
}

/// A trust dialog on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrustDialog {
    /// Which of the manifest's variants it is.
    pub(crate) variant: usize,
    /// The paths it shows, joined where they wrapped.
    pub(crate) paths: Vec<(TrustPath, String)>,
    /// The option the marker is on.
    pub(crate) highlighted: usize,
}

/// Reads the dialog when the screen ends with exactly what `spec` describes.
pub(crate) fn read_dialog(spec: &TrustDialogSpec, screen: &str) -> Option<TrustDialog> {
    let mut lines: Vec<&str> = screen
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    // Key hints change their letter case between app versions (agy 1.6.7).
    let is_footer = |line: &str| line.eq_ignore_ascii_case(&spec.footer);
    let last = lines.pop()?;
    if !is_footer(last)
        && !(spec.status_line && is_status_line(spec, last) && is_footer(lines.pop()?))
    {
        return None;
    }
    spec.variants
        .iter()
        .enumerate()
        .find_map(|(index, variant)| read_variant(spec, index, variant, &lines))
}

/// Whether a line under the footer is only the app's status: nothing that
/// could be an option or a question of another dialog.
fn is_status_line(spec: &TrustDialogSpec, line: &str) -> bool {
    let numbered = line
        .trim_start_matches(|ch: char| ch.is_ascii_digit())
        .starts_with(['.', ')'])
        && line.starts_with(|ch: char| ch.is_ascii_digit());
    let option = spec
        .variants
        .iter()
        .flat_map(|variant| &variant.options)
        .any(|option| line.contains(option.as_str()));
    let first = line
        .split(|ch: char| !ch.is_alphanumeric())
        .next()
        .unwrap_or_default();
    !(option
        || numbered
        || line.contains('?')
        || line.starts_with(spec.marker.as_str())
        || line.starts_with(['>', '❯', '›', '○', '●', '['])
        || first.eq_ignore_ascii_case("yes")
        || first.eq_ignore_ascii_case("no"))
}

/// `lines` end with the last option row.
fn read_variant(
    spec: &TrustDialogSpec,
    index: usize,
    variant: &TrustVariant,
    lines: &[&str],
) -> Option<TrustDialog> {
    let (above, rows) = lines.split_at(lines.len().checked_sub(variant.options.len())?);
    let mut highlighted = None;
    for (row_index, (row, option)) in rows.iter().zip(&variant.options).enumerate() {
        match row.strip_prefix(spec.marker.as_str()) {
            Some(marked) if marked.trim_start() == option => {
                if highlighted.replace(row_index).is_some() {
                    return None;
                }
            }
            None if row == option => {}
            _ => return None,
        }
    }
    let highlighted = highlighted?;
    // The nearest start from which every line is accounted for.
    let paths = (0..above.len())
        .rev()
        .find_map(|start| match_lines(&variant.lines, &above[start..]))?;
    Some(TrustDialog {
        variant: index,
        paths,
        highlighted,
    })
}

/// Text compared without spaces, so it matches however it wrapped.
fn squeeze(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// What follows the fixed `text` at the start of `joined`.
fn after_text<'a>(joined: &'a str, text: &str) -> Option<&'a str> {
    let mut rest = joined;
    for expected in text.chars().filter(|ch| !ch.is_whitespace()) {
        rest = rest.trim_start().strip_prefix(expected)?;
    }
    Some(rest.trim_start())
}

/// Matches all of `lines` against all of `items`; the paths shown.
fn match_lines(
    items: &[crate::detect::manifest::TrustLine],
    lines: &[&str],
) -> Option<Vec<(TrustPath, String)>> {
    let Some((item, rest)) = items.split_first() else {
        return lines.is_empty().then(Vec::new);
    };
    let text = squeeze(&item.text);
    let mut joined = String::new();
    for (count, line) in lines.iter().enumerate() {
        joined.push_str(line);
        let after = &lines[count + 1..];
        let Some(slot) = item.path else {
            let seen = squeeze(&joined);
            if seen == text {
                return match_lines(rest, after);
            }
            if !text.starts_with(&seen) {
                return None;
            }
            continue;
        };
        let Some(path) = after_text(&joined, &item.text) else {
            continue;
        };
        // Anything but a path here is a dialog this does not know.
        if !(path.starts_with('/') || path.starts_with('~') || Path::new(path).is_absolute()) {
            continue;
        }
        if let Some(mut found) = match_lines(rest, after) {
            found.insert(0, (slot, path.to_owned()));
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
#[path = "agent_trust_tests.rs"]
pub(crate) mod tests;
