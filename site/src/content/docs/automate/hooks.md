---
title: Hooks
description: Services klark starts with the first server and stops after the last one.
---

## Ask your agent

:::tip[Say to your agent]
Add a klark hook that runs npm run dev for this project. Tell me if it stops.

Which klark hooks are failing, and why?

Restart the api hook.
:::

The [klark skill](/agents/skill/) teaches agents about hooks. The agent adds the hook to klark's config file and starts it.

## What a hook is

Hooks run the services your agents rely on, such as a local API or a dashboard.
They belong to the machine, not to a session.

## Add a start hook

In `~/.config/klark/config.toml`:

```toml
[[hooks.start]]
name = "api"
run  = "npm run dev"
cwd  = "~/work/shop"
env  = { PORT = "8080" }
```

`run` goes through your shell. `cwd` defaults to your home folder. `name` takes
letters, digits, `.`, `_` and `-`, and must be unique. Check the file with:

```sh
klark config check
```

Start hooks run once, when the first klark server starts. They keep running while
any session runs, and stop a few seconds after the last server stops.

## Example: a page for what your agents make

One hook can serve every web page your agents make, at one address that stays up:

```toml
[[hooks.start]]
name = "preview"
run = '''
mkdir -p ~/.klark/previews && cd ~/.klark/previews || exit 1
(while :; do
  find . -mindepth 1 -maxdepth 1 | while IFS= read -r d; do
    [ -n "$(find "$d" -ctime -7 | head -n 1)" ] || rm -rf "$d"
  done
  sleep 86400
done) &
exec python3 -u -m http.server 7480 --bind 127.0.0.1
'''
```

```sh
klark hooks start preview
```

Then say "show me a preview" to an agent. It copies the page to
`~/.klark/previews/<name>/` and gives you `http://127.0.0.1:7480/<name>/`.
<http://127.0.0.1:7480/> lists them all. Only this machine can open the pages, and
a preview not changed for a week is deleted, so agents put copies there. It needs
`python3`, and macOS or Linux.

## Add a stop hook

```toml
[[hooks.stop]]
name = "flush"
run  = "./scripts/flush.sh"
cwd  = "~/work/shop"
```

Stop hooks run after the start hooks have stopped. Each gets up to two minutes.

## Restart policies

| `restart` | a start hook that ends |
|---|---|
| `"always"` (default) | is started again |
| `"on-failure"` | is started again unless it exited 0 |
| `"never"` | stays ended |

Restarts wait 1 second, then double up to 60. After many failures in a row the
wait grows to 5 minutes. A hook you stop by hand stays stopped.

## Tell an agent

Add one line to the hook:

```toml
notify = ["reviewer", "shop/api"]
```

`notify` takes `agent`, `session/agent` or `machine/session/agent`, as in
[messaging](/agents/messaging/). The agents are told when the hook stops running
on its own and when it is running again. A restart loop is not reported every
time. Stopping it yourself sends nothing.

To send the hook's output to an agent as well, use a [feed](/feeds/overview/):

```sh
klark feed add reviewer "Report errors." --hook api
```

## Failing hooks

A failing hook shows a warning in the tab bar, and klark raises a notification.
`klark hooks list` shows the last line it printed. Retry at once with:

```sh
klark hooks restart api
```

## Exit codes that need a person

If a command exits with a known code when someone must sign in or fix something:

```toml
needs_person_exit = [77]
```

klark says the hook needs you and tries again every 10 minutes instead of
restarting quickly.

## Commands

| command | does |
|---|---|
| `klark hooks list [--json]` | state, restarts, last exit |
| `klark hooks start [name]` | start one; with no name, all of them, even with no klark server |
| `klark hooks stop [name]` | stop one; with no name, all, then run the stop hooks |
| `klark hooks restart [name]` | restart one or all |
| `klark hooks logs <name> [-n N] [-f]` | the hook's output (50 lines by default) |

After editing `config.toml`, run `klark hooks restart <name>` to apply it to a
running hook. Start a newly added hook with `klark hooks start <name>`. After updating klark, `klark hooks restart` with no name moves all
hooks to the new version.

## Logs

Each hook writes to `hooks/<name>.log` in the klark config folder, rotated once
at 5 MB. `hooks/supervisor.log` beside it records what klark itself did. klark
does not log the values in `env`, but it cannot stop your command printing them.

## The jobs panel

Open **menu** at the bottom of the sidebar, then **jobs**. It has a `feeds` tab
and a `hooks` tab. You can also click rows and buttons.

| key | does |
|---|---|
| `tab` | switch between feeds and hooks |
| `↑` `↓` | select |
| `l` or `enter` | open the log in a new tab |
| `s` / `x` | start / stop (stopping a feed asks you to confirm) |
| `e` | restart (hooks) |
| `o` | settings (feeds) |
| `r` | refresh |
| `esc` or `q` | close |

Closing a log tab does not stop the job.
