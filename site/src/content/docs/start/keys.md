---
title: Keys
description: Every default key, how to change keys, and how to run your own commands from a key.
---

Press the prefix `ctrl+b`, release it, then press the action key. `ctrl+b ?`
opens the key list inside klark; swapping panes is not on it. Press the prefix
twice to send it to the pane. `esc` cancels the prefix.

![The key list that ctrl+b ? opens, with a filter](../../../assets/terminal/help.png)

## Panes

| action | keys |
|---|---|
| split right / down | `ctrl+b v` / `ctrl+b -` |
| focus left / down / up / right | `ctrl+b h` `j` `k` `l` |
| swap left / down / up / right | `ctrl+b shift+h` `j` `k` `l` |
| next / previous pane | `ctrl+b tab` / `ctrl+b shift+tab` |
| zoom | `ctrl+b z` |
| resize mode | `ctrl+b r` |
| rename / close | `ctrl+b shift+p` / `ctrl+b x` |
| copy mode | `ctrl+b [` |
| open the scrollback in your editor | `ctrl+b e` |

## Tabs

| action | keys |
|---|---|
| new tab | `ctrl+b c` |
| next / previous | `ctrl+b n` / `ctrl+b p` |
| go to tab 1 to 9 | `ctrl+b 1` … `ctrl+b 9` |
| rename / close | `ctrl+b shift+t` / `ctrl+b shift+x` |

## Workspaces

| action | keys |
|---|---|
| new workspace | `ctrl+b shift+n` |
| new worktree | `ctrl+b shift+g` |
| rename / close | `ctrl+b shift+w` / `ctrl+b shift+d` |

## Agents

| action | keys |
|---|---|
| rename the agent | `ctrl+b shift+a` |
| open what a notification points to | `ctrl+b o` |

![The rename agent box](../../../assets/terminal/rename-agent.png)

## Go to

| action | keys |
|---|---|
| go to any terminal or workspace | `ctrl+b g` |
| workspace picker | `ctrl+b w` |

See [Move around](/start/navigate/).

## Other

| action | keys |
|---|---|
| help | `ctrl+b ?` |
| settings | `ctrl+b s` |
| toggle the sidebar | `ctrl+b b` |
| reload the config | `ctrl+b shift+r` |
| detach | `ctrl+b q` |
| paste an image | `ctrl+v` (no prefix) |

## Actions with no default key

| setting | action |
|---|---|
| `open_worktree`, `remove_worktree` | open or delete a worktree |
| `previous_workspace`, `next_workspace` | step through workspaces |
| `switch_workspace` | workspace 1 to 9 |
| `previous_agent`, `next_agent` | step through agents |
| `focus_agent` | agent 1 to 9 |
| `last_pane` | back to the last pane |
| `move_tab_previous`, `move_tab_next` | move the tab |
| `resize_pane_left`, `_down`, `_up`, `_right` | resize without resize mode |
| `clear_pane` | clear the pane |

Bind them in `~/.config/klark/config.toml`:

```toml
[keys]
move_tab_previous = "alt+shift+left"
focus_agent = "prefix+alt+1..9"
clear_pane = "prefix+ctrl+k"
```

## Navigate mode

The workspace picker (`ctrl+b w`) opens navigate mode. No prefix is needed.

| action | keys |
|---|---|
| highlight a workspace | `↑` / `↓`, then `enter` |
| switch to workspace 1 to 9 | `1` … `9` |
| focus another pane | `h` `j` `k` `l`, `←` `→` |
| next / previous pane | `tab` / `shift+tab` |
| leave | `esc` or `ctrl+b` |

Other prefix actions also work here without the prefix. Change the movement keys
with `navigate_workspace_up`, `navigate_workspace_down` and
`navigate_pane_left` / `down` / `up` / `right`. These take no `prefix+`.

## Resize mode

After `ctrl+b r`, use `h` `j` `k` `l` or the arrows. Leave with `esc`, `enter`
or `r`.

## Change or turn off a key

```toml
[keys]
prefix = "ctrl+a"
new_tab = ["prefix+c", "alt+t"]   # two keys for one action
close_workspace = ""              # turned off
```

- `prefix+x` needs the prefix. A chord such as `alt+t` works directly. A plain
  letter without `prefix+` is refused.
- Your binding wins over a default that uses the same key. If two of your own
  bindings clash, one is disabled with a warning.
- `klark config check` prints the warnings.
- Some chords, such as `alt` or `cmd` ones, depend on your terminal.

## Your own commands

```toml
[[keys.command]]
key = "prefix+alt+g"
type = "popup"
command = "lazygit"
width = "80%"
height = "80%"
description = "git"
```

| `type` | what happens |
|---|---|
| `shell` (default) | runs in the background |
| `pane` | runs in a temporary pane that closes when the command exits |
| `popup` | runs in a window over the layout; size in cells or percent |

A popup that runs `git log`:

![A popup window with git log over the panes](../../../assets/terminal/popup.png)

A fourth type, `plugin_action`, runs a [plugin](/customize/plugins/) action.
Commands receive `KLARK_ACTIVE_WORKSPACE_ID`, `KLARK_ACTIVE_TAB_ID`,
`KLARK_ACTIVE_PANE_ID` and `KLARK_ACTIVE_PANE_CWD`.

## Reload and reset

```sh
klark server reload-config    # or ctrl+b shift+r
klark config reset-keys       # back up config.toml, remove your key settings
```

`reset-keys` removes `[keys]`, `[keys.indexed]` and `[[keys.command]]`. It prints
where the backup is. Reload afterwards.
