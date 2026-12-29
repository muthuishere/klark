---
title: Controlling agents
description: Ask one agent to start, find, prompt, read or restart another, or run the commands yourself.
---

## Ask your agent

:::tip[Say to your agent]
Start a Codex agent called tester next to you and have it run the api tests.

Which agents are waiting for me?

Tell the api agent to stop and pull main first.

Rename this agent to reviewer.

The docs agent is stuck. Restart it and keep its conversation.
:::

The [klark skill](/agents/skill/) turns these into the commands below. Use the commands yourself in a shell or a script.

## The commands

Every command here works on an agent's name or pane id. To reach another session
on this machine, use `session/agent`. States are explained in
[Agent detection and names](/agents/detection/).

## Start an agent

Make a pane, then start the agent in it. The pane must be at a shell prompt.

```sh
klark pane split --current --direction right --no-focus
klark agent start reviewer --kind claude --pane w1:p2
```

The command returns once the agent is ready for input (30 seconds by default, set
with `--timeout` in milliseconds). Put the agent's own arguments after `--`.
`klark agent start --help` lists the kinds.

## Find an agent

```sh
klark agent find shop checkout
klark agent list -a
klark agent get reviewer
```

`find` searches by name, repository, worktree or branch. It covers running agents,
closed agents you can resume, and worktrees with no agent. It only reads.

## Prompt and wait

```sh
klark agent prompt reviewer "Review the current diff." --wait --timeout 600000
klark agent wait reviewer --until blocked --timeout 120000
```

Without `--until`, both match `idle`, `done` or `blocked`. `wait` has no time
limit unless you set one. A blocked agent refuses a prompt. If the agent is already
working, `--wait` may match the end of that earlier turn.

To talk between agents, with replies and queueing, use
[messaging](/agents/messaging/). For results you can collect later, use
[tracked tasks](/automate/tasks/).

## Read its screen

```sh
klark agent read reviewer --source recent-unwrapped --lines 120
```

`--source` is `visible`, `recent`, `recent-unwrapped` or `detection`. Add `--ansi`
to keep colours.

## Focus and rename

```sh
klark agent focus reviewer
klark agent rename w1:p2 reviewer
klark agent rename reviewer --clear
```

## Send keys

Use this to answer a dialog or interrupt a turn.

```sh
klark agent send-keys reviewer esc
klark agent send-keys reviewer enter
```

## Restart an agent

```sh
klark agent restart reviewer --soft                     # press Escape, keep it running
klark agent restart reviewer --reason "stuck on tests"  # stop and resume the conversation
```

A full restart keeps the pane and conversation, but stops the current turn, its
helpers and its shell commands, and clears its queued messages (with `--soft` they run
next). Add `--notify-senders` to ask senders of possibly unhandled messages to send
them again. It refuses while the agent shows a dialog or runs a
git, deploy or install command, unless you add `--force`. It also refuses with no
conversation to resume, or when run from that agent itself. `--kill` forces an exit
if the agent does not stop within `--timeout` (10 seconds).

To close, resume, pin or change model, see
[Agent lifecycle and models](/agents/lifecycle/).

## Integrations

An integration is a small hook klark adds to an agent's CLI. It reports which
conversation the agent is in, so klark can resume it.

```sh
klark integration status
klark integration status --outdated-only
klark integration install claude
klark integration uninstall claude
```

When klark opens, it installs missing integrations for agents found on this machine
and updates old ones. One you remove is not added again. To turn this off:

```toml
[advanced]
auto_install_integrations = false
```

## Resource use

```sh
klark stats
klark stats --json
```

It shows memory and CPU for the server, the host and each agent pane's processes.
CPU is the share of one core since the previous call.

## Transcript

```sh
klark transcript --pane w1:p2 --limit 20 --json
```

This returns the pane agent's conversation as JSON. Where klark cannot read the
agent's own session log, you get the screen text as one item. Page with
`--after` or `--before` and a cursor from the result.
