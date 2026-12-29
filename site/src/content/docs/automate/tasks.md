---
title: Tracked tasks
description: Give an agent a task with an id, then wait for and read its result.
---

## Ask your agent

:::tip[Say to your agent]
Give reviewer a klark task to list the bugs in the checkout diff. Wait for the result and summarise it.

What is the state of the tasks you handed out?

Cancel the review task, we no longer need it.
:::

The [klark skill](/agents/skill/) teaches agents to send, answer and follow tasks. Scripts can use the commands on this
page.

## What a task is

A [message](/agents/messaging/) is fire and forget. A task is recorded on disk, has
a state, and keeps the agent's answer, so a script or another agent can read it
later. Tasks go to agents on this machine only.

## Send a task

```sh
klark msg send --task new shop/reviewer "Review the checkout diff. List the bugs."
```

It prints the task id. The agent sees the prompt tagged with that id and told how
to answer. A task is typed at once, even into a working agent. It is not queued the
way a plain message is.

Send and wait for the answer in one step:

```sh
klark msg send --task new --wait-reply 600 reviewer "Run the api tests."
```

You can choose the id (1 to 64 letters, digits, `_`, `-`, `.`). Sending the same
id with the same agent, owner and text again does not type it twice:

```sh
klark msg send --task shop-review-1 reviewer "Review the checkout diff."
```

## Answer a task

From the agent's own pane:

```sh
klark task progress <id> "tests pass, reading the diff"
klark msg reply --task <id> "Two bugs: ..."
```

Only the agent the task was sent to can do either. The reply stores the result and
also tells the sender. A result over 64 KB is cut and marked as truncated, so put
long output in a file and reply with its path. A progress note keeps 2 KB.

## Wait for a result

```sh
klark task wait <id> --timeout 600
```

The default timeout is 300 seconds.

| exit code | meaning |
|---|---|
| 0 | done |
| 1 | failed, cancelled, not found, or another error |
| 124 | the wait timed out; the task is still open |

## Read and list tasks

```sh
klark task get <id>
klark task list --status running,blocked
klark task list -n 50 --json
```

`list` shows the newest first, 20 by default. It also filters by `--from`,
`--owner`, `--parent` and `--correlation`. The last two are labels you set on
`send` to group related tasks. The owner is the sender unless you pass `--owner`.
With `--owner`, another owner's task reads as not found.

## States

| state | meaning |
|---|---|
| `queued` | recorded, not sent yet |
| `running` | delivered to the agent |
| `blocked` | the agent was waiting for a person, so it was not delivered |
| `failed` | delivery failed |
| `done` | answered |
| `cancelled` | you gave up |

For a `blocked` task, clear the agent's dialog and send again with the same id.
A `failed` id can also be reused. `running` means delivered: it does not tell you
the agent is still working on it.

## Create without sending

```sh
klark task create --to reviewer --id shop-review-2 "Review the api diff."
klark msg send --task shop-review-2 reviewer "Review the api diff."
```

The second command delivers it. The text must match.

## Finish it yourself

If the agent answered on screen but never ran `reply`, the task's creator can
record the result:

```sh
klark task update <id> --status done --from <creator> --result "tests passed"
```

`<creator>` is the `from` address that `klark task get` shows.

## Cancel a task

```sh
klark task cancel <id> --reason "no longer needed"
```

If nothing was typed yet, it is never sent. If it was, klark messages the agent to
stop. No keys are sent, and work already done stays. A later reply is refused. A
done or failed task cannot be cancelled.

## Follow changes

```sh
klark task events --since 0
```

This prints state changes as JSON lines, without prompts or results.

## Retention

Finished tasks (done, failed, cancelled) are deleted 30 days after their last
change. To do it sooner:

```sh
klark task prune --older-than 7
```
