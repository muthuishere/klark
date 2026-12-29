---
title: Run the hub
description: klarkhub is one container on one port with its state on a volume. Docker, compose, sizing.
---

The hub (klarkhub) is a Go server with a React UI embedded, in `hub-go/`. People sign in to it and
watch and answer the agents on every linked machine. It is a separate server:
deploy it once, then link any number of machines to it.

- One container, one port: plain HTTP on **7470**.
- All state in `/data`: `hub.db` (SQLite), `session.key`, and by default the backups in `/data/backup`.
- Run **exactly one replica**. SQLite is a local file.
- Machines dial out to the hub. Nothing listens on the machines.

## One line: klark hub serve

On macOS, Linux or Windows with klark, no Docker is needed:

```sh
klark hub serve
```

```text
  klark hub  · local · x.y.z ·  installing

  ✓ Hub binary     klarkhub x.y.z downloaded, checksum ok
  ✓ Credentials    account sam and this machine's token created
  ✓ Supervised     klark hook klarkhub-local, restarts on failure
  ✓ Started        healthy in 1 s
  ✓ Account        sign-in verified
  ✓ This machine   linked, no approval needed

  Open      http://127.0.0.1:7470
  Sign in   sam
  Password  saved · klark hub creds local

  opening your browser, signed in as sam
```

- **Light by design.** klark does not carry the hub. The first run downloads the `klarkhub` for
  klark's own version (about 6 MB, checked against its sha256) into `~/.klark/hubs/bin/`; the
  current and the previous version are kept.
- **Runs in the background.** The hub is a klark start hook (a marked block in `config.toml`,
  restart on failure) that runs `klark hub _run <name>`, so it survives closing the terminal and
  starts again with klark's hooks, the same on every platform. See
  [hooks](https://github.com/muthuishere/klark/blob/master/docs/hooks.md). If the hooks supervisor
  was not running, `serve` starts it, and it starts every hook in `config.toml`.
- **Your account.** The account is your OS username (reduced to letters, digits and `. _ @ -`;
  `admin` if nothing is left) with a random password. Neither `serve` nor `creds` puts the password on
  screen by itself:
  - `klark hub creds [name]` prints the username and the file's path and copies the password to the clipboard;
  - `klark hub creds [name] --show` prints it, only when stdout is a terminal.

  It is kept in `~/.klark/hubs/local/credentials.json` (0600 on macOS and Linux; on Windows it is in your
  user profile). That is the first-run password: after you change it on the hub's **Account settings** page,
  the file does not know the new one.
  Forgotten it? On the hub's own machine, `klark hub creds [name] --reset` asks, sets a new random password,
  ends your other sessions, saves it to the file and copies it (`--yes` skips the question, and is needed
  without a terminal). The hub can keep running. It works only for a hub that `serve` installed. This machine's token goes straight into `hubs.json`, so the machine
  is linked with no approval step. A hub made by an earlier klark keeps its `admin` account.
- **Your own username or password.** On the first run of a new hub each of `KLARKHUB_ADMIN_USER` and
  `KLARKHUB_ADMIN_PASSWORD` is taken, in this order, from the environment, then from
  [sec](https://github.com/muthuishere/sec) if it is on `PATH` and holds that name, then from the default above.
  With sec, klark never holds the password: `sec run` hands it to the step that creates the account.

  ```sh
  KLARKHUB_ADMIN_USER=sam klark hub serve          # your choice of username
  sec ls                                           # if it lists KLARKHUB_ADMIN_PASSWORD, serve uses it
  ```

  A password from the environment or sec is not written to any file, and `klark hub creds` says where it
  lives. It must be 8 to 72 characters. If sec is installed but locked or fails, `serve` stops and says so.
  The two variables only create the account: a later `serve` ignores them, says so, and keeps what you set on
  the settings page.
- **Signed in for you.** `serve` (on a terminal) and `klark hub open [name]` write a one-time code
  to `data/login-once` (0600, valid 60 s) and open `/login/once?code=…`. The hub checks the code
  against that file in constant time, signs the browser in as your account, deletes the file and redirects
  to `/`. A second use, a wrong code or an expired one gets a 403. Only someone who can write the
  hub's data folder can use it, also with `--lan`.
- **Later runs.** `klark hub serve` prints one line and changes nothing. After `klark update` it
  upgrades the hub: `hub.db` is copied to `data/backup/pre-upgrade-<old>.db`, the new hub starts, and
  if it is not healthy the old binary and database come back.
- **Options.** `--port 7470` (the next free port is used when it is taken), `--lan` (bind every
  interface; plain HTTP, put TLS in front), `--no-browser`, `--json` (the steps as data, never the
  password), and a name: `klark hub serve lab` keeps its files in `~/.klark/hubs/lab/`.
  `klark hub stop-server [name]` stops the hub and keeps its data; `klark hub stop` still ends this
  machine's connection. `klark hub rm <name>` forgets the hub: it stops the hub, removes its hook block from `config.toml` and its saved entry, and keeps the folder (`~/.klark/hubs/<name>/`: data, credentials, backups), printing where it is. Delete that folder yourself to remove the data.
  An interrupted run is finished by running the command again. Colour is used
  only on a terminal and `NO_COLOR` turns it off.
- **Browser.** Set `BROWSER` to a program (a full path is fine, spaces included) to choose the
  browser: it is run with the URL as its only argument.
- **Offline or testing:** `KLARK_HUB_BINARY=/path/to/klarkhub klark hub serve` uses that binary
  instead of downloading.

For a server, a container, or more than one replica, use one of the options below.

## Start the hub

Pick one. All three end at the same place: a hub on port 7470 that you open in a browser.

### Docker, the published image

CI publishes a multi-arch image (linux/amd64 and linux/arm64) to GitHub's registry:
`ghcr.io/muthuishere/klarkhub:latest` for each tagged release, `:edge` for builds of other pushes.

```sh
docker run -d --name klarkhub -p 7470:7470 -v klarkhub-data:/data \
  -e KLARKHUB_ADMIN_USER=sam -e KLARKHUB_ADMIN_PASSWORD='a long password' \
  ghcr.io/muthuishere/klarkhub:latest
curl http://localhost:7470/healthz        # "ok"
```

To keep the password out of your shell history, let sec pass it through:

```sh
sec run KLARKHUB_ADMIN_PASSWORD -- docker run -d --name klarkhub -p 7470:7470 -v klarkhub-data:/data \
  -e KLARKHUB_ADMIN_PASSWORD ghcr.io/muthuishere/klarkhub:latest
```

:::caution
`KLARKHUB_ADMIN_USER` and `KLARKHUB_ADMIN_PASSWORD` need a klarkhub newer than 0.14.0. An older image ignores them
and starts with `admin` / `adminadmin`: set `HUB_ADMIN_PASSWORD` there.
:::

Or build it yourself from `hub-go/Dockerfile`:

```sh
docker build -t klarkhub hub-go
docker run -d --name klarkhub -p 7470:7470 -v klarkhub-data:/data klarkhub
```

The image is distroless and runs as non-root, sets `HUB_ADDR=:7470` and `HUB_DATA_DIR=/data`,
declares `VOLUME /data`, and exposes 7470. Keep `/data` on a volume.

Open `http://localhost:7470` and [sign in](/hub/sign-in/). With nothing set the account is `admin` /
`adminadmin`: set `KLARKHUB_ADMIN_PASSWORD`, or change it on the Account settings page.

### Docker Compose

`hub-go/docker-compose.yml` builds the image and keeps `/data` in a named volume. It sets
`KLARKHUB_ADMIN_PASSWORD` (change it, or pass your own with `sec run KLARKHUB_ADMIN_PASSWORD -- docker compose up -d`)
and lists the other settings as comments.

```sh
cd hub-go
docker compose up -d --build
HUB_BACKUP=s3 HUB_BACKUP_PATH=klarkhub docker compose --profile s3 up -d   # with a local S3 (SeaweedFS) for backups
```

### From source

```sh
cd hub-go/ui && npm ci && npm run build     # the binary embeds the built UI
cd .. && make build && ./bin/klarkhub
```

The hub listens on `:7470`. Needs Go and Node. Data goes to `./data` unless `HUB_DATA_DIR` is set.
With nothing configured only the built-in account and `HUB_USERS` sign in.

### Use your LDAP or Active Directory

```sh
docker run -d --name klarkhub -p 7470:7470 -v klarkhub-data:/data \
  -e HUB_LDAP_HOST=ldap.corp.example.com \
  -e HUB_LDAP_USER_DN_TEMPLATE='{0}@corp.example.com' \
  ghcr.io/muthuishere/klarkhub:latest
```

All the LDAP settings are on [LDAP and Active Directory](/hub/ldap/), or switch the
directory later in the UI at `/admin/directory`.

### Environment variables

The full list is in [Hub configuration](/reference/hub-config/). The ones you reach for first:

| variable | meaning |
|---|---|
| `HUB_ADDR` | the address to listen on (`:7470`) |
| `HUB_DATA_DIR` | where state lives (`/data` in the image) |
| `KLARKHUB_ADMIN_USER` | the built-in account's username when it is first created (default `admin`) |
| `KLARKHUB_ADMIN_PASSWORD` | its password; wins on every start (default `adminadmin`; set it). `HUB_ADMIN_PASSWORD` is the older name |
| `HUB_AUTH_MODE`, `HUB_LDAP_*` | sign-in; see [LDAP](/hub/ldap/) |
| `HUB_PUBLIC_URL` | the address people open, used in the links `klark hub connect` prints |
| `HUB_BASE_PATH` | mount prefix behind a reverse proxy, e.g. `/klark` |
| `HUB_BACKUP`, `HUB_BACKUP_PATH` | where SQLite backups go (a folder or S3) |

## Plain HTTP

The hub speaks plain HTTP. Passwords, tokens and pane output cross the network
unencrypted. Run it on a trusted LAN or VPN. For anything public, put a TLS
proxy in front and use `https://` URLs; klark machines support both. See
[Security model](/reference/security/).

No WebSockets are used, by machines or browsers. Any proxy, ingress, NodePort or
corporate firewall that passes HTTP passes the hub. Two proxy settings matter:
do not buffer responses, and allow a response to stay open for at least 60 s.
Details in the [FAQ](/help/faq/#a-proxy-in-front-of-the-hub).

## Sizing

Measured on the old Blazor hub image in experiment E-06, with the 100 and 500 machine
rows extrapolated from per-unit costs. The Go hub has not been load tested yet.

| machines | viewers | memory limit | vCPU | sockets / fds | machine → hub traffic |
|---|---|---|---|---|---|
| 10 | 10 | 512m (measured: 224 MiB peak with 101 machines) | 0.25 | ~30 / ~80 | ~50 KB/s while one busy pane is watched |
| 50 | 25 | 512m | 0.5 | ~100 / ~300 | ~50–100 KB/s |
| 100 | 50 | 1g | 1 | ~170 / ~500 | ~100–150 KB/s |
| 500 | 100 | 2g | 2 | ~650 / ~2,300 | ~0.5–1 MB/s |

- `--memory 512m --cpus 1` is enough up to about 50 machines and 25 viewers.
- Above about 200 machines, set `--ulimit nofile=65536:65536`.
- An idle machine costs almost nothing: one held HTTP request and a 22-byte
  ping line every 15 s (E-11).

More numbers: [Performance](/reference/performance/).

## Next

- [Kubernetes](/hub/kubernetes/)
- [First sign-in](/hub/sign-in/)
- [Connect a machine](/hub/machines/)
- [What the hub chat gives you](/app/chat/)