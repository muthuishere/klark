---
title: Connect machines
description: klark hub connect links a machine with a browser approval. Saved hubs, reconnect, revoke.
---

A machine joins a hub with a device code. Nobody copies a token by hand.

## Connect

On the machine:

```sh
klark hub connect --url http://hub.lan:7470
```

It prints a code such as `ABCD-EFGH` and a link, and opens your browser
(`--no-browser` to skip that). Open the link while signed in to the hub, check
the code matches, and press **Approve**. The machine receives its token and saves it.

Then the connection **runs in the background**, detached from your terminal. Closing the
tab does not drop the machine off the hub. It logs to `~/.config/klark/hub-<name>.log`.
Add `--foreground` to keep it in the terminal instead (`ctrl+c` ends it).

- **The default hub stays as it was.** The first hub you save is the default; `klark msg` and
  `klark offer` use it. `klark hub use <name>` changes it. Connecting another hub never changes it.
- **A machine can be linked to several hubs at once.** Each hub has its own background connection
  (`hub-<name>.pid` and `.log`), so connecting hub B leaves hub A connected, for example a team
  hub plus the one `klark hub serve` runs on this machine. Each hub lists the machine and its panes on its own.
- Codes expire after 10 minutes. Any signed-in user may approve. They are recorded
  as the machine's owner, and only they or an admin can re-key a machine of that name.

```sh
klark hub stop lab    # end the connection to "lab" only (alias: disconnect)
klark hub stop        # with no name, end every connection
klark hub ls          # saved hubs, each with linked / not linked; tokens are never printed
klark hub status      # every hub: URL, reachable?, machine name, is its link running?
```

To check it worked, open the hub: the machine's agents appear in the sidebar.

## Saved hubs

Hubs are saved in `~/.config/klark/hubs.json` (mode 0600). The name defaults to
the URL's host; `--as <name>` picks another.

```sh
klark hub connect                     # reconnect to the default hub with the saved token
klark hub connect lab                 # a saved hub by name
klark hub connect lab --agents reviewer,builder   # expose only some agents
klark hub ls                          # saved hubs
klark hub use lab                     # make "lab" the default
klark hub status [lab]
klark hub rm lab
```

If the hub answers 401 or 403 for a saved token, `connect` runs the browser
approval again.

`klark msg` and `klark offer` use the default hub when `KLARK_HUB_URL` and
`KLARK_HUB_TOKEN` are not set.

## Scripts and CI

Skip the browser with a machine token:

```sh
klark hub connect --url http://hub.lan:7470 --token-stdin < token.txt
KLARK_HUB_TOKEN=… klark hub connect --url http://hub.lan:7470
```

## HTTPS and private CAs

`https://` hubs work (rustls with the standard web roots). For a private or
self-signed CA:

```sh
KLARK_HUB_CA_FILE=/path/ca.pem klark hub connect --url https://klark.corp.example.com
```

## List and revoke

Admins see every machine at **`/admin/machines`**. **Revoke** drops the live
link at once; the token then gets 401. The machine has to be approved again.

## Machines from configuration

You can also list machines in `HUB_MACHINES` with the SHA-256 of their token,
which is useful for fleets and load tests:

```sh
openssl rand -hex 32 | tee token.txt | klarkhub hash-token   # prints the SHA-256; keep the token
# HUB_MACHINES=mac=<sha256>,fleet*=<sha256>
```

A name ending in `*` is a fleet token: one token serves many machines.
Both approved and configured tokens are accepted. Per-machine access groups are
not available yet in the current hub.
