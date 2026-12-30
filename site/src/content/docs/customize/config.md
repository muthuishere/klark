---
title: Configuration
description: Where the config file is, how to reload it, and what each section does.
---

klark works without a config file. Add one when you want to change a default.

:::tip[Say to your agent]
In klark's config, change the prefix key to ctrl+a. Run klark config check, then reload it.
:::

An agent can edit the file for you. The settings are below.

## Where the file is

| system | path |
|---|---|
| macOS, Linux | `~/.config/klark/config.toml` |
| Windows | `%APPDATA%\klark\config.toml` |

If `XDG_CONFIG_HOME` is set, klark uses `$XDG_CONFIG_HOME/klark/config.toml`.

To use another file, set `KLARK_CONFIG_PATH`. Set it where the klark server starts, not only in one client
shell.

```sh
KLARK_CONFIG_PATH=~/dotfiles/klark.toml klark
```

## See the defaults

```sh
klark --default-config
```

It prints a commented file. Copy only the lines you want to change. It does not list every section; the
table below does.

## Check and reload

```sh
klark config check             # report mistakes in config.toml
klark server reload-config     # apply it to the running server
```

`ctrl+b shift+r` also reloads. If the file cannot be parsed, a reload keeps the settings you have. If one
section is invalid, that section keeps its old values and the rest applies. A file that cannot be parsed
when klark starts means all defaults.

## Sections

| section | what it sets |
|---|---|
| `[keys]` | key bindings and custom commands, see [Keys](/start/keys/) |
| `[theme]` | colours, see [Themes](/customize/themes/) |
| `[ui]` | sidebar, tabs, borders, mouse, see [Sidebar and layout](/customize/sidebar/) |
| `[ui.toast]`, `[ui.sound]` | see [Notifications](/customize/notifications/) |
| `[terminal]` | shell and folder for new panes |
| `[server]` | terminal size when no client is attached |
| `[session]` | resuming agents after a restart |
| `[paste]` | pasting images |
| `[worktrees]` | where [worktrees](/start/worktrees/) are created |
| `[agents]` | closing idle agents |
| `[msg]` | how messages reach a busy agent |
| `[feeds]` | defaults for new [feeds](/feeds/overview/) |
| `[limit_handler]` | what to do when an agent hits a usage limit (off by default) |
| `[[hooks.start]]`, `[[hooks.stop]]` | services klark runs, see [Hooks](/automate/hooks/) |
| `[update]` | update channel and checks |
| `[remote]` | SSH settings for `klark --remote` |
| `[experimental]` | features that may change |
| `[advanced]` | scrollback size, agent integrations |

## Common settings

| setting | default | meaning |
|---|---|---|
| `terminal.default_shell` | `$SHELL`, then `/bin/sh` | program for new panes |
| `terminal.shell_mode` | `auto` | `auto`, `login` or `non_login`; `auto` is a login shell on macOS |
| `terminal.new_cwd` | `follow` | `follow`, `home`, `current` or a path |
| `terminal.path_clicks` | `preview` | what clicking a file or folder path does: `preview`, `system` (the default app) or `off`; see [Open paths](/start/navigate/#open-paths) |
| `server.headless_cols`, `headless_rows` | `120`, `40` | size with no client attached |
| `session.resume_agents_on_restore` | `true` | resume agent conversations after a server restart |
| `paste.image_as_path` | `true` | paste a clipboard image as a file path |
| `paste.keep_days` | `2` | delete pasted images after this many days |
| `worktrees.directory` | `~/.klark/worktrees` | root for new worktrees |
| `agents.close_idle_after` | off | for example `"3h"` |
| `agents.keep_closed` | `"7d"` | how long closed agents can be resumed |
| `msg.on_user_typing` | `stash` | `stash` sets your draft aside and restores it; `queue` waits |
| `msg.typing_idle_secs` | `5` | quiet time before a draft is set aside |
| `msg.min_gap_secs` | `10` | seconds between messages to one pane, at least 10 |
| `msg.deliver_while_working` | `["claude", "codex"]` | agents that get messages while they work |
| `update.channel` | `stable` | `stable` or `preview` (Windows preview builds default to `preview`) |
| `update.auto_install` | `true` | install new releases and hand running sessions over |
| `update.version_check` | `true` | look for new releases |
| `remote.manage_ssh_config` | `true` | add keepalive and connection reuse to `klark --remote` |
| `experimental.pane_history` | `false` | keep recent screen history across restarts |
| `experimental.allow_nested` | `false` | allow klark inside a klark pane |
| `advanced.scrollback_limit_bytes` | `10000000` | scrollback kept per pane |
| `advanced.auto_install_integrations` | `true` | add klark's hook to agent CLIs it finds |

```toml
[terminal]
new_cwd = "~/code/shop"

[agents]
close_idle_after = "3h"
```

## What needs more than a reload

| setting | to apply it |
|---|---|
| `session.startup_per_agent_delay_ms` | restart klark |
| `terminal.kitty_graphics` | restart klark |
| `server.allow_unelevated_clients` (Windows) | restart the server |
| `ui.sidebar_start_collapsed` | next time klark opens |
| `[[hooks.*]]` | `klark hooks restart` |
| `[agents]` | restart the server |

A known problem in 0.14.0: a reload turns `agents.close_idle_after` off and puts `agents.keep_closed` back to 7
days until the server restarts. `klark config check` also reports `[agents]` as an unknown section, although
the server reads it when it starts.

To remove your own key bindings, run `klark config reset-keys`. It backs up the file first.
