---
title: Feed commands
description: Every klark feed command, source, option and setting.
---

Most people [ask an agent](/feeds/overview/) for a feed, and the [klark skill](/agents/skill/) runs these commands. Use this page
to run them yourself or in a script.

## Create

```sh
klark feed add <agent> "<instruction>" <source> [options]
```

Give exactly one source:

| source | sends |
|---|---|
| `--follow <file>` | lines added to a file; rotation and truncation are followed |
| `--stream "<command>"` | lines from a command that keeps running |
| `--poll "<command>"` | what is new each time the command runs |
| `--hook <name>` | new lines in a [hook's](/automate/hooks/) log |

Options:

| option | meaning | default |
|---|---|---|
| `--message-gap <seconds>` | least time between two messages to one agent (not for poll) | 30, at least 5 |
| `--interval <seconds>` | time between two runs (poll only) | 30, at least 5 |
| `--diff lines\|unified\|"<command>"` | how a poll finds what is new | `lines` |
| `--filter "<command>"` | decide for each batch whether to send it | none |
| `--stale <seconds>` | one notice after this long without output | off |
| `--max-bytes <n>` | most bytes of lines in a message | 4096 |
| `--max-per-hour <n>` | stop an agent's subscription above this; `0` = no limit | 30 |
| `--idle-stop <duration>` | stop after this long with nothing sent; `0` = never | `7d` |
| `--name <id>` | the feed's ID, used in every other command | made from the command |
| `--label <text>` | the name shown in messages | the command's first word |
| `--cwd <folder>` | where the command runs | here |
| `--no-restore` | do not run it again after a klark restart | |
| `--no-small-subagent` | leave out the line that suggests a small model reads first | |
| `--foreground` | run in this terminal until `ctrl+c`, to try a feed out | |

Running `add` with a source that already has a feed adds the agent to that feed. The folder, `--diff` and, for a poll,
the interval must match.

## Look

```sh
klark feed list [--json]     # every feed: agents, state, last output, last sent
klark feed show <id>         # one feed with its command, settings and instructions
klark feed logs <id> [-f]    # what the worker did, such as why a message waits
klark feed batch <id> <n>    # a message that was cut, in full
```

| state | meaning |
|---|---|
| `running` | watching the source |
| `waiting` | no subscribed agent can be reached; the command is not running |
| `stopped` | it stopped itself; the reason is shown |
| `not running` | the klark server of its agents is not running |

## Change who listens

```sh
klark feed agent add <id> <agent> ["<instruction>"]
klark feed agent remove <id> <agent>
klark feed leave <id>        # the agent in this pane stops listening
```

When the last agent leaves, the feed is removed.

## Stop and start

```sh
klark feed stop <id>         # end it for every agent and delete it
klark feed stop --all        # every feed, in every session
klark feed start <id>        # run a feed again that stopped itself
klark feed resume            # run this session's feeds again; klark does this at start
```

`stop` does not tell the agents. A feed's settings cannot be edited: stop it and add it again.

## Defaults for new feeds

```sh
klark feed set                       # show them
klark feed set message-gap 60        # change one
```

They are saved in `config.toml`. Existing feeds keep their own settings.

```toml
[feeds]
message_gap_seconds = 30
poll_interval_seconds = 30
max_per_hour = 30
idle_stop = "7d"
max_bytes = 4096
restore = true
agents_may_create = true     # false: only you can add feeds, not agents
use_small_subagent = true
```

The same settings are in the app: `ctrl+b s`, then **feeds**.

## What your commands get

| command | input |
|---|---|
| `--filter` | the batch on standard input; `KLARK_FEED_ID` and `KLARK_FEED_LABEL` |
| `--diff "<command>"` | the previous and current output files as two arguments, also in `KLARK_FEED_PREV` and `KLARK_FEED_CURR` |

A filter answers with `true`, `yes`, `false` or `no` as its last line. Without one of those words, exit code 0 sends and
1 drops.

## Lines arrive late?

Many programs hold back output when they write to a pipe. Use `grep --line-buffered`, `python -u` or
`stdbuf -oL <command>`.
