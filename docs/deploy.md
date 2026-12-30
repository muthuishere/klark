# Deploying the hub (`klarkhub`)

The hub is one container, image `klarkhub`, serving plain HTTP on port 7470
with all state in `/data` (`hub.db`, `session.key`, backups). Run exactly
one replica: SQLite is a local file.

## Local hub in one command

For this machine (macOS, Linux or Windows, no Docker), with klark installed:

```sh
klark hub serve
```

The first run downloads the `klarkhub` for klark's version into `~/.klark/hubs/bin/` (sha256 checked), makes an account named after your OS user (or `KLARKHUB_ADMIN_USER` / `KLARKHUB_ADMIN_PASSWORD`, from the environment or sec) with a random password, and a machine token, runs the hub as a klark start hook (a marked block in `config.toml`, restart on failure), links this machine and opens the browser signed in. A later run prints one line.

```sh
klark hub open                  # browser, signed in
klark hub creds                 # copy the first-run password (--show prints it, --reset makes a new one)
klark hub stop-server           # stop the hub, keep its data
klark hub rm local              # remove its hook and saved entry; the folder ~/.klark/hubs/local/ stays
klark hub serve --lan           # bind every interface (plain HTTP)
klark hub serve --no-browser
```

`BROWSER` picks the browser program. `klark hub serve <name>` makes another hub in `~/.klark/hubs/<name>/`. For a server or more than one machine's worth of users, use Docker or Kubernetes below.

## Docker

```sh
docker build -t klarkhub hub-go
docker run -d --name klarkhub -p 7470:7470 -v klarkhub-data:/data klarkhub
```

With nothing configured only the built-in account (`admin` / `adminadmin`, or
`KLARKHUB_ADMIN_USER` / `KLARKHUB_ADMIN_PASSWORD`) and `HUB_USERS` sign in. Add
`-e HUB_LDAP_HOST=ldap.corp.example.com` (and the other `HUB_LDAP_*` settings,
see `hub-go/API.md`) to use LDAP, or switch later in the UI at `/admin/directory`.

## Kubernetes

```sh
kubectl create secret generic klarkhub \
  --from-literal=admin-password="$(openssl rand -base64 18)" \
  --from-literal=session-key="$(openssl rand -base64 48)"   # optional (HUB_SESSION_KEY)
kubectl apply -f deploy/k8s/
```

The manifest passes them as `KLARKHUB_ADMIN_PASSWORD` and `HUB_SESSION_KEY`.

`deploy/k8s/` is a plain example: a Deployment (1 replica, `Recreate`), a
NodePort Service (plain http on every node at `:30080`), a PVC for `/data`, and
probes on `/healthz`. Open `http://<node-ip>:30080`. Set `HUB_PUBLIC_URL`
to that address so the links `klark hub connect` prints point there.

No Ingress or TLS is needed, and nothing uses WebSockets (ADR 0013): machines
and browsers speak ordinary HTTP requests, so any proxy, NodePort or corporate
firewall that passes HTTP passes the hub. Behind a proxy, two settings help:
do not buffer responses (the hub already sends `X-Accel-Buffering: no` on the
machine event stream, which nginx honours) and allow a response to stay open
for at least 60 s (`/agent/events` is held open with a line every 15 s; the
browser's live views are Server-Sent Events). Behind a proxy the hub takes its
public address from `X-Forwarded-*` unless `HUB_PUBLIC_URL` is set.

## First sign-in

1. Sign in with `KLARKHUB_ADMIN_USER` / `KLARKHUB_ADMIN_PASSWORD` (else `admin` / `adminadmin`).
2. Without `KLARKHUB_ADMIN_PASSWORD`, change the password at `/settings/account`; with it,
   the variable wins on every start.
3. Pick the sign-in directory at `/admin/directory`:
   save LDAP settings, use Test connection, then switch the mode. Or manage the
   mock directory's users at `/admin/users`.
4. Connect a machine: on it, run `klark hub connect --url http://<node-ip>:30080`.
   It prints a code and a link; open the link signed in, check the code, and
   Approve. The machine receives its token by itself; nothing is copied by hand.
   Admins list and revoke machines at `/admin/machines`.
