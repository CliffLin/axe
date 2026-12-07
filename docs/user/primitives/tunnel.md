---
title: "Tunnel"
description: "A bot's or task's local web app, opened to you on its own private host."
---

A tunnel gives a web app running on the node (a dev server, a dashboard, a
preview) its own address, `t-<id>.<domain>`, that only you open: the browser
signs in through the portal first. It belongs to a task or a bot, closes
when its task is done, and expires after 24 hours unless extended.

Status: the tunnel records, the `axe tunnel` verbs, the host routing and the
browser sign-in are in. Carrying traffic to the app is the next milestone:
until then a signed-in browser gets `501 Not Implemented` from the tunnel's
host.

## When to use it

- A task's agent started a dev server and you want to click through it.
- A bot keeps a small dashboard and you want to look at it from your phone.

## Where tunnels work

Tunnels need a server that answers on a wildcard host: `[server] domain`
set, with DNS (and the ingress, if any) sending `*.<domain>` to the server.
They are on by default there, and `[tunnels] enabled = false` turns them off
([configuration](../reference/config.md)). Without `[server] domain`, such as
a Telegram-only install with no web host, tunnels are off: `axe tunnel add`
answers "tunnels are not enabled on this server", and no `t-*` site or
`/tunnel/auth` route exists.

The host follows `host_sep`: `t-<id>.axe.example` with `"."`,
`t-<id>-axe.example` with `"-"`. The id is 10 random lowercase letters and
digits (never a `-`).

## Main commands

| Command | What it does |
|---|---|
| `axe tunnel add PORT` | Open a tunnel to `127.0.0.1:PORT` on the node and print its address (`HOST:PORT` for another host; `--name`, `--ttl 8h`, `--task N`) |
| `axe tunnel list` | Open tunnels (`--all` adds closed and expired ones) |
| `axe tunnel show ID` | One tunnel: owner, target, expiry and its events (add, extend, close, expire, with who did it) |
| `axe tunnel extend ID --ttl 3d` | Keep it open for that long from now |
| `axe tunnel rm ID` | Close it now |

The owner is `--task N` or `$AXE_TASK`, else the bot `$AXE_BOT`, so an
agent's tunnel belongs to the task or bot it runs for. A task's tunnels close
when the task is done. A new tunnel lives `[tunnels] default_ttl_seconds`
(24 hours); `--ttl` sets another life, with no ceiling.

## Example

```sh
axe tunnel add 5173 --name vite --ttl 8h
axe tunnel list
axe tunnel rm k3x9q2m7ab
```

## Signing in

The first time a browser opens a tunnel's address, the tunnel's host sends
it to the portal (`/tunnel/auth`). Signed in to the portal (or after signing
in there), the portal sends the browser back with a one-time code, good for
60 seconds and only for that tunnel, to the reserved path
`/__axe_tunnel_auth` on the tunnel's host. That path trades the code for the
tunnel's own cookie and goes on to the page first asked for (a path on the
tunnel's host, never another site). The cookie is host-only, `HttpOnly`,
`SameSite=Lax`, `__Host-` and `Secure` over https, and expires with the
tunnel. Requests that are not a page load (fetch, XHR, WebSocket) without the
cookie get `401`, so open the tunnel's address in the browser first.

## Security notes

- **Only you, while it is open.** Each tunnel is open to whoever signs in to
  the portal, and to a browser holding its cookie, until the tunnel closes or
  expires. There are no share links. The app behind it is the bot's own: it
  sees what you do on it, so keep lifetimes short and close tunnels you no
  longer need.
- **Every tunnel is its own site, but not its own cookie jar.** Each tunnel
  has its own origin, so no tunnel's scripts read another tunnel's pages or
  the portal. All hosts under the domain are the same site, though: an app
  can set a cookie for the whole domain, which every other tunnel's app then
  receives. The portal's own session is safe from that (and on https it is
  `__Host-axe_read`, which no other host can set), but do not let tunnel
  apps rely on cookies being private from each other.
- **The portal session never reaches a tunnel.** The portal cookie is
  host-only, so the tunnel hosts never receive it, and a tunnel cookie opens
  only its own tunnel, never the portal.

More: [Bot](bot.md), [Task](task.md), [configuration](../reference/config.md).
