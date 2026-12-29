---
title: Git worktrees
description: Give each task its own checkout, workspace and agent, and clean up after the merge.
---

A Git worktree is a second checkout of a repository on its own branch. klark
opens each one as a workspace, grouped under the repository in the sidebar.

## Ask for one

:::tip[Say to your agent]
Use klark to start a Claude agent called fixer in a new worktree. Have it fix the missing discount crash in src/cart.js and message you when it is done.
:::

Your agent makes the worktree, starts the second agent in it, hands over the work and checks the result:

![The first agent reports that fixer fixed the crash, shows the one-line change and says it is not committed. The sidebar shows fixer under the shop workspace.](../../../assets/terminal/agent-worktree.png)

Your own checkout is not touched. More requests:

:::tip[Say to your agent]
Open the worktree for fix-cart again.

Which worktrees are merged? Remove those, but ask me first.
:::

The [klark skill](/agents/skill/) teaches agents to do this. The rest of this page is for doing it yourself, with keys or
commands.

Create and open worktrees from the main checkout, not from inside another
worktree. Without `--cwd` or `--workspace`, commands use the focused workspace.

## Create a worktree

In the repository's workspace, press `ctrl+b shift+g`, type a branch name and
press `enter`. Or right-click the workspace and pick **New worktree**. From a
shell:

```sh
klark worktree create --cwd ~/code/shop --branch fix-cart --base main --focus
```

![The new worktree box with a suggested branch name and its folder](../../../assets/terminal/new-worktree.png)

| flag | default |
|---|---|
| `--branch NAME` | a generated `worktree/…` name; an existing local branch is checked out |
| `--base REF` | `HEAD` (for a new branch) |
| `--path PATH` | under the worktree directory |
| `--label TEXT` | `<repo>-<branch>` |
| `--focus` | off |

The command prints JSON.

## Start an agent in it

When you run `create` from a pane with an agent, klark starts the same kind of
agent in the new worktree. From a plain shell it starts none.

```sh
klark worktree create --cwd ~/code/shop --branch add-tests --agent codex
klark worktree create --cwd ~/code/shop --branch docs --no-agent
```

The agent is named after the workspace label. `--agent google` or
`antigravity` means `agy`. A new folder usually makes the agent ask whether you
trust it. klark never answers that prompt, so answer it in the pane. The keyboard
dialog starts no agent.

## Parent agent

An agent in a worktree has a parent: the live agent in the repository's main
checkout. From the worktree pane:

```sh
klark msg send parent "tests pass on fix-cart, ready for review"
```

If there is no parent, or several fit, klark says so and sends nothing.
`klark msg ls` shows a PARENT column. See [Messaging](/agents/messaging/).

## List and open

```sh
klark worktree list --cwd ~/code/shop
klark worktree open --cwd ~/code/shop --branch fix-cart --focus
```

`open` takes `--branch` or `--path`, for a checkout that already exists. You can
also right-click the repository's workspace and pick **Open worktree...**.

## Remove

Right-click the worktree's workspace and pick **Delete worktree checkout...**, or
pass its workspace ID, which `list` shows:

```sh
klark worktree remove --workspace w3
```

This deletes the checkout folder and closes the workspace. The branch stays. A
checkout with uncommitted changes is refused unless you add `--force`, which
discards them.

## Clean up merged branches

```sh
klark worktree clean --cwd ~/code/shop          # dry run: lists what would go
klark worktree clean --cwd ~/code/shop --yes    # remove
```

A branch counts as merged when `gh` reports a merged pull request for it, or when
it has its own commits and the base branch contains them. Worktrees with
uncommitted changes are kept.

| flag | effect |
|---|---|
| `--yes` | really remove |
| `--delete-branch` | also delete the branch |
| `--base REF` | compare with this branch |
| `--no-gh` | do not ask GitHub |

## Worktree directory

New checkouts go to `<directory>/<repo>/<branch>`, with the branch name
lowercased and other characters turned into `-`.

```toml
[worktrees]
directory = "~/.klark/worktrees"   # default
```

## Keys

Only new worktree has a default key. To add the others:

```toml
[keys]
open_worktree = "prefix+alt+o"
remove_worktree = "prefix+alt+x"
```

The key and the right-click menu ask before deleting. The command does not.

## Repositories Git does not trust

Git refuses repositories owned by another user. If you have checked the
repository yourself, add `--trust-repository` to `create`, `list`, `open` or
`remove`. It applies to that one command and leaves your Git config unchanged.
