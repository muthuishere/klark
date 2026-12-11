#[path = "worktree_bindings.rs"]
pub(crate) mod bindings;

#[path = "worktree_clean.rs"]
mod clean;

pub(crate) use bindings::command;

pub(super) fn run_worktree_command(args: &[String]) -> std::io::Result<i32> {
    // `clean` is client-side: it lists worktrees, checks which branches are merged, then removes them.
    if args.first().map(String::as_str) == Some("clean") {
        return clean::run(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("create") {
        return run_worktree_create(args);
    }
    super::run_json_request(bindings::request(args))
}

/// Which agent `worktree create` starts in the new worktree's root pane.
#[derive(Debug, PartialEq, Eq)]
enum AgentChoice {
    /// Same kind as the agent in the calling pane, if any.
    Inherit,
    Kind(String),
    None,
}

/// Splits `--agent KIND`, `--agent=KIND` and `--no-agent` off the create args.
fn split_agent_args(args: &[String]) -> Result<(AgentChoice, Vec<String>), String> {
    let mut choice = AgentChoice::Inherit;
    let mut rest = Vec::with_capacity(args.len());
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--no-agent" {
            choice = AgentChoice::None;
        } else if arg == "--agent" {
            let kind = iter.next().ok_or("--agent requires a KIND")?;
            choice = AgentChoice::Kind(agent_kind_alias(kind));
        } else if let Some(kind) = arg.strip_prefix("--agent=") {
            choice = AgentChoice::Kind(agent_kind_alias(kind));
        } else {
            rest.push(arg.clone());
        }
    }
    Ok((choice, rest))
}

/// `google` and `antigravity` mean Antigravity's CLI, `agy`.
fn agent_kind_alias(kind: &str) -> String {
    match kind {
        "google" | "antigravity" => "agy".into(),
        other => other.into(),
    }
}

/// Agent name from the workspace label: lowercase, runs of other characters to `-`,
/// starts with a letter, at most 32 characters.
fn worktree_agent_name(label: &str) -> Option<String> {
    let mut out = String::new();
    for ch in label.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' {
            out.push(ch);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let start = out.find(|c: char| c.is_ascii_lowercase())?;
    let mut name: String = out[start..].chars().take(32).collect();
    while name.ends_with('-') {
        name.pop();
    }
    (!name.is_empty()).then_some(name)
}

fn caller_agent_kind() -> Option<String> {
    if super::target::is_remote() {
        return None;
    }
    let pane_id = std::env::var("KLARK_PANE_ID").ok()?;
    let response = super::send_request(&crate::api::schema::Request {
        id: "cli:worktree:create:caller".into(),
        method: crate::api::schema::Method::PaneGet(crate::api::schema::PaneTarget { pane_id }),
    })
    .ok()?;
    response["result"]["pane"]["agent"]
        .as_str()
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned)
}

fn run_worktree_create(args: &[String]) -> std::io::Result<i32> {
    let (choice, rest) = match split_agent_args(args) {
        Ok(split) => split,
        Err(message) => {
            eprintln!("{message}");
            return Ok(2);
        }
    };
    let request = match bindings::request(&rest) {
        Ok(request) => request,
        Err(error) => return super::run_json_request(Err(error)),
    };
    let response = super::send_request(&request)?;
    let code = super::print_response(&response)?;
    if code != 0 {
        return Ok(code);
    }
    let kind = match choice {
        AgentChoice::None => return Ok(0),
        AgentChoice::Kind(kind) => kind,
        AgentChoice::Inherit => match caller_agent_kind() {
            Some(kind) => kind,
            None => return Ok(0),
        },
    };
    let result = &response["result"];
    let Some(pane_id) = result["root_pane"]["pane_id"].as_str() else {
        eprintln!("worktree created, but the response had no root pane; agent not started");
        return Ok(0);
    };
    let label = result["workspace"]["label"].as_str().unwrap_or_default();
    let Some(name) = worktree_agent_name(label) else {
        eprintln!("worktree created, but no agent name could be made from label {label:?}; agent not started");
        return Ok(0);
    };
    super::agent::start_in_pane(name, kind, pane_id.to_owned())
}

fn normalize_path_arg(value: &str) -> std::io::Result<String> {
    if super::target::is_remote() {
        if super::target::remote_path_is_absolute(value) || value == "~" || value.starts_with("~/")
        {
            return Ok(value.to_owned());
        }
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "remote worktree paths must be absolute or start with ~/",
        ));
    }
    let path = crate::worktree::expand_tilde_path(value);
    let absolute = if path.is_absolute() {
        path
    } else {
        std::env::current_dir()?.join(path)
    };
    Ok(absolute.display().to_string())
}

#[cfg(test)]
mod machine_tests {
    #[test]
    fn worktree_create_splits_agent_flags() {
        use super::{split_agent_args, AgentChoice};
        let (choice, rest) =
            split_agent_args(&args(&["create", "--agent", "codex", "--branch", "x"])).unwrap();
        assert_eq!(choice, AgentChoice::Kind("codex".into()));
        assert_eq!(rest, args(&["create", "--branch", "x"]));
        let (choice, _) = split_agent_args(&args(&["create", "--agent=devin"])).unwrap();
        assert_eq!(choice, AgentChoice::Kind("devin".into()));
        let (choice, _) = split_agent_args(&args(&["create", "--agent", "google"])).unwrap();
        assert_eq!(choice, AgentChoice::Kind("agy".into()));
        let (choice, _) = split_agent_args(&args(&["create", "--no-agent"])).unwrap();
        assert_eq!(choice, AgentChoice::None);
        let (choice, _) = split_agent_args(&args(&["create"])).unwrap();
        assert_eq!(choice, AgentChoice::Inherit);
        assert!(split_agent_args(&args(&["create", "--agent"])).is_err());
    }

    #[test]
    fn worktree_agent_name_from_label() {
        use super::worktree_agent_name;
        assert_eq!(
            worktree_agent_name("klark worktree-agent").as_deref(),
            Some("klark-worktree-agent")
        );
        assert_eq!(
            worktree_agent_name("feat/Foo Bar").as_deref(),
            Some("feat-foo-bar")
        );
        assert_eq!(worktree_agent_name("123 abc").as_deref(), Some("abc"));
        assert_eq!(worktree_agent_name("---"), None);
        assert_eq!(worktree_agent_name(&"a".repeat(40)).unwrap().len(), 32);
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn simple_families_worktree_rejects_invalid_grammar_before_transport() {
        for values in [
            vec!["list", "--workspace"],
            vec!["list", "--workspace", "2", "--cwd", "."],
            vec!["create", "--branch"],
            vec!["create", "--base"],
            vec!["create", "--path"],
            vec!["create", "--label"],
            vec!["create", "--focus=true"],
            vec!["create", "--workspace", "2", "--cwd", "."],
            vec!["open"],
            vec!["open", "--json"],
            vec!["open", "--path", ".", "--branch", "topic"],
            vec![
                "open",
                "--workspace",
                "2",
                "--cwd",
                ".",
                "--branch",
                "topic",
            ],
            vec!["remove"],
            vec!["remove", "--json", "--force", "--trust-repository"],
            vec!["remove", "--workspace"],
        ] {
            assert!(
                super::bindings::request(&args(&values)).is_err(),
                "argv: {values:?}"
            );
        }
    }

    #[test]
    fn simple_families_worktree_validates_every_path_occurrence() {
        crate::cli::target::with_test_client(crate::api::client::ApiClient::local(), || {
            for values in [
                vec!["list", "--cwd", "relative", "--cwd", "/valid"],
                vec!["create", "--path", "relative", "--path", "/valid"],
                vec!["open", "--path", "relative", "--path", "/valid"],
            ] {
                assert!(super::bindings::request(&args(&values)).is_err());
            }
            assert_eq!(super::normalize_path_arg("~").unwrap(), "~");
        });
    }

    #[test]
    fn simple_families_worktree_dto_literal_defaults() {
        use crate::api::schema::{
            WorktreeCreateParams, WorktreeListParams, WorktreeOpenParams, WorktreeRemoveParams,
        };
        assert_eq!(
            serde_json::to_value(WorktreeListParams::default()).unwrap(),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(WorktreeCreateParams::default()).unwrap(),
            serde_json::json!({"focus": false})
        );
        assert_eq!(
            serde_json::to_value(WorktreeOpenParams::default()).unwrap(),
            serde_json::json!({"focus": false})
        );
        let remove: WorktreeRemoveParams =
            serde_json::from_value(serde_json::json!({"workspace_id": "ws-2"})).unwrap();
        assert!(!remove.force);
        assert!(!remove.trust_repository);
        assert_eq!(
            serde_json::to_value(remove).unwrap(),
            serde_json::json!({"workspace_id": "ws-2", "force": false})
        );
    }

    #[test]
    fn remote_worktree_paths_are_not_expanded_on_the_caller_machine() {
        crate::cli::target::with_test_client(crate::api::client::ApiClient::local(), || {
            for path in [
                "~/Projects/klark",
                "/Users/can/Projects/klark",
                r"C:\work\repo",
                "C:/work/repo",
                r"\\host\share\repo",
            ] {
                assert_eq!(super::normalize_path_arg(path).unwrap(), path);
            }
            assert!(super::normalize_path_arg("../other").is_err());
            assert!(super::normalize_path_arg("C:relative").is_err());
        });
    }
}
