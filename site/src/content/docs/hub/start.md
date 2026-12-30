---
title: Hub quick start
description: The shortest way to a local hub, a team hub, or both at once.
---

The hub shows your agents in a browser. Run one on your own machine, link to one on a server, or both.

## On this machine

:::tip[Say to your agent]
Set up a klark hub on this machine with klark hub serve, and open it in my browser.
:::

Or run it yourself:

```sh
klark hub serve
```

Your account is your OS username; the password is kept in a file, not printed.
It downloads the hub, starts it in the background, links this machine and opens your browser signed in. Run it
again after `klark update` to upgrade the hub.

| to | run |
|---|---|
| open it again, signed in | `klark hub open` |
| copy your password | `klark hub creds` |
| set a new one when you forgot it | `klark hub creds --reset` |
| change your username or password | Account settings, in the hub's account menu |
| stop it, keeping its data | `klark hub stop-server` |
| reach it from your phone or another computer on your network | `klark hub serve --lan` |

`--lan` uses plain HTTP, so use it only on a network you trust. Details: [Run the hub](/hub/run/).
Away from home, or as an app on your phone: [Reach it from anywhere](/hub/anywhere/).

## On a server

Start the hub on the server:

```sh
docker run -d --name klarkhub -p 7470:7470 -v klarkhub-data:/data \
  -e KLARKHUB_ADMIN_USER=sam -e KLARKHUB_ADMIN_PASSWORD='a long password' \
  ghcr.io/muthuishere/klarkhub:latest
```

Those two variables need a klarkhub newer than 0.14.0 (older images read only `HUB_ADMIN_PASSWORD`).

Then link each machine once:

:::tip[Say to your agent]
Connect this machine to our klark hub at https://hub.example.com and save it as team.
:::

Or run it yourself:

```sh
klark hub connect --url https://hub.example.com --as team
```

Open the link it prints, check the code and press **Approve**. Machines dial out, so they need no open port. Put
HTTPS in front of a hub that is reachable from the internet.

After that:

| to | run |
|---|---|
| connect again | `klark hub connect team` |
| share only some agents | `klark hub connect team --agents reviewer,builder` |
| see whether it is linked | `klark hub status team` |
| end the connection | `klark hub stop team` |

## Both at once

A machine can be linked to several hubs. Each has its own connection, so stopping one leaves the others.

```sh
klark hub ls          # saved hubs, and which are linked
klark hub use team    # the hub klark msg uses by default
```

## Share an agent or a file

:::tip[Say to your agent]
Share this.

Give me a link to that report.
:::

The agent answers with a hub link to itself or to the file. The [klark skill](/agents/skill/) teaches it how.

To make the link to an agent yourself, run this in its pane:

```sh
klark expose url --hub https://hub.example.com
```

People need to sign in to that hub to open the link.

## Next

- [Connect machines](/hub/machines/): approval, tokens, private certificates
- [Sign-in and users](/hub/sign-in/) and [LDAP](/hub/ldap/)
- [Web app tour](/app/tour/)
