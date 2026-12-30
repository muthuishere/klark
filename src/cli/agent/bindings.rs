use clap::{ArgGroup, ArgMatches, Command};

use crate::api::schema::agents::{
    AgentPromptProjection, AgentPromptWaitProjection, AgentReadProjection, AgentRenameProjection,
    AgentSendKeysProjection, AgentStartProjection, AgentWaitProjection,
};
use crate::api::schema::{
    AgentPromptParams, AgentReadParams, AgentRenameParams, AgentSendKeysParams, AgentStartParams,
    AgentStatus, AgentTarget, AgentWaitParams, ReadFormat, ReadSource, READ_FORMATS, READ_SOURCES,
};
pub(crate) use crate::cli::projection::optional_text;
use crate::cli::projection::{
    choices, cli_projection, parse_choice, Choice, Field, Input, ParseError,
};

const STATUSES: &[Choice<AgentStatus>] = &[
    Choice::new("idle", AgentStatus::Idle),
    Choice::new("working", AgentStatus::Working),
    Choice::new("blocked", AgentStatus::Blocked),
    Choice::new("done", AgentStatus::Done),
    Choice::new("unknown", AgentStatus::Unknown),
];
const EXPLAIN_FORMATS: &[Choice<bool>] = &[Choice::new("text", false), Choice::new("json", true)];

pub(crate) fn target() -> Input<String> {
    text_position("target", "TARGET", 0).help(
        "Pane id or agent name in this session, or session/agent and machine/session/agent for another klark session on this machine",
    )
}

pub(crate) fn text_position(
    name: &'static str,
    value_name: &'static str,
    index: usize,
) -> Input<String> {
    Input::positional(name, index, |slot, value| {
        *slot = value.to_owned();
        Ok(())
    })
    .value_name(value_name)
}

pub(crate) fn until() -> Input<Vec<AgentStatus>> {
    Input::<Vec<AgentStatus>>::value("until", "STATUS", |slot, value| {
        slot.push(parse_choice(STATUSES, "agent status", value)?);
        Ok(())
    })
    .configure(|arg| choices(arg, STATUSES))
}

pub(crate) fn timeout() -> Input<Option<u64>> {
    Input::value("timeout", "MS", |slot, value| {
        *slot = Some(super::super::parse_u64_flag("--timeout", value)?);
        Ok(())
    })
    .configure(|arg| arg.value_parser(clap::builder::ValueParser::new(validate_timeout)))
}

fn validate_timeout(value: &str) -> Result<String, String> {
    super::super::parse_u64_flag("--timeout", value)
        .map(|_| value.to_owned())
        .map_err(|error| error.to_string())
}

pub(crate) fn source() -> Input<ReadSource> {
    Input::value("source", "SOURCE", |slot, value| {
        *slot = parse_choice(READ_SOURCES, "read source", value)?;
        Ok(())
    })
    .configure(|arg| choices(arg, READ_SOURCES))
}

pub(crate) fn format() -> Input<ReadFormat> {
    Input::value("format", "FORMAT", |slot, value| {
        *slot = parse_choice(READ_FORMATS, "read format", value)?;
        Ok(())
    })
    .configure(|arg| choices(arg, READ_FORMATS))
}

pub(crate) fn ansi() -> Input<ReadFormat> {
    Input::flag("ansi", |slot, _| {
        *slot = ReadFormat::Ansi;
        Ok(())
    })
}

pub(crate) fn lines() -> Input<Option<u32>> {
    Input::value("lines", "N", |slot, value| {
        *slot = Some(super::super::parse_u32_flag("--lines", value)?);
        Ok(())
    })
}

pub(crate) fn keys() -> Input<Vec<String>> {
    Input::<Vec<String>>::positional("key", 1, |slot, value| {
        slot.push(value.to_owned());
        Ok(())
    })
    .value_name("KEY")
    .configure(|arg| arg.num_args(1..))
    .verbatim()
}

pub(crate) fn trust() -> Input<bool> {
    Input::flag("trust", |slot, _| {
        *slot = true;
        Ok(())
    })
    .help(
        "Answer the agent's folder trust prompt for this launch, whatever [agents] auto_trust says; in a git worktree the agent then trusts the whole repository",
    )
}

pub(crate) fn agent_args() -> Input<Vec<String>> {
    Input::<Vec<String>>::positional("agent_args", 1, |slot, value| {
        slot.push(value.to_owned());
        Ok(())
    })
    .value_name("AGENT_ARG")
    .configure(|arg| arg.required(false).num_args(0..).last(true))
}

pub(crate) fn kind() -> Input<String> {
    Input::value("kind", "KIND", |slot, value| {
        *slot = value.to_owned();
        Ok(())
    })
    .required()
    .configure(|arg| arg.value_parser(AgentKindCodec))
    .help("Supported agent kind and canonical executable")
}

/// Lists kinds for help and completion. Only the final `--kind` is validated, by
/// `agent_start`, so an overwritten earlier value is not rejected.
#[derive(Clone)]
struct AgentKindCodec;

impl clap::builder::TypedValueParser for AgentKindCodec {
    type Value = String;

    fn parse_ref(
        &self,
        command: &Command,
        argument: Option<&clap::Arg>,
        value: &std::ffi::OsStr,
    ) -> Result<String, clap::Error> {
        clap::builder::StringValueParser::new().parse_ref(command, argument, value)
    }

    fn possible_values(
        &self,
    ) -> Option<Box<dyn Iterator<Item = clap::builder::PossibleValue> + '_>> {
        Some(Box::new(crate::detect::Agent::ALL.into_iter().map(
            |agent| clap::builder::PossibleValue::new(crate::detect::agent_label(agent)),
        )))
    }
}

pub(crate) fn pane() -> Input<String> {
    Input::value("pane", "ID", |slot, value| {
        *slot = super::super::normalize_pane_id(value);
        Ok(())
    })
    .required()
    .help("Existing pane at an interactive shell prompt")
}

pub(crate) fn rename_name() -> Input<Option<String>> {
    Input::positional("name", 1, |slot, value| {
        *slot = Some(value.to_owned());
        Ok(())
    })
    .value_name("NAME")
    .verbatim()
    .configure(|arg| arg.required(false).conflicts_with("clear"))
}

pub(crate) fn clear_name() -> Input<Option<String>> {
    Input::flag("clear", |slot, _| {
        *slot = None;
        Ok(())
    })
}

pub(crate) fn wait_presence() -> Input<Option<crate::api::schema::AgentPromptWaitOptions>> {
    Input::flag("wait", |slot, _| {
        *slot = Some(crate::api::schema::AgentPromptWaitOptions {
            until: Vec::new(),
            timeout_ms: None,
            submission_deadline: None,
        });
        Ok(())
    })
    .help("Wait for the first matching state observed after submission")
}

cli_projection! {
    pub(crate) TargetProjection for AgentTarget {
        target => Field::new(String::new()).input(target()),
    }
}

pub(crate) struct Attach {
    pub(crate) target: String,
    pub(crate) takeover: bool,
}

cli_projection! {
    AttachProjection for Attach {
        target => Field::new(String::new()).input(target()),
        takeover => Field::new(false).input(Input::flag("takeover", |slot, _| { *slot = true; Ok(()) })),
    }
}

pub(crate) struct Explain {
    pub(crate) target: Option<String>,
    pub(crate) file: Option<String>,
    pub(crate) agent: Option<String>,
    pub(crate) json: bool,
    pub(crate) verbose: bool,
}

cli_projection! {
    ExplainProjection for Explain {
        target => Field::new(None).input(Input::positional("target", 0, |slot, value| {
            *slot = Some(value.to_owned()); Ok(())
        }).value_name("TARGET").configure(|arg| arg.required(false).allow_hyphen_values(false).conflicts_with("file"))),
        file => Field::new(None).input(optional_text("file", "PATH").path().configure(|arg| arg.requires("agent"))),
        agent => Field::new(None).input(optional_text("agent", "LABEL").configure(|arg| arg.requires("file").conflicts_with("target"))),
        json => Field::new(false)
            .input(Input::flag("json", |slot, _| { *slot = true; Ok(()) }))
            .input(Input::value("format", "FORMAT", |slot, value| { *slot = parse_choice(EXPLAIN_FORMATS, "explain format", value)?; Ok(()) })
                .configure(|arg| choices(arg, EXPLAIN_FORMATS))),
        verbose => Field::new(false).input(Input::flag("verbose", |slot, _| { *slot = true; Ok(()) }).configure(|arg| arg.short('v'))),
    }
}

#[derive(Debug, Default, Clone)]
pub(crate) struct ListOpts {
    pub(crate) all_sessions: bool,
    pub(crate) json: bool,
    pub(crate) closed: bool,
    pub(crate) status: Option<String>,
    pub(crate) idle_for: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct FindOpts {
    pub(crate) query: Vec<String>,
    pub(crate) json: bool,
    pub(crate) local: bool,
}

pub(crate) enum Operation {
    List(ListOpts),
    Find(FindOpts),
    Get(AgentTarget),
    Focus(AgentTarget),
    Read(AgentReadParams),
    SendKeys(AgentSendKeysParams),
    Rename(AgentRenameParams),
    Wait(AgentWaitParams),
    Prompt(AgentPromptParams),
    Start(AgentStartParams),
    Attach(Attach),
    Explain(Explain),
    Restart(super::restart::Restart),
    Resume(String),
    Pin(String, bool),
    Close(super::lifecycle::CloseCmd),
    Models(super::models::ModelsCmd),
    Model(super::models::ModelCmd),
}

fn leaf(name: &'static str, arguments: Vec<clap::Arg>, about: &'static str) -> Command {
    crate::cli::projection::command(name, arguments).about(about)
}

pub(crate) fn command() -> Command {
    Command::new("agent")
        .about("Control and inspect agent panes")
        .subcommand_required(true)
        .subcommand(leaf("list", vec![
                clap::Arg::new("all-sessions")
                    .long("all-sessions")
                    .short('a')
                    .action(clap::ArgAction::SetTrue)
                    .help("List the agents of every running klark session on this machine"),
                clap::Arg::new("status")
                    .long("status")
                    .value_name("STATUS")
                    .value_parser(crate::agent_lifecycle::LIST_STATUSES.to_vec())
                    .help("Only agents in this state (idle, working, blocked, done, unknown, closed)"),
                clap::Arg::new("idle-for")
                    .long("idle-for")
                    .value_name("DURATION")
                    .help("Only idle or done agents that have been so for at least this long (30m, 3h, 1d, 90s)"),
                clap::Arg::new("closed")
                    .long("closed")
                    .action(clap::ArgAction::SetTrue)
                    .help("Only closed agents that can be brought back with `klark agent resume`"),
                clap::Arg::new("json")
                    .long("json")
                    .action(clap::ArgAction::SetTrue)
                    .help("Print JSON even on a terminal (piped output is always JSON)"),
            ], "List agents (this session; -a for every session)")
            .after_help("On a terminal the output is a table (NAME SESSION AGENT STATE FOR FOLDER); piped or with --json it is JSON. Each agent carries `status_since` (unix seconds) and `status_seconds` (time in its state). With -a, closed agents are listed too (STATE closed). Each agent carries `session` and `address` (machine/session/name-or-pane). Any command that takes a TARGET accepts that address, or session/agent."))
        .subcommand(Command::new("find")
            .about("Find agents by repository, worktree, branch or name (read-only; creates nothing)")
            .arg(clap::Arg::new("query").value_name("QUERY").num_args(1..).required(true)
                .help("What to look for: an agent name, a repository, a worktree or a branch; case, spaces, - and _ are ignored"))
            .arg(clap::Arg::new("local").long("local").action(clap::ArgAction::SetTrue)
                .help("Only this machine (skip the hub's other machines)"))
            .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue)
                .help("Print JSON even on a terminal (piped output is always JSON)"))
            .override_usage("klark agent find <QUERY>... [--json] [--local]")
            .after_help("Finds live agents (every session on this machine, and other machines via the hub), closed agents that `klark agent resume` can bring back, and worktrees of the same repositories that have no agent. `CTX Optimize`, `ctx-optimize` and `ctx_optimize` are the same query. On a terminal the output is a table (KIND STATE NAME/ADDRESS REPO WORKTREE BRANCH PATH) and the recommended match; piped or with --json it is JSON: query, normalized, outcome (agent, ambiguous, reusable, not_found), recommended, matches (each with score, matched and the exact `next` commands) and note. Exit 0 when anything matches, 1 for not_found. It never creates, opens, resumes or messages anything: when nothing matches, the note says how to create one."))
        .subcommand(leaf("get", {
            // The output is always JSON: --json is accepted so scripts can pass it as to `list`.
            let mut arguments = TargetProjection::arguments();
            arguments.push(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue)
                .help("Accepted for scripts; the output is always JSON"));
            arguments
        }, "Show an agent"))
        .subcommand(leaf("focus", TargetProjection::arguments(), "Focus an agent"))
        .subcommand(leaf("read", AgentReadProjection::arguments(), "Read agent terminal output")
            .override_usage("klark agent read <TARGET> [OPTIONS]"))
        .subcommand(leaf("send-keys", AgentSendKeysProjection::arguments(), "Send key presses to an agent")
            .after_help("Use esc as the canonical Escape key name; escape is also accepted."))
        .subcommand(leaf("rename", AgentRenameProjection::arguments(), "Rename an agent")
            .override_usage("klark agent rename <TARGET> <NAME>|--clear")
            .group(ArgGroup::new("rename").args(["name", "clear"]).required(true)))
        .subcommand(leaf("wait", AgentWaitProjection::arguments(), "Wait until an agent reaches one of the requested states")
            .override_usage("klark agent wait <TARGET> [OPTIONS]")
            .after_help("Without --until, matches idle, done, or blocked. Use --until unknown explicitly when needed. Without --timeout, waits indefinitely."))
        .subcommand(leaf("prompt", AgentPromptProjection::arguments(), "Submit a prompt to an agent")
            .args(AgentPromptWaitProjection::arguments().into_iter().map(|arg| arg.requires("wait")))
            .override_usage("klark agent prompt <TARGET> <TEXT> [OPTIONS]")
            .after_help("If the agent is already blocked, submission is rejected with agent_blocked before any input is sent; an agent stopped at a startup dialog instead gets the prompt held (held: true) and sent when ready, unless --wait is given. A prompt for an agent that is still starting is sent when it is ready. If it becomes blocked after the text is typed, Enter is withheld and agent_blocked is returned (with the lifted unsent_draft, if any); the text stays unsent in the input. When an accepted submission starts from another non-working state, --wait requires an observed working or blocked state within 5000ms; otherwise it returns agent_prompt_stalled. A caller timeout that expires first returns timeout. It then matches idle, done, or blocked by default, or any exact --until state. It does not track turns: if the agent is already working, that active turn's completion may match."))
        .subcommand(leaf("start", AgentStartProjection::arguments(), "Start a supported interactive agent in an existing pane")
            .args(super::task_args())
            .override_usage("klark agent start <NAME> --kind <KIND> --pane <ID> [OPTIONS] [-- [AGENT_ARG]...]")
            .after_help("The pane must be at its interactive shell prompt. Success means the expected agent was detected in the same terminal and is ready for input.\n\nnext: klark agent prompt <TARGET> <TEXT> --wait"))
        .subcommand(leaf("attach", AttachProjection::arguments(), "Attach directly to an agent terminal")
            .override_usage("klark agent attach <TARGET> [OPTIONS]"))
        .subcommand(Command::new("restart")
            .about("Stop an agent and resume the same conversation in the same pane, clearing its queue")
            .args(super::restart::args())
            .override_usage("klark agent restart <TARGET> [--soft] [--force] [--kill] [--reason TEXT] [--timeout MS] [--no-notice] [--notify-senders]")
            .after_help("Refuses, unless --force, while the agent shows a dialog or runs a git, deploy or install command. Also refuses with no conversation id to resume, with no shell under the agent, or from inside the agent itself.\n\nThe agent gets SIGTERM and is started again in its pane with its resume command; Claude Code keeps its launch flags. Its current turn, background helpers and shell commands stop; messages delivered since its last reply are listed as possibly unhandled and told to the resumed agent.\n\n--soft only presses Escape: the current turn stops and Claude Code runs its queued messages next."))
        .subcommand(Command::new("resume")
            .about("Bring back a closed agent: a new pane in its folder and session, resuming its conversation")
            .args(super::lifecycle::resume_args())
            .override_usage("klark agent resume <NAME>")
            .after_help("Reads the closed-agent record (klark agent list --closed). Agents with a resume command (claude --resume ID, devin --resume ID, ...) continue the same conversation; others start a new one and say so."))
        .subcommand(Command::new("pin")
            .about("Never close this agent automatically or in bulk")
            .args(super::lifecycle::pin_args())
            .override_usage("klark agent pin <TARGET>")
            .after_help("For agents whose work lives in the session, such as an in-session schedule. The pin is kept by session and agent name, so it survives restarts; a pinned agent is skipped by `klark agent close --idle-for` and `[agents] close_idle_after`. `klark agent close <TARGET>` still closes it."))
        .subcommand(Command::new("unpin")
            .about("Allow closing this agent in bulk again")
            .args(super::lifecycle::pin_args())
            .override_usage("klark agent unpin <TARGET>"))
        .subcommand(Command::new("close")
            .about("Close an agent's pane and keep it resumable, or close every long-idle agent")
            .args(super::lifecycle::close_args())
            .override_usage("klark agent close <TARGET> | --idle-for DURATION [-a] [--dry-run] [--json]")
            .after_help("The agent is recorded as closed (klark agent list --closed) and comes back with `klark agent resume NAME`. --idle-for never closes working or blocked agents, pinned agents (klark agent pin), or the agent running the command. Without -a only this session is considered."))
        .subcommand(Command::new("models")
            .about("List the models an agent (or agent type) can switch to")
            .args(super::models::models_args())
            .override_usage("klark agent models <TARGET|TYPE> [--json]")
            .after_help("Devin: from `devin models`. Claude: the list in models.toml (no list command). Configure other agent types in models.toml in the klark config dir."))
        .subcommand(Command::new("model")
            .about("Switch a running agent's model, keeping its conversation")
            .args(super::models::model_args())
            .override_usage("klark agent model <TARGET> <MODEL> [--restart] [--wait] [--force] [--json]")
            .after_help("If the agent type has a switch command (Claude: /model MODEL) and the agent is idle, it is typed with Enter and the pane is checked for the change. Otherwise, or with --restart, the agent is restarted on the same conversation with the model flag (claude/devin: --model MODEL). Note: Claude's /model also makes it Claude's default for new sessions; --restart does not. Refuses while the agent is working unless --wait.\n\nConfig: models.toml in the klark config dir, e.g.\n  [codex]\n  models = [\"gpt-5\", \"o3\"]\n  restart_args = [\"-m\", \"{model}\"]"))
        .subcommand(leaf("explain", ExplainProjection::arguments(), "Explain agent detection state")
            .group(ArgGroup::new("explain_source").args(["target", "file"]).required(true)))
}

pub(crate) fn from_matches(matches: &ArgMatches) -> Result<Operation, ParseError> {
    let Some((name, matches)) = matches.subcommand() else {
        return Err(ParseError::Usage("missing agent command".into()));
    };
    Ok(match name {
        "list" => Operation::List(ListOpts {
            all_sessions: matches.get_flag("all-sessions"),
            json: matches.get_flag("json"),
            closed: matches.get_flag("closed"),
            status: matches.get_one::<String>("status").cloned(),
            idle_for: matches.get_one::<String>("idle-for").cloned(),
        }),
        "find" => Operation::Find(FindOpts {
            query: matches
                .get_many::<String>("query")
                .map(|v| v.cloned().collect())
                .unwrap_or_default(),
            json: matches.get_flag("json"),
            local: matches.get_flag("local"),
        }),
        "get" => Operation::Get(TargetProjection::from_matches(matches)?),
        "focus" => Operation::Focus(TargetProjection::from_matches(matches)?),
        "read" => {
            let mut params = AgentReadProjection::from_matches(matches)?;
            params.strip_ansi = !matches!(params.format, ReadFormat::Ansi);
            Operation::Read(params)
        }
        "send-keys" => Operation::SendKeys(AgentSendKeysProjection::from_matches(matches)?),
        "rename" => Operation::Rename(AgentRenameProjection::from_matches(matches)?),
        "wait" => Operation::Wait(AgentWaitProjection::from_matches(matches)?),
        "prompt" => {
            let mut params = AgentPromptProjection::from_matches(matches)?;
            if params.wait.is_some() {
                params.wait = Some(AgentPromptWaitProjection::from_matches(matches)?);
            }
            Operation::Prompt(params)
        }
        "start" => {
            let mut params = AgentStartProjection::from_matches(matches)?;
            let value = |id: &str| matches.get_one::<String>(id).map(String::as_str);
            params.prompt =
                super::read_task(value("prompt"), value("prompt_file"))?.map(|task| task.text);
            Operation::Start(params)
        }
        "attach" => Operation::Attach(AttachProjection::from_matches(matches)?),
        "explain" => Operation::Explain(ExplainProjection::from_matches(matches)?),
        "restart" => Operation::Restart(super::restart::from_matches(matches)),
        "resume" => Operation::Resume(
            matches.get_one::<String>("target").cloned().unwrap_or_default(),
        ),
        "pin" | "unpin" => Operation::Pin(
            matches.get_one::<String>("target").cloned().unwrap_or_default(),
            name == "pin",
        ),
        "close" => Operation::Close(super::lifecycle::close_from(matches)),
        "models" => Operation::Models(super::models::models_from(matches)),
        "model" => Operation::Model(super::models::model_from(matches)),
        _ => return Err(ParseError::Usage(format!("unknown agent command: {name}"))),
    })
}

#[cfg(test)]
mod choice_tests {
    #[test]
    fn agent_statuses_cover_every_api_value() {
        crate::cli::projection::assert_choices_cover_api_enum(super::STATUSES);
    }
}
