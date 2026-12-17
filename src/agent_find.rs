//! `klark agent find <QUERY>`: repository- and worktree-aware, read-only agent
//! discovery.
//!
//! One query finds the live agents (this machine's sessions and, unless
//! `--local`, the other machines on the hub), the closed agents that can be
//! resumed, and the worktrees of the same repositories that have no agent.
//! Everything is matched on normalised names (`CTX Optimize`, `ctx-optimize`
//! and `ctx_optimize` are one query), ranked, deduplicated on canonical paths
//! and answered as one JSON document with the exact command to reuse each
//! match. It never creates, opens, resumes or messages anything.
//!
//! Everything but `gather` and `run` is pure (or reads plain files) so it is
//! tested without sockets.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Value};

use crate::agent_index::{self, LocalAgent};

// ------------------------------------------------------------------ matching

/// Lowercase ASCII letters and digits only: `CTX Optimize`, `ctx-optimize`,
/// `ctx_optimize` and `ctxoptimize` are all `ctxoptimize`.
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The query split on whitespace, `-`, `_`, `/` and `.`, each part normalised;
/// empty parts dropped. The fallback when no field equals the whole query.
pub fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| c.is_whitespace() || matches!(c, '-' | '_' | '/' | '.'))
        .map(normalize)
        .filter(|t| !t.is_empty())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A live agent: reachable now.
    Agent,
    /// A closed agent that `klark agent resume` can bring back.
    ClosedAgent,
    /// A worktree (or main checkout) of a known repository with no agent.
    Worktree,
}

/// One thing a query can match, before ranking.
#[derive(Debug, Clone)]
pub struct Entry {
    pub kind: Kind,
    pub machine: String,
    pub session: Option<String>,
    pub name: Option<String>,
    pub address: Option<String>,
    /// The live status, or `closed`; none for a worktree.
    pub status: Option<String>,
    pub agent: Option<String>,
    pub repo: Option<String>,
    pub repo_root: Option<String>,
    pub worktree: Option<String>,
    pub branch: Option<String>,
    /// The checkout's top folder (an agent's folder when it is not in git).
    pub path: Option<String>,
    pub title: Option<String>,
    pub conversation_id: Option<String>,
    pub closed_at: u64,
    /// A closed agent whose folder is gone: `klark agent resume` refuses it.
    pub folder_missing: bool,
}

impl Entry {
    fn blank(kind: Kind, machine: &str) -> Entry {
        Entry {
            kind,
            machine: machine.to_string(),
            session: None,
            name: None,
            address: None,
            status: None,
            agent: None,
            repo: None,
            repo_root: None,
            worktree: None,
            branch: None,
            path: None,
            title: None,
            conversation_id: None,
            closed_at: 0,
            folder_missing: false,
        }
    }

    fn folder_name(&self) -> Option<String> {
        self.path
            .as_deref()
            .and_then(|p| Path::new(p).file_name())
            .map(|n| n.to_string_lossy().into_owned())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Matched {
    pub field: String,
    pub how: String,
}

/// One match in the answer.
#[derive(Debug, Clone, Serialize)]
pub struct Match {
    pub kind: Kind,
    pub machine: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// idle, working, blocked, done, unknown, or closed; absent for a worktree.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo_root: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub matched: Matched,
    pub score: u32,
    /// The exact commands that reuse it.
    pub next: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FindResult {
    pub query: String,
    pub normalized: String,
    /// `agent`, `ambiguous`, `reusable` or `not_found`.
    pub outcome: String,
    pub recommended: Option<Match>,
    pub matches: Vec<Match>,
    /// What matched but is left out of `matches`.
    pub skipped: Skipped,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Skipped {
    /// Closed agents that match but cannot be resumed: their folder is gone.
    pub closed_missing_folder: usize,
}

impl FindResult {
    /// Exit status of `klark agent find`: 1 when nothing matched.
    pub fn exit_code(&self) -> i32 {
        i32::from(self.outcome == "not_found")
    }
}

/// The best tier an entry reaches for the query, and the field and manner.
fn score(
    e: &Entry,
    raw: &str,
    nq: &str,
    toks: &[String],
) -> Option<(u32, &'static str, &'static str)> {
    if nq.is_empty() {
        return None;
    }
    let norm = |o: &Option<String>| o.as_deref().map(normalize).unwrap_or_default();
    let name = norm(&e.name);
    let repo = norm(&e.repo);
    let worktree = norm(&e.worktree);
    let folder = e.folder_name().map(|f| normalize(&f)).unwrap_or_default();
    let branch = norm(&e.branch);
    let session = norm(&e.session);
    let address = norm(&e.address);
    let title = norm(&e.title);

    let mut best: Option<(u32, &'static str, &'static str)> = None;
    let mut hit = |s: u32, field: &'static str, how: &'static str| {
        if best.is_none_or(|b| s > b.0) {
            best = Some((s, field, how));
        }
    };

    if name == nq {
        hit(100, "name", "exact");
    }
    if e.address
        .as_deref()
        .is_some_and(|a| a.eq_ignore_ascii_case(raw.trim()))
    {
        hit(100, "address", "exact");
    }
    if repo == nq {
        hit(90, "repo", "exact");
    }
    if worktree == nq {
        hit(80, "worktree", "exact");
    }
    if folder == nq {
        hit(80, "folder", "exact");
    }
    if let Some(b) = e.branch.as_deref() {
        let after_prefix = b.split_once('/').map(|(_, rest)| rest).unwrap_or(b);
        let last = b.rsplit('/').next().unwrap_or(b);
        if [b, after_prefix, last].iter().any(|v| normalize(v) == nq) {
            hit(70, "branch", "exact");
        }
    }
    for (field, value) in [("name", &name), ("repo", &repo), ("worktree", &worktree)] {
        if !value.is_empty() && value.contains(nq) {
            hit(50, field, "substring");
        }
    }
    if !toks.is_empty() {
        let all = [&name, &address, &repo, &worktree, &folder, &branch]
            .map(String::as_str)
            .concat();
        if toks.iter().all(|t| all.contains(t.as_str())) {
            hit(40, "fields", "tokens");
        }
    }
    if !session.is_empty() && session == nq {
        hit(30, "session", "exact");
    }
    if !title.is_empty() && title.contains(nq) {
        hit(20, "title", "substring");
    }
    best
}

// -------------------------------------------------------------------- dedupe

/// A path made comparable: symlinks resolved as far as the path exists, the
/// rest appended as written. `/var/x` and `/private/var/x` are one folder, and
/// so are a deleted folder's two spellings.
pub fn canon_loose(p: &str) -> PathBuf {
    let path = Path::new(p);
    let mut tail = Vec::new();
    let mut cur = Some(path);
    while let Some(c) = cur {
        if let Ok(real) = std::fs::canonicalize(c) {
            return tail
                .iter()
                .rev()
                .fold(real, |acc, part: &std::ffi::OsString| acc.join(part));
        }
        match (c.file_name(), c.parent()) {
            (Some(name), parent) => {
                tail.push(name.to_os_string());
                cur = parent;
            }
            _ => break,
        }
    }
    path.to_path_buf()
}

/// What an entry's folder is, comparable across entries: the machine it is
/// on plus its path. Only this machine's paths are resolved against the disk;
/// another machine's path is just text.
fn canon_of(e: &Entry, my_machine: &str) -> Option<(String, PathBuf)> {
    let path = e.path.as_deref()?;
    let path = if e.machine == my_machine {
        canon_loose(path)
    } else {
        PathBuf::from(path)
    };
    Some((e.machine.clone(), path))
}

/// Drop what another entry already says: live agents by address; a closed
/// agent that a live one replaced (same folder, same name or conversation);
/// older duplicates of a closed agent; a worktree an agent already covers.
pub fn dedupe(my_machine: &str, entries: Vec<Entry>) -> Vec<Entry> {
    let mut live: Vec<Entry> = Vec::new();
    let mut seen = HashSet::new();
    for e in entries.iter().filter(|e| e.kind == Kind::Agent) {
        if let Some(a) = &e.address {
            if !seen.insert(a.clone()) {
                continue;
            }
        }
        live.push(e.clone());
    }
    let live_keys: Vec<(Option<(String, PathBuf)>, &Entry)> =
        live.iter().map(|l| (canon_of(l, my_machine), l)).collect();

    let mut closed: Vec<Entry> = Vec::new();
    for e in entries.iter().filter(|e| e.kind == Kind::ClosedAgent) {
        let path = canon_of(e, my_machine);
        let replaced = live_keys.iter().any(|(lp, l)| {
            *lp == path
                && path.is_some()
                && ((e.name.is_some() && l.name == e.name)
                    || (e.conversation_id.is_some() && l.conversation_id == e.conversation_id))
        });
        if replaced {
            continue;
        }
        match closed
            .iter_mut()
            .find(|c| c.name == e.name && canon_of(c, my_machine) == path)
        {
            Some(existing) if e.closed_at > existing.closed_at => *existing = e.clone(),
            Some(_) => {}
            None => closed.push(e.clone()),
        }
    }

    let covered: HashSet<(String, PathBuf)> = live
        .iter()
        .chain(closed.iter())
        .filter_map(|e| canon_of(e, my_machine))
        .collect();
    let mut worktrees: Vec<Entry> = Vec::new();
    let mut wt_seen = HashSet::new();
    for e in entries.iter().filter(|e| e.kind == Kind::Worktree) {
        let Some(path) = canon_of(e, my_machine) else {
            continue;
        };
        if covered.contains(&path) || !wt_seen.insert(path) {
            continue;
        }
        worktrees.push(e.clone());
    }

    live.into_iter().chain(closed).chain(worktrees).collect()
}

// ---------------------------------------------------------------- the answer

fn sh_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

fn next_commands(e: &Entry, local: bool) -> Vec<String> {
    match e.kind {
        Kind::Agent => {
            let Some(addr) = e.address.as_deref() else {
                return Vec::new();
            };
            let mut next = vec![format!("klark msg send {} \"<text>\"", sh_quote(addr))];
            if local {
                next.push(format!("klark agent focus {}", sh_quote(addr)));
            }
            next
        }
        Kind::ClosedAgent => match (&e.session, &e.name) {
            (Some(session), Some(name)) => {
                vec![format!(
                    "klark agent resume {}",
                    sh_quote(&format!("{session}/{name}"))
                )]
            }
            _ => Vec::new(),
        },
        Kind::Worktree => match (&e.repo_root, &e.path) {
            (Some(root), Some(path)) => vec![format!(
                "klark worktree open --cwd {} --path {}",
                sh_quote(root),
                sh_quote(path)
            )],
            _ => Vec::new(),
        },
    }
}

fn to_match(e: &Entry, s: (u32, &'static str, &'static str), my_machine: &str) -> Match {
    Match {
        kind: e.kind,
        machine: e.machine.clone(),
        session: e.session.clone(),
        name: e.name.clone(),
        address: e.address.clone(),
        status: e.status.clone(),
        agent: e.agent.clone(),
        repo: e.repo.clone(),
        repo_root: e.repo_root.clone(),
        worktree: e.worktree.clone(),
        branch: e.branch.clone(),
        path: e.path.clone(),
        matched: Matched {
            field: s.1.to_string(),
            how: s.2.to_string(),
        },
        score: s.0,
        next: next_commands(e, e.machine == my_machine),
    }
}

fn skipped_note(s: &Skipped) -> String {
    match s.closed_missing_folder {
        0 => String::new(),
        n => format!(" ({n} closed agent(s) matched but their folder no longer exists, so they cannot be resumed)"),
    }
}

/// Rank `entries` against `query`. `create_in` is the repository the caller is
/// in, used only to word the hint when nothing matches.
pub fn find(
    query: &str,
    my_machine: &str,
    entries: Vec<Entry>,
    create_in: Option<&Path>,
) -> FindResult {
    let nq = normalize(query);
    let toks = tokens(query);
    let mut skipped = Skipped::default();
    let mut scored: Vec<(Match, bool)> = dedupe(my_machine, entries)
        .iter()
        .filter_map(|e| {
            let s = score(e, query, &nq, &toks)?;
            if e.kind == Kind::ClosedAgent && e.folder_missing {
                skipped.closed_missing_folder += 1;
                return None;
            }
            Some((to_match(e, s, my_machine), true))
        })
        .collect();
    scored.sort_by(|(a, _), (b, _)| {
        b.score
            .cmp(&a.score)
            .then(a.kind.cmp(&b.kind))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.path.cmp(&b.path))
    });
    let matches: Vec<Match> = scored.into_iter().map(|(m, _)| m).collect();

    let top_tier = |kind: Option<Kind>| -> Vec<&Match> {
        let pool: Vec<&Match> = matches
            .iter()
            .filter(|m| kind.is_none_or(|k| m.kind == k))
            .collect();
        let top = pool.iter().map(|m| m.score).max().unwrap_or(0);
        pool.into_iter().filter(|m| m.score == top).collect()
    };

    let (outcome, recommended, note) = if matches.is_empty() {
        let hint = match create_in {
            Some(root) => {
                let branch = tokens(query).join("-");
                format!(
                    "to start one: klark worktree create --cwd {} --branch {}",
                    sh_quote(&root.to_string_lossy()),
                    sh_quote(&branch)
                )
            }
            None => "to start one, open a new workspace (or: klark worktree create --cwd <repo> --branch <name>)".to_string(),
        };
        (
            "not_found",
            None,
            format!(
                "nothing matches {query:?}{}; nothing was created or opened; {hint}",
                skipped_note(&skipped)
            ),
        )
    } else if matches.iter().any(|m| m.kind == Kind::Agent) {
        let tier = top_tier(Some(Kind::Agent));
        if let [one] = tier.as_slice() {
            (
                "agent",
                Some((*one).clone()),
                format!(
                    "one live agent matches best: {}",
                    one.address.as_deref().unwrap_or("-")
                ),
            )
        } else {
            (
                "ambiguous",
                None,
                format!(
                    "{} live agents match equally well; pick one by address, nothing was selected: {}",
                    tier.len(),
                    tier.iter()
                        .filter_map(|m| m.address.as_deref())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        }
    } else {
        let tier = top_tier(None);
        let rec = if let [one] = tier.as_slice() {
            Some((*one).clone())
        } else {
            None
        };
        (
            "reusable",
            rec,
            format!(
                "no live agent matches; a closed agent or a worktree can be reused (see next); nothing was created or opened{}",
                skipped_note(&skipped)
            ),
        )
    };

    FindResult {
        query: query.to_string(),
        normalized: nq,
        outcome: outcome.to_string(),
        recommended,
        matches,
        skipped,
        note,
    }
}

// ---------------------------------------------------------------- worktrees

/// The main checkout of each repository in `mains` and its linked worktrees,
/// read from `<main>/.git/worktrees/*/{gitdir,HEAD}` (no `git` process, no
/// scan of the disk). A worktree whose folder is gone is skipped (prunable).
pub fn worktree_entries(mains: &[PathBuf], machine: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for main in mains {
        let git = main.join(".git");
        if !git.is_dir() {
            continue;
        }
        let repo = main.file_name().map(|n| n.to_string_lossy().into_owned());
        let base = |path: &Path, worktree: Option<String>, branch: Option<String>| {
            let mut e = Entry::blank(Kind::Worktree, machine);
            e.repo = repo.clone();
            e.repo_root = Some(main.to_string_lossy().into_owned());
            e.worktree = worktree;
            e.branch = branch;
            e.path = Some(path.to_string_lossy().into_owned());
            e
        };
        out.push(base(main, None, agent_index::head_branch(&git)));
        let Ok(dir) = std::fs::read_dir(git.join("worktrees")) else {
            continue;
        };
        let mut admins: Vec<PathBuf> = dir.filter_map(|d| d.ok()).map(|d| d.path()).collect();
        admins.sort();
        for admin in admins {
            let Ok(text) = std::fs::read_to_string(admin.join("gitdir")) else {
                continue;
            };
            let dot_git = PathBuf::from(text.trim());
            let dot_git = if dot_git.is_absolute() {
                dot_git
            } else {
                admin.join(dot_git)
            };
            let Some(path) = dot_git.parent().map(Path::to_path_buf) else {
                continue;
            };
            if !path.exists() {
                continue;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            out.push(base(&path, name, agent_index::head_branch(&admin)));
        }
    }
    out
}

/// The repositories of the open workspaces in a `workspace.list` answer:
/// each workspace in git names its repository's main checkout.
pub fn workspace_repo_roots(result: &Value) -> Vec<PathBuf> {
    result
        .get("workspaces")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|w| w.pointer("/worktree/repo_root")?.as_str())
        .filter(|r| !r.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The repositories behind klark's managed worktree root: exactly two levels,
/// `<root>/<repo>/<name>`. Every `<name>` holding a `.git` file is a linked
/// worktree; its main checkout is the repository. Nothing deeper is read.
pub fn managed_repo_roots(root: &Path) -> Vec<PathBuf> {
    let subdirs = |dir: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|d| d.ok())
            .map(|d| d.path())
            .filter(|p| p.is_dir())
            .collect();
        v.sort();
        v
    };
    let mut roots: Vec<PathBuf> = Vec::new();
    for repo_dir in subdirs(root) {
        for wt in subdirs(&repo_dir) {
            if !wt.join(".git").is_file() {
                continue;
            }
            if let Some(main) = agent_index::checkout(&wt).and_then(|c| c.main_root) {
                if !roots.contains(&main) {
                    roots.push(main);
                }
            }
        }
    }
    roots
}

/// The distinct main checkouts the entries already know, plus `extra`.
fn known_mains(entries: &[Entry], extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut mains = Vec::new();
    let roots = entries
        .iter()
        .filter_map(|e| e.repo_root.as_deref().map(PathBuf::from))
        .chain(extra.iter().cloned());
    for root in roots {
        if seen.insert(canon_loose(&root.to_string_lossy())) {
            mains.push(root);
        }
    }
    mains
}

// ------------------------------------------------------------------ gathering

fn live_entry(a: &LocalAgent, machine: &str, local: bool) -> Entry {
    let mut e = Entry::blank(Kind::Agent, machine);
    e.session = Some(a.session.clone());
    e.name = a.name.clone();
    e.address = Some(a.address.clone());
    e.status = Some(a.status.clone());
    e.agent = a.agent.clone();
    e.repo = a.repo.clone();
    e.worktree = a.worktree.clone();
    e.branch = a.branch.clone();
    e.title = a.title.clone();
    if local {
        e.repo_root = a
            .main_root
            .as_ref()
            .or(a.root.as_ref())
            .map(|p| p.to_string_lossy().into_owned());
        e.path = a
            .root
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| a.cwd.clone());
    } else {
        e.path = a.cwd.clone();
    }
    e
}

/// A live agent of another machine, from a hub row of `msg ls`. Fields are
/// read one by one, so a peer on an older klark (no `repo`, no `pane_id`)
/// still shows, as it does in `msg ls`. A row without an address cannot be
/// reached and is skipped.
pub fn entry_from_row(row: &Value) -> Option<Entry> {
    let s = |k: &str| {
        row.get(k)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    let address = s("address")?;
    let parts: Vec<&str> = address.split('/').collect();
    let from_address = |i: usize| (parts.len() == 3).then(|| parts[i].to_string());
    let mut e = Entry::blank(Kind::Agent, &s("machine").or_else(|| from_address(0))?);
    e.session = s("session").or_else(|| from_address(1));
    e.name = s("name");
    e.address = Some(address);
    e.status = Some(s("status").unwrap_or_else(|| "unknown".into()));
    e.agent = s("agent");
    e.repo = s("repo");
    e.worktree = s("worktree");
    e.branch = s("branch");
    e.title = s("title");
    e.path = s("cwd");
    Some(e)
}

fn closed_entry(r: &crate::agent_lifecycle::ClosedRecord, machine: &str) -> Entry {
    let mut e = Entry::blank(Kind::ClosedAgent, machine);
    e.session = Some(r.session.clone());
    e.name = r.name.clone();
    e.status = Some("closed".into());
    e.agent = Some(r.agent.clone());
    e.conversation_id = r.conversation_id.clone();
    e.closed_at = r.closed_at;
    e.path = r.folder.clone();
    // Same test `klark agent resume` applies before it opens a pane there.
    e.folder_missing = r.folder.as_deref().is_some_and(|f| !Path::new(f).is_dir());
    // Many closed agents point at deleted folders: no repo is invented for those.
    if let Some(folder) = r.folder.as_deref().filter(|f| Path::new(f).exists()) {
        if let Some(c) = agent_index::checkout(Path::new(folder)) {
            e.repo = c.repo_name();
            e.repo_root = Some(c.repo_root().to_string_lossy().into_owned());
            e.worktree = c.worktree.clone();
            e.branch = c.branch.clone();
            e.path = Some(c.root.to_string_lossy().into_owned());
        }
    }
    e
}

/// Every candidate there is: live agents (this machine, plus the hub's other
/// machines unless `local_only`), closed agents, and the agentless worktrees
/// of the repositories those belong to (and of `cwd`'s repository).
pub fn gather(local_only: bool, cwd: Option<&Path>) -> (String, Vec<Entry>, Option<PathBuf>) {
    let machine = crate::msg_cmd::my_machine();
    let local = agent_index::local_agents(&machine);
    let mut entries: Vec<Entry> = local
        .iter()
        .map(|a| live_entry(a, &machine, true))
        .collect();
    for row in crate::msg_cmd::merged_rows(&[], &machine, !local_only) {
        if row.get("local") == Some(&json!(true)) {
            continue;
        }
        entries.extend(entry_from_row(&row));
    }
    crate::agent_lifecycle::load_keep_closed_from_config();
    let now = crate::agent_lifecycle::now_secs();
    for r in crate::agent_lifecycle::read_closed(&crate::agent_lifecycle::closed_log_path(), now) {
        entries.push(closed_entry(&r, &machine));
    }
    let here = cwd
        .and_then(agent_index::checkout)
        .map(|c| c.repo_root().to_path_buf());
    let mut extra: Vec<PathBuf> = here.iter().cloned().collect();
    // Open workspaces of every running session (read-only `workspace.list`).
    for session in agent_index::running_sessions() {
        if let Ok(result) = agent_index::call(
            &agent_index::session_socket(&session),
            "workspace.list",
            json!({}),
        ) {
            extra.extend(workspace_repo_roots(&result));
        }
    }
    // Klark's own managed worktree root (`[worktrees] directory`).
    let configured = crate::config::Config::load().config.worktrees.directory;
    extra.extend(managed_repo_roots(
        &crate::worktree::expand_tilde_absolute_path(&configured),
    ));
    let mains = known_mains(&entries, &extra);
    entries.extend(worktree_entries(&mains, &machine));
    (machine, entries, here)
}

// ------------------------------------------------------------------- the CLI

fn table(result: &FindResult) -> String {
    let home = std::env::var("HOME").ok().filter(|h| h.len() > 1);
    let short = |p: &str| match &home {
        Some(h) if p.starts_with(h.as_str()) => format!("~{}", &p[h.len()..]),
        _ => p.to_string(),
    };
    let mut rows = vec![[
        "KIND",
        "STATE",
        "NAME/ADDRESS",
        "REPO",
        "WORKTREE",
        "BRANCH",
        "PATH",
    ]
    .map(String::from)];
    for m in &result.matches {
        let kind = match m.kind {
            Kind::Agent => "agent",
            Kind::ClosedAgent => "closed",
            Kind::Worktree => "worktree",
        };
        let who = match m.kind {
            Kind::Agent => m.address.clone(),
            Kind::ClosedAgent => match (&m.session, &m.name) {
                (Some(s), Some(n)) => Some(format!("{s}/{n}")),
                _ => m.name.clone(),
            },
            Kind::Worktree => None,
        };
        let dash = |o: &Option<String>| o.clone().unwrap_or_else(|| "-".into());
        rows.push([
            kind.to_string(),
            dash(&m.status),
            dash(&who),
            dash(&m.repo),
            dash(&m.worktree),
            dash(&m.branch),
            m.path.as_deref().map(short).unwrap_or_else(|| "-".into()),
        ]);
    }
    let widths: Vec<usize> = (0..7)
        .map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0))
        .collect();
    let mut out = String::new();
    for r in &rows {
        let line: Vec<String> = r
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{c:<w$}", w = widths[i]))
            .collect();
        out.push_str(line.join("  ").trim_end());
        out.push('\n');
    }
    out
}

fn human(result: &FindResult) -> String {
    let mut out = String::new();
    if !result.matches.is_empty() {
        out.push_str(&table(result));
        out.push('\n');
    }
    match (&result.recommended, result.outcome.as_str()) {
        (Some(m), _) => {
            out.push_str(&format!(
                "recommended: {}\n",
                m.address.as_deref().or(m.path.as_deref()).unwrap_or("-")
            ));
            for c in &m.next {
                out.push_str(&format!("  {c}\n"));
            }
        }
        (None, "ambiguous") => out.push_str(&format!("ambiguous: {}\n", result.note)),
        (None, "reusable") => {
            out.push_str("several reusable candidates; pick one and run its next command\n")
        }
        _ => {}
    }
    if result.outcome == "not_found" {
        out.push_str(&format!("{}\n", result.note));
    }
    out
}

/// `klark agent find`: prints JSON when piped or with `--json`, a table on a
/// terminal. Exit 0 when anything matched, 1 when nothing did.
pub fn run(query: &[String], json_out: bool, local_only: bool) -> std::io::Result<i32> {
    use std::io::IsTerminal;
    let query = query.join(" ");
    if normalize(&query).is_empty() {
        eprintln!("klark agent find: the query needs a letter or a digit");
        return Ok(2);
    }
    let cwd = std::env::current_dir().ok();
    let (machine, entries, here) = gather(local_only, cwd.as_deref());
    let result = find(&query, &machine, entries, here.as_deref());
    if !json_out && std::io::stdout().is_terminal() {
        print!("{}", human(&result));
    } else {
        println!(
            "{}",
            serde_json::to_string(&result).map_err(std::io::Error::other)?
        );
    }
    Ok(result.exit_code())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("klark-find-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// A repository `name` under `base` with linked worktrees `(folder, branch,
    /// exists)`; a worktree that does not exist keeps its admin entry only.
    fn make_repo(base: &Path, name: &str, worktrees: &[(&str, &str, bool)]) -> PathBuf {
        let main = base.join(name);
        std::fs::create_dir_all(main.join(".git")).unwrap();
        std::fs::write(main.join(".git/HEAD"), "ref: refs/heads/master\n").unwrap();
        for (folder, branch, exists) in worktrees {
            let admin = main.join(".git/worktrees").join(folder);
            let wt = base.join("wt").join(folder);
            std::fs::create_dir_all(&admin).unwrap();
            std::fs::write(admin.join("HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
            std::fs::write(
                admin.join("gitdir"),
                format!("{}\n", wt.join(".git").display()),
            )
            .unwrap();
            if *exists {
                std::fs::create_dir_all(&wt).unwrap();
                std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
            }
        }
        main
    }

    fn live(session: &str, name: &str, repo: &str, path: &str) -> Entry {
        let mut e = Entry::blank(Kind::Agent, "m1");
        e.session = Some(session.into());
        e.name = Some(name.into());
        e.address = Some(format!("m1/{session}/{name}"));
        e.status = Some("idle".into());
        e.agent = Some("claude".into());
        e.repo = Some(repo.into());
        e.repo_root = Some(format!("/r/{repo}"));
        e.path = Some(path.into());
        e
    }

    fn closed(session: &str, name: &str, repo: &str, path: &str, at: u64) -> Entry {
        let mut e = live(session, name, repo, path);
        e.kind = Kind::ClosedAgent;
        e.address = None;
        e.status = Some("closed".into());
        e.closed_at = at;
        e
    }

    fn worktree(repo: &str, wt: Option<&str>, path: &str) -> Entry {
        let mut e = Entry::blank(Kind::Worktree, "m1");
        e.repo = Some(repo.into());
        e.repo_root = Some(format!("/r/{repo}"));
        e.worktree = wt.map(str::to_string);
        e.path = Some(path.into());
        e
    }

    fn kinds(r: &FindResult) -> Vec<(Kind, Option<&str>)> {
        r.matches
            .iter()
            .map(|m| (m.kind, m.name.as_deref()))
            .collect()
    }

    #[test]
    fn normalize_makes_spellings_equal_and_tokens_split() {
        for q in [
            "CTX Optimize",
            "ctx-optimize",
            "ctx_optimize",
            "ctxoptimize",
            "Ctx-Optimize",
            " ctx.optimize ",
        ] {
            assert_eq!(normalize(q), "ctxoptimize", "{q}");
        }
        assert_eq!(
            tokens("CTX Optimize/foo_bar-baz.qux"),
            ["ctx", "optimize", "foo", "bar", "baz", "qux"]
        );
        assert!(tokens(" - _ ").is_empty());
        assert_eq!(normalize("--"), "");
    }

    #[test]
    fn every_alias_finds_the_repository() {
        for q in [
            "CTX Optimize",
            "ctx_optimize",
            "ctxoptimize",
            "Ctx-Optimize",
        ] {
            let r = find(
                q,
                "m1",
                vec![live("s", "audit", "ctx-optimize", "/w/audit")],
                None,
            );
            assert_eq!(r.outcome, "agent", "{q}");
            assert_eq!(r.matches[0].score, 90, "{q}");
            assert_eq!(
                r.matches[0].matched,
                Matched {
                    field: "repo".into(),
                    how: "exact".into()
                }
            );
            assert_eq!(r.matches[0].repo.as_deref(), Some("ctx-optimize"));
        }
    }

    #[test]
    fn score_tiers() {
        let mut e = live("sess", "audit", "ctx-optimize", "/w/code-apply");
        e.branch = Some("feat/agent-find".into());
        e.title = Some("Reviewing the Release Notes".into());
        let s = |q: &str| score(&e, q, &normalize(q), &tokens(q));
        assert_eq!(s("audit"), Some((100, "name", "exact")));
        assert_eq!(s("m1/sess/audit"), Some((100, "address", "exact")));
        assert_eq!(s("ctx optimize"), Some((90, "repo", "exact")));
        assert_eq!(s("code-apply"), Some((80, "folder", "exact")));
        assert_eq!(s("feat/agent-find"), Some((70, "branch", "exact")));
        assert_eq!(s("agent-find"), Some((70, "branch", "exact")));
        assert_eq!(s("ctx"), Some((50, "repo", "substring")));
        assert_eq!(s("audit sess"), Some((40, "fields", "tokens")));
        assert_eq!(s("release notes"), Some((20, "title", "substring")));
        assert_eq!(s("nothing like it"), None);
        assert_eq!(s("--"), None);
        let mut wt = worktree("ctx-optimize", Some("code-apply"), "/w/code-apply");
        assert_eq!(
            score(&wt, "code apply", "codeapply", &tokens("code apply"))
                .unwrap()
                .0,
            80
        );
        wt.worktree = None;
        assert_eq!(score(&wt, "audit", "audit", &tokens("audit")), None);
    }

    #[test]
    fn a_repo_with_three_checkouts_returns_all_three_ranked() {
        let base = tmp("multi");
        let main = make_repo(
            &base,
            "ctx-optimize",
            &[
                ("audit", "feat/audit", true),
                ("code-apply", "feat/apply", true),
            ],
        );
        let audit = base.join("wt/audit");
        let mut entries = vec![
            live("work", "audit", "ctx-optimize", &audit.to_string_lossy()),
            live("work", "owner", "ctx-optimize", &main.to_string_lossy()),
        ];
        entries[0].repo_root = Some(main.to_string_lossy().into());
        entries[1].repo_root = Some(main.to_string_lossy().into());
        let mains = known_mains(&entries, &[]);
        assert_eq!(mains.len(), 1);
        entries.extend(worktree_entries(&mains, "m1"));
        let r = find("ctx optimize", "m1", entries, None);
        // main checkout is covered by "owner", audit by "audit": only code-apply is agentless.
        assert_eq!(
            kinds(&r),
            [
                (Kind::Agent, Some("audit")),
                (Kind::Agent, Some("owner")),
                (Kind::Worktree, None)
            ]
        );
        assert_eq!(r.matches[2].worktree.as_deref(), Some("code-apply"));
        assert_eq!(r.matches[2].branch.as_deref(), Some("feat/apply"));
        assert!(r.matches[2].next[0].starts_with("klark worktree open --cwd "));
        assert!(r.matches[2].next[0].ends_with("code-apply"));
        assert_eq!(
            r.outcome, "ambiguous",
            "two live agents tie on the repository"
        );
        assert!(r.recommended.is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_closed_agent_is_returned_with_its_resume_command() {
        let r = find(
            "apply",
            "m1",
            vec![closed("work", "apply", "ctx-optimize", "/w/code-apply", 5)],
            None,
        );
        assert_eq!(r.outcome, "reusable");
        let m = &r.matches[0];
        assert_eq!(m.kind, Kind::ClosedAgent);
        assert_eq!(m.status.as_deref(), Some("closed"));
        assert_eq!(m.next, ["klark agent resume work/apply"]);
        assert_eq!(
            r.recommended.as_ref().unwrap().name.as_deref(),
            Some("apply")
        );
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["matches"][0]["kind"], "closed_agent");
    }

    #[test]
    fn agents_of_one_repo_in_two_sessions_are_both_found() {
        let r = find(
            "ctx-optimize",
            "m1",
            vec![
                live("one", "audit", "ctx-optimize", "/w/audit"),
                live("two", "secfix", "ctx-optimize", "/w/security"),
                live("two", "other", "unrelated", "/w/other"),
            ],
            None,
        );
        let sessions: Vec<_> = r
            .matches
            .iter()
            .map(|m| m.session.as_deref().unwrap())
            .collect();
        assert_eq!(sessions, ["one", "two"]);
        assert_eq!(r.outcome, "ambiguous");
    }

    #[test]
    fn a_live_agent_ties_are_ambiguous_and_never_auto_selected() {
        let r = find(
            "ctx-optimize",
            "m1",
            vec![
                live("s", "a", "ctx-optimize", "/w/a"),
                live("s", "b", "ctx-optimize", "/w/b"),
            ],
            None,
        );
        assert_eq!(r.outcome, "ambiguous");
        assert!(r.recommended.is_none());
        assert!(r.note.contains("pick one by address"));
        assert!(r.note.contains("m1/s/a") && r.note.contains("m1/s/b"));
        // A better name match beats the tie.
        let r = find(
            "a",
            "m1",
            vec![
                live("s", "a", "ctx-optimize", "/w/a"),
                live("s", "b", "ctx-optimize", "/w/b"),
            ],
            None,
        );
        assert_eq!(r.outcome, "agent");
        assert_eq!(r.recommended.unwrap().address.as_deref(), Some("m1/s/a"));
    }

    #[test]
    fn nothing_found_creates_nothing_and_exits_1() {
        let r = find(
            "no such thing",
            "m1",
            vec![live("s", "a", "ctx-optimize", "/w/a")],
            None,
        );
        assert_eq!(r.outcome, "not_found");
        assert!(r.recommended.is_none() && r.matches.is_empty());
        assert_eq!(r.exit_code(), 1);
        assert!(r.note.contains("nothing was created or opened"));
        assert!(r.note.contains("open a new workspace"));
        let r = find("no such thing", "m1", vec![], Some(Path::new("/r/my repo")));
        assert!(
            r.note
                .contains("klark worktree create --cwd '/r/my repo' --branch no-such-thing"),
            "{}",
            r.note
        );
        let ok = find("a", "m1", vec![live("s", "a", "x", "/w/a")], None);
        assert_eq!(ok.exit_code(), 0);
        assert_eq!(
            find("a", "m1", vec![closed("s", "a", "x", "/w/a", 1)], None).exit_code(),
            0
        );
    }

    #[test]
    fn duplicates_are_dropped_on_canonical_paths() {
        let base = tmp("dedupe");
        let real = std::fs::canonicalize(&base).unwrap();
        let wt = base.join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        let spelled = wt.to_string_lossy().to_string(); // /var/... on macOS
        let canonical = std::fs::canonicalize(&wt)
            .unwrap()
            .to_string_lossy()
            .to_string(); // /private/var/...
        assert_eq!(canon_loose(&spelled), canon_loose(&canonical));
        let _ = real;

        let mut dead = closed("s", "old", "ctx-optimize", &canonical, 1);
        dead.conversation_id = Some("c1".into());
        let mut dead_dup = closed("s", "old", "ctx-optimize", &spelled, 9);
        dead_dup.conversation_id = Some("c2".into());
        let kept = dedupe(
            "m1",
            vec![
                live("s", "live", "ctx-optimize", &canonical),
                live("s", "live", "ctx-optimize", &canonical), // same address twice
                closed("s", "live", "ctx-optimize", &spelled, 3), // a live agent replaced it
                dead,
                dead_dup, // newest of the same (name, folder) wins
                worktree("ctx-optimize", Some("wt"), &spelled), // covered by an agent
                worktree("ctx-optimize", Some("free"), "/nowhere/free"),
                worktree("ctx-optimize", Some("free"), "/nowhere/free"), // twice
            ],
        );
        let shown: Vec<_> = kept
            .iter()
            .map(|e| (e.kind, e.name.clone(), e.closed_at))
            .collect();
        assert_eq!(
            shown,
            [
                (Kind::Agent, Some("live".to_string()), 0),
                (Kind::ClosedAgent, Some("old".to_string()), 9),
                (Kind::Worktree, None, 0),
            ]
        );
        // Same name in another folder is a different closed agent; a different
        // name in a live agent's folder is kept too.
        let kept = dedupe(
            "m1",
            vec![
                live("s", "live", "r", "/w/a"),
                closed("s", "other", "r", "/w/a", 1),
                closed("s", "live", "r", "/w/elsewhere", 1),
            ],
        );
        assert_eq!(kept.len(), 3);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn closed_agent_replaced_by_a_live_one_with_the_same_conversation() {
        let mut l = live("s", "renamed", "r", "/w/a");
        l.conversation_id = Some("c9".into());
        let mut c = closed("s", "before", "r", "/w/a", 1);
        c.conversation_id = Some("c9".into());
        assert_eq!(dedupe("m1", vec![l, c]).len(), 1);
    }

    #[test]
    fn ctx_optimize_regression_finds_live_closed_and_agentless() {
        let base = tmp("regress");
        let main = make_repo(
            &base,
            "ctx-optimize",
            &[
                ("audit", "audit", true),
                ("code-apply", "feat/apply", true),
                ("code-docs", "docs", true),
            ],
        );
        let p = |n: &str| base.join("wt").join(n).to_string_lossy().to_string();
        let mut audit = live("work", "audit", "ctx-optimize", &p("audit"));
        audit.worktree = Some("audit".into());
        audit.repo_root = Some(main.to_string_lossy().into());
        let mut apply = closed("work", "apply", "ctx-optimize", &p("code-apply"), 7);
        apply.repo_root = Some(main.to_string_lossy().into());
        let mut entries = vec![audit, apply];
        let mains = known_mains(&entries, &[]);
        entries.extend(worktree_entries(&mains, "m1"));
        for q in ["CTX Optimize", "ctx-optimize", "ctx_optimize"] {
            let r = find(q, "m1", entries.clone(), None);
            assert_eq!(r.outcome, "agent", "{q}");
            assert_eq!(
                r.recommended.as_ref().unwrap().name.as_deref(),
                Some("audit")
            );
            assert!(
                r.matches
                    .iter()
                    .all(|m| m.repo.as_deref() == Some("ctx-optimize")),
                "{q}"
            );
            let by_kind: Vec<Kind> = r.matches.iter().map(|m| m.kind).collect();
            assert_eq!(
                by_kind,
                [
                    Kind::Agent,
                    Kind::ClosedAgent,
                    Kind::Worktree,
                    Kind::Worktree
                ],
                "{q}"
            );
            assert_eq!(r.matches[1].next, ["klark agent resume work/apply"]);
            // the agentless ones are the main checkout and code-docs
            let agentless: Vec<_> = r.matches[2..]
                .iter()
                .map(|m| m.path.as_deref().unwrap())
                .collect();
            assert!(agentless.contains(&p("code-docs").as_str()));
            assert!(agentless.contains(&main.to_string_lossy().as_ref()));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn worktree_enumeration_reads_files_and_skips_missing_paths() {
        let base = tmp("enum");
        let main = make_repo(
            &base,
            "repo",
            &[("here", "feat/here", true), ("gone", "feat/gone", false)],
        );
        let entries = worktree_entries(&[main.clone(), base.join("not-a-repo")], "m1");
        let names: Vec<_> = entries.iter().map(|e| e.worktree.clone()).collect();
        assert_eq!(
            names,
            [None, Some("here".to_string())],
            "main first, the missing worktree skipped"
        );
        assert_eq!(entries[0].branch.as_deref(), Some("master"));
        assert_eq!(entries[0].repo.as_deref(), Some("repo"));
        assert_eq!(entries[1].branch.as_deref(), Some("feat/here"));
        assert_eq!(
            entries[1].repo_root.as_deref(),
            Some(main.to_string_lossy().as_ref())
        );
        assert!(entries
            .iter()
            .all(|e| e.kind == Kind::Worktree && e.status.is_none()));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remote_agents_get_send_only_and_json_omits_absent_fields() {
        let mut e = live("s", "far", "ctx-optimize", "/their/path");
        e.machine = "m2".into();
        e.address = Some("m2/s/far".into());
        let r = find("far", "m1", vec![e], None);
        assert_eq!(r.matches[0].next, ["klark msg send m2/s/far \"<text>\""]);
        let local = find("a", "m1", vec![live("s", "a", "r", "/w/a")], None);
        assert_eq!(
            local.matches[0].next,
            [
                "klark msg send m1/s/a \"<text>\"",
                "klark agent focus m1/s/a"
            ]
        );
        let json = serde_json::to_value(find("x", "m1", vec![], None)).unwrap();
        assert_eq!(json["outcome"], "not_found");
        assert!(json["recommended"].is_null());
        assert_eq!(json["normalized"], "x");
    }

    #[test]
    fn quoting_keeps_odd_paths_runnable() {
        assert_eq!(sh_quote("/a/b-c_d.e"), "/a/b-c_d.e");
        assert_eq!(sh_quote("/a b/it's"), r"'/a b/it'\''s'");
    }

    #[test]
    fn another_machines_paths_are_not_compared_with_ours() {
        let mut remote = live("s", "far", "ctx-optimize", "/w/shared");
        remote.machine = "m2".into();
        remote.address = Some("m2/s/far".into());
        let kept = dedupe(
            "m1",
            vec![
                remote.clone(),
                worktree("ctx-optimize", Some("shared"), "/w/shared"),
            ],
        );
        let kinds: Vec<Kind> = kept.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [Kind::Agent, Kind::Worktree]);
        let kept = dedupe(
            "m1",
            vec![remote, closed("s", "far", "ctx-optimize", "/w/shared", 1)],
        );
        let kinds: Vec<Kind> = kept.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [Kind::Agent, Kind::ClosedAgent]);
        // The same machine still dedupes the same folder.
        let kept = dedupe(
            "m1",
            vec![
                live("s", "far", "r", "/w/shared"),
                closed("s", "far", "r", "/w/shared", 1),
                worktree("r", Some("shared"), "/w/shared"),
            ],
        );
        assert_eq!(kept.len(), 1);
    }

    #[test]
    fn hub_rows_become_entries_even_when_they_are_not_full_agents() {
        let full = json!({
            "machine": "m2", "local": false, "session": "work", "name": "audit",
            "agent": "claude", "pane_id": "p1", "status": "working",
            "address": "m2/work/audit", "worktree": "audit", "cwd": "/their/ctx-optimize/audit",
            "branch": "audit", "repo": "ctx-optimize", "title": "reviewing"
        });
        let e = entry_from_row(&full).unwrap();
        assert_eq!(e.kind, Kind::Agent);
        assert_eq!(
            (e.machine.as_str(), e.session.as_deref(), e.name.as_deref()),
            ("m2", Some("work"), Some("audit"))
        );
        assert_eq!(e.repo.as_deref(), Some("ctx-optimize"));
        assert_eq!(e.status.as_deref(), Some("working"));
        assert_eq!(e.path.as_deref(), Some("/their/ctx-optimize/audit"));

        // An older peer: no pane_id, no repo, no status, no session or machine keys.
        let old = json!({"address": "m3/other/builder", "agent": "codex", "name": "builder"});
        let e = entry_from_row(&old).unwrap();
        assert_eq!(
            (e.machine.as_str(), e.session.as_deref()),
            ("m3", Some("other"))
        );
        assert_eq!(e.status.as_deref(), Some("unknown"));
        assert_eq!(e.repo, None);
        // Found by name, with a send-only next command (not focusable from here).
        let r = find("builder", "m1", vec![e], None);
        assert_eq!(r.outcome, "agent");
        assert_eq!(
            r.matches[0].next,
            ["klark msg send m3/other/builder \"<text>\""]
        );

        assert!(
            entry_from_row(&json!({"name": "x", "machine": "m2"})).is_none(),
            "no address"
        );
        assert!(
            entry_from_row(&json!({"address": "plain"})).is_none(),
            "no machine to place it"
        );
        // It matches the repository through the peer's own repo name.
        let r = find(
            "CTX Optimize",
            "m1",
            vec![entry_from_row(&full).unwrap()],
            None,
        );
        assert_eq!(r.matches[0].score, 90);
    }

    #[test]
    fn the_terminal_view_shows_a_table_and_the_next_command() {
        let entries = vec![
            live("work", "audit", "ctx-optimize", "/w/audit"),
            closed("work", "apply", "ctx-optimize", "/w/code-apply", 3),
            worktree("ctx-optimize", Some("code-docs"), "/w/code-docs"),
        ];
        let r = find("ctx-optimize", "m1", entries.clone(), None);
        let out = human(&r);
        let lines: Vec<&str> = out.lines().collect();
        assert!(
            lines[0].starts_with("KIND")
                && lines[0].contains("NAME/ADDRESS")
                && lines[0].contains("PATH")
        );
        assert!(lines[1].starts_with("agent") && lines[1].contains("m1/work/audit"));
        assert!(lines[2].starts_with("closed") && lines[2].contains("work/apply"));
        assert!(lines[3].starts_with("worktree") && lines[3].contains("code-docs"));
        assert!(out.contains("recommended: m1/work/audit"));
        assert!(out.contains("  klark msg send m1/work/audit \"<text>\""));
        assert!(out.contains("  klark agent focus m1/work/audit"));

        // Two live agents: the ambiguity is spelled out, nothing recommended.
        let two = find(
            "ctx-optimize",
            "m1",
            vec![
                live("s", "a", "ctx-optimize", "/w/a"),
                live("s", "b", "ctx-optimize", "/w/b"),
            ],
            None,
        );
        let out = human(&two);
        assert!(out.contains("ambiguous:") && !out.contains("recommended:"));

        // Nothing: no table, just the note with the create hint.
        let none = find("zzz", "m1", entries, None);
        let out = human(&none);
        assert!(!out.contains("KIND") && out.contains("nothing was created or opened"));
    }

    #[test]
    fn a_session_name_matches_only_exactly_and_never_pulls_its_agents_in() {
        let mut stale = closed(
            "ctx-optimize0test",
            "haiku-code-edit-1",
            "other",
            "/tmp/x/haiku",
            1,
        );
        stale.repo = None;
        let r = find("ctx optimize", "m1", vec![stale.clone()], None);
        assert_eq!(
            r.outcome, "not_found",
            "tokens no longer look at the session"
        );
        let r = find("ctx-optimize0test", "m1", vec![stale], None);
        assert_eq!(r.matches.len(), 1);
        assert_eq!(r.matches[0].score, 30);
        assert_eq!(
            r.matches[0].matched,
            Matched {
                field: "session".into(),
                how: "exact".into()
            }
        );
    }

    #[test]
    fn closed_agents_without_a_folder_are_skipped_and_counted() {
        let mut gone = closed("work", "apply", "ctx-optimize", "/w/code-apply", 5);
        gone.folder_missing = true;
        let kept = closed("work", "docs", "ctx-optimize", "/w/code-docs", 4);
        let r = find("ctx-optimize", "m1", vec![gone.clone(), kept], None);
        assert_eq!(r.matches.len(), 1);
        assert_eq!(r.matches[0].name.as_deref(), Some("docs"));
        assert_eq!(
            r.skipped,
            Skipped {
                closed_missing_folder: 1
            }
        );
        assert_eq!(
            serde_json::to_value(&r).unwrap()["skipped"]["closed_missing_folder"],
            1
        );

        let only = find("ctx-optimize", "m1", vec![gone.clone()], None);
        assert_eq!(only.outcome, "not_found");
        assert!(only
            .note
            .contains("1 closed agent(s) matched but their folder no longer exists"));
        // Skipped ones are counted only when they match.
        let nomatch = find("zzz", "m1", vec![gone], None);
        assert_eq!(nomatch.skipped.closed_missing_folder, 0);
        assert_eq!(find("x", "m1", vec![], None).skipped, Skipped::default());
    }

    #[test]
    fn a_closed_record_knows_whether_its_folder_still_exists() {
        let base = tmp("missing");
        let record = |folder: Option<String>| crate::agent_lifecycle::ClosedRecord {
            name: Some("a".into()),
            session: "s".into(),
            workspace: None,
            folder,
            agent: "claude".into(),
            conversation_id: None,
            conversation_kind: None,
            source: None,
            closed_at: 1,
            reason: "user".into(),
        };
        let here = closed_entry(&record(Some(base.to_string_lossy().into())), "m1");
        assert!(!here.folder_missing);
        let gone = closed_entry(
            &record(Some(base.join("deleted").to_string_lossy().into())),
            "m1",
        );
        assert!(gone.folder_missing);
        assert!(!closed_entry(&record(None), "m1").folder_missing);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn managed_worktree_root_is_read_two_levels_deep() {
        let base = tmp("managed");
        let main = make_repo(&base, "ctx-optimize", &[("audit", "audit", true)]);
        // <root>/<repo>/<name> with a .git file: a worktree of ctx-optimize.
        let root = base.join("managed");
        let wt = root.join("ctx-optimize/code-docs");
        let admin = main.join(".git/worktrees/code-docs");
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/docs\n").unwrap();
        std::fs::write(
            admin.join("gitdir"),
            format!("{}\n", wt.join(".git").display()),
        )
        .unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        // Too deep, a .git directory, and a plain folder: all ignored.
        let deep = root.join("a/b/c");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        std::fs::create_dir_all(root.join("x/y/.git")).unwrap();
        std::fs::create_dir_all(root.join("plain")).unwrap();
        std::fs::write(root.join("file.txt"), "x").unwrap();

        let roots = managed_repo_roots(&root);
        assert_eq!(roots, [std::fs::canonicalize(&main).unwrap()]);
        assert!(managed_repo_roots(&base.join("no-such-root")).is_empty());

        // With no agent anywhere, the repo's worktrees are still found.
        let entries = worktree_entries(&known_mains(&[], &roots), "m1");
        let r = find("CTX Optimize", "m1", entries, None);
        assert_eq!(r.outcome, "reusable");
        let names: Vec<_> = r.matches.iter().map(|m| m.worktree.clone()).collect();
        assert!(names.contains(&Some("code-docs".to_string())));
        assert!(names.contains(&Some("audit".to_string())));
        assert!(names.contains(&None), "the main checkout itself");
        assert!(r.matches.iter().all(|m| m.kind == Kind::Worktree));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn open_workspaces_name_their_repositories() {
        let answer = json!({"workspaces": [
            {"workspace_id": "1", "label": "a", "worktree": {"repo_root": "/r/ctx-optimize", "repo_name": "ctx-optimize",
              "repo_key": "k", "checkout_path": "/w/audit", "is_linked_worktree": true}},
            {"workspace_id": "2", "label": "no git"},
            {"workspace_id": "3", "worktree": {"repo_root": ""}}
        ]});
        assert_eq!(
            workspace_repo_roots(&answer),
            [PathBuf::from("/r/ctx-optimize")]
        );
        assert!(workspace_repo_roots(&json!({})).is_empty());
        let mains = known_mains(&[], &workspace_repo_roots(&answer));
        assert_eq!(mains, [PathBuf::from("/r/ctx-optimize")]);
    }
}
