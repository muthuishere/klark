---
title: Panes, tabs, workspaces
description: The layout model and the keys you use most.
---

klark organises terminals into **workspaces**, each with **tabs**, each split
into **panes**. A pane is a terminal. When a coding agent runs in a pane, klark
recognises it and shows its state.

![klark with the shop workspace open: spaces and agents in the sidebar, an agent on the left and a test run on the right](../../../assets/terminal/layout.png)

IDs are stable and never reused: workspace `w1`, tab `w1:t1`, pane `w1:p1`.

## Most used keys

Keys work like tmux: press the prefix `ctrl+b`, then the action key.

| action | keys |
|---|---|
| help | `ctrl+b ?` |
| split right / down | `ctrl+b v` / `ctrl+b -` |
| move between panes | `ctrl+b h` `j` `k` `l` |
| zoom a pane | `ctrl+b z` |
| close a pane | `ctrl+b x` |
| new tab | `ctrl+b c` |
| next / previous tab | `ctrl+b n` / `ctrl+b p` |
| new workspace | `ctrl+b shift+n` |
| go to any terminal or workspace | `ctrl+b g` |
| detach | `ctrl+b q` |

You can also click a pane or tab, drag a split border to resize, and right-click
for a menu.

All keys, and how to change them: [Keys](/start/keys/). Finding your way,
scrollback and copying: [Move around](/start/navigate/). A checkout per task:
[Git worktrees](/start/worktrees/).

## Pasting an image

With an image on the clipboard, `ctrl+v` (or your `remote_image_paste` key under
`[keys]`) saves the PNG to `<state dir>/pastes/<date>/paste-<ms>.png` and pastes
`@/that/path ` into the pane, so Claude, Devin and other agents that read files
can open it. Text pastes are unchanged, and if anything fails the original input
is forwarded. It works for local panes on macOS and Linux; `klark --remote`
uploads the image to the remote machine.

```toml
[paste]
image_as_path = true   # default on
keep_days = 2          # pasted images older than this are deleted
```

## The same from the command line

Layout actions are also commands. They print JSON, except `pane read`, which
prints text.

```sh
klark workspace list
klark tab create --label tests
klark pane split --current --direction right --no-focus
klark pane run w1:p2 "cargo test"
klark pane read w1:p2 --source recent-unwrapped --lines 50
```

`--current` means the pane the command runs in (`KLARK_PANE_ID`). Inside a pane,
klark sets `KLARK_ENV=1`, `KLARK_WORKSPACE_ID`, `KLARK_TAB_ID` and
`KLARK_PANE_ID`.

All commands: [CLI reference](/reference/cli/).
