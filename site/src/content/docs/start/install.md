---
title: Install
description: Download klark from the GitHub release, or build it from source.
---

klark is one binary. The quickest way to get it is one line.

## One line

macOS and Linux, with curl or wget:

```sh
curl -fsSL https://muthuishere.github.io/klark/install.sh | sh
```

```sh
wget -qO- https://muthuishere.github.io/klark/install.sh | sh
```

Windows, in Command Prompt (`curl.exe` ships with Windows 10 and later):

```bat
curl -fsSL https://muthuishere.github.io/klark/install.cmd -o "%TEMP%\klark-install.cmd" && "%TEMP%\klark-install.cmd"
```

In PowerShell, run the same thing through `cmd`:

```powershell
cmd /c "curl.exe -fsSL https://muthuishere.github.io/klark/install.cmd -o %TEMP%\klark-install.cmd && %TEMP%\klark-install.cmd"
```

Each script picks the build for your machine from the
[latest GitHub release](https://github.com/muthuishere/klark/releases/latest), checks its
sha256, installs it without admin or root and tells you if the folder is not on your PATH. The
Windows script adds it to your user PATH (not the machine PATH) and needs no admin.

Options, set before the command:

| setting | meaning | default |
|---|---|---|
| `KLARK_VERSION=v0.15.2` | install that release | the latest |
| `INSTALL_DIR=/usr/local/bin` | where to put klark | `~/.local/bin`; on Windows `%LOCALAPPDATA%\klark\bin` |

macOS and Linux: `curl -fsSL https://muthuishere.github.io/klark/install.sh | KLARK_VERSION=v0.15.2 sh`.
Windows: run `set KLARK_VERSION=v0.15.2` (and `set INSTALL_DIR=C:\tools` if you want) on their own lines first, then the command above.

Prefer to read a script before you run it? It is plain text:
[install.sh](https://muthuishere.github.io/klark/install.sh) and
[install.cmd](https://muthuishere.github.io/klark/install.cmd). Then see the
[Quick start](/start/quickstart/) for your first session.

## npm

macOS, Linux and Windows, with Node 16 or later:

```sh
npm i -g @muthuishere/klark       # or run it once: npx @muthuishere/klark
```

The `@muthuishere/klark` package installs the native binary for your machine from an optional dependency
(`@muthuishere/klark-<os>-<cpu>`), so do not install with `--no-optional`. On macOS and Linux a
small Node launcher swaps itself for the native binary on its first run, so later calls skip Node's startup (only where that folder isn't writable does each call go through Node). The package has no install script, so npm shows no allow-scripts warning. Update with `npm i -g @muthuishere/klark@latest`: `klark update` does not change an
npm install.

The name is `@muthuishere/klark`, not `klark`: npm does not allow the short name. The command is `klark`.

On Windows the package `@muthuishere/klark-win32-x64` carries `klark.exe` with Microsoft's modern ConPTY folder
beside it (the same files as the `klark-windows-x86_64.zip` release asset), and works on x64 and on Windows on ARM.
npm's `klark.cmd` always starts Node first, so there is nothing to swap and each call pays Node's startup; the
`install.cmd` install runs `klark.exe` directly.

## Download from the latest GitHub release

| platform | file |
|---|---|
| macOS, Apple Silicon | `klark-macos-aarch64` |
| macOS, Intel | `klark-macos-x86_64` |
| Linux x86_64 | `klark-linux-x86_64` |
| Linux arm64 | `klark-linux-aarch64` |
| Windows x64 (also runs on Windows on ARM) | `klark-windows-x86_64.exe` |

The Windows build is new: it starts and runs on Windows 11, but klark's Windows
support has had little real use. Please report problems.

```sh
# pick the file for your machine from the table
f=klark-macos-aarch64
curl -fLO https://github.com/muthuishere/klark/releases/latest/download/$f
curl -fLO https://github.com/muthuishere/klark/releases/latest/download/$f.sha256
shasum -a 256 -c $f.sha256
install -m 0755 $f ~/.local/bin/klark
klark --version
```

On Windows, download `klark-windows-x86_64.exe` from the release page and rename it `klark.exe`.

The macOS binaries are signed and notarized by Apple.

The Linux binaries need glibc (Ubuntu 22.04, Debian 12 or newer); Alpine (musl) is not supported.

## Update

```sh
klark update            # check, show what is new, install
klark update --check    # only report: exit 0 when up to date, 10 when an update is available
klark update --yes      # never prompt (scripts, cron)
```

`klark update` reads the manifest of the [latest klark release](https://github.com/muthuishere/klark/releases/latest)
and checks its sha256 before replacing the binary. Every running session is then **handed off
live**: the server passes its panes and agents to the new binary, so nothing running stops.
Reattach with `klark` afterwards. You can run it inside klark too.

If the installed binary is already current but a session still runs an older server (an update
you installed earlier), `klark update` hands that session off too. A server too old to hand off
is left running and listed with the command to restart it; klark never stops one for you.
`klark update --stop-servers` is the explicit, confirmed alternative that stops them (their panes
end, and it refuses to run inside klark).

The background check shows an update notice and, with `[update] auto_install = true` (the
default), also installs the release and hands the sessions off in a detached `klark update --yes`.
It does so only for a direct install (not Homebrew, Nix or mise) when every running server can
hand off; otherwise you just get the notice. Set `auto_install = false` to be notified only, or
`version_check = false` to stop checking.

```toml
[update]
channel = "stable"
version_check = true
auto_install = true
```

## Build from source

Requirements:

- Rust (stable) and Cargo.
- **Zig 0.16**, for the vendored `libghostty-vt` terminal engine.
- macOS or Linux. Windows code exists (ConPTY) but has not been run as klark.

```sh
git clone https://github.com/muthuishere/klark
cd klark
cargo build --release
install -m 0755 target/release/klark ~/.local/bin/klark
klark --version
```

A debug build (`cargo build`) works too. It keeps its config and sockets in
`~/.config/klark-dev` instead of `~/.config/klark`, so it never touches the
sessions of a release build.

## Start klark in a terminal

```sh
klark
```

This starts the background server if it is not running, and attaches to the
default session. Start an agent (`claude`, `devin`, `codex`, ...) in a pane.
**Detach with `ctrl+b q`**: the panes keep running, and `klark` attaches again.

```sh
klark status       # local client and running server status
klark server       # run the server in the foreground, no UI (for a service or a headless box)
klark server stop  # stop the running server
klark --help       # every command
```

`klark -s` gives each project folder its own session: see [Sessions](/start/sessions/).

## Next: the hub, if you want a browser view

klark works fully in a terminal. To watch and answer your agents from a browser
or a phone, [run the hub](/hub/run/) and [connect this machine](/hub/machines/).

## Where things live

| what | path |
|---|---|
| config | `~/.config/klark/config.toml` (`KLARK_CONFIG_PATH` overrides) |
| logs | `~/.config/klark/klark.log`, `klark-client.log`, `klark-server.log` |
| saved hubs | `~/.config/klark/hubs.json` (mode 0600) |
| default config | `klark --default-config` prints it |

Coming from herdr: klark never touches `~/.config/herdr`, so herdr keeps running
alongside it. klark's own settings live in `~/.config/klark`, and its environment
variables are `KLARK_*`, for example `KLARK_SOCKET_PATH`.

## The hub is separate

The web hub (klarkhub) is a separate server in `hub/`. You do not need it to use
klark in a terminal. See [Run the hub](/hub/run/). (A Go + React rewrite of the hub is in progress; the released hub is the one in `hub/`.)
