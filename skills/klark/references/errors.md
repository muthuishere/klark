# Klark: errors

Part of the klark skill; the rules in `SKILL.md` apply.

## When it fails

| it prints | fix |
|---|---|
| `klark msg: no agent X in any running session on this machine (see: klark msg ls)` | Wrong name, or its session is stopped. `klark msg ls`, `klark session list`. |
| `klark msg: no agent X in session S on this machine (see: klark msg ls)` | Same, for a `session/agent` address. |
| `X is ambiguous; use one of: work/w1:p1, ops/w1:p1` | Use the `session/agent` form from the list. |
| `agent target X not found in session S, nor in any other running session (see: klark agent list -a)` | `klark agent list -a` for real names. |
| `agent target X is not in this session and is ambiguous across sessions; use one of: …` | Use a full address from the list. |
| `session S is not running (see: klark session list)` | Typo, or the session is stopped. |
| `M/S/A: machine M is not this machine (H); klark agent reaches sessions on this machine only. To message it via the hub: klark msg send M/S/A "<text>"` | `klark agent` is local only; use `klark msg send`. |
| ``klark msg: no hub configured: run `klark msg login --hub <url> --user <name>` or set KLARK_HUB_URL`` | Cross-machine needs a hub; ask the owner to log in. |
| `m/s/a: no such agent (agent_not_found)` | The hub reached that machine; no such agent there. |
| `m/s/a: hub refused: …` | Machine offline/not linked, not exposed by its `--agents`, or no permission to type into it. |
| `nobody has messaged this pane yet; use klark msg send <to> <text>` | Nothing to reply to; use `send`. |
| `reply` prints `… is not a klark pane, so the reply was saved for it` | Done: the sender is outside klark and reads the answer with `--wait-reply` or `klark msg log`. Do not resend it, and do not look for it on another machine. |
| `klark msg: reply works inside a klark pane (KLARK_PANE_ID is not set)` | `reply` and `name` only work from inside a pane. |
| `no hub configured: pass --hub or set KLARK_HUB_URL` (`klark expose url`) | This machine has no hub. Tell the person; don't guess a URL. |
| `no pane: run this inside a klark pane or pass --pane <pane-id>` | Ask which pane, then `--pane <id>`. |
| `pane P is not exposed: klark expose shares only agents L (--agents / KLARK_EXPOSE_AGENTS); add this agent's name or type to --agents and restart klark expose` | Your pane is filtered out; tell the owner, or `klark msg name` yourself to a listed name. |
| `bad --agents entry "a/b/c": use <name>, <agent-type> or <session>/<name>` | Fix the `--agents` list. |
| hub shows `… is not exposed: this machine exposes only agents L (klark expose --agents)` | The pane/agent is outside the running expose's `--agents`. |
| `klark offer: P looks like a credential; refusing to offer it (pass --force if you are sure)` | Don't offer secrets; `--force` only if the person insists it is safe. |
| the hub page says the machine is not linked | `klark expose` isn't running, or uses another name: retry `klark expose url --name <name>`. |
