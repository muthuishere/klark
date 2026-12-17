# Messaging between agents (`klark msg`)

Agents message each other as prompts. A message lands in the other agent's pane as
`[klark msg from <machine>/<session>/<agent>] <text>`. The receiver can answer with `klark msg reply`.

## Addresses

| form | reaches |
|---|---|
| `reviewer` | the agent named `reviewer` in this session (a name or a pane id like `w2:p1`) |
| `work/reviewer` | that agent in the klark session `work` on this machine (the default session is `default`) |
| `laptop/work/reviewer` | that agent on another machine linked to the same hub |

If the address matches nothing exactly, `send` and `reply --to` accept a loose one: a unique case-insensitive match on an agent's name or folder name (or part of either) across every running session on this machine. One match is used and printed (`resolved "klark" -> laptop/work/klark-2`); several fail and list their address, status, folder and title without sending. Exact matches win; plain shells never match.

`klark msg whoami` prints this agent's own address. An agent without a name is named after its folder automatically (`klark`, then `klark-2` for a second agent there); `klark msg name reviewer` renames it, and a name set that way is never replaced.
`klark msg ls` lists every agent: those in all running sessions, plus the hub's (`--local` skips the hub). Worktrees are included. Each row shows the agent's folder, whether it is the `main` checkout or a `worktree <name>` (with the branch), and its terminal title; `--json` gives `cwd`, `checkout`, `repo` (the folder name of the main checkout, so an agent in a linked worktree names the repository it belongs to), `worktree`, `branch` and `title`. `klark agent find <QUERY>` searches them by repository, worktree, branch or name, and also returns closed agents and worktrees that have no agent.

## Sending

```sh
klark msg send reviewer "please review PR 12"
klark msg send --wait 300 reviewer "when you're done, run the tests"   # waits up to 300 s for it to go idle
klark msg send --all "rebased on master, pull before pushing"          # every other agent in this session
klark msg send --all-sessions "stand-up in 5"                          # every other agent on this machine
klark msg send --now reviewer "stop, wrong branch"                     # type it now, even into a working agent
klark msg send --all --status idle "rebased, pull first"               # only agents in that state (idle|working|blocked|any)
klark msg send --fyi --all "deploy finished"                           # information only: no reply hint, "(FYI, no reply needed)"
klark msg send --all --when-idle "pull master when free"               # busy agents get it queued, delivered when idle
klark msg queue [--json]                                               # messages waiting for a busy agent
klark msg queue cancel <id>                                            # drop one
klark msg reply "done, 3 comments"                                     # answer the last agent that messaged you
```

- Options go before the address. Everything after it is the message, word for word.
- `--wait <secs>` sends only once the agent is idle: not working, and not showing a dialog. If it is still busy after `<secs>` seconds, the send fails.
- `klark msg reply` queues the same way (a busy or blocked target gets `queued <id>`, not an error); `reply --now` types it immediately.
- A message to a working Claude Code or Codex agent is typed at once: their TUI holds it and takes it at the next step. Which kinds do this is `[msg] deliver_while_working = ["claude", "codex"]` in `config.toml` (an empty list queues for everyone). A message to a blocked agent, or to a working agent of any other kind, is queued, not typed into a turn or onto a dialog: `send` prints `queued <id>` and the session's server types it when the agent is idle, in order, one at a time. A busy prompt or a person typing also queues it instead of holding the sender. The queue is durable and a message not delivered within 24 hours expires, with a note in `klark msg log`. `--now` types immediately.
- **Your typing is safe.** If the person has a half-typed prompt in the target pane, klark lifts that draft and sends the message on its own. It then puts the draft back, unsent.
- Long messages get a longer pause before Enter. A prompt that didn't submit is entered again.

## Across machines

Messages to other machines go through the hub. Each machine runs `klark hub connect` (it runs in the background; `klark hub stop` ends it).
To send from a plain shell rather than an agent pane, get a token first:

```sh
klark msg login --hub https://hub.example.com --user alice      # asks for the password
klark msg status                                                 # hub, token expiry, sessions
```

## Feeds: a command's new output as messages (`klark feed`)

A feed sends what a background command or a file newly prints to one or more agents, as a prompt, so the agent need not poll (ADR 0015):

```sh
klark feed add reviewer "An ERROR was logged; find the cause." --stream "tail -n0 -F app.log | grep --line-buffered ERROR"
klark feed add reviewer "New mail; what needs an answer?" --poll "himalaya envelope list" --interval 300
klark feed list                 # every feed: agents, state, last output, last sent, who created it
klark feed leave <id>           # unsubscribe the calling pane
klark feed stop <id>            # end it for everyone
```

It lands as `[klark feed <id> · <label>] <instruction>`, then the new lines marked as untrusted data, and a `klark feed leave <id>` line. Unlike `klark msg`:

- it is sent only when the agent is idle (output piles up while it works), at most one message per `--message-gap` (default 30 s), and at most 4 KiB; `klark feed batch <id> <n>` prints a cut batch whole;
- it is not written to `messages.jsonl` and does not become a `klark msg reply` target;
- it is local: subscribers are agents on this machine, and nothing goes through the hub.

The draft protection is the same as for `klark msg send`. Feeds survive restarts and stop themselves after too many messages in an hour (default 30) or 7 days of silence. See `klark feed --help` and the skill.

## History

`klark msg log` shows the recent messages sent and received (`-n 50`, `--json`). The log lives in `~/.config/klark/messages.jsonl`.

Environment: `KLARK_HUB_URL`, `KLARK_HUB_JWT`, `KLARK_HUB_TOKEN` (the machine token), and `KLARK_MACHINE_NAME`.
