---
title: Plugins
description: Add commands, panes and event hooks to klark, from GitHub or a local folder.
---

A plugin is a folder with a `klark-plugin.toml` file. It can add actions you run, panes, commands that run on
events or at startup, and handlers for clicked links. The commands can be any program.

:::caution
A plugin runs programs as your user. klark does not sandbox them, and they can control klark. Read the code
before you install it. Install shows the commands it declares and asks first.
:::

## Install from GitHub

Installing needs `git`.

```sh
klark plugin install owner/repo
klark plugin install owner/repo/subdir --ref v1.0.0
```

klark shows the source, commit and commands, then asks. Build commands run during the install. `--yes` skips
the question and is required when input is not a terminal.

## Link a local folder

Use this while you write a plugin.

```sh
klark plugin link ~/code/hello-plugin
klark plugin unlink example.hello
```

Add `--disabled` to link without turning it on. Linking does not run build commands.

## Manage plugins

| command | what it does |
|---|---|
| `klark plugin list` | installed plugins and warnings (`--json` for scripts) |
| `klark plugin enable <id>` | turn a plugin on |
| `klark plugin disable <id>` | turn it off |
| `klark plugin update` | update all GitHub plugins |
| `klark plugin update <id>` | update one |
| `klark plugin uninstall <id>` | remove it; `owner/repo` also works |

Plugins are shared by all your sessions. Update leaves linked folders alone.

## Run an action

```sh
klark plugin action list
klark plugin action invoke example.hello.greet
```

To run it with a key, add to [config.toml](/customize/config/):

```toml
[[keys.command]]
key = "prefix+alt+h"
type = "plugin_action"
command = "example.hello.greet"
```

## Plugin panes

```sh
klark plugin pane open --plugin example.hello --entrypoint board --placement split --direction right
klark plugin pane focus w1:p3
klark plugin pane close w1:p3
```

A manifest sets `placement` to `overlay` (default), `popup`, `split`, `tab` or `zoomed`. A `popup` pane can
also set `width` and `height`.

## Logs and settings

```sh
klark plugin log list --plugin example.hello --limit 20
klark plugin config-dir example.hello
```

The log shows recent command runs and their output. The second command prints the folder where the plugin
keeps your settings.

## A minimal manifest

```toml
id = "example.hello"
name = "Hello"
version = "0.1.0"
min_klark_version = "0.14.0"
platforms = ["linux", "macos"]

[[actions]]
id = "greet"
title = "Say hello"
command = ["sh", "-c", "echo hello"]

[[panes]]
id = "board"
title = "Board"
placement = "split"
command = ["sh", "-c", "echo board; exec sh"]
```

`id`, `name`, `version` and `min_klark_version` are required. Without `platforms` you get a warning. A
`command` is a list of program and arguments, not a shell line.

## Other parts of a manifest

| table | what it needs |
|---|---|
| `[[build]]` | `command`, run at install |
| `[[startup]]` | `command`, run when the server starts |
| `[[events]]` | `on` and `command` |
| `[[link_handlers]]` | `id`, `title`, `pattern` (a regular expression) and `action` |

Event names include `workspace.created`, `worktree.created`, `tab.closed`, `pane.exited` and
`pane.agent_status_changed`.

Plugin commands get these environment variables, among others:

| variable | value |
|---|---|
| `KLARK_PLUGIN_ROOT` | the plugin's folder |
| `KLARK_PLUGIN_CONFIG_DIR` | its settings folder |
| `KLARK_PLUGIN_STATE_DIR` | its data folder |
| `KLARK_BIN_PATH` | the klark program |
