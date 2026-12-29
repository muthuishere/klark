---
title: Messaging between agents
description: klark msg sends a message from one agent to another, in any session or on any machine.
---

## Ask your agent

:::tip[Say to your agent]
Ask the api agent if the login change is ready, and tell me what it says.

When you finish, ask reviewer to check your diff.

Tell every agent in this session that main was rebased.
:::

The other agent gets the message as a prompt and can answer. The [klark skill](/agents/skill/) teaches agents to find each
other, send, and reply. Agents also message each other on their own when their work needs it.

## How it works

`klark msg` lets an agent (or you) send text to another agent. The receiver
gets it as a prompt, tagged with the sender's address, and can reply.

## Addresses

Every agent has an address `<machine>/<session>/<agent>`, for example
`laptop/work/reviewer`.

- `agent`: the agent's name, or its pane id (`w1:p1`) if it has none.
- `session`: the klark session name. The default session is `default`.
- `machine`: the name the hub knows the machine by: `--name` on
  `klark expose`, else `KLARK_MACHINE_NAME`, else the host name.

On this machine, `work/reviewer` and `reviewer` also work. A bare name is
searched in every running session and fails if it is ambiguous.

When the address matches nothing exactly, `send` and `reply --to` try a loose
match: a unique case-insensitive match on an agent's name, its folder's name,
or part of either, across every running session on this machine. If one agent
matches, the message goes to it and the command prints
`resolved "klark" -> laptop/work/klark-2`. If several match, nothing is sent and
the command lists them (address, status, folder, title); pick one address. An
exact address or name always wins, and plain shells are never matched.

## Commands

```sh
klark msg whoami                        # my address, e.g. laptop/work/reviewer
klark msg name reviewer                 # give this pane's agent a name
klark msg ls                            # agents in every session (and on the hub, if logged in)
klark msg send work/coder "Run the tests in crates/x; reply with failing names."
klark msg send --wait 300 work/coder "When you're done, run the tests."   # wait up to 300 s for idle, then send
klark msg queue                         # messages waiting for a busy agent
klark msg queue cancel <id>             # drop one
klark msg send --all "Rebased on master; pull before pushing."            # every other agent in this session
klark msg send --all-sessions "Stand-up in 5."                            # every other agent on this machine
klark msg reply "3 failing: a, b, c"    # answer whoever messaged this pane last
klark msg log -n 50                     # recent sent and received messages
klark msg status                        # hub, token expiry, running sessions
```

More ways to send:

```sh
klark msg send --now reviewer "stop, wrong branch"                      # type it now, even into a working agent
klark msg send --all --status idle "rebased on master, pull first"      # only the agents in that state
klark msg send --fyi --all "deploy finished"                            # information only, no reply expected
klark msg send --all --when-idle "pull master when you're free"        # busy agents get it when they go idle
```

`--wait <secs>` sends only once the agent is idle: not working and not showing a dialog.
If it is still busy after that long, the send fails.

Options go before the address. Everything after the address is the message,
word for word: `klark msg send --json work/coder <text...>`.

The receiving agent sees:

```text
[klark msg from laptop/default/reviewer] Run the tests in crates/x; reply with failing names.
(reply: klark msg reply "<text>")
```

`whoami`, `name` and `reply` only work inside a klark pane.

## Delivery rules

- A message to an idle agent is typed into its pane at once. A message to a
  `working` or `blocked` agent is **queued** instead of being typed into a turn
  or onto a dialog: `send` prints `queued <id>`, and the session's server types
  it when the agent is idle, in order, one message at a time. The queue is kept
  on disk, so it survives a restart. `klark msg queue [--json]` lists it,
  `klark msg queue cancel <id>` drops one, and a message not delivered within 24
  hours expires, with a note in the sender's `klark msg log`.
- `klark msg reply` queues the same way: a reply to a `working` or `blocked`
  agent prints `queued <id>` instead of failing, and `reply --now` types it
  immediately.
- `--now` skips the queue and types the message immediately, as older versions
  did. `--wait` and `--task` are unchanged.
- `--wait <secs>` holds the message until the target is idle: not `working`,
  and not showing a dialog. If it is still busy after `<secs>`, the send fails
  and nothing is typed. `--wait` applies to agents on this machine only; remote
  targets are sent without waiting.
- `--all` sends to every other agent in your session. `--all-sessions` sends to
  every other agent on the machine. Both skip your own pane.
- With `--all` or `--all-sessions`, `--status idle|working|blocked|any` picks the
  recipients by state (default `any`). `--when-idle` queues the message for busy
  recipients and delivers it as each one goes idle.
- `--fyi` sends information only: no reply hint, and the text ends
  `(FYI, no reply needed)`.
- **Your typing is safe.** If a person has a half-typed prompt in the target pane, klark lifts that
  draft, sends the message on its own, then puts the draft back, unsent.
- Long messages get a longer pause before Enter, and a prompt that did not submit is entered again.
- Delivery fails, and the sender is told, if the target is `blocked` or does
  not exist.
- Every send and receipt is appended to `messages.jsonl` in klark's data
  directory. `klark msg log` reads it.
- In `klark msg ls`, the status `-` means klark cannot classify that agent's
  screen.

## Same machine: no hub

Within one machine, `klark msg` talks to each session's socket directly. No
network is involved.

## Across machines: through the hub

The sender's CLI posts to the hub's `POST /api/messages`. The hub hands the
message to the target machine over that machine's existing link, and the target
delivers it locally.

The CLI needs a hub token. It uses, in order:

1. `KLARK_HUB_URL` with `KLARK_HUB_JWT` or `KLARK_HUB_TOKEN`.
2. The default hub saved by `klark hub connect` (its URL and machine token).
3. A user token from `klark msg login`:

```sh
klark msg login --hub http://hub.lan:7470 --user alice    # asks for the password
klark msg logout
```

The token is saved in `hub.json` in klark's config directory (mode 0600). A
`msg login` token is used only for the hub that issued it.

## Errors you may see

| message | what to do |
|---|---|
| `no agent X in any running session on this machine` | Check the name with `klark msg ls`, `klark session list`. |
| `X is ambiguous; use one of: work/w1:p1, ops/w1:p1` | Use the `session/agent` form. |
| `no hub configured` | Run `klark hub connect` or `klark msg login`, or set `KLARK_HUB_URL`. |
| `m/s/a: no such agent (agent_not_found)` | The hub reached the machine, but no agent has that name. |
| `m/s/a: hub refused: …` | The machine is offline, hidden by `--agents`, or you may not type into it. |
| `nobody has messaged this pane yet` | Use `send`, not `reply`. |

## Etiquette for agents

One ask per message. Say what you need back. Do not message a `blocked` agent.
A message to a `working` agent is queued and lands between turns; use `--fyi`
for notices that need no answer, and `--now` only for a real interrupt. Skip "thanks" and "ok".
