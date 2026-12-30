<p align="center">
  <img src="https://raw.githubusercontent.com/muthuishere/klark/master/assets/klark-wordmark.svg" alt="klark" width="260">
</p>

# klark

**A terminal workspace for coding agents.** Run Claude Code, Codex, Devin, Gemini, OpenCode and others side by side,
see which one is waiting for you, and let them work together. Everything keeps running when you close the terminal, and
you can watch and answer from a browser or your phone.

```sh
npm i -g klark
```

[Documentation](https://muthuishere.github.io/klark/) · [Quick start](https://muthuishere.github.io/klark/start/quickstart/) · [Source](https://github.com/muthuishere/klark) · [Changelog](https://github.com/muthuishere/klark/blob/master/CHANGELOG.md)

![One agent started a second agent, fixer, in its own Git worktree, and reports the fix it made](https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/terminal/agent-worktree.png)

## What you get

- **Agents that keep running.** Panes, tabs and workspaces live in a background server. Detach, close the terminal, come
  back later: nothing stopped.
- **Every agent's state at a glance.** Each one is marked working, blocked, idle or done. The ones waiting for you come
  first.
- **Agents that work together.** An agent can start another one in its own Git worktree, hand it a task and get the
  answer back.
- **Feeds.** klark watches a log, a build, a folder or a page, and tells an agent when something changes.
- **Hooks.** Dev servers and other programs start with klark and are restarted if they stop.
- **A hub in your browser.** Read every agent as a chat, reply, and open the files it mentions, from any device.
- **No telemetry.** Agents are recognised by rules built into klark. It goes online by itself only to look for a new
  release.

## Start in a minute

```sh
npm i -g klark        # or try it once: npx klark
cd ~/code/shop
klark -s              # a session named after this folder; run it again to come back
```

Start an agent in the pane the way you always do, for example `claude` or `codex`. klark recognises it; there is
nothing to register. Detach with **`ctrl+b q`**.

## Tell your agent what you want

You don't need to learn klark's commands. klark installs a skill that teaches them to your agents, so say it in your
own words:

> Use klark to start a Claude agent called fixer in a new worktree. Have it fix the login bug and message you when it is done.

> Ask the api agent if the login change is ready, and tell me what it says.

> Use a klark feed to watch api.log. When an error shows up, find the cause and tell me.

> Add a klark hook that runs npm run dev, and tell me if it stops.

More: [Ask your agent](https://muthuishere.github.io/klark/agents/skill/), [feeds](https://muthuishere.github.io/klark/feeds/overview/), [hooks](https://muthuishere.github.io/klark/automate/hooks/).

## Find the agent that needs you

![The Go to list: five terminals grouped by workspace, each with its agent and state](https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/terminal/goto.png)

| you want | press |
|---|---|
| go to any agent or terminal (then `b`: only the blocked ones) | `ctrl+b g` |
| a second pane, side by side / below | `ctrl+b v` / `ctrl+b -` |
| move between panes | `ctrl+b h` `j` `k` `l` |
| a new tab / workspace | `ctrl+b c` / `ctrl+b shift+n` |
| a new Git worktree | `ctrl+b shift+g` |
| zoom a pane | `ctrl+b z` |
| detach; everything keeps running | `ctrl+b q` |
| every key | `ctrl+b ?` |

Press `ctrl+b`, release it, then press the next key.

## Watch and answer from a browser

```sh
klark hub serve
```

This runs a hub on your machine, with no Docker, and opens your browser signed in. The first time, it downloads the hub
for your platform and checks its sha256.

![The klark hub: agents on the left, a Claude Code chat with clickable file paths on the right](https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/hub/desktop-claude.webp)

```sh
klark hub open          # open it again, signed in
klark hub creds         # your username; copies the password
klark hub stop-server   # stop it; the data stays
```

For your phone, a team or several machines, see the [hub guide](https://muthuishere.github.io/klark/hub/start/).

## Commands worth knowing

| command | does |
|---|---|
| `klark` | open klark, or come back to it |
| `klark -s` | a session for this folder |
| `klark msg ls` | every agent and its state |
| `klark msg send reviewer "check my diff"` | send an agent a message |
| `klark worktree create --branch fix-cart --focus` | a Git worktree with its own workspace |
| `klark preview <file>` | look at a file or a picture in the terminal |
| `klark doctor` | check klark's macOS permissions |

The [command reference](https://muthuishere.github.io/klark/reference/cli/) has the rest.

## Platforms

| system | processor |
|---|---|
| macOS | Apple Silicon, Intel |
| Linux (glibc) | x64, arm64 |
| Windows 11 | x64; also runs on Windows on ARM |

From 0.15.2, the Linux build runs on Ubuntu 22.04, Debian 12 and newer. Alpine (musl) is not supported.

## How this package works

`klark` is a native program, not a Node app. npm adds the one platform package your machine needs
(`@muthuishere/klark-<os>-<cpu>`), with the same file as the [GitHub release](https://github.com/muthuishere/klark/releases).
There is no install script. Installing needs Node 16 or later; on macOS and Linux the first run replaces the small Node
launcher with the native program, so later starts don't go through Node. On Windows each start does.

**Update:** `npm i -g klark@latest`. (`klark update` is for installs made without npm.)

**Uninstall:** `npm rm -g klark`. Your settings stay in `~/.config/klark`.

**Without npm**, on macOS and Linux:

```sh
curl -fsSL https://muthuishere.github.io/klark/install.sh | sh
```

For Windows and manual downloads, see [Install](https://muthuishere.github.io/klark/start/install/).

## If something goes wrong

| you see | do |
|---|---|
| `@muthuishere/klark-… is not installed` | npm skipped optional packages: install again without `--no-optional` or `--omit=optional` |
| `GLIBC_2.39 not found` | an older Linux build: `npm i -g klark@latest` |
| `klark: command not found` | npm's global folder is not on your PATH: `npm prefix -g` shows it; programs are in its `bin` folder (on Windows, the folder itself) |
| an agent does not know klark | restart the agent, so it loads the klark skill |

Still stuck? [Open an issue](https://github.com/muthuishere/klark/issues).

## License

Apache-2.0. klark is a fork of [herdr](https://github.com/herdrdev/herdr).
