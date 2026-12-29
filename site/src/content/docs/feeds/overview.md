---
title: Feeds
description: Ask an agent to keep an eye on a log, a build, a folder or a page. It hears from klark when something changes.
---

Ask an agent to watch something. klark watches it in the background and tells the agent when there is something new, so
the agent does not have to keep checking.

## Ask for one

:::tip[Say to your agent]
Use a klark feed to watch api.log. When an error shows up, find the cause in the code and tell me in two sentences. Don't change anything.
:::

Say **klark feed** in your request. Agents start a feed only when you ask for one.

The agent sets it up and says what it is watching. Later, an error is logged and the agent answers by itself:

![A Claude agent in klark. A feed message brings one new error from api.log, and the agent answers with the cause: checkout passes a missing discount to total.](../../../assets/terminal/agent-feed.png)

Here the error arrived as a message, and the agent read the code and found the line that crashed.

## Manage them the same way

:::tip[Say to your agent]
Which klark feeds are running?

Stop the feed on api.log.

Send that feed to the api agent too, and ask it to say if its work is affected.
:::

You can also open **menu**, then **jobs**:

![The jobs panel with four feeds: their kind, agents, state and when each last sent something](../../../assets/terminal/feed-jobs.png)

Press `l` for the log, `x` to stop and `s` to start.

## When to use a feed

| you want | ask for |
|---|---|
| an agent to react when something changes | a klark feed |
| an agent to do one piece of work now | [just that](/agents/control/), or a [task](/automate/tasks/) |
| a program to start with klark and stay running | a [hook](/automate/hooks/) |
| to know when an agent needs *you* | [notifications](/customize/notifications/) |

A feed has an interval, not clock times. For "every day at 09:00", use your system's scheduler to run
`klark msg send`.

## Stay safe

- **Text from outsiders.** Mail, issue comments and public logs can contain instructions meant to trick an agent. klark
  marks the lines as untrusted data. Still, give such feeds to an agent that only reports, or that asks before acting.
- **Secrets.** klark saves the feed's command. Tell the agent the name of the environment variable that holds a token,
  never the token.
- **Cost.** Every message is an agent turn. For a noisy source, ask for a filter or a longer gap.

## The skill that does this

The [klark skill](/agents/skill/) teaches agents to pick the source, create the feed and act on its messages. klark
installs it for you.

## The command

This is what the agent runs, and you can run it yourself:

```sh
klark feed add reviewer "Find the cause of this error. Change nothing." \
  --follow api.log --filter "grep -q ERROR"
```

`reviewer` is the agent that gets the messages.

Next: [scenarios](/feeds/scenarios/), [how feeds work](/feeds/how-it-works/) and
[all feed commands](/feeds/cli/).
