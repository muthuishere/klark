# ADR 0016: starting an agent: real signals, held input, one repeatable command, folder trust

- Status: accepted (2026-12-29; #108, #38, #39). The folder trust boundary below is the recommended default; its owner
  has not confirmed it separately, so it is not to be widened without asking.
- Numbers: [E-14](../experiments/E-14-agent-start-and-ui-latency.md).

## Context
Starting an agent took about 7 seconds, nearly all of it fixed waits. Until then, input was refused as busy or typed
into whatever was there. Creating an agent for a task took three commands, and running one again made a second
worktree or failed. A new folder stopped the agent at its trust prompt and lost the task.

## Decision

### Signals instead of waits
- The shell is ready when the terminal leaves canonical mode with only the shell in the foreground, which is what a
  line editor does before its first prompt. A shell without a line editor falls back to being idle for a while.
- The agent is ready when its screen shows it takes input. Which text proves that is data, the `[startup]` table of
  the bundled detection manifests, because an agent can draw its input box before it reads it.

### Input is held, not refused
- From the start command until the agent is ready, text, keys, pastes and messages for the pane wait in one queue in
  the server and are delivered in order. While a dialog is up, new keys go to the dialog.
- A launch that fails gives the text back to the shell's line, never submitted.
- A task (`--prompt`, `--prompt-file`) belongs to the server: `startup_task` is `held`, `sent` or `failed`.

### One command, safe to run again
- `klark worktree create --agent KIND --prompt TEXT` makes the worktree, its workspace, the agent, and hands over the
  task. Run again, it answers with the same worktree and agent and says when the task was sent.
- A task is recorded *before* it is submitted, as a hash and never as text. If the server dies in between, the state is
  `unknown` and the task is not sent again: a task that ran twice is worse than one the caller is told to check.
- `worktree.create` has a frozen shape, so this is a new method, `worktree.ensure`, and an optional `checkout` on
  `agent.start`. A client asks for the `checkout_tasks` capability first; an older server gets the old calls.

### Folder trust
`[agents] auto_trust` is `known` (default), `off` or `all`; `--trust` allows it for one launch.

- `known` answers in two cases: a git worktree whose main checkout that agent already trusts, and a new empty folder
  klark made for this launch (`workspace create --new-folder`).
- Only the agent's own trust dialog is answered. The bundled manifests hold its whole text; one word off is no match,
  and a remote manifest update cannot add or change one. The paths it shows must be the agent's folder and the main
  checkout, linked to each other in both directions. `--trust` and `all` relax the reason, not these checks.
- The agent's trust store is read, never written. What cannot be read is not trusted.
- One key at a time, the screen read before each. Any other input to the pane ends it, until someone runs the start again
  with `--trust`: that is a new decision, so a dialog still up is then answered. Claude builds its dialog twice,
  so a key goes only to a dialog that has stopped changing.
- In a worktree both Claude and Codex then trust the **whole repository**; the help and the skill say so.

## Consequences
- Claude and Codex already skip the question in a worktree of a trusted repository. `known` there serves Antigravity
  and older versions; its main use is new folders.
- An agent that rewords its dialog is not answered until its manifest is updated: the person sees the prompt, and the
  task stays held.

## Known limits
- Windows cannot read another process's environment here, so `known` never answers for a worktree there.
- A worktree folder deleted without `git worktree prune`, then made again by someone else with its old `.git` file,
  still passes as that worktree.
- Codex started in a subfolder of a main checkout is left alone, also with `--trust`.
- Input sent in the moment an agent exits during its start, before klark has noticed (about 0.1 to 0.3 s), counts as
  meant for the agent: it is put back on the shell's line, not run.
- A live handoff to a new server forgets an unanswered trust prompt; a task being submitted at that moment is reported
  as failed.
