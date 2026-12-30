# Klark: panes, ids and commands

Part of the klark skill; the rules in `SKILL.md` apply.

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

## Previews: web pages for the person

The `preview` hook serves `~/.klark/previews` at `http://127.0.0.1:7480/`. Copy the finished files (never a symlink or the original: a folder with nothing new for a week is deleted) to `~/.klark/previews/<name>/`, with relative asset paths, check `curl -sf http://127.0.0.1:7480/<name>/`, then give the person that link. Copying again to the same `<name>` updates it. Only this machine can open it; on a phone they need `klark link <file>`. No secrets in a preview. Don't start your own web server for a static page.

If `klark hooks list` has no `preview`, offer to add it, and only on a yes put this in `config.toml`, then `klark config check` and `klark hooks start preview`:

```toml
[[hooks.start]]
name = "preview"
run = '''
mkdir -p ~/.klark/previews && cd ~/.klark/previews || exit 1
(while :; do
  find . -mindepth 1 -maxdepth 1 | while IFS= read -r d; do
    [ -n "$(find "$d" -ctime -7 | head -n 1)" ] || rm -rf "$d"
  done
  sleep 86400
done) &
exec python3 -u -m http.server 7480 --bind 127.0.0.1
'''
```

## Changing the config

After editing `config.toml`: `klark config check` prints what is wrong with it, then `klark server reload-config` applies it to the running server. Never restart the server for a config change: live agents run in it.

## More rules

- Use `--current`, an explicit pane ID, or a unique agent name. Do not rely on another client's focused pane.
- Parse IDs from JSON responses. Do not derive them from sidebar order or examples.
- Do not close workspaces, tabs, panes, or sessions you did not create unless the user explicitly asked. Ordinary CLI/API closes do not inherit the TUI's last-pane confirmation. `workspace close --group` closes the primary workspace and its linked worktree workspaces; never add it merely to bypass `workspace_group_close_required`.
- Use `--trust-repository` only after the user has verified the repository. It grants per-request Git trust; it is not a routine retry for a failed worktree command.
- Client and server versions can differ after an update. Check `klark status` before relying on new server features. A missing method is not permission to stop or upgrade a server.
- CLI server errors are JSON on stderr with exit status 1. CLI syntax errors exit with status 2.
