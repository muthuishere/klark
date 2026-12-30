# E-14: starting an agent, and what a person feels in the UI

Date: 2026-12-29. Questions (#108): where do the 7 seconds of an agent start go, and is klark itself slow to attach,
switch, type in or scroll?

## Setup
M-series Mac, macOS 26, load average 3 to 6, medians. "Before" is the 0.14.0 release build, "after" the release build
of this work. Every server had its own config, state and socket. Scripts:
- [`agent_start_bench.py`](../../experiments/agent_start_bench.py): `klark worktree create --agent KIND` until the
  command returns, 5 runs, with the installed Claude 2.1.358, Codex 0.170.0 and Antigravity 1.6.4. No prompt, no model turn.
- [`ui_latency_bench.py`](../../experiments/ui_latency_bench.py): a real client on a pseudo-terminal, 160×50; the
  clock stops when the bytes showing the effect come out. The terminal drawing them is not included. 20 workspaces with
  5,000 lines each, then the same plus 20 that print 20 lines a second. Against tmux 3.8 and herdr 0.9.3.

## Agent start
| | before | after | after, slowest of 10 |
|---|---:|---:|---:|
| no agent | 0.30 s | 0.30–0.32 s | 0.35 s |
| Claude | 6.85–6.88 s | 1.68–1.74 s | 1.86 s |
| Codex | 7.32–7.40 s | 1.99–2.09 s | 3.32 s |
| Antigravity | 6.88–7.28 s, stopped at its trust prompt | 4.21–4.68 s, prompt answered and ready | 5.39 s |

Two rounds per build, alternating. The Antigravity row needs `--answer-trust`: klark answered its prompt because it already
trusted the repository, and Antigravity then saved each test worktree in its own settings. The old time was mostly two fixed waits. What is left is the agents' own start.

With `--trust` in a repository the agent did not trust, and the task delivered: Claude 1.54–1.57 s, Codex 1.61–1.72 s (3 runs).

## UI
20 quiet panes / 20 quiet and 20 printing. Milliseconds.

| | klark before | klark after | herdr | tmux |
|---|---:|---:|---:|---:|
| cold start to a prompt | 373 | 377 | 318 | 27 |
| attach | 139 / 17 | 114 / 21 | 253 / 27 | 7 / 14 |
| attach, slowest of 5 | 275 / 44 | 287 / 45 | 290 / 46 | 15 / 15 |
| a typed character shows | 0.3 / 0.3 | 0.5 / 0.3 | 0.5 / 0.4 | 0.2 / 0.2 |
| switch workspace | 6.8 / 4.7 | 6.9 / 5.2 | 7.1 / 4.7 | 1.5 / 5.0 |
| scroll one notch | 3.8 / 3.4 | 4.6 / 3.7 | 5.0 / 3.8 | 2.9 / 2.2 |
| scroll 50 notches | 5.0 | 5.5 | 5.3 | 163 |
| `seq 1 300000` | 243 / 243 | 247 / 246 | 242 / 239 | 220 / 221 |
| server CPU | 0.6 % / 2.8 % | 0.8 % / 3.0 % | 2.4 % / 4.6 % | 0.0 % / 0.8 % |

Two earlier full rounds agree on all rows but the cold start, where the clock stopped too early. Quiet attach medians moved
between 85 and 230 ms from round to round for both klark builds, so the difference between those columns is noise.

`just bench-render-scale`, master against this work: 48 rows, median +0.9 %, from −10 % to +4 %.
`native_file_render_scale_profile` fails on both on this Mac.

## Conclusion
- The slowness was the agent start, and it was waiting, not work.
- Typing, switching and scrolling are well under one screen refresh (16 ms), about level with herdr and near tmux. This
  work did not change them.
- Two gaps against tmux: a cold start (about 375 ms against 27) and attach, which takes 85 to 290 ms and is *slower when the
  panes are quiet* (about 20 ms when some print). That looks like a wait for a timer that other output cuts short. Not
  investigated and not changed.

## Claude's trust dialog
Driven without klark, by the delay between the dialog appearing and the first key: with 0, 50 or 100 ms the answer was
lost or taken for "No, exit"; with 200, 400 and 800 ms it was accepted. Claude draws the dialog and builds it again
about 150 ms later, with the marker back on "No, exit". klark therefore waits until the dialog has not changed for 250 ms
before each key, and follows the marker when it goes back.

## Follow-up
Not measured: Linux, Windows, a remote (SSH) client, the terminal app's own drawing, more than 40 workspaces.
