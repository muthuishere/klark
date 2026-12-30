---
title: Reach it from anywhere
description: Put your hub behind a Cloudflare Tunnel with sign-in, and install it as an app on your phone.
---

The hub made by `klark hub serve` listens only on your own machine. This page puts it on an address of your own, over
HTTPS, so you can read and answer your agents from your phone.

:::caution
Whoever signs in can type to your agents, and your agents can run commands on your computer. Treat the hub's password
like the login to that computer.
:::

## On your own network

On a network you trust, this is enough:

```sh
klark hub serve --lan
```

It uses plain HTTP. For anything outside that network, use a tunnel.

## From anywhere, with a Cloudflare Tunnel

You need a domain on Cloudflare and
[`cloudflared`](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/). The tunnel dials out from
your machine, so you open no port.

1. **Set a strong password.** Open **Account settings** in the hub's account menu. If the hub has other accounts
   (`/admin/users`), check them too.

2. **Create the tunnel**, once, with your own domain:

   ```sh
   cloudflared tunnel login
   cloudflared tunnel create klark
   cloudflared tunnel route dns klark klark.example.com
   ```

3. **Let klark keep it running.** Add this to `~/.config/klark/config.toml`:

   ```toml
   [[hooks.start]]
   name = "tunnel"
   run  = "cloudflared tunnel run --url http://127.0.0.1:7470 klark"
   ```

   Start it now; from then on it starts with klark:

   ```sh
   klark hooks start tunnel
   klark hooks logs tunnel     # if the address does not answer
   ```

4. **Open `https://klark.example.com`** and sign in.

:::tip[Say to your agent]
Put my klark hub behind a Cloudflare Tunnel at klark.example.com, and keep the tunnel running with a klark start hook.
:::

Use a named tunnel as above. Temporary `trycloudflare.com` tunnels do not carry the hub's live updates (Server-Sent Events).

For a second lock in front of the hub's own sign-in, add
[Cloudflare Access](https://developers.cloudflare.com/cloudflare-one/applications/) to the address. That suits people in
a browser; other machines that connect to this hub with `klark hub connect` would be stopped by it.

## Install it as an app

The hub is a web app you can install. Open its HTTPS address on the device and sign in:

| device | do |
|---|---|
| iPhone, iPad | Safari: Share, then **Add to Home Screen** |
| Android | Chrome: menu, then **Install app** or **Add to Home screen** |
| Computer | Chrome or Edge: the install icon in the address bar |

It opens full screen, like any other app. It needs a connection: there is no offline mode.

## Stop it

```sh
klark hooks stop tunnel     # the address stops answering
klark hub stop-server       # the hub stops; its data stays
```

To remove it for good, delete the hook from `config.toml` and the tunnel with `cloudflared tunnel delete klark`.

## Another way in

Any HTTPS proxy works if it does not buffer responses: see [A proxy in front of the hub](/help/faq/#a-proxy-in-front-of-the-hub).
For a team, run the hub [on a server](/hub/start/#on-a-server).
