# Klark: panes, agents and commands

Part of the klark skill; the rules in `SKILL.md` (KLARK_ENV check, safety) apply.

## Understand layout, panes, and agents

Choose the primitive that matches the job:

- Workspace, tab, and pane topology organize terminal locations.
- Pane commands control raw terminals, shells, tests, servers, input, and output.
- Agent commands control the recognized coding agent currently occupying a pane.

A pane exists whether or not it contains an agent. `agent start` requires an existing available shell pane and never creates, splits, or moves layout. Use pane commands for ordinary processes. Use agent commands when Klark must validate agent identity or interpret `idle`, `working`, `blocked`, `done`, and `unknown` lifecycle states.

Agent commands accept either a unique live agent name or the pane ID currently hosting that agent. They do not accept terminal IDs or bare agent-kind labels. Names must match `[a-z][a-z0-9_-]{0,31}` and be unique among live agents. A name follows the current pane occupant and is cleared when that agent exits, is released, or is replaced. Suspending an agent with Ctrl+Z and running a non-agent command preserves its identity while the exact process remains alive. This does not preserve the original identity across another recognized agent taking over. A retained identity does not mean the agent is in the foreground; inspect the pane before sending input.

`idle` and `done` normally indicate the agent is ready for input; neither guarantees that an unfamiliar approval dialog was recognized or that a retained agent is in the foreground. The CLI/API uses the server's seen state to distinguish them; explicit focus commands mark the target seen, while reads do not. Each TUI client tracks viewed completions independently, so its Done badge can differ from the CLI or another client's badge. Antigravity and Grok can be idle while background tasks or subagents keep running, so a settled-state wait is not proof those jobs have finished. `blocked` means Klark recognized an approval or question UI. `unknown` means an agent is present but Klark cannot classify it confidently; it does not prove completion.

## Use IDs and caller context

Public IDs are opaque stable handles:

- workspace: `w1`
- tab: `w1:t1`
- pane: `w1:p1`

Closed tab and pane IDs are not reused. A pane moved into another workspace receives a new workspace-qualified pane ID. After `pane move`, continue with `.result.move_result.pane.pane_id` or the live agent name. The old value is reported as `.result.move_result.previous_pane_id`; only the moved process's inherited caller context keeps resolving that old ID, so do not use it as a general agent target.

Klark injects the caller's context into each managed pane:

```bash
printf '%s\n' "$KLARK_WORKSPACE_ID" "$KLARK_TAB_ID" "$KLARK_PANE_ID"
```

Prefer `--current` when a pane command should target the calling pane. An omitted `pane split` target uses the calling pane when `KLARK_PANE_ID` is available, otherwise the focused pane. Other commands may use the UI-focused pane, which can belong to the user or another client.

Discover live state with:

```bash
klark workspace list
klark tab list --workspace "$KLARK_WORKSPACE_ID"
klark pane current --current
klark pane list --workspace "$KLARK_WORKSPACE_ID"
klark agent list
```

Creation responses expose the IDs to use next. `workspace create` returns `.result.workspace`, `.result.tab`, and `.result.root_pane`. `tab create` returns `.result.tab` and `.result.root_pane`. `pane split` returns the new pane as `.result.pane`.

Other klark sessions on this machine: `klark agent list -a` lists the agents of every running session, each with `session` and `address`. Agent TARGETs accept `session/agent` (e.g. `klark agent read work/reviewer`); a bare name missing from your session is looked up in the others. To message another agent, use `klark msg send` (see `messaging.md`).

IDs and live agent names are scoped to one server. Two saved SSH machines can both have `w1:p1` or an agent named `reviewer`. Selecting a machine in the TUI does not retarget commands running in your pane: without `--machine`, they still use the inherited session and socket context.

To control a saved SSH machine, use the same global prefix for discovery and every later command:

```bash
klark --machine <label-or-id> agent list
klark --machine <label-or-id> pane list
klark --machine <label-or-id> agent prompt <remote-agent-name> "Reply with your current status." --wait --timeout 120000
```

The selector must be an enabled saved profile ID or a unique, case-sensitive label, not an arbitrary SSH hostname. Commands use that profile's remote session without an open TUI. Do not combine `--machine` with `--session` or `--remote`. Discover IDs on that machine; inherited local IDs and `--current` do not identify remote panes.

Both installations must support machine API forwarding, and the remote server must already be running and API-compatible. Forwarding never installs, starts, or restarts a server and never falls back to Local. Local configuration, session management, installation commands, and interactive attachment are not forwarded. Remote worktree paths must be absolute, `~`, or start with `~/`; plugin link paths must be absolute. A connection failure does not prove a mutation was not applied: inspect remote state before retrying.

Saved machines belong to one Klark session: `klark machine` commands act on the current session (`KLARK_SESSION`, or `klark -s <name> machine ...`), and other sessions do not see those machines. The global menu's "add machine" opens a popup that runs `klark machine add` for the current session and asks for the SSH target. `klark machine list` lists saved connection profiles, not a cross-machine pane inventory; add `--json` for scripts. Only add, remove, enable, or disable profiles when the user asks. Removing a profile disconnects the client but does not stop remote sessions. Interactive `machine add` discovers running remote sessions and may ask the user to pick one; non-interactive setup uses the remote default session unless `--remote-session` is explicitly supplied. Use `klark machine status [<label-or-id>] --json` to diagnose a failing machine. `klark machine reconnect` needs the user to complete SSH authentication in their terminal; do not run it for them. Setup asks before stopping an incompatible server and defaults to No; do not approve replacement without the user's consent. Experimental handoff is not part of `machine add`.

## Start and coordinate an agent

First decide where the new agent works. A location or layout the user names ("in a split", "in this folder", "in a new workspace") wins; otherwise:

| the request | where the agent goes | how |
|---|---|---|
| a helper on your own checkout: review this diff, answer a question, run something and report back | a sibling pane, same cwd | the split and `agent start` steps below |
| "create / spin up / start a <kind> agent" for a feature, fix or task in this repo | a new klark worktree of this repo | [A new agent in its own worktree](#a-new-agent-in-its-own-worktree) |
| the same, but the work belongs to another git repo on this machine | a new klark worktree of that repo | the same, with `--cwd <that repo>` |
| the same, for a project that does not exist yet, or a folder that is not a git repo | a new workspace | [A new agent in a new workspace](#a-new-agent-in-a-new-workspace) |

Decide yourself which repo the work belongs to, from the request and what you know of the code; ask only when it plausibly fits two repos, or no folder is named for a new project. Two agents never change code in one checkout: that is what the worktree is for.

### A new agent in its own worktree

```bash
klark worktree create --cwd <repo root> --branch <kind>/<slug> --label "<kind> <slug>" --agent <kind> --no-focus
```

- `<kind>` is the agent the user asked for: `claude`, `codex`, `devin`, `opencode`, `grok`, `agy` (also `google`, `antigravity`), `gemini`, `copilot`, `kimi`, …; `klark agent start --help` lists every kind. Always pass `--agent`: without it the new agent is your own kind. `--no-agent` creates only the worktree.
- The branch starts from the repo's current `HEAD`; pass `--base <ref>` (for example the default branch) when the work should not build on what is checked out there. Uncommitted changes are never carried over.
- The agent is named after the label, lowercased with other characters as `-`: `--label "codex auth fix"` gives `codex-auth-fix`. The command prints two JSON lines: the worktree (`.result.workspace`, `.result.root_pane`), then the agent (`.result.agent.name`).
- In a new folder codex, claude and agy usually stop at their "trust this folder?" prompt. klark then says so on stderr (`agent <name> started in pane <id> and is waiting on a startup prompt`) and exits 0. Never answer a trust prompt yourself: tell the person which agent is waiting (`klark agent focus <name>` takes them there), then `klark agent wait <name> --until idle --timeout 600000`.

Then hand over the task, saying how to report back (`klark msg whoami` gives your address):

```bash
klark agent prompt <name> "<the task>. You are on branch <kind>/<slug> in your own worktree. When done, reply with: klark msg send <your address> \"<summary>\"" --wait --timeout 120000
```

When its branch is merged, `klark worktree clean` lists merged worktrees and `--yes` removes them with their workspaces.

### A new agent in a new workspace

```bash
mkdir -p <dir>
klark workspace create --cwd <dir> --label <name> --no-focus
klark agent start <name> --kind <kind> --pane <.result.root_pane.pane_id from the line above>
```

Run `git init` in `<dir>` first when the project should be a repo. Hand over the task with `agent prompt` as above. The same trust-prompt rule applies: `agent start` returns `agent_not_ready` while the agent waits on it.

### A helper in a sibling pane

Honor a direction requested by the user. Otherwise inspect the caller pane:

```bash
klark pane layout --pane "$KLARK_PANE_ID"
```

Split a wide pane to the right and a narrow or tall pane down. Avoid repeated same-direction splits that create unusably narrow columns or short rows. Keep the user's focus in the calling pane and explicitly preserve the caller's working directory:

```bash
klark pane split --current --direction right --cwd "$PWD" --no-focus
```

Replace `right` with `down` when appropriate. Read the new pane ID from `.result.pane.pane_id`.

An available shell pane must be at its interactive prompt, with the shell itself in the foreground and no foreground command, editor, or agent running. Start a supported agent in that pane with a useful unique name:

```bash
klark agent start reviewer --kind codex --pane <returned-pane-id>
```

Use the kind requested by the user. Run `klark agent` to inspect the installed kind list and options. Pass native agent arguments only after `--`:

```bash
klark agent start reviewer --kind codex --pane <returned-pane-id> -- <agent-args...>
```

A successful `agent start` returns only after Klark detects the expected agent in the same pane and considers it ready for interactive input. If the agent is blocked during startup, the command returns `agent_not_ready` immediately but keeps the name available for `agent read` and `agent send-keys`. Wait until the agent becomes idle before prompting it. Startup defaults to a 30-second timeout.

Submit work through the agent surface:

```bash
klark agent prompt reviewer "Review the current diff and report only actionable findings." --wait --timeout 120000
```

`agent prompt` honors the pane's live bracketed-paste mode and sends text followed by encoded Enter as one ordered submission. It reports successful submission only after both have been written; that alone does not prove the agent started a turn. For Codex on Windows, Klark sends a paste boundary before Enter so submission does not depend on prompt size. It rejects an agent already waiting at an approval or question dialog with `agent_blocked` before sending any input. Inspect the blocked UI and ask the user before answering it. For normal agent work, `--wait` is enough: it waits for the first settled `idle`, `done`, or `blocked` state. Do not repeat those defaults with `--until`.

With `--wait`, a prompt sent from a non-working state must produce observed `working` or `blocked` activity. After submission, Klark waits up to five seconds for that activity; unrelated `idle`, `done`, or session changes do not satisfy this gate. It returns `agent_prompt_stalled` if no activity is observed, or `timeout` if the caller's timeout expires first. The caller timeout includes submission time. Without a timeout, the settled-state wait is indefinite after activity is observed. This wait tracks lifecycle state, not an individual turn; if the agent is already working, completion of the active turn may satisfy it.

Use `--until` only for a state-specific workflow, such as waiting for an already-running agent to request input:

```bash
klark agent wait reviewer --until blocked --timeout 120000
```

Without `--until`, standalone `agent wait` uses the same settled-state defaults as `agent prompt --wait`.

Use logical keys for interactive agent UI controls:

```bash
klark agent send-keys reviewer esc
klark agent send-keys reviewer ctrl+c
```

### Unstick a busy or hung agent

A message sent to a busy agent waits in the agent CLI's own queue. Two ways out, mildest first:

```bash
klark agent restart reviewer --soft     # Escape only: the current turn stops; Claude Code then runs its queued messages
klark agent restart reviewer --reason "hung on a tool call"
```

A full restart stops the agent (SIGTERM; `--kill` adds SIGKILL after `--timeout`) and starts it again in the same pane on the same conversation, so its queue is gone but its context, files and worktree stay. Claude Code keeps its launch flags. Its current turn, background helpers and shell commands stop. Messages delivered since its last reply are listed as `possibly_unhandled` and told to the resumed agent; `--notify-senders` also asks their senders to resend. It refuses, unless `--force`, while the agent shows a dialog or runs a git, deploy or install command, and always without a conversation id, without a shell under the agent, or from inside the agent itself. Prefer `--soft` first; restart only an agent that is really stuck, and never one you were not asked to.

Klark validates all keys before writing any bytes. Read the result through the resolved agent:

```bash
klark agent get reviewer
klark agent read reviewer --source recent-unwrapped --lines 120
```

If a wait fails or returns `blocked`, inspect `agent get` and `agent read` before deciding what input to send. A timeout or stalled response does not prove the prompt was never delivered; do not blindly submit it again. Use the pane surface only when raw terminal control is intentional.

## Run an ordinary command in another pane

Create a sibling pane with the same geometry rule, preserve the caller's working directory, and keep user focus unchanged:

```bash
klark pane split --current --direction right --cwd "$PWD" --no-focus
```

Read the new pane ID from `.result.pane.pane_id`, then run and inspect the command:

```bash
klark pane run <returned-pane-id> "just test"
klark pane wait-output <returned-pane-id> --match "test result" --timeout 120000
klark pane read <returned-pane-id> --source recent-unwrapped --lines 120
```

`pane run` queues command text and Enter together; success acknowledges admission, not command execution. On macOS, `pane run` and `agent start` reject a command that exceeds the terminal's current canonical line-input limit before queuing it. Wait for the interactive shell prompt before retrying. The check covers this submission, not an earlier incomplete line or a later terminal-mode change. `pane wait-output` searches the selected snapshot immediately, so output that already exists can match. Use `--match <text>` for a literal substring or `--regex <pattern>` for a Rust regular expression. Omitting `--timeout` allows an indefinite wait.

Use the read source that matches the task:

- `visible`: the currently rendered viewport.
- `recent`: recent rendered output, including soft wraps.
- `recent-unwrapped`: recent output with soft wraps joined; prefer it for logs and transcripts.
- `detection`: the plain-text bottom-buffer snapshot used for agent detection.

Use `--format ansi` when colors and terminal styling are evidence. Otherwise use text.

`--lines` asks Klark for more rows from the pane's available screen and host scrollback. Alternate-screen rows do not enter ordinary host scrollback. For supported idle agents, Klark can collect application-owned history and restore the viewport afterward, but not every application or response can be recovered this way.

If a larger recent read still does not reveal the completed response, ask the agent to write it as Markdown in a temporary directory and reply only with the file path, then read that file on the same machine. Use this only as a fallback; do not request file output in the initial prompt.

## Hooks (machine services)

`[[hooks.start]]` / `[[hooks.stop]]` in `config.toml` are services klark runs once per machine: started with the first klark server, restarted by policy (default `always`), stopped after the last server stops. `klark hooks list [--json]` shows them; `klark hooks start|stop|restart <name>` and `klark hooks logs <name> [-n N] [-f]` control and read them. Only add hooks or stop one when the user asks. `klark feed add <agent> "<instruction>" --hook <name>` sends a hook's new output to an agent, including klark's own lines when the hook exits (any code, exit 0 included) or runs again. `notify = ["<agent>", "<session>/<agent>"]` in a `[[hooks.start]]` sends those notices to agents, framed `[klark hook <name>]` (not a `klark msg`; there is nothing to reply to); a changed list applies to a running hook after `klark hooks restart <name>`. `hooks list` shows the restart policy and when the hook last exited (`exited_at` in `--json`). Details: docs/hooks.md in the klark repo.

