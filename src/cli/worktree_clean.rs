//! `klark worktree clean`: remove linked worktrees whose branch is already merged, and close their
//! workspaces. Dry run unless `--yes`.
//!
//! A branch counts as merged when GitHub reports a merged pull request for it (covers squash merges), or
//! when its tip is an ancestor of the base branch AND the branch has had commits of its own. A fresh
//! branch that nobody committed to is an ancestor of its base too, and must never be removed.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

const USAGE: &str = "usage: klark worktree clean [--yes] [--delete-branch] [--base REF] [--cwd PATH] [--no-gh]\n\
\n\
Removes linked worktrees whose branch is merged and closes their workspaces. Without --yes it only lists\n\
what it would do. A worktree with uncommitted changes is always kept.";

#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    yes: bool,
    delete_branch: bool,
    no_gh: bool,
    base: Option<String>,
    cwd: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--yes" | "-y" => options.yes = true,
            "--dry-run" => options.yes = false,
            "--delete-branch" => options.delete_branch = true,
            "--no-gh" => options.no_gh = true,
            "--base" => options.base = Some(iter.next().ok_or("--base needs a ref")?.clone()),
            "--cwd" => options.cwd = Some(iter.next().ok_or("--cwd needs a path")?.clone()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    Ok(options)
}

/// True when the branch reflog shows anything beyond its creation, i.e. someone committed, merged or
/// rebased on it.
fn reflog_shows_work(reflog_subjects: &str) -> bool {
    reflog_subjects
        .lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && !line.starts_with("branch: Created"))
}

fn git(repo: &Path, args: &[&str]) -> Option<(bool, String)> {
    let out = Command::new("git").current_dir(repo).args(args).output().ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
    ))
}

fn default_base(repo: &Path) -> Option<String> {
    if let Some((true, head)) = git(repo, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
        if !head.is_empty() {
            return Some(head);
        }
    }
    ["main", "master"]
        .into_iter()
        .find(|name| matches!(git(repo, &["rev-parse", "--verify", "--quiet", name]), Some((true, _))))
        .map(str::to_owned)
}

fn gh_reports_merged(repo: &Path, branch: &str) -> bool {
    Command::new("gh")
        .current_dir(repo)
        .args(["pr", "list", "--head", branch, "--state", "merged", "--json", "number", "--limit", "1"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).contains("number"))
}

pub(super) fn run(args: &[String]) -> std::io::Result<i32> {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(2);
        }
    };
    let mut list_args = vec!["list".to_owned()];
    if let Some(cwd) = &options.cwd {
        list_args.push("--cwd".into());
        list_args.push(cwd.clone());
    }
    let request = match super::bindings::request(&list_args) {
        Ok(request) => request,
        Err(_) => {
            eprintln!("{USAGE}");
            return Ok(2);
        }
    };
    let response = super::super::send_request(&request)?;
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(&response).unwrap_or_default());
        return Ok(1);
    }
    let result = &response["result"];
    let Some(repo) = result["source"]["repo_root"].as_str().map(Path::new) else {
        eprintln!("klark worktree clean: no repository for this directory");
        return Ok(1);
    };
    let Some(base) = options.base.clone().or_else(|| default_base(repo)) else {
        eprintln!("klark worktree clean: cannot find a base branch; pass --base REF");
        return Ok(1);
    };
    println!("base {base}{}", if options.yes { "" } else { " (dry run, pass --yes to remove)" });

    let mut failed = false;
    let empty = Vec::new();
    for worktree in result["worktrees"].as_array().unwrap_or(&empty) {
        if worktree["is_linked_worktree"] != Value::Bool(true) || worktree["is_bare"] == Value::Bool(true) {
            continue;
        }
        let (Some(branch), Some(path)) = (worktree["branch"].as_str(), worktree["path"].as_str()) else {
            continue;
        };
        let gh_merged = !options.no_gh && gh_reports_merged(repo, branch);
        let ancestor = matches!(
            git(repo, &["merge-base", "--is-ancestor", &format!("refs/heads/{branch}"), &base]),
            Some((true, _))
        );
        let has_work = git(repo, &["reflog", "show", "--format=%gs", &format!("refs/heads/{branch}")])
            .is_some_and(|(_, subjects)| reflog_shows_work(&subjects));
        if !(gh_merged || (ancestor && has_work)) {
            println!("keep    {branch}  not merged");
            continue;
        }
        let dirty = git(Path::new(path), &["status", "--porcelain"]).is_none_or(|(_, status)| !status.is_empty());
        if dirty {
            println!("keep    {branch}  uncommitted changes in {path}");
            continue;
        }
        if !options.yes {
            println!("remove  {branch}  {path}");
            continue;
        }
        let removed = match worktree["open_workspace_id"].as_str() {
            Some(workspace) => {
                let remove = vec!["remove".to_owned(), "--workspace".to_owned(), workspace.to_owned()];
                match super::bindings::request(&remove) {
                    Ok(request) => {
                        let response = super::super::send_request(&request)?;
                        response.get("error").is_none()
                    }
                    Err(_) => false,
                }
            }
            None => matches!(git(repo, &["worktree", "remove", path]), Some((true, _))),
        };
        if !removed {
            println!("failed  {branch}  could not remove {path}");
            failed = true;
            continue;
        }
        println!("removed {branch}  {path}");
        if options.delete_branch {
            let flag = if gh_merged && !ancestor { "-D" } else { "-d" };
            if !matches!(git(repo, &["branch", flag, branch]), Some((true, _))) {
                println!("kept branch {branch}");
            }
        }
    }
    Ok(i32::from(failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn parses_flags_and_defaults_to_dry_run() {
        assert_eq!(parse_args(&args(&[])).unwrap(), Options::default());
        let parsed = parse_args(&args(&["--yes", "--delete-branch", "--base", "origin/main", "--no-gh"])).unwrap();
        assert!(parsed.yes && parsed.delete_branch && parsed.no_gh);
        assert_eq!(parsed.base.as_deref(), Some("origin/main"));
        assert!(parse_args(&args(&["--base"])).is_err());
        assert!(parse_args(&args(&["--force"])).is_err());
    }

    #[test]
    fn a_branch_nobody_committed_to_is_not_work() {
        assert!(!reflog_shows_work("branch: Created from HEAD\n"));
        assert!(!reflog_shows_work(""));
        assert!(reflog_shows_work("commit: fix the thing\nbranch: Created from HEAD"));
        assert!(reflog_shows_work("rebase (finish): refs/heads/x onto abc"));
    }
}
