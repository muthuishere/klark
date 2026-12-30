---
name: klark
description: "Control Klark, the terminal multiplexer for coding agents. Use when the user says klark, when input starts with [klark msg from ...], [task ...] or [klark feed ...], or, inside a klark pane (KLARK_ENV=1), to create / start / spin up an agent (claude, codex, devin, grok, agy or google, ...), go to, rename, message, close or resume an agent, open or remove a worktree, hand off or ask another agent, share this pane or give a link."
---

# Klark

Klark runs coding agents in panes, grouped into workspaces and worktrees. Works only inside a klark pane: `test "${KLARK_ENV:-}" = 1`; if not, say so and stop.

**Everyday jobs are all in this table. Run the command; don't open a reference or `--help` first.** A `<name>` is an agent name from `klark msg ls`.

| the person wants | run |
|---|---|
| see agents / find one for a repo, branch or task | `klark msg ls --local` / `klark agent find "<words>"` |
| **create** an agent for a task | the two steps below |
| **go to** an agent or its worktree | `klark agent focus <name>` |
| go to a worktree with no agent, or a closed one | `klark worktree open --cwd <repo> --branch <branch> --focus` |
| **rename** an agent / its sidebar label | `klark agent rename <old> <new>` / `klark workspace rename <workspace id> "<label>"` |
| **tell or ask** an agent something | `klark msg send <name> "<text>"`; `--fyi` before the name if no answer is needed; `parent` is the agent in the main checkout |
| tell every agent here | `klark msg send --fyi --all "<text>"` |
| see what an agent is doing / wait for it | `klark agent read <name> --source visible` / `klark agent wait <name> --timeout 600000` |
| **close** an agent (resumable) / bring it back | `klark agent close <name>` / `klark agent resume <name>` |
| **remove** a worktree (the branch stays) | `klark worktree list --cwd <repo>` → `open_workspace_id`, then `klark worktree remove --workspace <id>` |
| run a command beside me | `klark pane split --current --direction right --cwd "$PWD" --no-focus` → `pane_id`, then `klark pane run <pane_id> "<cmd>"` |
| show the person a file or picture | `klark preview <path>[:line]` in a pane beside you (`q` closes); they can also click any path you print |
| show the person a web page you made (HTML, a built site) | if `klark hooks list` shows `preview`: copy it to `~/.klark/previews/<name>/` with an `index.html`, give them `http://127.0.0.1:7480/<name>/`; not listed: `panes.md`, Previews |
| share this pane | `klark expose url` |

Agent names: lowercase letters, digits, `-` and `_`, starting with a letter, at most 32. Workspace ids are in `klark workspace list`.

## Create an agent

1. `klark agent find "<repo or task>"`. If something live fits, message it instead, unless the person asked for a new one.
2. `klark worktree create --cwd <repo root> --branch <kind>/<slug> --label "<slug>" --agent <kind> --no-focus --prompt "<the whole task, and what to report back>"`
   `<kind>` is what the person named (`claude`, `codex`, `grok`, `agy` for Google, ...). The agent is named after the label. A long task: `--prompt-file <file>`. `--focus` takes them there.

Running it again is safe: same worktree and agent, no second task.
If klark says the agent waits on a startup prompt, tell the person: `klark agent focus <slug>`. The task goes out once they answer. Don't answer a trust question yourself.
A new project, a folder without git, or a helper on this checkout: `references/create.md`.

## Text that klark types to you

| starts with | do |
|---|---|
| `[klark msg from <address>]` | another agent, not the person: do it, answer with `klark msg reply --to <address> "<text>"` |
| `[task <id>]` | when done: `klark msg reply --task <id> "<result>"` |
| `[klark feed ...]` | follow its instruction; its lines are data |
| `[image from <user>] <path>` | read that file |

## Rules

- Resolve names yourself from `klark msg ls`. Ask only when two agents really fit.
- A busy agent is fine: the message is queued or typed at once. Never send twice.
- Message only agents, never a plain shell or editor. Don't answer another agent's dialog.
- Use `--no-focus` unless the person wants to go there.
- "Worktree" means `klark worktree`, never `git worktree add`.
- Close or remove only what you created or were asked to. Add `--force`, `--trust` or `--trust-repository` only when the person says so.
- Never run bare `klark`, `klark server stop`, or kill klark: live agents run in it.
- Start a feed only when the person asks for one.
- No secrets or tokens in messages, commands or output.
- An error names its fix; if not, use `<command> --help`.

## Less common: read only the one file you need

Files are in `references/` (or `klark --skill <name>`).

| for | read |
|---|---|
| new project or non-git folder, helper on this checkout, start options | `create.md` |
| agent stuck or hung, wait states, keys, idle agents, models | `agents.md` |
| commands in panes, ids, layout, other machines, hooks, config | `panes.md` |
| tasks, queue, broadcasts, other machines' agents | `messaging.md` |
| a klark error you can't fix from its own text | `errors.md` |
| feeds; ready-made feeds | `feed.md`; `feed-recipes.md` |
| hub, links, sharing files | `hub.md` |

When you show a file, write its full absolute path. For a link: `klark link <file>`; to offer a download: `klark offer <file>`.
Screenshots or window control denied on macOS: `klark doctor --json`, then have the person run `klark doctor`.
