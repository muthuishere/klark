---
title: Feed scenarios
description: What to say to your agent to watch logs, builds, pull requests, files, web pages and servers.
---

Copy a request, change the names and send it to an agent in klark. Open **The command** to see one way the agent can do
it. The commands are written for a macOS or Linux shell.

## Logs

### An error is logged

:::tip[Say to your agent]
Use a klark feed to watch api.log for errors. When one shows up, find the cause and tell me. Don't change anything.
:::

<details>
<summary>The command</summary>

```sh
klark feed add reviewer "Find the cause of this error. Change nothing." \
  --stream "tail -n0 -F api.log | grep --line-buffered ERROR"
```

</details>


### A log goes quiet

:::tip[Say to your agent]
Use a klark feed on import.log. If nothing is written for 10 minutes, check that the importer still runs.
:::

The agent also gets the log's new lines.

<details>
<summary>The command</summary>

```sh
klark feed add ops "Check that the importer still runs." --follow import.log --stale 600
```

</details>


## GitHub

The agent uses the [`gh`](https://cli.github.com) command, so sign in to it first.

### A build fails

:::tip[Say to your agent]
Use a klark feed to watch builds on main. When one fails, read its log and tell me the cause.
:::

<details>
<summary>The command</summary>

```sh
klark feed add fixer "A build failed. Read its log with gh run view <id> --log-failed and tell me the cause." \
  --interval 120 \
  --poll 'gh run list --branch main --status failure --limit 10 --json databaseId,name --jq ".[] | \"\(.databaseId) \(.name)\""'
```

</details>


### A pull request needs your review

:::tip[Say to your agent]
Use a klark feed for pull requests waiting for my review. Summarise each one and say what to look at first.
:::

<details>
<summary>The command</summary>

```sh
klark feed add reviewer "Summarise this pull request and say what to look at first." \
  --interval 300 \
  --poll 'gh pr list --search "review-requested:@me" --json number,title,url --jq ".[] | \"#\(.number) \(.title) \(.url)\""'
```

</details>


### A check changes on your pull request

:::tip[Say to your agent]
Use a klark feed to follow the checks on pull request 123. If one fails, find out why.
:::

<details>
<summary>The command</summary>

```sh
klark feed add coder "If a check failed, find out why." \
  --interval 60 --diff unified \
  --poll 'gh pr checks 123 --json name,state --jq ".[] | \"\(.name) \(.state)\""'
```

</details>


## Files

### A file lands in a folder

:::tip[Say to your agent]
Use a klark feed to tell you about new files in the inbox folder, and say what each one is.
:::

It compares names, so a change inside a file does not count.

<details>
<summary>The command</summary>

```sh
klark feed add sorter "Say what each new file is." --poll "ls -1 inbox" --interval 60
```

</details>


### A config file changes

:::tip[Say to your agent]
Use a klark feed on shop.conf. When it changes, tell me if the change is safe.
:::

The agent gets the changed lines as a diff.

<details>
<summary>The command</summary>

```sh
klark feed add reviewer "Is this change safe?" --poll "cat shop.conf" --diff unified --interval 60
```

</details>


## Web pages and servers

### A status page changes

:::tip[Say to your agent]
Use a klark feed to check https://status.example.com/summary.json every two minutes. When a component's status changes, tell me what broke.
:::

<details>
<summary>The command</summary>

```sh
klark feed add ops "Say what broke." --interval 120 --diff unified \
  --poll 'curl -fsS https://status.example.com/summary.json | jq -r ".components[] | \"\(.name) \(.status)\""'
```

</details>


### An API needs a token

:::tip[Say to your agent]
Use a klark feed to watch https://deploy.example.com/api/latest. The token is in the environment variable DEPLOY_TOKEN; don't print it. When there is a new deploy, check it.
:::

The single quotes in the command keep the token's value out of the saved feed.

<details>
<summary>The command</summary>

```sh
klark feed add ops "A new deploy is out. Check it." --interval 120 --diff unified \
  --poll 'curl -fsS -H "Authorization: Bearer $DEPLOY_TOKEN" https://deploy.example.com/api/latest'
```

</details>


### A container stops

:::tip[Say to your agent]
Use a klark feed to watch for Docker containers that stop. Read the last logs and tell me why.
:::

<details>
<summary>The command</summary>

```sh
klark feed add ops "Read its last logs and tell me why it stopped." --interval 60 \
  --poll "docker ps -a --filter status=exited --format '{{.ID}} {{.Names}}'"
```

</details>


### Your dev server prints an error

:::tip[Say to your agent]
Use a klark feed on the dev-server hook. If it prints an error, find the cause.
:::

`dev-server` is a [hook](/automate/hooks/).

<details>
<summary>The command</summary>

```sh
klark feed add coder "If this is an error, find the cause." --hook dev-server
```

</details>


## Several agents

### Two agents, one log

:::tip[Say to your agent]
Use a klark feed on api.log. You find the cause; also subscribe the api agent and ask it to say if its work is affected.
:::

The log is watched once, and each agent gets its own instruction.

<details>
<summary>The command</summary>

```sh
klark feed add reviewer "Find the cause." --follow api.log --name api-log
klark feed agent add api-log api "Say if this affects your work."
```

</details>


### A small model reads first

:::tip[Say to your agent]
Use a klark feed to send api.log to the triage agent. Tell it to message the main agent only when a line needs action.
:::

Run `triage` on a small, fast model. The main agent is then woken only for what matters.

<details>
<summary>The command</summary>

```sh
klark feed add triage 'If a line needs action, run: klark msg send main "<what and why>". Otherwise do nothing.' \
  --follow api.log
```

</details>


## Tune a feed

:::tip[Say to your agent]
That feed is too noisy. Send me only errors, at most every five minutes.

Compare only the price column, so the date does not count as a change.
:::

The agent stops the feed and adds it again with new settings, or writes a small script that decides what counts. The
options are in [Feed commands](/feeds/cli/).
