use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::detect::manifest::trust_dialog;
use crate::detect::Agent;

/// A throwaway home, a repository and one worktree of it, laid out as git
/// leaves them. Nothing here touches the real home folder.
pub(crate) struct Sandbox {
    root: PathBuf,
    pub(crate) home: PathBuf,
    pub(crate) main: PathBuf,
    pub(crate) worktree: PathBuf,
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(path, text).expect("write");
}

/// A path as a TOML or JSON string.
fn quoted(path: &Path) -> String {
    serde_json::to_string(&path.to_string_lossy()).expect("json")
}

impl Sandbox {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "klark-trust-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");
        let root = root.canonicalize().expect("canonical");
        let home = root.join("home");
        let main = root.join("repo");
        let worktree = root.join("wt");
        std::fs::create_dir_all(&home).expect("home");
        let admin = main.join(".git/worktrees/wt");
        write(&admin.join("commondir"), "../..\n");
        write(
            &admin.join("gitdir"),
            &format!("{}\n", worktree.join(".git").display()),
        );
        write(
            &worktree.join(".git"),
            &format!("gitdir: {}\n", admin.display()),
        );
        Self {
            root,
            home,
            main,
            worktree,
        }
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.root.join(name);
        std::fs::create_dir_all(&folder).expect("folder");
        folder
    }

    pub(crate) fn trust(&self, store: TrustStore, folder: &Path) {
        match store {
            TrustStore::Claude => write(
                &self.home.join(".claude.json"),
                &format!(
                    "{{\"projects\":{{{}:{{\"hasTrustDialogAccepted\":true}}}}}}",
                    quoted(folder)
                ),
            ),
            TrustStore::Codex => write(
                &self.home.join(".codex/config.toml"),
                &format!("[projects.{}]\ntrust_level = \"trusted\"\n", quoted(folder)),
            ),
            TrustStore::Agy => write(
                &self.home.join(".gemini/antigravity-cli/settings.json"),
                &format!("{{\"trustedWorkspaces\":[{}]}}", quoted(folder)),
            ),
        }
    }

    pub(crate) fn process(&self, cwd: &Path) -> AgentProcess {
        AgentProcess {
            cwd: cwd.to_path_buf(),
            env: Some(AgentEnv {
                home: Some(self.home.clone()),
                ..Default::default()
            }),
        }
    }
}

const STORES: [TrustStore; 3] = [TrustStore::Claude, TrustStore::Codex, TrustStore::Agy];

fn request(store: TrustStore, mode: AutoTrust) -> TrustRequest {
    TrustRequest {
        store,
        mode,
        forced: false,
        new_folder: None,
    }
}

fn known(sandbox: &Sandbox, store: TrustStore, cwd: &Path) -> Option<AgentTrustAnswer> {
    decide(
        &request(store, AutoTrust::Known),
        &sandbox.process(cwd),
        &[],
    )
}

#[test]
fn a_worktree_of_a_trusted_repository_is_answered() {
    for store in STORES {
        let sandbox = Sandbox::new();
        assert_eq!(known(&sandbox, store, &sandbox.worktree), None, "no store");
        sandbox.trust(store, &sandbox.main);
        assert_eq!(
            known(&sandbox, store, &sandbox.worktree),
            Some(AgentTrustAnswer::KnownWorktree),
            "{store:?}"
        );
        // The main checkout is not a worktree, and neither is a subfolder.
        assert_eq!(known(&sandbox, store, &sandbox.main), None);
        let below = sandbox.folder("wt/sub");
        assert_eq!(known(&sandbox, store, &below), None);
    }
}

#[test]
fn another_trusted_folder_or_a_trusted_parent_is_not_enough() {
    for store in STORES {
        let sandbox = Sandbox::new();
        sandbox.trust(store, &sandbox.folder("other"));
        assert_eq!(known(&sandbox, store, &sandbox.worktree), None);
        sandbox.trust(store, sandbox.main.parent().expect("parent"));
        assert_eq!(known(&sandbox, store, &sandbox.worktree), None);
    }
}

#[test]
fn a_git_file_pointing_at_a_trusted_repository_is_refused() {
    let sandbox = Sandbox::new();
    sandbox.trust(TrustStore::Claude, &sandbox.main);
    let forged = sandbox.folder("forged");
    let git_file = std::fs::read_to_string(sandbox.worktree.join(".git")).expect("git file");
    write(&forged.join(".git"), &git_file);
    assert_eq!(known(&sandbox, TrustStore::Claude, &forged), None);
    // Straight at the repository, not at a worktree entry.
    write(
        &forged.join(".git"),
        &format!("gitdir: {}\n", sandbox.main.join(".git").display()),
    );
    assert_eq!(known(&sandbox, TrustStore::Claude, &forged), None);
}

#[cfg(unix)]
#[test]
fn symlinked_git_parts_are_refused() {
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    sandbox.trust(TrustStore::Claude, &sandbox.main);
    let linked = sandbox.folder("linked");
    symlink(sandbox.worktree.join(".git"), linked.join(".git")).expect("symlink");
    assert_eq!(known(&sandbox, TrustStore::Claude, &linked), None);

    let admin = sandbox.main.join(".git/worktrees/wt");
    let moved = sandbox.folder("moved").join("wt");
    std::fs::rename(&admin, &moved).expect("move");
    symlink(&moved, &admin).expect("symlink");
    assert_eq!(known(&sandbox, TrustStore::Claude, &sandbox.worktree), None);
}

#[test]
fn an_unreadable_or_malformed_store_is_not_answered() {
    for store in STORES {
        let sandbox = Sandbox::new();
        sandbox.trust(store, &sandbox.main);
        let file = match store {
            TrustStore::Claude => sandbox.home.join(".claude.json"),
            TrustStore::Codex => sandbox.home.join(".codex/config.toml"),
            TrustStore::Agy => sandbox.home.join(".gemini/antigravity-cli/settings.json"),
        };
        write(&file, "{ not = [ valid");
        assert_eq!(known(&sandbox, store, &sandbox.worktree), None);
        std::fs::remove_file(&file).expect("remove");
        std::fs::create_dir(&file).expect("a folder in the way");
        assert_eq!(known(&sandbox, store, &sandbox.worktree), None);
    }
}

#[test]
fn the_agents_own_environment_names_the_store() {
    let sandbox = Sandbox::new();
    sandbox.trust(TrustStore::Claude, &sandbox.main);
    let ask = |env: Option<AgentEnv>| {
        decide(
            &request(TrustStore::Claude, AutoTrust::Known),
            &AgentProcess {
                cwd: sandbox.worktree.clone(),
                env,
            },
            &[],
        )
    };
    let with = |dir: &str| {
        Some(AgentEnv {
            home: Some(sandbox.home.clone()),
            claude_config_dir: Some(dir.into()),
            ..Default::default()
        })
    };
    assert_eq!(ask(None), None, "unreadable environment");
    assert_eq!(ask(Some(AgentEnv::default())), None, "no home");
    assert_eq!(ask(with("")), None);
    assert_eq!(ask(with("relative")), None);
    let other = sandbox.folder("config");
    assert_eq!(
        ask(with(&other.to_string_lossy())),
        None,
        "empty config dir"
    );
    std::fs::copy(
        sandbox.home.join(".claude.json"),
        other.join(".claude.json"),
    )
    .expect("copy");
    assert_eq!(
        ask(with(&other.to_string_lossy())),
        Some(AgentTrustAnswer::KnownWorktree)
    );
}

#[test]
fn a_worktree_codex_marks_untrusted_is_not_answered() {
    let sandbox = Sandbox::new();
    write(
        &sandbox.home.join(".codex/config.toml"),
        &format!(
            "[projects.{}]\ntrust_level = \"trusted\"\n[projects.{}]\ntrust_level = \"untrusted\"\n",
            quoted(&sandbox.main),
            quoted(&sandbox.worktree)
        ),
    );
    assert_eq!(known(&sandbox, TrustStore::Codex, &sandbox.worktree), None);
}

#[test]
fn modes_and_the_trust_flag() {
    let sandbox = Sandbox::new();
    sandbox.trust(TrustStore::Claude, &sandbox.main);
    let plain = sandbox.folder("plain");
    let ask = |mode, forced, cwd: &Path| {
        let request = TrustRequest {
            forced,
            ..request(TrustStore::Claude, mode)
        };
        decide(&request, &sandbox.process(cwd), &[])
    };
    assert_eq!(ask(AutoTrust::Off, false, &sandbox.worktree), None);
    assert_eq!(
        ask(AutoTrust::Off, true, &plain),
        Some(AgentTrustAnswer::Flag)
    );
    assert_eq!(ask(AutoTrust::Known, false, &plain), None);
    assert_eq!(
        ask(AutoTrust::All, false, &plain),
        Some(AgentTrustAnswer::All)
    );
    assert_eq!(ask(AutoTrust::All, true, &sandbox.root.join("gone")), None);
}

#[test]
fn the_shown_path_must_be_the_panes_folder() {
    let sandbox = Sandbox::new();
    let folder = sandbox.folder("home/project");
    let ask = |shown: &str| {
        let request = TrustRequest {
            forced: true,
            ..request(TrustStore::Claude, AutoTrust::Known)
        };
        let shown = [(TrustPath::Folder, shown.to_owned())];
        decide(&request, &sandbox.process(&folder), &shown).is_some()
    };
    assert!(ask(&folder.to_string_lossy()));
    assert!(ask("~/project"));
    for other in ["~", "~/other", "project", "…/project", "~other/project"] {
        assert!(!ask(other), "{other}");
    }
    assert!(!ask(&sandbox.main.to_string_lossy()));
}

#[test]
fn a_new_folder_counts_only_while_it_is_still_empty() {
    let sandbox = Sandbox::new();
    let folder = sandbox.folder("new");
    let ask = |mode| {
        let request = TrustRequest {
            new_folder: Some(folder.clone()),
            ..request(TrustStore::Claude, mode)
        };
        decide(&request, &sandbox.process(&folder), &[])
    };
    let yes = Some(AgentTrustAnswer::NewFolder);
    assert_eq!(ask(AutoTrust::Known), yes);
    assert_eq!(ask(AutoTrust::Off), None);

    let git = folder.join(".git");
    for dir in ["objects/info", "objects/pack", "refs/heads", "info"] {
        std::fs::create_dir_all(git.join(dir)).expect("dirs");
    }
    write(&git.join("HEAD"), "ref: refs/heads/main\n");
    write(&git.join("config"), "[core]\n\tbare = false\n");
    write(&git.join("hooks/pre-commit.sample"), "");
    assert_eq!(ask(AutoTrust::Known), yes, "an empty git init");

    for (path, text) in [
        (git.join("hooks/pre-commit"), ""),
        (git.join("index"), ""),
        (git.join("refs/heads/main"), "0\n"),
        (git.join("config"), "[core]\n\tfsmonitor = run\n"),
        (folder.join("file"), ""),
    ] {
        let before = std::fs::read_to_string(&path).ok();
        write(&path, text);
        assert_eq!(ask(AutoTrust::Known), None, "{}", path.display());
        match before {
            Some(before) => write(&path, &before),
            None => std::fs::remove_file(&path).expect("remove"),
        }
    }
    assert_eq!(ask(AutoTrust::Known), yes);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_process_environment_can_be_read() {
    let process = read_agent_process(std::process::id()).expect("this process");
    assert!(process.env.is_some());
}

const FILES_HERE: &str =
    "Files here can run code without asking. Learn more: https://code.claude.com/docs/en/permissions";
const CODEX_TRUST: &str = "Trust this folder? Codex can read, edit, and run files here, subject to your permission settings. Folder settings\ncan run code automatically, even without a model request. Continue only if you trust these files. Your trust\ndecision will be saved.";

fn claude_options(highlighted: usize, what: &str) -> String {
    let mark = |row| if row == highlighted { "❯ " } else { "  " };
    format!(
        "{}No, exit\n{}Yes, I trust this {what}\nenter to confirm · esc to cancel",
        mark(0),
        mark(1)
    )
}

/// A main checkout or a plain folder.
pub(crate) fn claude_screen(path: &str, highlighted: usize) -> String {
    format!(
        "Trust this folder?\n\n{path}\n\n{FILES_HERE}\n\n{}",
        claude_options(highlighted, "folder")
    )
}

/// A linked worktree.
pub(crate) fn claude_worktree_screen(main: &str, worktree: &str, highlighted: usize) -> String {
    format!(
        "Trust this repository?\n{main}\nOpened from {worktree}\n{FILES_HERE}\n{}",
        claude_options(highlighted, "repository")
    )
}

pub(crate) fn codex_screen(path: &str, repo: Option<&str>) -> String {
    let note = repo.map_or_else(String::new, |repo| {
        format!("  Note: You’re in a subdirectory of a Git project. Trusting will apply to the repository root:\n  {repo}\n")
    });
    format!(
        "  Folder access\n  {path}\n\n{note}  {CODEX_TRUST}\n\n› 1. Trust and continue\n  2. Back to Agent Command Center\n\n  enter continue · esc back\n"
    )
}

pub(crate) fn agy_screen(path: &str) -> String {
    format!(
        "Accessing workspace:\n{path}\nDo you trust the contents of this project?\nAntigravity CLI requires permission to read, edit, and execute files here.\n> Yes, I trust this folder\n  No, exit\n↑/↓ Navigate · enter Confirm\n                                   auto · some model · medium"
    )
}

/// The screen as a pane `width` columns wide wraps it, mid-word.
pub(crate) fn narrow(screen: &str, width: usize) -> String {
    let mut wrapped = String::new();
    for line in screen.lines() {
        for (index, ch) in line.chars().enumerate() {
            if index > 0 && index % width == 0 {
                wrapped.push('\n');
            }
            wrapped.push(ch);
        }
        wrapped.push('\n');
    }
    wrapped
}

fn spec(agent: Agent) -> TrustDialogSpec {
    trust_dialog(agent).expect("a trust dialog")
}

#[test]
fn only_claude_codex_and_agy_have_a_dialog() {
    for agent in Agent::ALL {
        let expected = matches!(agent, Agent::Claude | Agent::Codex | Agent::Antigravity);
        assert_eq!(trust_dialog(agent).is_some(), expected, "{agent:?}");
    }
}

#[test]
fn every_variant_is_read_at_full_width_and_wrapped() {
    use TrustPath::{Folder, Repo};
    const MAIN: &str = "/made-up/projects/some-long-repository-name/main";
    const WORKTREE: &str = "/made-up/projects/some-long-repository-name/wt/x";
    let cases = [
        (
            Agent::Claude,
            claude_worktree_screen(MAIN, WORKTREE, 0),
            0,
            vec![(Repo, MAIN), (Folder, WORKTREE)],
        ),
        (
            Agent::Claude,
            claude_screen(MAIN, 0),
            1,
            vec![(Folder, MAIN)],
        ),
        (
            Agent::Codex,
            codex_screen(WORKTREE, Some(MAIN)),
            0,
            vec![(Folder, WORKTREE), (Repo, MAIN)],
        ),
        (
            Agent::Codex,
            codex_screen(MAIN, None),
            1,
            vec![(Folder, MAIN)],
        ),
        (
            Agent::Antigravity,
            agy_screen(WORKTREE),
            0,
            vec![(Folder, WORKTREE)],
        ),
    ];
    for (agent, screen, variant, paths) in cases {
        let expected = Some(TrustDialog {
            variant,
            paths: paths
                .iter()
                .map(|(slot, path)| (*slot, (*path).to_owned()))
                .collect(),
            highlighted: 0,
        });
        let spec = spec(agent);
        let full = format!("$ start\n{screen}\n\n");
        assert_eq!(read_dialog(&spec, &full), expected, "{screen}");
        // Option rows, footer and status line fit in these widths.
        for width in [44, 57, 80] {
            let mut wrapped = narrow(&screen, width);
            if agent == Agent::Antigravity {
                let (dialog, _) = screen.rsplit_once('\n').expect("status line");
                wrapped = narrow(dialog, width) + "auto · some model · medium";
            }
            assert_eq!(read_dialog(&spec, &wrapped), expected, "{width}: {wrapped}");
        }
    }
}

#[test]
fn text_wrapped_between_words_is_still_read() {
    let claude = claude_worktree_screen("/made-up/main", "/made-up/wt/x", 0);
    let claude = claude.replace("Opened from ", "Opened from\n");
    assert!(read_dialog(&spec(Agent::Claude), &claude).is_some());
    let codex = codex_screen("/made-up/wt/x", Some("/made-up/main"));
    let codex = codex.replace("Git project. ", "Git project.\n  ");
    assert!(read_dialog(&spec(Agent::Codex), &codex).is_some());
}

#[test]
fn the_marker_may_already_be_on_yes() {
    let screen = claude_screen("/made-up/dir", 1);
    let dialog = read_dialog(&spec(Agent::Claude), &screen).expect("dialog");
    assert_eq!(dialog.highlighted, 1);
}

#[test]
fn anything_else_is_not_the_dialog() {
    let claude = spec(Agent::Claude);
    let good = claude_screen("/made-up/dir", 0);
    for screen in [
        String::new(),
        "Detected a custom API key in your environment\nANTHROPIC_API_KEY: made-up\nDo you want to use this API key?\n  Yes\n❯ No (recommended)\nenter to confirm · esc to cancel".to_owned(),
        // The words of the dialog in another one.
        "Bash command\n  echo 'Trust this folder?'\nDo you want to proceed?\n❯ 1. Yes\n  2. No, exit\nesc to cancel".to_owned(),
        // Quoted above a composer.
        format!("{good}\n❯ \n? for shortcuts"),
        // Claude draws nothing under its footer.
        format!("{good}\nauto · some model · medium"),
        good.replace("  Yes, I trust this folder", "  Yes, I trust this folder\n  Yes, always"),
        good.replace("  Yes,", "❯ Yes,"),
        good.replace("❯ No", "  No"),
        good.replace("esc to cancel", "esc to exit"),
        good.replace("/made-up/dir", "Reads and runs your files"),
        good.replace("without asking", "when asked"),
        claude_screen("", 0),
        good.replace("Trust this folder?", "Trust this plugin?"),
    ] {
        assert_eq!(read_dialog(&claude, &screen), None, "{screen}");
    }
}

#[test]
fn only_one_status_line_may_follow_agys_footer() {
    let agy = spec(Agent::Antigravity);
    let good = agy_screen("/made-up/wt/x");
    let (without, _) = good.rsplit_once('\n').expect("status line");
    assert!(read_dialog(&agy, without).is_some());
    assert!(read_dialog(&agy, &format!("{good}\nanother line")).is_none());
    for line in [
        "> Yes, I trust this folder",
        "No, exit",
        "Yes",
        "no",
        "2. Back",
        "❯ anything",
        "Allow this command?",
    ] {
        let screen = format!("{without}\n{line}");
        assert!(read_dialog(&agy, &screen).is_none(), "{line}");
    }
}

#[test]
fn agys_footer_may_change_its_letter_case_and_nothing_else_may() {
    let agy = spec(Agent::Antigravity);
    let good = agy_screen("/made-up/wt/x");
    // 1.6.7
    let lower = good.replace("Navigate · enter Confirm", "navigate · enter confirm");
    assert_ne!(good, lower);
    assert_eq!(read_dialog(&agy, &lower), read_dialog(&agy, &good));
    assert!(read_dialog(&agy, &lower).is_some());
    for screen in [
        lower.replace("enter confirm", "enter delete"),
        lower.replace("Yes, I trust this folder", "yes, i trust this folder"),
        lower.replace("Do you trust the contents", "do you trust the contents"),
    ] {
        assert!(read_dialog(&agy, &screen).is_none(), "{screen}");
    }
}

#[test]
fn every_shown_path_is_checked_whatever_allows_the_answer() {
    let sandbox = Sandbox::new();
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let other = sandbox.folder("other");
    let plain = sandbox.folder("plain");
    sandbox.trust(TrustStore::Claude, &sandbox.main);
    for (forced, mode) in [
        (true, AutoTrust::Off),
        (false, AutoTrust::All),
        (false, AutoTrust::Known),
    ] {
        let ask = |cwd: &Path, folder: &Path, repo: Option<&Path>| {
            let request = TrustRequest {
                forced,
                ..request(TrustStore::Claude, mode)
            };
            let mut shown = vec![(TrustPath::Folder, text(folder))];
            shown.extend(repo.map(|repo| (TrustPath::Repo, text(repo))));
            decide(&request, &sandbox.process(cwd), &shown).is_some()
        };
        let (worktree, main) = (sandbox.worktree.as_path(), sandbox.main.as_path());
        assert!(ask(worktree, worktree, Some(main)), "{mode:?}");
        assert!(!ask(worktree, &other, Some(main)));
        assert!(!ask(worktree, main, Some(main)));
        assert!(!ask(worktree, worktree, Some(&other)));
        assert!(!ask(worktree, worktree, main.parent()));
        assert!(!ask(worktree, worktree, Some(worktree)));
        // Not a verified worktree: there is no repository to name.
        assert!(!ask(&plain, &plain, Some(main)));
        assert!(!ask(&plain, &plain, Some(&plain)));
    }
}
