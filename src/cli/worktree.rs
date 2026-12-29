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

/// Splits `--agent KIND`, `--agent=KIND`, `--no-agent` and `--trust` off the create
/// args. Only the exact word `--trust` counts: `--trust-repository` is another flag.
fn split_agent_args(args: &[String]) -> Result<(AgentChoice, bool, Vec<String>), String> {
    let mut choice = AgentChoice::Inherit;
    let mut trust = false;
    let mut rest = Vec::with_capacity(args.len());
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--trust" {
            trust = true;
        } else if arg == "--no-agent" {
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
    Ok((choice, trust, rest))
}

/// `--name`, `--prompt`, `--prompt-file` and `--if-exists`.
#[derive(Debug, Default, PartialEq, Eq)]
struct TaskArgs {
    name: Option<String>,
    prompt: Option<String>,
    prompt_file: Option<String>,
    if_exists: Option<String>,
}

/// Splits the task flags off first, so a prompt that looks like a flag stays a prompt.
fn split_task_args(args: &[String]) -> Result<(TaskArgs, Vec<String>), String> {
    let mut task = TaskArgs::default();
    let mut rest = Vec::with_capacity(args.len());
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value.to_owned())),
            None => (arg.as_str(), None),
        };
        let slot = match flag {
            "--name" => &mut task.name,
            "--prompt" => &mut task.prompt,
            "--prompt-file" => &mut task.prompt_file,
            "--if-exists" => &mut task.if_exists,
            _ => {
                rest.push(arg.clone());
                continue;
            }
        };
        *slot = Some(match inline {
            Some(value) => value,
            None => iter
                .next()
                .cloned()
                .ok_or_else(|| format!("{flag} requires a value"))?,
        });
    }
    Ok((task, rest))
}

struct CheckedArgs {
    name: Option<String>,
    task: Option<super::agent::Task>,
    if_open: bool,
}

/// What `--name`, the task flags and `--if-exists` ask for, or why not.
fn check_task_args(kind: Option<&str>, args: &TaskArgs) -> Result<CheckedArgs, String> {
    let if_open = match args.if_exists.as_deref() {
        None | Some("open") => true,
        Some("error") => false,
        Some(other) => return Err(format!("--if-exists takes open or error, not {other}")),
    };
    if args.name.is_some() || args.prompt.is_some() || args.prompt_file.is_some() {
        let Some(kind) = kind else {
            return Err(
                "--name, --prompt and --prompt-file need an agent: pass --agent KIND".into(),
            );
        };
        if crate::detect::parse_agent_label(kind).is_none() {
            return Err(format!("unsupported interactive agent kind: {kind}"));
        }
    }
    let name = args.name.as_deref().map(crate::app::normalize_agent_name);
    if name
        .as_deref()
        .is_some_and(|name| !crate::app::valid_agent_name(name))
    {
        return Err(crate::app::INVALID_AGENT_NAME_MESSAGE.into());
    }
    let task = super::agent::read_task(args.prompt.as_deref(), args.prompt_file.as_deref())?;
    Ok(CheckedArgs {
        name,
        task,
        if_open,
    })
}

/// An explicit `--name` held by an agent outside this branch's checkout would
/// fail after the worktree exists.
fn name_taken_elsewhere(
    name: &str,
    params: &crate::api::schema::WorktreeCreateParams,
) -> std::io::Result<bool> {
    use crate::api::schema::{EmptyParams, Method, Request, WorktreeListParams};
    let agents = super::send_request(&Request {
        id: "cli:worktree:create:agents".into(),
        method: Method::AgentList(EmptyParams::default()),
    })?;
    let Some(holder) = agents["result"]["agents"].as_array().and_then(|agents| {
        agents
            .iter()
            .find(|agent| agent["name"].as_str() == Some(name))
    }) else {
        return Ok(false);
    };
    let worktrees = super::send_request(&Request {
        id: "cli:worktree:create:list".into(),
        method: Method::WorktreeList(WorktreeListParams {
            workspace_id: params.workspace_id.clone(),
            cwd: params.cwd.clone(),
            trust_repository: params.trust_repository,
        }),
    })?;
    let ours = worktrees["result"]["worktrees"]
        .as_array()
        .is_some_and(|worktrees| {
            worktrees.iter().any(|worktree| {
                worktree["branch"].as_str() == params.branch.as_deref()
                    && worktree["open_workspace_id"].is_string()
                    && worktree["open_workspace_id"] == holder["workspace_id"]
            })
        });
    Ok(!ours)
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
    let usage = |message: String| {
        eprintln!("{message}");
        Ok(2)
    };
    let split = split_task_args(args)
        .and_then(|(task, rest)| split_agent_args(&rest).map(|split| (task, split)));
    let (task_args, (choice, trust, rest)) = match split {
        Ok(split) => split,
        Err(message) => return usage(message),
    };
    if trust && choice == AgentChoice::None {
        return usage("--trust starts no agent with --no-agent; drop one of them".into());
    }
    let mut request = match bindings::request(&rest) {
        Ok(request) => request,
        Err(error) => return super::run_json_request(Err(error)),
    };

    // Everything about the agent and its task is checked before anything exists.
    let kind = match choice {
        AgentChoice::None => None,
        AgentChoice::Kind(kind) => Some(kind),
        AgentChoice::Inherit => caller_agent_kind(),
    };
    let checked = match check_task_args(kind.as_deref(), &task_args) {
        Ok(checked) => checked,
        Err(message) => return usage(message),
    };
    let CheckedArgs {
        name,
        task,
        if_open,
    } = checked;
    // An older server knows neither `worktree.ensure` nor the checkout start.
    let support = super::agent::require_task_support("cli:worktree:create")?;
    let supported = support.is_ok();
    if let Err(message) = support {
        if task.is_some() || task_args.if_exists.as_deref() == Some("open") {
            eprintln!("{message}");
            return Ok(1);
        }
    }
    let mut base_given = false;
    if let crate::api::schema::Method::WorktreeCreate(params) = &mut request.method {
        base_given = params.base.is_some();
        if let Some(name) = name.as_deref() {
            if name_taken_elsewhere(name, params)? {
                eprintln!("agent name {name} is already used by another agent");
                return Ok(1);
            }
        }
    }

    if if_open && supported {
        request.method = match request.method {
            crate::api::schema::Method::WorktreeCreate(create) => {
                crate::api::schema::Method::WorktreeEnsure(
                    crate::api::schema::worktrees::WorktreeEnsureParams {
                        create,
                        if_exists: Some(crate::api::schema::worktrees::WorktreeIfExists::Open),
                    },
                )
            }
            other => other,
        };
    }

    let response = super::send_request(&request)?;
    let code = super::print_response(&response)?;
    if code != 0 {
        return Ok(code);
    }
    let result = &response["result"];
    let already_open = result["already_open"].as_bool().unwrap_or(false);
    if already_open {
        eprintln!(
            "already open: reusing the checkout at {}{}",
            result["worktree"]["path"].as_str().unwrap_or_default(),
            if base_given {
                " (--base is ignored for an existing checkout)"
            } else {
                ""
            }
        );
    }
    let Some(kind) = kind else {
        if trust {
            eprintln!("--trust has no effect: no agent to start (use --agent KIND)");
        }
        return Ok(0);
    };
    let Some(pane_id) = result["root_pane"]["pane_id"].as_str() else {
        eprintln!("worktree created, but the response had no root pane; agent not started");
        return Ok(0);
    };
    let label = result["workspace"]["label"].as_str().unwrap_or_default();
    let any_name = name.is_none();
    let Some(name) = name.or_else(|| worktree_agent_name(label)) else {
        eprintln!("worktree created, but no agent name could be made from label {label:?}; agent not started");
        return Ok(0);
    };
    // An older server ignores the checkout fields: start as before.
    if !supported {
        return super::agent::start_in_pane(name, kind, pane_id.to_owned(), trust);
    }
    super::agent::start_in_checkout(super::agent::CheckoutStart {
        name,
        any_name,
        kind,
        pane_id: pane_id.to_owned(),
        workspace_id: result["workspace"]["workspace_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        cwd: result["worktree"]["path"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        new_pane: !already_open || result["new_workspace"].as_bool().unwrap_or(false),
        task,
        trust,
    })
}

pub(crate) fn normalize_path_arg(value: &str) -> std::io::Result<String> {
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
        let (choice, _, rest) =
            split_agent_args(&args(&["create", "--agent", "codex", "--branch", "x"])).unwrap();
        assert_eq!(choice, AgentChoice::Kind("codex".into()));
        assert_eq!(rest, args(&["create", "--branch", "x"]));
        let (choice, _, _) = split_agent_args(&args(&["create", "--agent=devin"])).unwrap();
        assert_eq!(choice, AgentChoice::Kind("devin".into()));
        let (choice, _, _) = split_agent_args(&args(&["create", "--agent", "google"])).unwrap();
        assert_eq!(choice, AgentChoice::Kind("agy".into()));
        let (choice, _, _) = split_agent_args(&args(&["create", "--no-agent"])).unwrap();
        assert_eq!(choice, AgentChoice::None);
        let (choice, _, _) = split_agent_args(&args(&["create"])).unwrap();
        assert_eq!(choice, AgentChoice::Inherit);
        assert!(split_agent_args(&args(&["create", "--agent"])).is_err());
    }

    #[test]
    fn worktree_create_splits_task_flags() {
        use super::split_task_args;
        let (task, rest) = split_task_args(&args(&[
            "create",
            "--name",
            "a",
            "--prompt=--no-agent please",
            "--if-exists=error",
            "--branch",
            "x",
        ]))
        .unwrap();
        assert_eq!(task.name.as_deref(), Some("a"));
        assert_eq!(task.prompt.as_deref(), Some("--no-agent please"));
        assert_eq!(task.if_exists.as_deref(), Some("error"));
        assert_eq!(rest, args(&["create", "--branch", "x"]));
        // A prompt that looks like a flag is still the prompt.
        let (task, rest) = split_task_args(&args(&["create", "--prompt", "--no-agent"])).unwrap();
        assert_eq!(task.prompt.as_deref(), Some("--no-agent"));
        assert_eq!(rest, args(&["create"]));
        assert!(split_task_args(&args(&["create", "--prompt-file"])).is_err());
    }

    #[test]
    fn worktree_create_checks_task_flags_before_creating() {
        use super::{check_task_args, TaskArgs};
        let task = TaskArgs {
            prompt: Some("do it".into()),
            ..TaskArgs::default()
        };
        assert!(check_task_args(None, &task).is_err());
        assert!(check_task_args(Some("nope"), &task).is_err());
        assert!(check_task_args(Some("codex"), &task).is_ok());
        let bad_name = TaskArgs {
            name: Some("9 lives".into()),
            ..TaskArgs::default()
        };
        assert!(check_task_args(Some("codex"), &bad_name).is_err());
        let bad_if_exists = TaskArgs {
            if_exists: Some("maybe".into()),
            ..TaskArgs::default()
        };
        assert!(check_task_args(None, &bad_if_exists).is_err());
        assert!(check_task_args(None, &TaskArgs::default()).unwrap().if_open);
    }

    #[test]
    fn worktree_create_keeps_trust_and_trust_repository_apart() {
        use super::split_agent_args;
        let (_, trust, rest) = split_agent_args(&args(&["create", "--trust-repository"])).unwrap();
        assert!(!trust);
        let request = super::bindings::request(&rest).unwrap();
        let params = serde_json::to_value(request).unwrap()["params"].clone();
        assert_eq!(params["trust_repository"], true);

        let (_, trust, rest) = split_agent_args(&args(&["create", "--trust"])).unwrap();
        assert!(trust);
        assert_eq!(rest, args(&["create"]));
        let request = super::bindings::request(&rest).unwrap();
        let params = serde_json::to_value(request).unwrap()["params"].clone();
        assert!(params.get("trust_repository").is_none());

        for abbreviated in ["--trust-repo", "--trus"] {
            let (_, trust, rest) = split_agent_args(&args(&["create", abbreviated])).unwrap();
            assert!(!trust, "{abbreviated}");
            assert!(super::bindings::request(&rest).is_err(), "{abbreviated}");
        }
    }

    #[test]
    fn worktree_create_refuses_trust_without_an_agent() {
        let code = super::run_worktree_create(&args(&["create", "--trust", "--no-agent"]));
        assert!(matches!(code, Ok(2)));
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
