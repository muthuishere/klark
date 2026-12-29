---
title: Agent lifecycle and models
description: See how long agents have been idle, close and resume them, and switch a running agent's model.
---

klark records when each agent's state last changed, so you can find agents that are done and clean them up.

:::tip[Say to your agent]
Which agents have been idle for more than three hours? Close them.

Resume the checkout agent.

Keep reviewer open, even when it is idle.

Switch the api agent to a faster model.
:::

Closed agents can be resumed with their conversation. The [klark skill](/agents/skill/) teaches agents the commands on this page.

## How long has it been in this state

```sh
klark agent list -a                       # every session; the FOR column shows e.g. idle 3h12m
klark agent list --status idle            # idle | working | blocked | done | closed
klark agent list --idle-for 3h            # idle or done for at least 3h (30m, 3h, 1d, 90s)
klark agent list --json                   # JSON even on a terminal
```

On a terminal `klark agent list` prints a table (NAME SESSION AGENT STATE FOR FOLDER). Piped output stays
JSON. Each agent carries `status_since` (unix seconds) and `status_seconds`.

## Close, resume, pin

```sh
klark agent close reviewer                      # close the pane, keep the agent resumable
klark agent close --idle-for 3h -a --dry-run    # what would be closed, across every session
klark agent close --idle-for 3h -a              # close them
klark agent list --closed                       # closed agents that can come back
klark agent resume reviewer                     # new workspace, same folder and session, same conversation
klark agent pin reviewer                        # never close this one in bulk or automatically
klark agent unpin reviewer
```

- `--idle-for` closes only idle or done agents. It never closes working or blocked agents, pinned agents, or
  the agent running the command. Without `-a` it looks at this session only.
- `close <target>` still closes a pinned agent.
- When a pane closes or the agent exits, klark records it in `agents-closed.jsonl` in the state dir
  (name, session, workspace, folder, agent kind, conversation id, time, and the reason: `user`,
  `idle-close` or `exit`). Records are pruned after 7 days.
- `resume` continues the same conversation for agents that have a resume command (claude, devin and
  others); the rest start fresh and say so.
- A pin is kept by session and agent name, so it survives restarts.

Settings in `config.toml`:

```toml
[agents]
keep_closed = "7d"        # how long closed agents stay resumable
close_idle_after = "3h"   # off by default; the server closes long-idle agents every 5 minutes
```

## Switch a running agent's model

```sh
klark agent models claude            # models an agent or an agent type can switch to
klark agent model reviewer <model>   # switch, keeping the conversation
```

By default the agent is restarted on the same conversation with `--model <model>`, which applies to that
session only. Claude switches this way because its live `/model` also saves the model as Claude's default in
`~/.claude/settings.json`; `--live` types `/model <model>` anyway and warns about that. `--live` and
`--restart` together are a usage error. The command refuses while the agent is working unless you add
`--wait`, and refuses a model missing from Devin's list unless you add `--force` (for Claude it only warns).

Other agent types, and overrides per field, go in `models.toml` in the klark config directory
(`models`, `list_command`, `switch`, `confirm`, `restart_args`, `switch_persists_default`, with a `{model}`
placeholder). See `klark agent model --help`.
