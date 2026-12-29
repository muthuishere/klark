---
title: SSH machines
description: Attach to klark on another computer, or save it and send commands there.
---

There are two ways to use klark over SSH.

| you want | use |
|---|---|
| work on one remote machine | `klark --remote` |
| see and control it from your local klark | `klark machine add` |

SSH keys and passwords stay with OpenSSH. Targets are anything `ssh` accepts,
such as `user@host` or a `Host` from `~/.ssh/config`.

## Attach to a remote machine

```sh
klark --remote dev@buildbox
klark --remote buildbox --session api
```

The panes and agents run on the remote machine. If klark is missing or needs an
update there, it asks before changing anything. An update that has to stop the
remote server ends the programs in its panes, and the prompt says so.

Your local key bindings apply by default. To use the remote ones:

```sh
klark --remote buildbox --remote-keybindings server
```

With local bindings, custom `[[keys.command]]` keys are not available. Pasting an
image with `ctrl+v` uploads it to the remote machine.

klark adds SSH keepalive settings and reuses the connection. Your own SSH
settings win. To run plain `ssh`, set `manage_ssh_config = false` under
`[remote]`.

## Save a machine

```sh
klark machine add dev@buildbox --label buildbox
```

This prepares klark on the remote machine and starts its server before saving.
Installing or updating needs your approval in an interactive terminal. There,
`add` also lets you pick among running remote sessions. Elsewhere it uses the
default session, or `--remote-session NAME`.

Open clients connect on their own. Saved machines belong to the current local
session, so another session does not see them.

## Manage saved machines

```sh
klark machine list                 # ID, label, target, session, state
klark machine status               # check without asking for a password
klark machine reconnect buildbox   # sign in again in this terminal
```

These four commands take the profile ID from `list`, not the label:

```sh
klark machine rename <profile-id> --label ci
klark machine disable <profile-id>
klark machine enable <profile-id>
klark machine remove <profile-id>
```

Disabling or removing a machine leaves its remote sessions running. `list` and
`status` also accept `--json`.

## Run commands on a saved machine

```sh
klark --machine buildbox agent list
klark --machine buildbox pane run w1:p2 "cargo test"
klark --machine buildbox worktree list --cwd '~/code/shop'
```

Use a label or ID. Update klark on both machines so they understand each other.
A failed remote command never runs locally instead.

- Worktree paths must be absolute or start with `~/`. Quote `~` so your local
  shell does not expand it.
- `--current` and your local pane are not sent. Name the target.
- `worktree create` starts an agent only with `--agent KIND`.

## What is not forwarded

`--machine` accepts these commands:

| command | limits |
|---|---|
| `workspace`, `worktree`, `tab`, `pane`, `notification`, `stats` | run `worktree clean` on the machine itself |
| `agent` | not `attach`, not `explain --file` |
| `plugin` | link, unlink, enable, disable, list, action, log, pane |
| `server` | stop, reload-config, agent-manifests, reload-agent-manifests |
| `api snapshot`, `status server` | only these forms |

Everything else is refused, including `msg`, `feed`, `session`, `config`,
`integration` and `machine`. To run those, attach with `--remote` and use a
remote pane. To message agents on other machines, see
[Messaging](/agents/messaging/).

## Moving a session

klark has no command that moves a session or a running agent to another machine.
A session stays on the machine that runs it.
