# Spec: `klark hub serve`, a hub in one line, movable later

Status: draft for the owner to review. Nothing here is built. Written 2026-12-22.
Related: npm distribution of klark (branch feat/npm-dist).

## Decisions, 2026-12-22 (owner), with measurements

The owner chose: **native first, no Docker needed**, so `npm i -g klark && klark hub serve` just works.
**klark stays light**, so the hub is not bundled in klark or in its npm package: `klark hub serve`
downloads it the first time it's needed. **Local hub credentials:** show them on the first run and
keep them in SQLite. Docker Compose becomes an option for servers (`--docker`), not the default.

Measured on this Mac (klarkhub built with `CGO_ENABLED=0 -ldflags "-s -w"`, UI embedded):

| | size | download (gzip -9) |
|---|---|---|
| klark itself (darwin-arm64) | 31 MB | 12 MB |
| klarkhub darwin-arm64 / darwin-x64 | 14.2 / 15.0 MB | 5.8 / 6.2 MB |
| klarkhub linux-arm64 / linux-x64 | 14.0 / 14.8 MB | 5.6 / 6.2 MB |
| klarkhub Docker image (0.12.3) | 26 MB, plus Docker itself | |

klarkhub at runtime, measured idle: ready in 0.7 s, 23 MB RSS, 0% CPU, 232 KB of data on first start.

Bundling it would make every klark install about 45% bigger (31 → 45 MB) for a feature most
installs never use. Downloading it on first use costs about 6 MB, once per version.

How it works:
- Releases attach `klarkhub-<os>-<arch>.gz` and `.sha256` (four platforms).
- `klark hub serve` downloads the hub matching klark's own version into
  `~/.klark/hubs/bin/klarkhub-<version>`, checks it, and runs it as a supervised klark start
  hook (restart on-failure), the way dmcp terminal runs. It keeps only the current version and the one before it.
- **Credentials on a local hub:**
  - On the first run, `serve` generates the admin password and passes it to the hub once
    (`HUB_ADMIN_PASSWORD` on that first start only). The hub saves it, bcrypt-hashed, in its own
    SQLite (`hub.db`); `auth.Seed` already keeps an existing admin when the variable isn't set.
    Later starts don't pass it, so a password changed in `/admin/users` stays changed.
  - `serve` shows `admin` and the password on the first run. It keeps a copy for the local hub
    only (0600, in the hub folder), so later runs and `klark hub creds` can show it again.
  - Inside an agent pane, it shows "password: run `klark hub creds` in your own terminal"
    instead of the value.
  - Never `adminadmin`.

## Goal

1. One command takes a machine from nothing to a running klark hub, with real
   credentials and this machine already linked:

   ```sh
   klark hub serve
   ```

2. Later, the same hub moves to a server without re-approving any machine,
   re-creating any user, or losing history:

   ```sh
   klark hub export local -o hub.tar.gz      # on the laptop
   # copy hub.tar.gz to the server, then:
   tar xzf hub.tar.gz && cd klarkhub-local && docker compose up -d
   klark hub move local --url https://hub.example.com   # on each machine (phase 3 does this by itself)
   ```

## What exists today (checked 2026-12-22)

- The hub (`hub-go`, binary `klarkhub`) ships only as the image
  `ghcr.io/muthuishere/klarkhub:<version>`. It is one container, port 7470, all state
  in `/data`: `hub.db` (SQLite), `session.key`, `backup/`.
- It builds with `CGO_ENABLED=0` and uses `modernc.org/sqlite` (pure Go), so a static
  `klarkhub` binary for macOS and Linux is a plain cross-compile. Releases don't ship one yet.
- Starting one today means a hand-written `docker run`. If `HUB_ADMIN_PASSWORD` isn't set,
  the admin password is `adminadmin`.
- Machines join by device code in the browser, or skip that with a token the hub already
  knows: `HUB_MACHINES=name=<sha256 of token>` (`klarkhub hash-token`) and
  `klark hub connect --url … --token-stdin`.
- Backups: `HUB_BACKUP=folder|s3`. On start, `backup.Start` restores `hub.db` from the
  newest snapshot when the local one is missing or older (`hub-go/internal/backup/backup.go:103`).
  A claim marker stops two hubs from owning the same backup location.
  Snapshots run every `HUB_SQLITE_BACKUP_EVERY` (6 h by default). `klarkhub` has no
  "snapshot now" command.
- On this Mac: a hand-started container `klarkhub` (image 0.12.3, klark is 0.13.4) on
  127.0.0.1:7472 is saved in hubs.json as `klark-deemwar`. hubs.json also lists `local` (7470) and `127.0.0.1` (7481).

## Phase 1: `klark hub serve` (Docker Compose)

### The experience

One command, every time. The first run installs the hub. Later runs reuse it. Nothing to
read first and no file to edit.

First run:

```text
$ klark hub serve
klark hub: no hub "local" yet, installing (0.13.4)
  ✓ Docker found (OrbStack 29.8)
  ✓ compose file downloaded   klarkhub-compose.yml, checksum ok
  ✓ credentials created       admin password, session key, this machine's token
  ✓ hub started               http://127.0.0.1:7470   (healthy in 3 s)
  ✓ this Mac linked           no approval needed
Opening http://127.0.0.1:7470 …   sign in as admin; password: klark hub creds
```

Every later run:

```text
$ klark hub serve
klark hub: "local" already running at http://127.0.0.1:7470 (0.13.4), this Mac linked
```

After `klark update` installs a newer klark:

```text
$ klark hub serve
klark hub: "local" is 0.13.4, klark is 0.13.5: backing up hub.db, upgrading … ✓ running 0.13.5
```

Rules for the experience:
- **Each step prints one line**, with a tick or a cross. A cross gives the exact fix in one line,
  for example "Docker isn't running: open OrbStack, then run klark hub serve again". It never
  prints a stack trace or a raw docker error. That goes to `~/.klark/hubs/<name>/serve.log`,
  and the cross line names the file.
- **Fully idempotent.** Run it as often as you like: it starts, reuses, or upgrades, and never
  makes new credentials or loses data.
- **Interrupted part-way** (Ctrl-C, no network): the next run carries on from the step that
  failed. Nothing is left half-written. Files are written to a temporary name, then renamed.
- **The hub keeps running in the background** (`restart: unless-stopped`), so it survives
  closing the terminal, and it starts again after Docker restarts.
- **The browser opens signed in where possible:** `serve` asks the hub for a one-time admin
  sign-in link (60 s, single use; a new hub endpoint, admin only, called with this machine's
  token). The person never has to copy the password. `klark hub creds` is only the fallback.
- `--json` gives the same steps as data, for agents and scripts.

### Commands

```
klark hub serve   [<name>] [--port 7470] [--lan] [--public-url URL] [--version X.Y.Z] [--no-browser] [--json]
klark hub install [<name>] …        the same first steps without starting the hub (for scripts and servers)
klark hub stop    <name>            today this ends the connection; it becomes "stop the hub" for a hub that serve installed
klark hub uninstall <name> [--purge --yes]
klark hub creds   <name>            the admin password, on a terminal only
klark hub status  <name>            the container, the version, the data size, the link
klark hub open    <name>            opens the browser signed in
```

`<name>` defaults to `local`. Everything for a hub lives in one folder, so moving it means
copying that folder:

```
~/.klark/hubs/<name>/            0700
  compose.yml                    downloaded from the release, pinned to this klark's version
  .env                           0600: HUB_ADMIN_PASSWORD, HUB_SESSION_KEY, HUB_MACHINES, HUB_PUBLIC_URL, HUB_PORT, HUB_BIND
  data/                          bind-mounted to /data (hub.db, session.key, backup/)
  serve.log                      what each run did, with no secrets
```

### Where the compose file comes from

- Each release attaches `klarkhub-compose.yml` and its `.sha256`, built from
  `hub-go/docker-compose.yml`. It uses the published image `ghcr.io/muthuishere/klarkhub:<version>`
  instead of `build:`, and reads every value from `.env`: port, bind address, public URL and
  credentials.
- `serve` downloads it for its own version and checks the sha256.
- **It also works offline:** klark carries a copy of the same file inside its binary
  (`include_str!`). If the download fails, `serve` uses that copy and prints
  "using the built-in compose file".
- The compose file is the same one a person runs by hand on a server (`docker compose up -d`).
  There is one file and no second format.

### Steps of the first run

1. Check Docker: `docker compose version`, and that the daemon answers. If not, say how to fix it
   (install or open OrbStack or Docker Desktop, or phase 2's `--native`).
2. Get the compose file (above).
3. **Credentials, created once:** the admin password (24 random characters), the session key
   (48 random bytes, base64), and a machine token for this machine (32 random bytes, hex). Write
   the password, the key and `HUB_MACHINES=<this machine>=<sha256(token)>` to `.env`. The token
   itself goes only into hubs.json, the same way `klark hub connect --token-stdin` stores it.
   Never use `adminadmin`.
4. **Port:** if 7470 is taken, use the next free one and say so. Never stop or reuse a container
   that `serve` didn't create.
5. `docker compose -p klarkhub-<name> up -d`, then wait for `/healthz` (60 s). If it fails,
   show the last 20 lines of the container log in `serve.log` and point to them.
6. Listen on `127.0.0.1` by default. `--lan` binds `0.0.0.0` and prints the plain-HTTP warning
   from the docs.
7. Link this machine: save the hub in hubs.json under `<name>`, start the connection (the same
   code as `klark hub connect`), and make it the default hub if there is none.
8. Open the browser signed in (above).

**Credentials are never printed by default.** `klark hub creds <name>` prints the password only
on a terminal (TTY). Piped, with `--json`, or inside an agent pane, it prints the file path
instead. The value never goes into logs, `--json`, `serve.log` or hubs.json.
Reason: agents run klark commands, and a secret must not land in an agent's context.

**Upgrade:** when the running image is older than this klark, copy `data/hub.db` to
`data/backup/pre-upgrade-<old version>.db`, download the new compose file, pull, recreate, and
wait for `/healthz`. If the new version fails, go back to the old image, report the failure,
and keep the hub running. `klark update` prints one note when a hub that `serve` installed
is older than klark.

## Phase 2: `--native` (no Docker)

- Releases also ship `klarkhub-<os>-<arch>` for the same four platforms, with `.sha256`.
  The npm platform packages can carry it too (from phase 1 of the npm work).
- `klark hub serve --native` downloads the matching `klarkhub` (same version), checks its
  sha256, and runs it as a supervised klark start hook (`[[hooks.start]]`, restart on-failure),
  the same way dmcp terminal runs. It uses the same folder layout and the same `.env`, with
  `HUB_DATA_DIR=~/.klark/hubs/<name>/data`.
- It lasts for days with no Docker, and klark already shows a restarting hub in the tab bar.

## Phase 3: moving a hub

What has to move, and what breaks if it doesn't:

| file | without it |
|---|---|
| `hub.db` | every machine must be approved again; users, history and settings are gone |
| `session.key` (or `HUB_SESSION_KEY`) | everyone signed in to the browser has to sign in again |
| `.env` | the admin password and the `HUB_MACHINES` tokens change |

Commands:
- `klark hub export <name> [-o file] [--stop]` writes one `tar.gz` (mode 0600, holds secrets)
  with `compose.yml`, `.env`, and `data/` holding a *consistent* `hub.db`. Two ways to get it:
  - stop the hub first (`--stop`; recommended for a move), or
  - add `klarkhub snapshot <out>` (SQLite `VACUUM INTO`) to take a copy while it runs.

  The bundle works with no klark on the server: `docker compose up -d` in the unpacked folder.
  Set `HUB_PUBLIC_URL` and the bind address there.
- **Option with no copying:** when the hub backs up to S3 (`HUB_BACKUP=s3`), a new hub with the
  same S3 settings, `.env` and session key restores the newest snapshot on start. That already works today.
  The catch: you lose anything newer than the last snapshot, so take one when the old hub stops.
  That needs `klarkhub snapshot` and a snapshot on shutdown.
- `klark hub move <name> --url <new>` (on each machine): keep the saved token, change the URL,
  reconnect, and confirm the new hub accepts the token before saving. A wrong URL changes nothing.
- **Automatic move (last):** the old hub's admin sets "moved to <url>". The old hub then answers
  every machine's pull with that URL. Each machine checks that the new URL accepts its same token,
  then switches and updates hubs.json. A machine never follows a URL that rejects its token.
  The old hub keeps that redirect until it is shut down.
- **Two hubs must never run live with the same tokens:** machines would split between them.
  `export --stop` and the backup claim marker guard this. The docs say it plainly.

## Out of scope

- TLS. Put Caddy, Cloudflare Tunnel or an ingress in front; the docs already say so.
  `--tunnel` may come later.
- Kubernetes (`deploy/k8s` stays the example) and more than one replica (SQLite).
- Windows.

## Questions for the owner

1. **Order:** Docker Compose first (the image exists), `--native` second? Or native first, so
   `npm i -g klark && klark hub serve` needs no Docker?
2. **Bind address:** 127.0.0.1 by default and `--lan` to open it up, or the LAN by default?
3. **Credentials:** store them in `.env` (0600, inside the hub folder, so they move with it)?
   Or also put them in `sec` when it is installed?
4. **The current 0.12.3 container on 7472** (`klark-deemwar`): should `klark hub serve` adopt it
   (`--adopt klarkhub`: copy its volume into the folder layout, keep its tokens)? Or leave it alone?
5. **The klark freeze until 20 Jan** (bug fixes only): this is new work, so it needs your exception,
   as the npm work did.

## Rough size

| phase | what | estimate |
|---|---|---|
| 1 | `hub serve/install/stop/uninstall/creds/status/open`, the compose release asset, credentials, this machine linked, the one-time sign-in link, tests | ~1–1.5 days |
| 2 | `klarkhub` release binaries, `--native` hook | ~1 day |
| 3a | `export`, `klarkhub snapshot`, `move` | ~1 day |
| 3b | the hub's automatic "moved to" redirect | ~1 day (hub and klark) |

## How each phase is checked

1. On a clean temporary HOME: `klark hub serve`, then each step prints one line, `/healthz` answers, signing in as admin works
   with the generated password, this machine shows on `/admin/machines` with no approval step,
   a second run changes nothing and prints one line, a run with Docker stopped prints one cross with its fix, and an interrupted first run is finished by the next run. `klark hub creds` prints nothing secret when piped.
2. The same with `--native` and no Docker on PATH. Kill the process: the hook restarts it.
3. Export from hub A, start hub B from the bundle on another port, and run `klark hub move`.
   The machine reconnects with no approval, the admin's browser session stays signed in,
   and the history is there.
