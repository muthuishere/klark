---
title: Sidebar and layout
description: Size the sidebar, choose what its rows show, and arrange the tab bar, borders and window title.
---

The sidebar lists your spaces (workspaces) and agents. Settings on this page go in
[config.toml](/customize/config/).

:::tip[Say to your agent]
In klark's config, show only the agent name and workspace on each agent row. Check the config and reload it.
:::

An agent can edit the file for you. The settings are below.

## Width and collapse

| action | how |
|---|---|
| collapse or expand | `ctrl+b b` |
| resize | drag the sidebar's edge |
| back to the configured width | double-click the edge |

```toml
[ui]
sidebar_width = 30
sidebar_min_width = 18
sidebar_max_width = 40
sidebar_start_collapsed = false
sidebar_collapsed_mode = "compact"   # or "hidden"
```

The defaults are width 26, between 18 and 36. `compact` leaves a narrow status strip; `hidden` removes the
sidebar. klark remembers a width you dragged and a collapse you toggled, and these win over the config.

## Rows and tokens

Each inner list is one line of an entry. Each word in it is a token.

```toml
[ui.sidebar.agents]
rows = [["state_icon", "workspace", "tab"], ["agent", "state_text"]]
row_gap = 1

[ui.sidebar.spaces]
rows = [["state_icon", "workspace"], ["branch", "git_status"]]
```

| list | tokens |
|---|---|
| agents | `state_icon`, `state_text`, `machine`, `workspace`, `tab`, `pane`, `agent`, `terminal_title`, `terminal_title_stripped` |
| spaces | `state_icon`, `state_text`, `workspace`, `branch`, `git_status` |

The default agent rows are `[["state_icon", "machine", "workspace", "tab"], ["agent"]]`. The default space
rows are the ones above. `row_gap` is 0 by default. A list takes up to 16 rows of 16 tokens.

For example, one line per agent:

```toml
[ui.sidebar.agents]
rows = [["state_icon", "agent", "workspace"]]
```

![The sidebar with one line per agent: state, name and workspace](../../../assets/terminal/sidebar-custom.png)

## Rows for one kind of agent

```toml
[ui.sidebar.agents.rows_by_agent]
claude = [["state_icon", "workspace"], ["terminal_title_stripped"]]
```

Use klark's agent names, such as `claude`, `codex`, `devin`, `opencode` and `copilot`. An unknown name is a
config error. These rows replace `rows` for that agent.

## Styles and your own values

A token can be a table with `fg` (`#RGB` or `#RRGGBB`), `bold` and `dim`.

A token that starts with `$` shows a value that a script reported:

```sh
klark pane report-metadata w1:p2 --source tests --token failed=3
```

```toml
[ui.sidebar.agents]
rows = [["state_icon", "workspace"], [{ token = "$failed", rules = [{ gt = 0, fg = "#f38ba8" }] }]]
```

For space rows, use `klark workspace report-metadata`. A rule has one condition: `equals`, `contains`,
`starts_with`, `gt` or `lt`. It can set `fg`, `bold`, `dim` or `hide`.

## Sort agents

```toml
[ui]
agent_panel_sort = "priority"   # default: "spaces"
```

`spaces` groups agents by space. `priority` puts blocked first, then done, working and idle. You can also
click the sort label in the agents panel; klark remembers that choice.

## Tab bar

```toml
[ui]
tab_bar_position = "bottom"          # default: "top"
hide_tab_bar_when_single_tab = true  # default: false
tab_bar_right_separator = "  "
tab_bar_right = [
  { type = "zoom" },
  { type = "hostname" },
  { type = "command", command = "git -C ~/code/shop branch --show-current", interval_seconds = 10 },
  { type = "datetime", format = "%H:%M" },
]
```

`tab_bar_right` also takes `{ type = "text", text = "buildbox" }`. Commands run on the server and show the
last line of output. They default to every 5 seconds with a 2 second timeout.

## Pane borders

| setting in `[ui]` | default | meaning |
|---|---|---|
| `pane_borders` | `auto` | `auto` (split panes), `always`, `off` |
| `pane_outer_borders` | `true` | frame around the pane area |
| `pane_gaps` | `true` | keep split panes separate |
| `pane_scrollbars` | `true` | scrollbar beside each pane |
| `show_agent_labels_on_pane_borders` | `false` | agent name on unnamed panes |

## Window title

```toml
[ui]
window_title = "{hostname}: {workspace}"   # the default
```

Tokens are `{hostname}`, `{workspace}`, `{tab}`, `{pane}` and `{terminal_title}`. `{hostname}` is the machine
that runs the panes. Set `""` to leave your terminal's title alone.

## Narrow screens

At 64 columns or fewer, klark uses a one-column mobile layout. Raise the limit for a tablet:

```toml
[ui]
mobile_width_threshold = 90
```
