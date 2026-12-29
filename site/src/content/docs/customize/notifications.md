---
title: Notifications
description: Get a pop-up or a sound when an agent needs you or finishes.
---

klark tells you when an agent becomes **blocked** (needs attention) or **finishes** work you were not
watching. Sounds are on by default. Pop-ups are off.

:::tip[Say to your agent]
In klark's config, turn the sound off for Claude agents and keep it for the others. Check the config and reload it.
:::

An agent can edit the file for you. The settings are below.

## Turn on pop-ups

Press `ctrl+b s` and open the toast settings, or:

```toml
[ui.toast]
delivery = "klark"
delay_seconds = 1
```

![The toasts tab in settings](../../../assets/terminal/settings-toasts.png)

| `delivery` | where the pop-up appears |
|---|---|
| `off` (default) | nowhere |
| `klark` | inside klark |
| `terminal` | your terminal's notification: Ghostty, iTerm2, kitty or WezTerm |
| `system` | the operating system's notification |

`delay_seconds` waits before notifying. If the state changes back in that time, nothing is shown.

You get no pop-up for the tab you are looking at. `terminal` and `system` still notify when your terminal
reports that it lost focus.

For `system`: macOS uses `terminal-notifier` if installed, otherwise the built-in notifications. Linux uses
`notify-send` and needs a graphical session.
On Windows, clicking the notification jumps to its pane.

## In-app pop-ups

```toml
[ui.toast.klark]
position = "top-right"   # default: "bottom-right"
```

![An in-app pop-up in the bottom right corner: codex needs attention](../../../assets/terminal/toast.png)

The positions are `top-left`, `top-right`, `bottom-left` and `bottom-right`. Press `ctrl+b o` to go to the
agent a pop-up is about.

## Copy confirmation

klark shows a short note when it copies text. It does not depend on `delivery`.

```toml
[ui.toast.clipboard]
enabled = false             # default: true
position = "bottom-center"  # also top-center and the four corners
```

## Sounds

| event | sound | setting |
|---|---|---|
| agent finished, in a tab you are not watching | done | `done_path` |
| agent is blocked | request | `request_path` |

```toml
[ui.sound]
enabled = true
done_path = "sounds/done.mp3"
request_path = "sounds/request.mp3"
```

Files must be MP3. `path` sets one file for both events. Relative paths start at the folder that holds
`config.toml`. A missing file falls back to the built-in sound.

On Linux, klark needs one of `paplay`, `pw-play`, `ffplay`, `mpg123` or `mpv`.

## Mute one agent

```toml
[ui.sound.agents]
claude = "off"
droid = "on"
```

Values are `default`, `on` and `off`. `droid` is off by default. `enabled = false` silences every agent.

Names: `pi`, `claude`, `codex`, `gemini`, `cursor`, `devin`, `agy`, `cline`, `open_code`, `github_copilot`,
`kimi`, `kiro`, `droid`, `amp`, `grok`, `hermes`, `kilo`, `qodercli`, `qwen`, `letta`, `maki`, `muse`,
`karya`.

## Notify from a script

```sh
klark notification show "Build finished" --body "shop: all tests passed" --sound done
```

| option | values |
|---|---|
| `--body` | text under the title |
| `--sound` | `none`, `done`, `request` |
| `--position` | the four corners, for in-app pop-ups |

The pop-up follows your `delivery` setting. Titles are cut at 80 characters and bodies at 240. More than one
call a second is rate limited. The command prints JSON with `shown` and a `reason`.

## Remote machines

With `klark --remote`, the client on your own computer plays sounds and shows notifications.

## System permissions

`system` hands the notification to your operating system (on macOS, `terminal-notifier` or `osascript`).
`terminal` asks your terminal to show it. If nothing appears, check the notification settings for that app
in your operating system. For klark's own macOS permissions, see
[macOS permissions](/help/macos-permissions/).

Reload after editing: `klark server reload-config`. All settings are in
[Configuration](/customize/config/).
