# Klark: creating agents

Part of the klark skill; the rules in `SKILL.md` apply.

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
