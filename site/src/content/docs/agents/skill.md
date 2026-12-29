---
title: Ask your agent
description: Tell an agent in klark what you want. The klark skill turns it into commands.
---

You do not need to learn klark's commands. Agents in klark know them from the **klark skill**, which klark installs for
you. Say what you want in your own words.

## What you can say

| to | say |
|---|---|
| start another agent | "Use klark to start a Claude agent called fixer in a new worktree and have it fix the login bug." |
| ask another agent | "Ask the api agent if the login change is ready." |
| hand over and wait | "Give reviewer a klark task to check my diff, and wait for the result." |
| see what is going on | "Which agents are waiting for me?" |
| watch something | "Use a klark feed to watch api.log and tell me when there is an error." |
| keep a program running | "Add a klark hook that runs npm run dev." |
| get a link | "Share this." |

![An agent reports on the work of a second agent it started in its own worktree](../../../assets/terminal/agent-worktree.png)

This came from one sentence: the agent started `fixer` in its own worktree, gave it the work, got its message and
checked the change.

**Mention klark** when another tool could do the same job, for example "use a klark feed". Agents never start a feed
without being asked.

More to copy: [feeds](/feeds/scenarios/), [worktrees](/start/worktrees/), [messages](/agents/messaging/),
[tasks](/automate/tasks/) and [hooks](/automate/hooks/).

## What agents will not do

- Close panes, tabs or sessions they did not create, unless you ask.
- Connect this machine to a hub, unless you ask.
- Answer another agent's "trust this folder?" question for you.
- Print a token or put a password in a command.

These are rules in the skill. The agent's own permission settings still apply.

## Where the skill is installed

klark installs the skill with `install.sh` or `install.cmd`, and updates it whenever the klark server starts. It writes to
these folders if they exist:

- `~/.claude/skills/klark/` for Claude Code
- `~/.agents/skills/klark/`, the shared folder other agents read
- `$CLAUDE_CONFIG_DIR/skills/klark/`, if you use a Claude Code profile folder

A `klark` skill that you wrote yourself is never replaced. Set `KLARK_NO_SKILL_INSTALL=1` to turn installing off. If an
agent does not seem to know klark, restart it.

An agent reads one short file, and more only when the request needs it. It acts only inside a klark pane.

## The commands

```sh
klark --install-skill     # install it now
klark --skill             # print it
klark --skill feed        # print one part
```

klark records each install in `~/.config/klark/versions.txt`.
