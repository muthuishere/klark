<p align="center">
  <img src="https://raw.githubusercontent.com/muthuishere/klark/master/assets/klark-wordmark.svg" alt="klark" width="260">
</p>

# klark

**All your projects and all your coding agents, in one terminal. And on your phone.**

You work on five projects. Each has a terminal for Claude, one for Codex, one for the dev server, one for the logs. Soon
there are twenty windows, and you can't tell which agent finished, which one is stuck, and which one has been waiting for
your "yes" for half an hour.

klark puts them all in one place. You see every agent in every project, they can talk to each other, and they keep
working when you close the terminal.

```sh
npm i -g @muthuishere/klark
```

[Documentation](https://muthuishere.github.io/klark/) · [Quick start](https://muthuishere.github.io/klark/start/quickstart/) · [Source](https://github.com/muthuishere/klark) · [Changelog](https://github.com/muthuishere/klark/blob/master/CHANGELOG.md)

![One agent started a second agent, fixer, in its own Git worktree, and reports the fix it made](https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/terminal/agent-worktree.png)

## What you can do with it

| you want to | with klark |
|---|---|
| stop juggling terminal windows | every project is a workspace in one window, with its agents, shells and servers |
| know who needs you | each agent shows working, blocked, idle or done; the blocked ones come first |
| get a second opinion | agents ask each other, across projects, and come back with a decision |
| work on several things at once | each task gets its own Git worktree and its own agent |
| stop watching logs and messages | klark watches them and wakes an agent, which looks into it and answers |
| leave your desk | read and answer every agent from a browser, or install it as an app on your phone |

It works with the agents you already use: Claude Code, Codex, Devin, Gemini, Copilot, Cursor, OpenCode and others.

## Start with your existing projects

There is nothing to set up or import. Go to a project you already have and open klark there:

```sh
cd ~/code/shop
klark -s              # a session for this project; run it again to come back
```

Start your agent the way you always do, for example `claude` or `codex`. klark recognises it. Open more panes for
your dev server and shells, and press `ctrl+b shift+n` to add the next project beside it.

Leave with **`ctrl+b q`**. Everything keeps running, and `klark -s` brings you back to the same agents.

## Then just say what you want

klark teaches your agents its commands, so you ask in your own words.

### Let agents talk and decide

> Ask the api agent and the reviewer agent how we should store sessions. Discuss it with them, then give me one recommendation and the reasons.

> Ask the web agent if the login change is ready, and tell me what it says.

An agent finds the others, asks, waits for the answers and reports back. It works across projects, and across machines
that share a hub. Every question and answer shows up in the agents' own chats, so you can follow the discussion and step
in at any time.

### Give each task its own worktree

> Use klark to start a Claude agent called fixer in a new worktree. Have it fix the login bug and message you when it is done.

The new agent works on its own branch in its own folder, so nothing touches the code you have open.

### Watch a log, and act on it

> Use a klark feed to watch api.log. When an error shows up, find the cause in the code and tell me.

![A new error in api.log reaches the agent, and the agent answers with the cause](https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/terminal/agent-feed.png)

### Watch messages, and answer them

> Use a klark feed to check the support channel in Teams every minute with our teams script. When someone asks a question, look it up in the code and answer it.

A feed can run any command that prints something: a script or command-line tool for Teams, Slack or mail, `gh` for pull
requests and failed builds, `curl` for a status page. You bring the tool and its sign-in; klark passes only what is new
to the agent, and the agent answers with the same tool. Ask it to show you the answer first if you want to approve it.

### Keep things running

> Add a klark hook that runs npm run dev, and tell me if it stops.

More to copy: [feeds](https://muthuishere.github.io/klark/feeds/scenarios/), [messages](https://muthuishere.github.io/klark/agents/messaging/), [worktrees](https://muthuishere.github.io/klark/start/worktrees/), [hooks](https://muthuishere.github.io/klark/automate/hooks/).

## See everything in your browser

```sh
klark hub serve
```

One command, no Docker. It starts a hub on your machine and opens it, signed in. Every agent becomes a chat: read it,
reply, send it a picture, open the files it mentions, search across all of them.

![The klark hub: agents on the left, a Claude Code chat with clickable file paths on the right](https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/hub/desktop-claude.webp)

```sh
klark hub open          # open it again, signed in
klark hub creds         # your username; copies the password
klark hub stop-server   # stop it; the data stays
```

## Reach it from anywhere, as an app on your phone

<img src="https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/hub/phone-claude.webp" alt="An agent's chat in the klark hub on a phone" width="280">

The hub listens only on your own machine until you decide otherwise. To reach it from outside, put it behind HTTPS. With
a free [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/) and a domain
on Cloudflare, no port on your machine is opened:

1. **Set a strong password** on the hub's Account settings page. Whoever signs in can type to your agents, so treat it
   like a login to your computer.
2. **Create the tunnel**, once (use your own domain):

   ```sh
   cloudflared tunnel login
   cloudflared tunnel create klark
   cloudflared tunnel route dns klark klark.example.com
   ```

3. **Let klark keep it running.** Add this to `~/.config/klark/config.toml`, then run `klark hooks start tunnel`:

   ```toml
   [[hooks.start]]
   name = "tunnel"
   run  = "cloudflared tunnel run --url http://127.0.0.1:7470 klark"
   ```

4. **Install it on your phone.** Open `https://klark.example.com`, sign in, and choose **Add to Home Screen** (iPhone)
   or **Install app** (Android). It then opens full screen, like any other app.

More on this, and how to stop it: [Reach it from anywhere](https://muthuishere.github.io/klark/hub/anywhere/).

Use a named tunnel as above, not a temporary `trycloudflare.com` one: those don't carry the hub's live updates.

For a team, run one hub on a server, with sign-in through LDAP, Active Directory or OpenID Connect, and connect every
machine to it: [hub guide](https://muthuishere.github.io/klark/hub/start/).

## Find your way around

![The Go to list: five terminals grouped by project, each with its agent and state](https://raw.githubusercontent.com/muthuishere/klark/master/site/src/assets/terminal/goto.png)

| you want | press |
|---|---|
| go to any agent or terminal (then `b`: only the blocked ones) | `ctrl+b g` |
| a second pane, side by side / below | `ctrl+b v` / `ctrl+b -` |
| move between panes | `ctrl+b h` `j` `k` `l` |
| a new tab / a new workspace for a project | `ctrl+b c` / `ctrl+b shift+n` |
| a new Git worktree | `ctrl+b shift+g` |
| zoom a pane | `ctrl+b z` |
| leave; everything keeps running | `ctrl+b q` |
| every key | `ctrl+b ?` |

Press `ctrl+b`, release it, then press the next key.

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

**Update:** `npm i -g @muthuishere/klark@latest`. (`klark update` is for installs made without npm.)

**Uninstall:** `npm rm -g @muthuishere/klark`. Your settings stay in `~/.config/klark`.

**Without npm**, on macOS and Linux:

```sh
curl -fsSL https://muthuishere.github.io/klark/install.sh | sh
```

For Windows and manual downloads, see [Install](https://muthuishere.github.io/klark/start/install/).

## Private by default

No telemetry. klark goes online by itself only to look for a new release. Agents, chats and files stay on your machine and
the hub you run.

## If something goes wrong

| you see | do |
|---|---|
| `@muthuishere/klark-… is not installed` | npm skipped optional packages: install again without `--no-optional` or `--omit=optional` |
| `GLIBC_2.39 not found` | an older Linux build: `npm i -g @muthuishere/klark@latest` |
| `klark: command not found` | npm's global folder is not on your PATH: `npm prefix -g` shows it; programs are in its `bin` folder (on Windows, the folder itself) |
| an agent does not know klark | restart the agent, so it loads the klark skill |

Still stuck? [Open an issue](https://github.com/muthuishere/klark/issues).

## License

Apache-2.0
