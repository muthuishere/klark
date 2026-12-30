# klark

**A terminal workspace for AI coding agents, and a self-hosted web hub to watch
and answer them from any browser or phone.**

Run Claude Code, Codex, Devin and other agents in persistent klark panes. klark
knows which agent is working, blocked or idle, lets agents message each other
across sessions and machines, and links each machine to **klarkhub**, where your
team reads every agent as a clean, Claude-style chat.

![klarkhub chat](docs/screens/chat-claude-1440.png)

Docs: **https://muthuishere.github.io/klark/**

## What you get

- **Persistent panes.** Agents keep running in a background server when you
  detach. `klark` reattaches; `ctrl+b q` detaches.
- **Folder sessions.** `klark -c` creates or attaches a session named after the
  current folder; `klark -s ~/work/api` uses that folder; `klark -s review`
  uses that name.
- **Agent-aware.** Every agent pane shows working, blocked or idle. Agents can be
  named (`klark msg name reviewer`) and read (`klark transcript`).
- **Agents message agents.** `klark msg send reviewer "please review PR 12"` (all options: [docs/messaging.md](docs/messaging.md))
  reaches an agent in any session on this machine, or on any other machine
  connected to the same hub (`machine/session/agent`).
- **Machine services with the workspace.** `[[hooks.start]]` / `[[hooks.stop]]` in
  `config.toml` start services (a dashboard, a tunnel, an MCP server) once per machine
  with the first klark server, restart them by policy (default `always`), and stop
  them after the last server stops. `klark hooks list|start|stop|restart|logs`, the
  menu's **jobs** panel, and `klark feed add … --hook <name>` to tell an agent what a
  service prints. `notify = ["<agent>"]` on a hook tells agents when it stops running,
  a clean exit included ([docs/hooks.md](docs/hooks.md)).
- **klarkhub, the web hub (default port 7470).** One self-hosted server (Docker or Kubernetes, plain
  HTTP, SQLite) for many machines and people:
  - a chat for every agent (Claude, Devin, generic agents, plain shells as
    command blocks), markdown and tables rendered, tool calls folded;
  - search across agents, folders and messages (⌘K);
  - click a file path to open it in a GitHub-style viewer and download it
    (10 MB limit, secrets refused);
  - send images from your phone to an agent; `klark offer` (agents share files) is not available yet in the current hub;
  - sign-in with LDAP / Active Directory or the built-in user directory;
  - machines join by browser approval (`klark hub connect --url …`).
- **Light on load.** Panes stream only while someone is watching. An idle
  machine costs ~1 B/s and no CPU; a 512 MB hub serves 100 machines (measured,
  see docs/experiments).
- **Almost no phoning home.** No telemetry. The only network check is for new klark
  releases on this repo's GitHub releases; `klark update` installs one and keeps your
  running sessions alive (live handoff). Set `[update] version_check = false` to turn the check off.

## Quick start

Prebuilt binary (Linux and macOS, x86_64 and arm64; no Rust or Zig needed):

```bash
curl -fsSL https://raw.githubusercontent.com/muthuishere/klark/master/install.sh | sh
```

Or with npm (installs the same binary through a per-platform package; macOS, Linux and Windows):

```bash
npm i -g @muthuishere/klark          # or try it once: npx @muthuishere/klark
```

Update an npm install with `npm i -g @muthuishere/klark@latest`; `klark update` steps aside for it, as for Homebrew.

Or build from source:

```bash
cargo build --release              # needs Zig 0.16 (for the vendored libghostty-vt)
ln -s "$PWD/target/release/klark" ~/.local/bin/klark
klark -c                           # a session for this folder; start an agent in it
```

Prebuilt Linux and macOS binaries come with each tagged release.

### Updating

```bash
klark update            # check, show, install; running sessions are handed to the new binary live
klark update --check    # only report (exit 0 up to date, 10 update available)
klark update --yes      # no prompts
```

npm installs update with `npm i -g @muthuishere/klark@latest` (`klark update` and the background installer leave them alone, as for Homebrew); there is no live handoff for those.

Live handoff keeps every pane and agent running; reconnect clients with `klark` afterwards. A
server too old to hand off is never stopped for you: `klark update` lists it with the command to
restart it yourself. By default a background check also installs a new release and hands the
sessions off by itself (`[update] auto_install`).

## Run a hub in one command

Install klark (the installer above, or `npm i -g @muthuishere/klark`), then:

```bash
klark hub serve
```

No Docker. It works on macOS, Linux and Windows. The first run downloads the matching `klarkhub` (checked against its sha256), creates an account named after your OS user with a password and a machine token, starts the hub in the background as a klark hook, links this machine, and opens your browser signed in. It prints the address and your username; the password is kept in a file, not printed. The second run prints one line and changes nothing.

From your phone, over HTTPS, as an installed app: [Reach it from anywhere](https://muthuishere.github.io/klark/hub/anywhere/).

```bash
klark hub open          # the browser again, signed in
klark hub creds         # your username; copies the first-run password (--show prints it)
klark hub creds --reset # forgotten password: a new one, saved and copied
klark hub stop-server   # stop the hub; its data is kept
klark hub rm local      # forget the hub: removes its hook, keeps ~/.klark/hubs/local/ and says so
klark hub serve --lan   # reachable from other machines (plain HTTP: put TLS in front)
klark hub serve --no-browser   # do not open a browser
```

A name (`klark hub serve lab`) keeps a second hub in `~/.klark/hubs/lab/`; `--port` picks the port (default 7470). Set `BROWSER` to choose the browser program. Details: [run the hub](site/src/content/docs/hub/run.md). For a server, a container or Kubernetes, use the next section.

## Hub in two steps

The hub is klarkhub: a Go API with the React UI embedded, one container on port 7470 ([hub-go/README.md](hub-go/README.md),
known gaps there; [why](docs/adr/0014-go-react-hub.md)). The old C# Blazor hub is removed.

1. Run klarkhub (see [deploy guide](docs/deploy.md)):

   ```bash
   docker run -d -p 7470:7470 -v klarkhub-data:/data ghcr.io/muthuishere/klarkhub:latest
   # or: kubectl apply -f deploy/k8s/
   ```

   Open `http://<host>:7470` and sign in as `admin` / `adminadmin` (set `HUB_ADMIN_PASSWORD` to change it).

2. On each machine:

   ```bash
   klark hub connect --url http://<host>:7470   # approve this machine in the browser
   klark hub connect                            # later: reconnect to the default hub
   klark hub stop                               # take this machine off the hub
   klark hub ls | use <name> | rm <name> | status
   ```

## Layout

| path | what |
|---|---|
| `src/` | klark itself (Rust) |
| `crates/klark-link` | the machine side of the hub link (HTTP: NDJSON down, POST up) |
| `hub-go/` | klarkhub, the hub: Go API + React UI, one container, SQLite; see [hub-go/README.md](hub-go/README.md) and [ADR 0014](docs/adr/0014-go-react-hub.md) |
| `deploy/k8s/` | example Kubernetes manifest |
| `site/` | the documentation site (`just docs`) |
| `skills/klark` | the skill that teaches agents to use klark |
| `docs/` | design records: [ADRs](docs/README.md), [status](docs/STATUS.md), [experiments](docs/experiments/README.md) |

## Where klark comes from

klark is a fork of **[herdr](https://github.com/herdrdev/herdr)** (Apache-2.0), a
terminal multiplexer for coding agents. klark keeps herdr's core and builds on it.

**From herdr:**
- the terminal multiplexer (server, client, panes, tabs, workspaces, layouts,
  keybindings, copy mode, the libghostty-vt terminal);
- agent detection and the working / blocked / idle states;
- persistent sessions and live handoff across restarts;
- the socket API and its schema, and the agent integrations.

**New in klark:**
- klarkhub, the self-hosted web hub, and the HTTP-only machine link;
- agent-to-agent messaging across sessions and machines (`klark msg`);
- the Claude-style chat view with transformers for Claude, Devin and other agents;
- structured transcripts (Claude Code logs, Devin's session database);
- the file viewer, image upload and `klark offer`;
- LDAP / directory sign-in, browser approval for machines, saved hubs;
- `klark -c` folder sessions and the single `klark` skill.

**Changed from herdr:** hosted announcements and remote catalogs are removed. Self-update
stays, but only from klark's own GitHub releases (`klark update`, see below). The config folder is `~/.config/klark`; klark never reads or moves
`~/.config/herdr`, so herdr and klark run side by side. Environment variables are
`KLARK_*`, for example `KLARK_SOCKET_PATH`. klark has its own version line (0.10.0 and up);
the herdr commit it is based on is recorded in `vendor/upstream.json`.

herdr-expose, the earlier web view for herdr, is a separate product; klarkhub
re-implements its ideas without sharing code (ADR 0008).

## License

Apache-2.0, as herdr.
