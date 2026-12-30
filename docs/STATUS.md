# klark status

What exists, what has been verified, and what is left. IDs are referenced from
the ADRs and experiments. Last updated 2026-11-06 (first real builds; messaging, ADR 0009).

## Go + React hub (ADR 0014)

The hub is the Go + React one in `hub-go/`; the Blazor hub (`hub/`) is removed. Its state is tracked in
`hub-go/README.md` (known gaps) and GitHub issues. The D- and S- rows below about the Blazor hub are history.

| item | state | verified how |
|---|---|---|
| machine link (ADR 0013), tokens, config, base path, SQLite | done | `go test -race`; real `klark expose` machine online |
| static and OIDC sign-in, mock ADFS | done | HTTP-level e2e test; browser login; the mock ADFS is the tested path |
| data API, SSE, chat pipeline, files, messages, admin users/machines | done | Go tests; browser |
| React UI | done | 51 vitest tests; real browser (login, shell, admin/machines) |
| single-container image | done | built by the backend agent (25 MB, healthy, base path); not rebuilt by others |
| image upload, offers, slash-command server list, syntax highlighting, quick replies, token and password pages | not done | |
| LDAP, per-machine groups, browser approval for `klark hub connect` | not done | |
| load / soak test, memory per viewer | not done | |
| cut-over and retiring `hub/` | done: `hub/` removed | |

## Done
| id | item | verified how |
|---|---|---|
| D-01 | Rename herdr → klark everywhere (code, env vars, paths, files); legacy config dir is moved over on first run | text rename only; **klark not compiled yet** (S-01) |
| D-02 | Self-update, announcements and remote catalog disabled | code review; same caveat |
| D-03 | Website, versioned docs, install scripts, nix and release scripts deleted | git |
| D-04 | `crates/klark-link`: Rust port of expose's upstream layer and the hub link | 12 unit and end-to-end tests pass |
| D-05 | Lazy pull protocol v1 (ADR 0002) | end-to-end test + E-01 |
| D-06 | Binary output frames, 50 ms merging (E-02, E-03) | tests + experiments |
| D-07 | `klark expose` subcommand | **not compiled** (S-01) |
| D-08 | Blazor Server hub: sign-in, machines page, live pane view, reply/Esc/Ctrl-C | **not compiled** (S-02) |
| D-09 | SQLite store, 10 MB per machine (ADR 0003) | **not compiled** |
| D-10 | Mock LDAP, LDAP and local sign-in, allowed groups (ADR 0004) | **not compiled** |
| D-11 | Fleet tokens + `klark-loadtest` | load test run against a stand-in hub |
| D-12 | Dockerfile, compose with `/data` volume, `ldap` profile | **not built** |
| D-13 | S-05 per-group machine visibility (`Machines[].Groups`, `AdminGroups`) | **not compiled** |
| D-14 | S-06 read-only viewers (`ReadOnlyGroups`, enforced server-side; mock user `viewer`) | **not compiled** |
| D-15 | S-07 offline machines: last pane list + recorded output from SQLite, loaded on expand | **not compiled** |
| D-16 | S-09 transcript view (`agent.read`, falls back to `pane.read`), pulled on request | **not compiled** |
| D-17 | S-10 hub closes links that speak another protocol version | **not compiled** |
| D-18 | S-11 sign-in rate limit (10/min per address) | **not compiled** |
| D-19 | S-13 per-viewer bounded queues; a lagging viewer is repainted from the current screen | **not compiled** |
| D-20 | S-14 reconnect backoff with ±50 % jitter | unit test |
| D-22 | S-22/S-23 git hooks, commit-format checker, changelog tooling, release perf scripts and justfile release/preview/docs recipes removed; Windows packaging, libghostty-vt tooling and render benchmarks kept | 62 maintenance tests pass |
| D-23 | Windows ConPTY: vendored portable-pty patches now read `KLARK_WINDOWS_CONPTY` and `klark-conpty.json`, matching the packaging script (the earlier rename had skipped `vendor/`, which would have made Windows reject its own bundle) | patch reverse-apply test + loader test pass; Windows not run |
| D-24 | "share this" for klark (idea from herdr-expose): `klark expose url` prints the hub link for the current pane; hub `/go` resolves the machine by reported name; `skills/klark` (ADR 0008; was `skills/klark-share`, merged) | `pane_url` unit test; `klark` and hub not compiled |
| D-25 | S-01 first `cargo build --release` of klark (Zig 0.16, macOS); rename fallout fixed in tests (checksum fixture, endpoint shape hashes, announcements test, SIGPIPE leak in unit tests) | `just test` (nextest): 3946 passed |
| D-26 | S-02 first hub build: .NET 10, Razor fix, SQLite advisory bump, per-machine store index bug (events table was never created), DataProtection keys kept in `/data/keys`, `.dockerignore` | `dotnet build` 0 warnings; `docker build` + `/healthz` + `/api/token` in the container |
| D-27 | Sign-in: Ldap default (direct / search-then-bind, LDAPS, StartTLS, memberOf); MockLdap opt-in in the same image; `KLARK_` env prefix for hub settings | build + MockLdap runs; **real LDAP not yet tried** |
| D-28 | User JWTs: `/token` page after Blazor sign-in, `POST /api/token` | curl |
| D-29 | S-25 agents message agents: `klark msg` (whoami, ls, send, reply, deliver, log, name, login, logout, status), link protocol v2, hub `/api/agents`, `/api/messages`, `/messages` page, `skills/klark` (ADR 0009; was `skills/klark-msg`, merged) | `tests/msg_sessions.rs` (two sessions); manual two-machine run through the real hub with machine token and user JWT |
| D-30 | `klark expose --agents <name>[,<name>...]` (repeatable `--agent`, env `KLARK_EXPOSE_AGENTS`): expose only panes running those agents (name, `session/name`, or type; a name beats a type; case-insensitive), re-evaluated on every pull; hidden panes/agents are refused for subscribe/input/keys/call/transcript/asset/deliver, session-wide calls filtered; `klark expose url` errors for an unexposed pane. `skills/klark-msg` and `skills/klark-share` merged into `skills/klark` | `crates/klark-link/src/filter.rs` unit tests; `tests/expose_sessions.rs` (two fake agents in two sessions) |
| D-31 | Prebuilt macOS (arm64, x86_64) release binaries and `install.sh` (checksum-verified, no Rust or Zig needed); README leads with it | macOS arm64 source build run locally (`cargo build --release --locked`, Zig 0.16, `klark --version` = 0.12.3); `sh -n install.sh`; the new release matrix entries and `install.sh` download path are **not run until the next tag** |
| D-32 | #104 macOS: releases signed as `com.muthuishere.klark` (Developer ID, hardened runtime, notarized) in `klark.yml`, checked again in `npm.yml`; `klark doctor` for Screen Recording, Accessibility and Full Disk Access with a local fix page, pointed to once per new build | unit tests; `scripts/macos_ci_sign.sh` run on a Mac; doctor page used on a Mac; the workflow steps are **not run until the next tag** |
| D-21 | S-20 AGENTS.md and CONTRIBUTING.md rewritten for klark; herdr-only release skill and translation template removed; repo links point to muthuishere/klark | review |
| S-32 | Hub web app: faster (chat resume and cache, message shown when sent, no polling in a hidden tab) and usable from the keyboard | vitest and Go unit tests; E-13 (isolated hub, made-up machines); not tried against a real remote hub, Windows, Linux or a phone |
| D-33 | Pane links open on click in panes that keep printing, without a prior hover; URLs broken over several lines open whole (side padding, table cell, diff, scrollback); drag selects; opener failures show a notice | `cargo test --bin klark -- client:: app::actions`; isolated macOS client in a pty with a stub `open` and synthetic SGR mouse events, against 0.14.0; **Linux and Windows not run, `bench-render-scale` not run** |
| D-36 | ADR 0018: hub sessions carry a per-account version, so a password change ends the other sessions; the built-in account is found by source, not by name | Go tests (`internal/app`, `internal/auth`), including an old database and an old cookie |
| S-33 | Hub: your own username (not `admin`), Account settings page, password never shown by `klark hub serve`, `creds` copies it, `KLARKHUB_ADMIN_USER`/`KLARKHUB_ADMIN_PASSWORD` and sec for the first account | Go, vitest and Rust unit tests; isolated macOS hub with a fake sec and a stub clipboard; **not run on Linux, Windows, a phone, a container or with the real sec**. `creds --reset` and the fixed-username rule: Go, vitest, Rust tests and a live macOS reset |
| D-35 | Paths printed in panes open on click: preview popup (`klark preview`, text and images), new tab for folders, right-click menu, `terminal.path_clicks`; `pane.path.resolve` / `pane.path.open` (ADR 0017) | unit tests, a socket test in `tests/api_ping.rs`; isolated macOS klark in a scripted pty with synthetic mouse events and stub `open`/`pbcopy` (underline, preview, image bytes reaching the outer terminal, folder tab, menu items, `r`, `o`, `system` mode, double-click opens nothing); **not seen on a real screen; Linux and Windows not run or compiled here** |
| D-34 | #108 (#38, #39) Agent start on real signals, input and tasks held until the agent is ready, `worktree create --prompt` in one command that is safe to repeat, folder trust answered by `[agents] auto_trust` / `--trust` (ADR 0016) | unit tests; E-14; isolated servers with real Claude 2.1.358 and Codex 0.170.0 and a fake key: typing during start (18 starts, all in order), same command twice (one delivery), trust known / waiting / `--trust` / new folder (3 runs); `bench-render-scale` level with master. **Windows and Linux not run; Antigravity's prompt answered in the timing runs only; no real model turn** |

## Not done: must do before relying on it
| id | item | notes |
|---|---|---|
| S-03 | Manual browser check: klark → hub → browser → reply lands in the pane | messaging path proven by script; the browser pane view not yet clicked through |
| S-28 | Try `Mode=Ldap` against a real directory (the compose `ldap` profile, or the company AD) | |
| S-29 | Release-build integration tests hardcode the `klark-dev` config dir (5 `live_handoff`, 1 `api_ping`); upstream did the same with `herdr-dev` | `just test` (debug) is green |
| S-04 | Delete the 10 old `.github/workflows/*` files in the GitHub UI (ADR 0007) | this agent cannot touch that folder |

## Not done: features
| id | item | notes |
|---|---|---|
| S-31 | Renew the Developer ID Application certificate before 2027-02-01 and push it again (docs/macos-permissions.md, Release signing) | releases fail to sign after that date; same team, so grants are kept |
| S-08 | Admin page: machine tokens and users in hub.db | replaces appsettings editing |
| S-12 | Measure Blazor circuits with 50+ viewers (old Blazor hub, removed) | **measured on the old Blazor hub, at 10 live viewers + 40 chat circuits on one hub (E-06)**: 1.2–13 MiB per circuit, ~0 idle CPU; 100 live viewers extrapolated, not run (one headless tab tops out ~20 circuits). Follow-ups from E-06: Dockerfile `--no-restore` breaks blazor.web.js (bug 1), dead tabs poll 3 min (bug 2), `/api/agents` fan-out unshared, global `Changed` re-renders every pane view |
| S-15 | Switch the tree source from `session.snapshot` to klark `events.subscribe` (cheaper on the machine) | |
| S-16 | Windows support for `klark expose` (named pipe) | the named pipe call client exists and `klark feed` delivers through it; `klark expose` end to end on Windows not verified |
| S-17 | Remove dead updater code in `src/update.rs` | disabled, still compiled |

| S-24 | Hub guest links: one pane, time-boxed, pairing code / QR, no account needed (idea from herdr-expose `share`) | ADR 0008 |
| S-26 | Hub admin: disconnect a machine, revoke its token (idea from herdr-expose `panic`) | with S-08 |
| S-27 | `klark expose` as an autostart service (systemd user unit, launchd agent) + `klark expose doctor` | |
| S-30 | `klark feed add <agent> "<instruction>" --stream|--follow|--poll …`: only the new output of a background command or file goes to the subscribed agents, when they are idle; survives restarts; stops itself; `--diff`, `--filter`; settings tab, menu overlay, socket API `feed.list|stop|start`; in `skills/klark` | ADR 0015 (accepted). Built M1–M6: unit tests, `tests/feed_sessions.rs` (headless server, fake agent; I16 runs every skill example), Windows target clippy clean. Windows: feeds work (named pipe), `tests/feed_windows.rs` runs in the workflow's `windows` job (not a release gate); `--shell` and Windows fixes added 2026-12-29, their Windows tests compiled, not yet run on Windows. Left: M-1 (one manual run with a real Claude Code and Codex agent); a green Windows run of the new tests, then decide whether that job gates releases |
| S-21 | Hub: notify (browser notification or sound) when a visible pane turns `blocked` | part of S-19 |
| S-19 | Pane search, filters and "blocked first" notifications (sound or push) in the hub | |

## Experiments
See [experiments/README.md](experiments/README.md): E-01 to E-04 are done,
E-05 to E-10 are to do.

## Open questions for the owner
- ~~O3~~: answered by S-05: per-group visibility, admins see all.
- ~~O4~~: no local UI in klark; the hub is its web UI. herdr-expose stays a separate product (ADR 0008).
- Should hub output history be kept longer than "while viewed", for example
  always recording blocked panes? That would break pure lazy pull, so it would
  need a decision.

