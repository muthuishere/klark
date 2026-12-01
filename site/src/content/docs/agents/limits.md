---
title: Usage-limit handler
description: Move an agent's work on in the same pane when it stops at a usage or rate limit.
---

When an agent stops because it hit a usage or rate limit, klark can switch the pane to another model or another agent on its own. It is off by default.

```toml
[limit_handler]
enabled       = true
fallbacks     = ["claude:sonnet-5-5", "devin", "codex"]   # tried in order
# patterns    = ["hit your limit", "usage limit", "rate limit", "quota", "resets at", "resets in"]
# lines       = 15      # bottom lines of the screen that are inspected
# cooldown_secs = 600   # least time between two switches of one pane
```

| Key | Default | Meaning |
|---|---|---|
| `enabled` | `false` | Turn the handler on. |
| `patterns` | the list above | Case-insensitive text looked for in the bottom `lines` lines. |
| `fallbacks` | empty | Entries `kind` or `kind:model`, tried in order. |
| `lines` | `15` | How many bottom lines of the screen are inspected. |
| `cooldown_secs` | `600` | Least time between two switch attempts for one pane. |

## When it looks

Only at the moment an agent goes idle, done or blocked, and only at the bottom of the screen. It does not scan panes on a timer. Text higher up the screen is ignored.

A usage line counts too: `0% remaining` is always a limit (for example Devin's ` Pro · 0% remaining (resets in 5d 13h)`), whatever `patterns` says. A line that shows some percent still remaining (`40% remaining (resets in 5d)`) is never a limit.

## What it does

For the first entry in `fallbacks` that has not been tried for this pane:

- `kind:model` with the stopped agent's own kind: restarts the same conversation on that model (what `klark agent model <agent> <model> --restart` does), then queues the message `continue`.
- Any other kind: writes a handoff file (recent screen text, folder, branch, git status and the messages still queued) under `<state dir>/limit-handoff/`, asks the old agent to exit with Ctrl-C until the pane is back at a shell prompt (it gives up after six tries and starts nothing), starts the new agent in the same pane, and queues a message telling it to read the handoff file. The new agent cannot continue the old conversation. It starts with default flags, plus the model flag when the entry has a model and the kind has one (claude, devin, copilot, agy: `--model`; kimi, grok, codex: `-m`). opencode and karya take their model from their own config, so write them as `kind` only.

The pane keeps its name and address. Entries whose program is not on `PATH`, that name a kind klark does not know, or that would not change anything (the same kind without a model) are skipped. Each entry is tried at most once per pane until an idle screen shows no limit again, and a pane is switched at most once per `cooldown_secs`. When the list is used up the handler stops and logs that.

A limit is often per model or shared across a plan. A same-kind model switch only helps if the limit that hit was that model's; otherwise list a different kind first, or wait for the reset.

Every step is written to the server log and to `klark msg log` (sender `klark/limit-handler`).
