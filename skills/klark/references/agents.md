# Klark: controlling agents

Part of the klark skill; the rules in `SKILL.md` apply.

## Prompt, wait and read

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
klark agent read reviewer --source visible                         # works while it is busy
klark agent read reviewer --source recent-unwrapped --lines 120    # long history: only when idle, else agent_not_idle
```

If a wait fails or returns `blocked`, inspect `agent get` and `agent read` before deciding what input to send. A timeout or stalled response does not prove the prompt was never delivered; do not blindly submit it again. Use the pane surface only when raw terminal control is intentional.

## Idle agents and models

| I want to … | command |
|---|---|
| which agents are idle / how long; close idle agents; resume X; keep one open | `klark agent list [-a] [--status idle] [--idle-for 3h]` (FOR column; `--json` has `status_seconds`); `klark agent close <target>` or `close --idle-for 3h [-a] [--dry-run]` (never working, blocked, pinned or self); `klark agent list --closed`; `klark agent resume <name>`; `klark agent pin <name>` / `unpin` |
| which models / switch agent X to model Y | `klark agent models <target\|claude\|devin>`; `klark agent model <target> <model>` (Claude switches by restart on the same conversation, since its live `/model` also changes Claude's saved default; `--live` types `/model` anyway; `--restart`, `--wait`; other agent types via `models.toml` in the klark config dir) |
