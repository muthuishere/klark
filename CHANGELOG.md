# Changelog

## Unreleased

### Added
- Hub: filter the agent list by agent. Chips under the All / Recent tabs show each kind that is running, with a count and a dot when one needs you. The pick is remembered in the browser.

### Changed
- Hub: agy (Antigravity) chats are read from agy's own log instead of its screen. Markdown, tables, code, thinking, commands, edits, plans, subagents and background tasks look like they do for Claude Code, and the whole conversation is there. Needs this klark on the machine; with an older klark the hub still reads the screen, now also for agy 1.6.
- Hub: an agent's question shows "Question 1 of 3", tick boxes when several answers are allowed, a field for your own answer, and Back, Next, Skip and Submit. Answered questions stay in the chat with your answers. A long menu scrolls in its own box.

- Hub: Karya chats are read from Karya's own log, with their own badge, instead of a copy of the screen. Karya writes the log when a turn ends, so a running turn shows its text then. Needs this klark on the machine.
- Hub: OpenCode's questions have the same buttons: pick, tick, write your own answer, Back, Next, Skip and Submit. Its permission prompt shows the command or the diff, with Allow once, Always allow and Reject.

### Fixed
- OpenCode chats missed replies: what OpenCode added to a message after the hub first saw it, such as a tool's result or the text after it, never showed until the page's chat was read again from the start.
- Karya waiting for a permission or an answer counts as blocked. It read as working, so there was no alert, and the hub had no buttons for it.
- Hub: tapping an option of an agy question with several answers sent the question with nothing ticked. Questions with long options, or with the own-answer field open, did not show at all.
- `klark agent start --trust` and `auto_trust` answer the folder trust prompt of agy 1.6.7, which changed the letter case of its key hints.
- agy counts as blocked while it waits for you to accept a file edit, and while you type your own answer to its question. Both read as idle before.
- Hub: agy's approvals show the whole command or edit, with the file name. A longer one lost its first lines.
- Hub: `file://` links in replies open in the file viewer.
- Hub: code blocks no longer draw a faint line around every row.
- Hub: when an agent's log appears after its first message, the rows read off the screen go away instead of showing twice.
- Hub: agy panes are named after the conversation, without "1 needs you · Antigravity CLI".

## 0.15.3

### Fixed
- npm: the package is @muthuishere/klark (`npm i -g @muthuishere/klark`), because npm refuses the name `klark`. The command stays `klark`. klark recognises this install and leaves updating it to npm.

### Docs
- New page: reach the hub from anywhere with a Cloudflare Tunnel, and install it as an app on your phone.

## 0.15.2

### Fixed
- Linux: the binaries start on Ubuntu 22.04, Debian 12 and newer. They needed glibc 2.39 (Ubuntu 24.04).
- npm: publishing `klark` no longer waits for a macOS machine at GitHub.
- Hub: an account taken out of `HUB_USERS` is deleted on the next start. It could still sign in before, and the Users page refused to delete it.

### Added
- The klark skill and the docs have a `preview` hook: one address, `http://127.0.0.1:7480/`, for the web pages agents make.

## 0.15.1

### Changed
- New klark logo: "klARk" with small letters around a big AR, the A one open curve. The hub shows it on the sign-in page and above the agent list, the docs site in its header and on the home page; the browser tab and app icons show the AR.

## 0.15.0

### Added
- Clicking a file or folder path printed in a pane opens it: text, code and Markdown in a read-only popup (at the line of `path:12`), PNG, JPEG, WebP and GIF pictures in the same popup, a folder in a new tab, anything else with its name, type and size. The pane's right-click menu on a path previews it, copies it and shows it in the file manager. `terminal.path_clicks` is `preview` (default), `system` or `off`. New `klark preview <path>[:line]`; new API methods `pane.path.resolve` and `pane.path.open` (ADR 0017).
- `klark worktree create --agent KIND --prompt "<task>"` (or `--prompt-file <file>`, `-` for stdin) creates the worktree and the agent and hands over the task in one command. `klark agent start` takes the same two flags. `--name` names the agent.
- Running `klark worktree create` again is safe: it returns the existing worktree and agent, says when the task was sent, and never sends it twice. `--if-exists error` fails instead. A different task for that agent is refused with the command that sends it.
- `[agents] auto_trust = "known"` (default; also `"off"` and `"all"`) and `--trust` for one launch: klark answers the folder trust prompt of Claude, Codex and Antigravity, then sends the task. `known` covers a git worktree of a repository that agent already trusts and a new folder klark made; everything else waits for you, and running the same command again with `--trust` answers it. In a worktree, the agent then trusts the whole repository.
- `klark workspace create --new-folder <path>` makes a new empty folder and opens a workspace in it. It fails when the folder exists.
- `klark agent get` shows `startup_task` (`held`, `sent`, `failed`), `trust_pending` and `trust_answered`.
- `klark feed add … --shell cmd|powershell|pwsh|<path>` runs a feed's command, `--diff` and `--filter` through that shell. PowerShell runs with UTF-8 output and keeps the command's exit code. It is shown in `klark feed show` and is part of what makes two feeds the same. Without it feeds run as before.
- Hub: an **Account settings** page (`/settings/account`, in the account menu) to change your username, display name and password. A password change signs out your other sessions. `GET/PUT /api/account`.
- `klark hub creds [<name>] --show` prints the password (on a terminal only).
- `klark hub creds [<name>] --reset [--yes]` sets a new password on a hub `klark hub serve` installed, for a forgotten one, and copies it. The hub can stay running. `klarkhub reset-password` does the same for the password read from stdin.
- `KLARKHUB_ADMIN_USER` and `KLARKHUB_ADMIN_PASSWORD` set the built-in account, for klarkhub and for a new `klark hub serve` hub, which also takes them from `sec`. `HUB_ADMIN_PASSWORD` still works.
- `klarkhub seed` creates the built-in account and exits.
- Hub keyboard shortcuts: Cmd/Ctrl+K jumps to any agent by name, machine or folder (the ones that need you first); `j`/`k` or Alt+Down/Up go to the next or previous agent in the list; `n` to the next one that needs you; `/` to the message box and Esc out of it; `t` switches chat and terminal; `?` lists the keys (also in the account menu), where single-letter keys can be switched off. The live terminal keeps its keys, and typing in a box is left alone.

### Changed
- klark has its own icon (a k and a terminal cursor) in the hub's browser tab, the installed web app and the docs site, instead of the one of the project it was forked from. An app already on a home screen may keep the old icon until it is added again.
- **Before you upgrade a hub:** `KLARKHUB_ADMIN_PASSWORD` must be 8 to 72 characters, or the hub does not start. That includes an existing Kubernetes secret, which the example manifest now passes as that variable.
- **If you go back to an older hub** after renaming the account (or from a hub whose account is not `admin`), it makes a second `admin` with the default password `adminadmin`: change that password at once.
- With a directory, ADFS or an OIDC provider configured, only an administrator account can change its own username.
- `/admin/users` refuses a password for the built-in account while an environment variable sets it.
- Hub sign-in limits: a password change starts the count for that account again, and a change to the built-in account's password or name starts it again for every address.
- A new `klark hub serve` hub signs you in with your OS username instead of `admin`. Existing hubs keep their account.
- `klark hub serve` no longer prints the password, and `klark hub creds` copies it to the clipboard instead of printing it.
- Starting an agent goes on as soon as the shell and the agent are ready instead of after fixed waits: Claude from about 6.9 s to 1.7 s, Codex from about 7.4 s to 2 s (E-14).
- Input for an agent that is still starting (typing, `agent prompt`, `klark msg`) is kept and delivered in order when it is ready, instead of being refused as busy or lost.
- The klark agent skill is shorter (900 words) and creates an agent with its task in one command.
- Hub: going back to an agent already opened shows its chat at once, and only the new rows are fetched (the last 20 chats are kept in memory, forgotten at sign-out). The pane event stream takes an optional `after=<row id>`, so opening a chat no longer sends it twice.
- Hub: a message you send shows immediately, marked "sending…", until the transcript has it (after 30 s: "sent, not in the chat yet", as when the agent is busy). Chats read off the screen (older machines) are unchanged.
- Hub: a hidden tab stops polling machines and catches up when shown; an unchanged machine tree no longer redraws the page.
- `@muthuishere/klark-hub-ui`: `Transport` gains optional `resumes` and `events(..., { after })`; new `clearChatCache`, and `Sidebar searchKey={false}` for a host that owns Cmd/Ctrl+K. The sidebar's key hint says Ctrl K outside macOS.

### Fixed
- Hub: the agent list no longer goes empty when a machine is slow or an answer is lost. The page keeps the last list and says when it may be old, and always gives the reason when there is nothing to show: the hub is not answering, still loading, or no agents running. It connects again by itself.
- Hub: after one lost answer, a hub with more than one viewer could stop asking a machine for its agents until the machine linked again.
- `klark hub connect`: one busy session no longer hides the agents of all the others. Sessions are asked at the same time, for at most 3 s, and a busy one keeps its last list.
- `klark server reload-config` applies the `[agents]` section. It used to put `close_idle_after` and `keep_closed` back to their defaults, and `klark config check` called the section unknown.
- Windows: `klark feed add --cwd` ran the command in `C:\Windows` instead of that directory.
- Windows: a `--diff` command received the two file paths in quotes cmd does not understand.
- Windows: the feed log stopped rotating after 1 MB and grew without limit.
- Windows: the name shown for a followed file or a program given by a `\` path was the whole path.
- Windows: a followed file that a writer held locked for a moment could be sent again from the start.
- Windows: `klark feed --help` shows cmd and PowerShell examples instead of `tail` and `grep`.
- Hub: a chat that reached 2,000 rows stopped showing anything new, even after a reload. It now keeps the latest 2,000 and goes on.
- Hub: when a message does not reach the machine, Enter is no longer pressed in the pane anyway.
- Clicking a link works in a pane that keeps printing (an agent spinner or timer). Output elsewhere in the pane no longer drops the underline or the click, and an activation that loses a race with new output is retried while the clicked cells still read the same.
- A click opens a link without the pointer having hovered over it first.
- A link opens when the button is released, and dragging from a link selects text instead of opening it.
- When the system opener fails, klark shows a notice with the reason.
- More links that an app broke over several lines open whole: a URL on two rows with side padding, inside a table cell, with its other rows scrolled out of view, or in a diff, where the `+`/`-` marker is no longer glued into the URL. A list bullet below a URL is no longer added to it. These take effect after the server restarts.

## 0.14.0

### Added
- `klark doctor` checks that klark itself has Screen Recording, Accessibility and Full Disk Access on macOS: programs in klark panes are judged by klark's permissions, not the terminal app's. All good is one line. Otherwise it names the binary to add and opens a local page with a button per missing permission, turns each card green once its switch is on, and ends by itself when all are on, after 4 minutes without activity, or when the check keeps failing. `--no-browser` and `--json` print only; exit 1 means something is missing.
- The first start of a new klark build on macOS, release or local, runs the same check and shows one notice pointing to `klark doctor` when something is missing. `klark setup permissions --never` turns it off.
- `npm i -g klark` works on Windows (x64, and Windows on ARM through the same x64 exe): a fifth platform package `@muthuishere/klark-win32-x64` carries `klark.exe` with the pinned modern ConPTY (`conpty\`) and the third-party notices next to it, and the launcher starts `klark.exe` from it. On Windows the launcher always runs through Node (npm's `klark.cmd`), so nothing is swapped in; `install.cmd` still starts faster.
- Releases build `klark-windows-x86_64.exe` and `klark-windows-x86_64.zip` (klark.exe plus the ConPTY, as `install.cmd` prefers) in CI again, each with a `.sha256`, and `latest.json` lists `windows-x86_64`.
- `klark update` and the background installer step aside for an npm install on Windows too (`node_modules\@muthuishere\klark-win32-x64\bin\klark.exe`), as on macOS and Linux.
- Hub chat: a click on a file link opens the file in a preview panel beside the chat, which keeps its scroll position. Esc or the close button closes it, the grip resizes it (the width is remembered), and Cmd/Ctrl-click still opens the viewer in a new tab.
- `klark hub serve [<name>] [--port 7470] [--lan] [--no-browser] [--json]` runs a klark hub on this machine in one line, on macOS, Linux and Windows, with no Docker. The first run downloads the `klarkhub` that matches this klark's version from the GitHub release into `~/.klark/hubs/bin/` (checking its sha256; klark itself stays light, the hub is not bundled), creates a random admin password and a machine token, runs the hub as a supervised klark start hook (`restart = "on-failure"`, a marked block in `config.toml` that runs the hidden `klark hub _run <name>`), waits for `/healthz`, links this machine with no approval step, and opens the browser signed in. Each step prints one aligned line with a tick, or one line with the fix; colour only on a terminal (`NO_COLOR` respected). Everything for a hub is in `~/.klark/hubs/<name>/` (`local` by default).
- The admin password is passed to the hub only on its first start; the hub keeps it in its SQLite, so a password changed in the hub stays changed. It is printed when stdout is a terminal (also inside a klark pane); piped, with `--json` or in a non-terminal shell, `serve` and `klark hub creds [<name>]` print a hint instead.
- One-time local sign-in: `klark hub open [<name>]` (and `serve`) write `data/login-once` (0600, 60 s) and open `/login/once?code=…`. The hub signs the browser in as admin only if the code matches that file (constant-time compare) and has not expired, deletes the file, and redirects to `/`.
- Later runs print one line and change nothing. After `klark update`, `klark hub serve` upgrades the hub: it stops it, copies `hub.db` to `data/backup/pre-upgrade-<old>.db`, starts the new one, and rolls back (old binary and `hub.db`) if it is not healthy. A taken port moves to the next free one; `--lan` binds every interface and warns that it is plain HTTP. An interrupted run is finished by the next one. `klark hub stop-server [<name>]` stops the hub process and keeps its data (`klark hub stop` still ends the connection).
- A machine can be linked to several hubs at once: `klark hub connect` (and `klark hub serve`) start one background connection per hub and no longer end the others, and they no longer change the default hub (it is only set when there was none; `klark hub use <name>` changes it). `klark hub stop <name>` ends one connection, bare `klark hub stop` ends all; `klark hub ls` and `status` show every hub with its own linked / not linked (the old check matched any `hub connect` process and could report the wrong hub as linked).
- Releases attach `klarkhub-<os>-<arch>[.exe].gz` and `.sha256` for darwin-arm64, darwin-x64, linux-arm64, linux-x64 and windows-x64. `KLARK_HUB_BINARY=/path/to/klarkhub` skips the download. On Windows the background hub connection is started detached and found with `tasklist`/`taskkill`.

### Changed
- macOS release binaries are signed with a Developer ID certificate as `com.muthuishere.klark`, with the hardened runtime, and notarized, so permissions given to klark survive updates. Moving to the first signed release asks once more: remove the old klark entries in System Settings and grant again. Local builds use the same identifier (was `dev.klark.klark`).
- The `klark` npm package has no install script any more, so npm 11.17+ shows no allow-scripts warning (and npm 12 has nothing to block). On macOS and Linux the launcher swaps itself for the native binary on its first run, as it already did when scripts were blocked.
- Hub chat: tool calls are rows that say what happened. A shell command shows its command line and result, an edit or write shows a diff (added and removed lines, folded unchanged runs, per file), a read or search shows its path and arguments, and a todo list shows its items with their status. Code blocks in answers are syntax highlighted on the hub (go, js/ts, python, rust, shell, sql, json, yaml/toml, css, html, diff and C-like). Coloured tool output keeps its colours. Everything is built by the hub from the call's whole input before the stored text is capped, and every new field on a chat row is optional, so an older client still draws the plain row.
- Hub sidebar: calmer. A folder with a single agent is just that row, the tree lines and the machine and session text repeated in every row are gone, and a pane that needs you says so in the row.
- `klark transcript` for Devin and OpenCode keeps tool inputs up to 32 KB (was 1 KB) so the hub can build a whole diff or todo list; the hub still keeps at most 4000 characters of input text per row and caps every diff (400 lines a file, 40 files, 2000 lines).

### Fixed
- The macOS reminder about missing Full Disk Access is shown when you open klark. The server set it as a toast before any client was attached, so it never appeared.
- Local macOS release builds (`cargo build --release`) keep their Developer ID signature; cargo's strip replaced it with an ad-hoc one, so every build asked for permissions again. A signature that fails now fails the build (`KLARK_DEV_SIGN=0` builds without one).
- `klark hub rm <name>` of a hub made by `klark hub serve` now stops the hub, removes its managed block from `config.toml` (so klark no longer shows `hook klarkhub-<name> failing`), and prints where the kept data folder is. Only that hub's block is removed; the data is not deleted.

## 0.13.5

### Added
- `npm i -g klark` (and `npx klark`) installs the real klark binary on macOS and Linux (arm64 and x64). The `klark` package depends on one of `@muthuishere/klark-darwin-arm64`, `-darwin-x64`, `-linux-arm64`, `-linux-x64`, which carries the release binary; the postinstall, or the launcher's own first run when install scripts are blocked (npm 12's default), swaps the launcher for the native binary; where that folder isn't writable the Node launcher keeps working. The npm workflow publishes all five at each release tag once the binaries exist; `scripts/npm_pack_klark.sh <version>` builds the tarballs by hand.
- `klark update` and the background installer step aside for an npm install (a `klark` binary inside `node_modules`), as for Homebrew: `klark update` says to run `npm i -g klark@latest`, the preview channel is refused, and the update notice names the same command.

## 0.13.4

### Added
- `klark task cancel <id> [--owner U] [--from <creator>] [--reason <text>] [--json]` gives up on a task: a new final status `cancelled`. A task nothing was typed for (queued, or blocked with nothing delivered) is never typed afterwards. One that was typed gets an ordinary klark message saying the requester cancelled it, to stop and that no reply is needed (queued when the agent is busy); no keys are ever sent. `--json` is the task plus `typed` and `agent_told`. If a send is in flight at that moment, the task counts as typed. done and failed tasks are refused (`task_finished`); cancelling twice succeeds and sends nothing. With `--owner`, another owner's task reads as `task_not_found`.
- A cancelled task ends `klark task wait` at once (exit 1, like failed), is listed by `task list --status cancelled`, and is pruned like the other finished ones. `klark msg send --task <id>` for it is refused with `task_finished` and types nothing (a cancelled id is not recreated, unlike a failed one), and a late `klark msg reply --task` from the agent is refused with a message saying to stop and that no reply is needed. `tasks.db` gets a nullable `sending` column when opened; older files keep working.
- `klark agent get <target> --json` is accepted (the output was already JSON and is unchanged), as `agent list` does.

## 0.13.3

### Added
- A start hook that keeps failing now says why. When a run ends with a failure, or exits 0 under a policy that will not restart it, the last meaningful line of its log (klark's own notices and markers skipped, control characters stripped, cut to 200 characters) is kept as the hook's `detail`. `klark hooks list` prints it under the row, `--json` carries it, and the Jobs overlay hooks tab shows it for the selected hook. It clears once the hook has stayed up 10 seconds.
- A failing or stopped hook is no longer silent when it has no `notify` list: the first report of the incident, and the loop reaching the 60 s cap, also raise a klark notification in every running session, when `[ui.toast] delivery` is on (it is off by default; the tab bar warns either way) ("klark hook NAME failing" or "stopped", the reason, and `klark hooks logs NAME`). It is sent from the notifier thread, once per incident, and a failed delivery is ignored.
- The tab bar shows `⚠ hook NAME failing` (or `⚠ 2 hooks failing`) while a start hook is backing off, failed, or ended and will not be restarted. It is read from the supervisor's status file every 5 seconds, and dropped when the tab bar has no room.
- A hook that keeps failing at the 60 s cap waits 5 minutes between tries after 10 failures in a row. `klark hooks start` and `restart` retry at once and reset it. klark never gives up on its own.
- `needs_person_exit = [77]` on a hook: exit codes that mean a person must act (sign in, fix config). klark stops the fast retries, tells you once ("needs you", in the notice, the notification and the tab bar), and checks again every 10 minutes, so a fix is picked up without a manual restart. `klark hooks start|restart NAME` retries at once; a `config.toml` change applies with the next `klark hooks` start, stop or restart. The state string is unchanged; `--json` adds `needs_person: true`. An older klark only warns about the unknown key.
- The supervisor records the klark version it runs (`version` in its status). `klark hooks list` (text and `--json` as `supervisor_version` and `version_note`) and the hooks tab say when it differs from this binary. A bare `klark hooks restart` then replaces the supervisor with one from this binary, pinned as before, and prints `hooks restarted on klark X (was Y)`; it stops the hooks and runs the stop hooks, as `klark hooks stop` does, and starts nothing if the old supervisor does not stop in time. `klark hooks restart NAME` does not replace it and prints the note. `klark update` still does not restart hooks: that kills their processes, and stays your call.

## 0.13.2

### Fixed
- A URL that an agent with side padding (Codex, OpenCode and other padded TUIs) wraps across lines now opens in full from any of its rows, not only the first. The wrap is measured against the agent's own right margin, taken from the other rows of the same text block, instead of the pane edge; a lone short URL row next to prose is still not joined.

## 0.13.1

### Added
- Self-update is back, from klark's own GitHub releases only. The release workflow now builds macOS (arm64, x86_64) and Linux binaries and publishes `latest.json` (version, notes, protocol, endpoint generation, per-platform url and sha256), which `klark update` and the background check read.
- `klark update` checks the running servers every time, not just the binary. If the installed binary is current but servers are older (for example after an earlier install), it hands them to it; "already up to date" now means all N sessions run the installed version. Output: `klark X; latest Y`, `update available: Y (you have X)`, `installing Y...`, and per session `handing off work (v0.12.1 -> v0.13.0)... done, panes kept`.
- Live handoff is the default (`--handoff` is still accepted) and works inside klark, since panes survive. A server that cannot hand off is never stopped: it is listed with the command to restart it. `klark update --stop-servers` keeps the old confirmed stop path (refused inside klark).
- `klark update --yes` never prompts; without it a terminal gets one confirmation. `klark update --check` changes nothing and exits 0 when up to date or 10 when an update (binary or outdated servers) is available.
- `[update] auto_install` (default true): when the background check finds a newer release, klark shows the notice, then runs `klark update --yes` in a detached session of its own and hands every session off. Skipped for Homebrew, Nix and mise installs and when any running server cannot hand off; a lock file in the state dir keeps several session servers from installing at once and does not retry a failed version for a day.
- Background update checks follow `[update] version_check` and the background-updates policy again (they were forced off).
- Prebuilt macOS binaries and `install.sh` (#93, thanks @Shaamam).

### Removed
- The Homebrew formula lookup (formulae.brew.sh). klark is not on Homebrew; every update URL now points at github.com/muthuishere/klark (a test pins it). A Homebrew-managed install still gets the notice and the `brew upgrade klark` hint.

## 0.13.0

### Added
- `klark agent find <QUERY>... [--json] [--local]`: read-only, repository- and worktree-aware discovery. It matches live agents (every session on this machine, plus the hub's other machines unless `--local`), closed agents that `klark agent resume` can bring back, and worktrees of the same repositories that have no agent. Matching ignores case, spaces, `-` and `_` (`CTX Optimize`, `ctx-optimize` and `ctx_optimize` are one query) over name, address, repository, worktree, folder, branch, session and title, ranked by tier (exact name 100, repository 90, worktree or folder 80, branch 70, substring 50, every word 40, title 20). Piped or with `--json` it prints `{query, normalized, outcome, recommended, matches, note}`: `outcome` is `agent` (one live agent), `ambiguous` (live agents tie: `recommended` is null, pick by address), `reusable` (a closed agent or a worktree) or `not_found` (exit 1, with the command that would create one). Each match has `kind` (`agent`, `closed_agent`, `worktree`), `repo`, `repo_root`, `worktree`, `branch`, `path`, `matched`, `score` and the exact `next` commands. Entries are deduplicated on canonical paths. It reads `.git` files of the repositories it already knows, scans no disk, and never creates, opens, resumes or messages anything. Worktrees of another machine's repositories are not visible over the link. A session name matches only exactly (low tier), never as part of the word match. Closed agents whose folder is gone cannot be resumed, so they are left out of `matches` and counted in `skipped.closed_missing_folder`. Repositories are taken from the live and closed agents, the folders of the open workspaces of every running session and the managed worktree root (`[worktrees] directory`, two levels: `<root>/<repo>/<name>`), so a repository's worktrees are found even when no agent works in it.
- `klark agent list --json` and `klark msg ls --json` entries carry `repo` (the folder name of the main checkout, so an agent in a linked worktree names its repository); `agent list` also adds `repo_root`, and closed agents gain `checkout`, `repo`, `repo_root`, `worktree` and `branch` when their folder still exists. `repo` travels over the machine link as a name; older peers without it keep working.
- The hub web UI is installable as an app (PWA): a web manifest, app icons (including a maskable one) and the iOS/Android home-screen tags. "Add to Home Screen" (iOS) or "Install app" (Chrome) opens it in its own window. The manifest and icons use relative URLs, so it works under a `HUB_BASE_PATH` prefix. Install needs the hub served over HTTPS (a reverse proxy or Cloudflare Tunnel). There is no service worker yet, so no offline mode and no push notifications.
- `klark worktree create` starts an agent in the new worktree's pane: the same kind as the agent in the calling pane (from `KLARK_PANE_ID`), named after the workspace label (lowercased, other characters to `-`). `--agent KIND` picks another kind, `--no-agent` starts none. Run from a plain shell or against a remote machine, nothing is started. `--agent google` (or `antigravity`) means `agy`. It waits for the new pane's shell to finish its rc files before starting the agent. A new folder usually shows the agent's trust prompt: klark never answers it, says so on stderr and exits 0; answer it in the pane.
- `klark worktree clean [--yes] [--delete-branch] [--base REF] [--cwd PATH] [--no-gh]` removes linked worktrees whose branch is merged and closes their workspaces and panes. It is a dry run without `--yes`. A branch counts as merged when `gh` reports a merged pull request for it (squash merges included), or when it is an ancestor of the base branch and has had commits of its own (a fresh, uncommitted branch is never removed). A worktree with uncommitted changes is always kept. `--delete-branch` also deletes the branch.
- Rename the agent in the focused pane from the TUI: `prefix+shift+a` (`rename_agent` in `[keys]`), the same overlay as rename pane.

### Changed
- `klark msg send` to a working Claude Code or Codex agent types the message at once instead of queuing it until the agent is idle (median wait was 13 minutes): their TUI holds typed input and takes it at the next step. `[msg] deliver_while_working = ["claude", "codex"]` picks the kinds; an empty list keeps the old queue-for-everyone behaviour. Blocked agents and working agents of other kinds still queue, and the queue drainer now also delivers to a working agent of those kinds. When a message may be queued, a busy prompt or a person typing now queues it straight away instead of holding the sender for up to 60 seconds.
- The klark skill: asked to create or spin up a new agent (claude, codex, devin, opencode, grok, agy or google, …) for a task, an agent now gives it its own `klark worktree` (`worktree create --agent <kind>`) when the work belongs to this repo or another repo on the machine, and a new workspace for a project that does not exist yet, then hands it the task with a report-back address. It used to default to a sibling pane in the caller's own checkout. Helpers on your own checkout (review this diff) still get a sibling pane. Agents never answer the new agent's trust prompt.
- A workspace opened for a new linked worktree, with no `--label`, is named `<repo>-<branch>` (slashes and spaces become dashes) instead of the bare folder name.
- `klark agent rename` and `klark agent start --name` accept spaces and capitals: the name is trimmed, lowercased and spaces become `-` ("Devin Finder" becomes `devin-finder`). Other invalid characters are still rejected.

### Fixed
- A URL that an agent TUI (Claude Code, Codex, Devin, agy, grok, opencode) breaks across rows with its own hard line break and indent is now clickable as a whole, from either row: hover underlines every row and a click opens the joined URL. Rows are joined only when the next row's first word could not have fit on the previous row, so a URL that ends a short line is left alone. Terminal soft-wrapped URLs and OSC 8 links are unchanged.

## 0.12.3

### Fixed
- Upgrading `klarkhub` in place against a hub.db written by an older build no longer breaks uploads and machine polling (#87). The embedded migrations use `CREATE TABLE IF NOT EXISTS`, which skips a table that already exists, so old columns stayed. On start the hub now checks the live schema and repairs it: `assets.by` becomes `by_user` (uploads failed with "could not record the file"), the old C# `machines` table is kept as `machines_legacy` and the machine tokens in `hub_machines` move into the current `machines` table (the log repeated `no such column: name`), and `messages.from_addr`/`to_addr` become `from_`/`to_`. It is idempotent and does nothing on a fresh database. A failed asset record now logs its SQL error.

## 0.12.2

### Added
- Configurable incoming-message typing guard and minimum message gap under `[msg]` in `config.toml`: `on_user_typing = "stash" | "queue"` (default `"stash"`, `"buffer"` accepted as alias), `typing_idle_secs = 5`, and `min_gap_secs = 10` (default and floor 10s). In `stash` mode klark waits until keyboard input has been idle for `typing_idle_secs` before lifting and restoring the user's draft; in `queue` mode it never touches an unsent draft and holds incoming messages in `msg_queue` until the user submits or clears their input.
- Usage-limit handler (#84), off by default. `[limit_handler]` in config.toml (`enabled`, `patterns`, `fallbacks`, `lines`, `cooldown_secs`). When an agent goes idle, done or blocked and the bottom `lines` lines of its screen show a limit (a pattern such as "hit your limit", or `0% remaining`), klark moves the pane on through `fallbacks` (`kind` or `kind:model`, in order, each at most once per pane, at most one switch per `cooldown_secs`). Same kind: `klark agent model --restart` on the conversation, then "continue". Other kind: a handoff file under `<state dir>/limit-handoff/`, the old agent is exited with Ctrl-C until the pane shows a shell prompt, the new agent starts in the same pane and is told to read the file. Steps are logged to the server log and `klark msg log`. Not shown in `klark agent list` yet. See the Usage-limit handler page.
- `klark msg send` and `klark msg reply --to` accept a loose target when the exact address matches nothing: a unique case-insensitive match on an agent's name, folder name or part of either, across every running session on this machine. The resolved address is printed (`resolved "klark" -> <address>`); several matches fail and list address, status, folder and title without sending. Exact matches win and plain shells are never matched.
- The klark skill tells agents what to do on "inform / tell / notify / ping X": `klark msg ls`, resolve X, `klark msg send`.

### Changed
- `klark msg reply` now queues for a working or blocked agent like `send` (it used to fail with `agent_blocked`), prints `queued <id> ...`, and takes `--now` to type immediately.
- Karya is detected as an agent (#81): `karya` panes report idle, working and blocked, and `klark agent start --kind karya` is accepted.

### Fixed
- Incoming messages no longer scramble a user's draft or interleave when multiple messages arrive: active plain-text typing now waits for `typing_idle_secs` before stashing, `pane.send_text` / `pane.send_keys` / `pane.send_input` keep `input_draft` in sync so restored drafts are still lifted cleanly on subsequent messages, concurrent `agent.prompt` calls are serialized per pane (`agent_prompt_busy`), and back-to-back messages to the same pane respect `min_gap_secs` (`agent_prompt_cooldown` and `msg_queue` settle interval).

## 0.12.1

### Added
- Hub terminals take documents, not only images. The composer's attach button, paste and drop accept any file except obvious executables and scripts (exe, msi, sh, ps1, dmg, …); the hub server accepts images plus pdf, txt, md, csv, json, yaml, yml, log, docx, xlsx, pptx and zip (the attach input's label is now "Attach a file"; `imageLine` is unchanged). The hub checks the type by content (pdf and zip magic numbers, UTF-8 for text; docx, xlsx, pptx by their zip plus extension) at the same 10 MB cap and passes the file name to the machine. On the machine the file is stored as `<uploads>/<sha8>-<name>` (name sanitised to `[A-Za-z0-9._-]`, at most 80 chars; 0700 dir, 0600 file, 24 h sweep). `KLARK_UPLOAD_DIR` moves uploads elsewhere (`~` and `{date}` = local YYYY-MM-DD expand): files keep their sanitised name, a clash with different bytes gets `-<4 hex>` before the extension, and `KLARK_UPLOAD_KEEP_DAYS` (default 2) sweeps dated sibling folders (or old files when the path has no `{date}`) and nothing else.
- `klark msg send` to a working or blocked agent now queues the message instead of typing it into a turn or onto a dialog (#34). It prints `queued <id>`; the session's server types it when the agent is idle, in order, one message at a time. The queue is durable (`<state dir>/msg-queue/`). `klark msg queue [--json]` lists it, `klark msg queue cancel <id>` drops one, and a message not delivered within 24 hours expires with a note in the sender's `klark msg log`. `--now` keeps the old immediate delivery; `--wait` and `--task` are unchanged.
- Broadcast filters (#71): `klark msg send --all|--all-sessions --status idle|working|blocked|any` picks recipients by state, `--fyi` sends information only (no reply hint, ends `(FYI, no reply needed)`), and `--when-idle` queues the message for busy recipients and delivers it as each goes idle.

### Changed
- Hub sidebar no longer jumps (#74 follow-up): opening an agent never reorders anything. The tree keeps the machine's own order; a new All / Recent tab pair lists recent agents (newest first, a snapshot taken when the tab opens, never re-sorted while visible; search narrows it in place). The tab, collapsed groups and scroll position persist per browser, the open agent is highlighted in place and scrolled into view only if off-screen, and the list can no longer scroll sideways (long titles, deep worktrees and prefixes truncate with an ellipsis).
- Hub sidebar is compact, one line per item like the terminal's spaces panel: an agent is one row (status dot, agent icon, title; the agent kind is the icon and tooltip), a workspace with one agent and no worktrees collapses into that agent's row with the workspace name as a muted prefix, the machine level is hidden when there is one machine and session headers only appear when there are several, indent is 12px a level, tree lines mark only linked worktrees, and counts are small and muted on headers. Search, `belowHeader` and the folder-grouping fallback are unchanged; mobile rows are 40px tall.
- Hub sidebar shows the terminal's full spaces tree (#72): machine, session, workspace (repo) with its linked git worktrees indented under it (`├─ └─`), then agents, with `↑N ↓N` ahead/behind badges and the branch. A machine's tree now carries optional `session`, `worktree_of`, `branch`, `ahead` and `behind` per workspace (additive, no protocol bump; the API's `WorkspaceInfo` gains `branch`, `ahead`, `behind`). Search keeps a match's workspace, main repo, session and machine. A machine that does not send the fields keeps the folder grouping.
- Hub sidebar (`@muthuishere/klark-hub-ui` `Sidebar`) looks like the terminal spaces tree: agents under their folder with `├─ └─` tree lines. The search box is sticky and ranks as you type (exact, then prefix, substring, fuzzy), keeps each match under its folder, highlights the matched text, opens the top match on Enter and clears on Esc. With no search, the most recently opened agent comes first (a small list kept in the Sidebar's `store`). Props are unchanged (#72).
### Fixed
- Hub chat on a phone: opening an agent no longer visibly jumps while rows are measured (the list stays transparent until the bottom has settled, 300 ms at most), and the list no longer moves itself while you touch, wheel or coast through momentum scrolling. Scrolling up unpins at once instead of after 80 px.

## 0.12.0

### Added
- `@muthuishere/klark-hub-ui`: `HubPane`, the whole agent page (header, chat or terminal, composer) as one component over a `Transport`, with per-machine `canType`, `renderActions` and offline/read-only text; `Sidebar` gets a `belowHeader` slot. klark's own pane page uses it, so hosts such as the MCP Store console share one layout. Additive: existing exports are unchanged (#63).
- The npm package `@muthuishere/klark-hub-ui` is published on every release by OIDC trusted publishing (`.github/workflows/npm.yml`).
- Pasting an image into a local pane now saves it and pastes its path. With an image on the clipboard, ctrl+v (or your `remote_image_paste_key`) writes the PNG to `<state dir>/pastes/<date>/paste-<ms>.png` and pastes `@/that/path ` into the pane, so Claude, Devin and other agents that read files can open it. Config: `[paste] image_as_path = true` (default on) and `keep_days = 2` (older pasted images are deleted). Text pastes are unchanged, any failure forwards the original input, and `klark --remote` still uploads the image as before. macOS and Linux (Unix client) only for now; the Windows client is unchanged.
- Agent lifecycle (#58). The server records when each agent's state last changed: `klark agent list` shows a FOR column on a terminal (idle 3h12m; piped output stays JSON, `--json` forces it) and each agent carries `status_since` (unix seconds) and `status_seconds`. `--status idle|working|blocked|done|closed` and `--idle-for 3h` (30m, 3h, 1d, 90s) filter the list. When an agent's pane closes, or the agent exits, it is recorded in `agents-closed.jsonl` in the klark state dir (name, session, workspace, folder, agent kind, conversation id, time, reason `user`, `idle-close` or `exit`; pruned after 7 days; `[agents] keep_closed = "7d"` changes that). `klark agent list --closed` lists them (`-a` adds closed rows, STATE closed), and `klark agent resume <name>` opens a new workspace in the same folder and session and resumes the same conversation (claude, devin and the other agents that have a resume command; the rest start fresh and say so). `klark agent close <target>` closes an agent's pane and records it; `klark agent close --idle-for 3h [-a] [--dry-run] [--json]` closes every idle or done agent that long idle, never working or blocked agents, pinned agents or the agent running the command. `klark agent pin|unpin <target>` keeps an agent out of bulk and automatic closing (stored by session and agent name). `[agents] close_idle_after = "3h"` in config.toml (off by default) makes the server do the same every 5 minutes. New API method `agent.close`.

### Fixed
- macOS: test runs and sandboxes no longer add "klark" entries to Full Disk Access. The fixed dev-server copy (`klark-dev/dev-bin/klark`) is skipped whenever `XDG_STATE_HOME` is set, because tests point it at a new temp dir each time and every temp copy became a new denied entry.

## 0.11.10

### Added
- The hub shows OpenCode and Devin panes as chat, not as a terminal dump. The machine reads OpenCode 2's own store (`opencode.db`) like Devin's and Claude's logs: replies as markdown, thinking, tool cards with results, and turn errors such as an exhausted balance. When there is no store, new screen readers for Devin 3000 and OpenCode drop the banner, sidebar, composer and footers. Details: `docs/ux/hub-chat-opencode-devin.md`.
- `klark agent models <agent|type>` lists the models an agent can switch to (Devin: `devin models list --format json`; Claude: a configured list), and `klark agent model <agent> <model>` switches a running agent's model while keeping its conversation (#52). The agent is restarted on the same conversation with `--model <model>` (an earlier `--model` is replaced), which applies to that session only. Claude switches this way by default because its live `/model` also saves the model as Claude's default in `~/.claude/settings.json`, changing every future Claude session; `--live` types `/model <model>` anyway (idle agent, pane checked for the "Set model to" line, a model picker opening reported as `model_picker_open`) and warns about the saved default. `--live` and `--restart` together are a usage error. A type opts in with `switch_persists_default = true` in `models.toml`; types without it switch live when they have a switch command. Refuses while the agent is working unless `--wait`; a model missing from Devin's list is refused unless `--force`, one missing from Claude's list only warns. Other agent types are added, and the defaults overridden per field, in `models.toml` in the klark config dir (`models`, `list_command`, `switch`, `confirm`, `restart_args`, `switch_persists_default`, `{model}` placeholder).

### Removed
- The C# Blazor hub (`hub/`) is removed; the hub is the Go + React one in `hub-go/`. Gaps it does not cover yet are tracked as GitHub issues.

### Fixed
- A message sent from the hub to Devin now submits. The hub waits between the text and Enter, as `agent.prompt` does on the machine; Devin used to swallow the Enter as part of the paste.
- Devin chats no longer show injected context (compaction summaries, skill lists) as the person's messages, and command results drop Devin's "Output from command in shell …" header.
- `klark agent restart` picks the agent process its shell started when the agent runs a helper with the same name (Devin's `devin acp`), instead of refusing with `no_shell`.
- macOS: a klark built in a repo (`target/`, one per worktree) now starts its server from one fixed copy, `~/.local/state/klark-dev/dev-bin/klark` (debug and release builds alike), signed with the same identity. macOS ties Full Disk Access for a plain executable to its path, so every build folder used to add another "klark" to System Settings. Now one grant covers every repo build. Installed binaries are unchanged; `KLARK_DEV_SERVER_COPY=0` turns it off.

## 0.11.9

### Added
- Parent agents: an agent in a linked git worktree now has a parent, the live agent in that repository's main checkout (one in the same session wins over others). `klark msg ls` shows it in a PARENT column (shown when some agent works in a worktree: `session/agent`, `several (N)`, or `none`), and `--json` adds `parent` (or `parents` when several fit). `klark msg send parent "<text>"` sends to it from inside a worktree pane, and refuses with the reason (not in a worktree, no agent in the main checkout, or the candidates) instead of guessing. The klark skill maps "message the parent agent" to it.
- Durable tasks (#25). klark's `tasks.db` (SQLite, next to `messages.jsonl`, file mode 0600) is the single task store; callers such as dmcp keep no task rows. A task has a UUID v4 id (or the caller's own, which doubles as an idempotency key: the same owner, agent and prompt return the existing task, anything else is `task_conflict`), an owner, from/to and the agent's stable id (its CLI conversation id), parent and correlation ids, a status (`queued`, `running`, `blocked`, `done`, `failed`), a progress note, a result (capped at 64 KB, `truncated`) or error, `answered_by`, `source` (`agent`, or what the creator collected, e.g. `screen`) and created/updated/started/finished times. `klark task create` queues one; `klark msg send --task <id|new>` delivers it framed `[task <id>]` (running; `blocked` when the agent waits on a person; never typed twice); the addressee answers with `klark msg reply --task <id> "<result>"` (done) and may post `klark task progress`. The creator may finish a task the agent never answered (`task update --status done --from <creator> --source screen`). `klark task get/list/wait/events` read it, with `--owner` scoping (another owner's task reads as not found), and `list --status --from --parent --correlation` lets a restarted caller recover its queue. Every change is a line in `tasks.jsonl` without prompts or results (for `klark feed --follow`); finished tasks are pruned after 30 days (`klark task prune`). `--json` errors carry a code; an unknown id exits 1, a wait that times out 124. Tasks go to agents on this machine for now. `msg send/reply/log` without `--task` are unchanged.

### Fixed
- An unknown key in a hook (`[[hooks.start]]` / `[[hooks.stop]]`), such as one a newer klark added, is now ignored with an "unknown config key" warning instead of failing the whole config.toml. klark 0.11.6 and 0.11.7 refuse such a key, and the file then loads as defaults: every setting, not only hooks. So the `notify` key from 0.11.7 blanks a 0.11.6 client or server until it is updated. When the jobs → hooks tab finds no hooks and the config has a problem, it now names the problem and the klark version instead of "no hooks".


### Changed
- Links in panes underline when the mouse is over them and open on a plain click; Ctrl+click still works. A click that is not on a link is unchanged.
- Agents are named automatically. An agent pane that has no name gets one from the folder it works in (for a linked git worktree, the worktree's folder): lowercased, other characters turned into `-`, at most 32 characters, prefixed with the agent kind when it would not start with a letter, and `-2`, `-3`, … when another pane already uses it. `klark msg ls` addresses now say which agent is which (`laptop/work/klark` instead of `laptop/work/w6:p1`). A name set with `klark msg name`, `klark agent rename` or `agent start --name` is never replaced, and clearing a name (`klark agent rename <target> --clear`) keeps it cleared until that agent leaves the pane. Pane ids still work as targets everywhere.
- `klark msg ls` shows each agent's folder (`~`-shortened), whether it is the `main` checkout or a `worktree <name>`, its branch, and its terminal title (what it is working on). `--json` adds `cwd`, `checkout`, `branch` and `title`; `klark agent list` adds `checkout`, `worktree` and `branch`. Existing fields are unchanged. Through the hub, `--local --json` is what a linked machine answers, so these fields also reach other machines' listings.
- The klark skill lets agents message other agents on their own when their work needs it (asking for a review, handing off, reporting back), only panes `klark msg ls` lists (running a coding agent), never a plain shell, server or editor, and to ask the person when two agents still fit. `klark feed` stays user-initiated.
- Windows: klark's agent hooks are now small `.cmd` files that run `klark.exe` (`klark integration hook <agent>`), with no PowerShell; the JSON is read in Rust. Each agent's config runs the hook by its short (8.3) path, which works from cmd.exe, PowerShell and Git Bash (where Claude Code runs hooks); if a config folder has no such path free of spaces and special characters, install says so instead of writing a broken hook. Old PowerShell hooks, and the config entries that ran them, are replaced on the next install or update.
- klark now has its own version line. This release series starts at 0.10.0 and no longer follows herdr's number (the old `0.9.5.N` meant "herdr 0.9.5 plus patch N"). The herdr commit klark is based on is recorded in `vendor/upstream.json`.

### Added
- `klark agent restart <target>` unsticks an agent: it stops the agent (SIGTERM, `--kill` for SIGKILL after `--timeout`) and starts it again in the same pane on the same conversation, so whatever was queued in its input goes away while its context, files and worktree stay. Claude Code keeps its launch flags (`--dangerously-skip-permissions`, `--model`, ...); other agents get their resume command and the dropped flags are reported. Refuses, unless `--force`, while the agent shows a dialog or runs a git, deploy or install command; always refuses without a conversation id, without a shell under the agent (the pane would close), or from inside the agent itself. Messages delivered since its last reply are returned as `possibly_unhandled` and told to the resumed agent in one `[klark restart]` notice; `--notify-senders` asks their senders to resend. Each restart is recorded in the message log (`restart:restart` / `restart:soft`, who, why). `--soft` only presses Escape: the current turn stops and Claude Code runs its queued messages next. Client-side, so it works against a running 0.11 server. macOS and Linux (`--soft` everywhere) (#30).
- The jobs panel (global menu → jobs) answers the mouse: click a row to select it, the `feeds`/`hooks` tabs to switch, and the footer's actions (start, stop, restart, refresh, settings, close) as buttons. Clicking the selected row again, `l` or Enter opens its log: a new tab `log: <name>` that follows the output live (`klark hooks logs <name> -f` for a hook such as dmcp, `klark feed logs <id> -f` for a feed). Closing that tab stops only the watching. The hooks tab shows the selected hook's log file.
- `klark feed logs <id> -f` follows a feed's log.
- klark adds its hook to your agent CLIs by itself. Once per start, on the local machine, it installs klark's integration for every agent CLI it finds without one, and updates outdated ones, so agents resume after a restart with no `klark integration install`. A hook you remove is not added again (`<state>/integrations-auto.json` remembers). A failure opens settings → integrations. An agent that is on PATH but has never run (no config folder yet) is skipped until a later start. Turn it off with `[advanced] auto_install_integrations = false` or `KLARK_NO_AUTO_INTEGRATIONS=1`. On macOS, Linux, WSL and Windows.
- `klark stats [--json]` shows memory and CPU use of the klark server, the host (memory, load, CPUs) and each agent pane (resident memory and CPU of the process tree under its shell). It is backed by the new read-only API method `system.stats`, which the hub can also call through a linked machine. A number the OS cannot give is left out; CPU is the share of one core since the previous call.
- `klark feed`: a background command's new output goes to your agents, with no pane and no loop of the agent's own. `klark feed add <agent> "<instruction>" --stream "<command>"` (a command that keeps running, e.g. `tail -n0 -F app.log | grep --line-buffered ERROR`), `--follow <file>` (lines appended to a file, rotation and truncation followed) or `--poll "<command>"` (run every `--interval` seconds; only what is new is sent, `--diff lines|unified|"<script>"`). A message reaches an agent only when it is idle, at most one per `--message-gap` (default 30 s), at most 4 KiB (`klark feed batch` prints the rest), framed as untrusted data, and never over the user's unsent typing. `--filter "<command>"` judges a batch first (e.g. a `jevx` call) so a dull one costs no agent turn. Several agents share one command; `feed list`, `show`, `logs`, `leave`, `stop`, `start`, `agent add|remove`; defaults in `[feeds]` (`klark feed set`, a Feeds settings tab). Feeds survive a server restart and a reboot, and stop themselves after too many messages in an hour or 7 days of nothing to say. A Feeds entry in the global menu lists them, with stop and start. Local only: nothing goes through the hub. Not yet on Windows (needs the named pipe client). The klark skill teaches it (ADR 0015).
- The klark skill is now a folder: a short `SKILL.md` plus `references/operations.md`, `messaging.md`, `feed.md` and `hub.md`, read only when needed. `install.sh`, `install.cmd` and `install.ps1` install it right away (`klark --install-skill`; `klark server` still keeps it current, and removes references an older release shipped). `klark --skill <name>` prints one reference. The skill also goes to Claude Code's `CLAUDE_CONFIG_DIR` profile, when set.

### Fixed
- `agent.prompt` (`klark agent prompt`, `klark msg send`, dmcp) no longer presses Enter into a dialog. It checked for a blocked agent only before typing; the agent could raise a dialog (a tool-permission prompt) during the 0.3–1.5 s between the text and Enter, and Enter then picked the dialog's highlighted answer, usually "Yes". Now, immediately before Enter, klark checks again: the app's current state for the pane (hook reports and screen detection) and a fresh scan of the screen for a live dialog, after reading everything the agent has already written (on Windows, as far as the reader has got). If the agent is now blocked, Enter is not sent and the request fails with `agent_blocked`; nothing else is typed into the dialog. A prompt that was queued behind it gets the same check before its text is typed, and is refused with nothing typed. The prompt text stays unsent in the agent's input and the next accepted prompt erases it first. The person's draft that klark lifted out is returned as `unsent_draft` in the error (`klark msg` includes it in its error) instead of being typed into the dialog. The up-front check also scans the screen now, not only the last published state.

## [0.9.5.6] - 2026-11-12

### Added
- `klark session import-herdr` brings the current folder's herdr workspaces (from `~/.config/herdr`, read-only) into a klark session named after the folder. The newer file wins: an existing klark layout is replaced only when herdr's is newer, and the old one is kept as `session.json.bak-before-herdr-import` (`--force` replaces regardless). `klark session export-herdr` writes a klark session as a herdr `session.json`. Both use the shared version-3 format; the newer herdr app/core has no such file.
- Windows: the release now has `klark-windows-x86_64.zip` with Microsoft's modern ConPTY beside `klark.exe` (Windows' own ConPTY drops the replies agents send back to the terminal); `install.cmd` uses it and falls back to the bare `.exe`.
- On macOS, the first interactive launch tells you once, when Full Disk Access is missing, how to grant it so macOS stops asking for each folder and volume separately.

## [0.9.5.5] - 2026-11-10

### Added
- One-line install: `curl -fsSL https://muthuishere.github.io/klark/install.sh | sh` (or `wget -qO- … | sh`) on macOS and Linux, and `install.cmd` on Windows (one `curl` line in Command Prompt; see the Install page). They pick the right build from the latest release, check its sha256, install without admin or root and fix up PATH. The docs have a new Quick start page.
- `klark server` installs and keeps up to date the klark skill for your agents. It writes `skills/klark/SKILL.md` under `~/.claude` (Claude Code) and `~/.agents` only when those folders already exist, replaces only a klark skill file, and leaves every other skill alone. What it installed is recorded in `~/.config/klark/versions.txt`; the skill is rewritten only when the klark version changes.


### Changed
- The release version now comes from the git tag (`v0.9.5.5` is `0.9.5+5`) instead of being typed into the build, and is what `versions.txt` records.
- Docs: the skill and messaging pages describe the auto-install and the messaging options.

## [0.9.5.4] - 2026-11-10

### Added
- Hub: long chats stay fast. Only the messages near the screen are in the page; older ones load as you scroll up, without the view jumping, and scrolling back to the newest drops them again. Find-in-page now searches the messages on screen only.
- Hub: messages you send from the hub carry a short note asking the agent to give file paths as absolute paths, so the hub can link them to a preview. The hub chat hides the note; the terminal shows it. Change it with `Hub:AgentNote` (`Hub__AgentNote`); empty turns it off. Slash commands never get it.
- Hub: each agent in the list shows its name (`claude`, `devin`, `codex`, `agy`) before the machine and folder.
- Hub: type `/` in the message box of a Claude Code or Devin pane (and Codex, agy, Gemini, OpenCode, Cursor, Copilot, Grok) for a command list; pick with Up/Down and Tab or Enter, or tap. Lists come from each agent's own docs; agents without a documented list get no popup.
- Hub: a slash command's answer shows in the chat. Claude's `/context`, `/mcp` and `/model` output appears as a code block under the command. For Devin and other agents, the hub captures what the command printed on screen.

### Fixed
- `klark --session` with no name now creates or attaches a session named after the current folder, the same as `klark -s`. It used to fail with "missing value for --session".
- "What's new" in the terminal shows klark's own release notes (carried inside the binary). It used to show notes left over from herdr.
- Hub: the theme you pick now stays when you switch to another agent. It used to fall back to the default.
- Hub: opening a file under `/tmp`, `/var` or `/etc` from a pane whose folder is `/private/tmp` (macOS) no longer fails with "outside the pane's folder".
- Hub: agy replies show code as highlighted code blocks with its indentation kept.
- Hub: Codex panes no longer show the empty prompt box and footer as a message from you, nor the start-up banner, greeting or "Model changed" note.
- Hub: agy panes no longer show the logo banner or the account email, and its reply is no longer merged into your message.

## [0.9.5.3] - 2026-11-09

### Added
- `klark msg send --all` messages every other agent in this session, and `--all-sessions` every other agent on the machine. `klark msg ls` includes agents in git worktrees. All options: [docs/messaging.md](docs/messaging.md).
- `klark msg send --wait <secs>` waits until the agent is idle before sending, and fails if it is still busy when the time runs out.
- Hub themes: Paper (the default), Teal, Indigo, Forest, Dusk, Term and Term dark. Pick one from the account menu; the choice is saved per browser. The same five new themes are in the klark TUI, with a theme item in the klark menu.
- Hub branding: `Hub:Brand:Name`, `Hub:Brand:Tagline` and `Hub:Brand:Logo` (or `Hub__Brand__*` in Docker) set the hub's name, tagline under the name, and logo/tab icon.
- `klark hub connect` runs in the background (log in `hub-<name>.log`; `--foreground` to stay attached). `klark hub stop` ends it.


### Changed
- An image picked in the hub is uploaded to the machine and shown as an attachment. It goes to the agent with your next message, or on its own if you send with no text. It used to be sent the moment you picked it.
- The hub you connect to becomes the default, and klark keeps one hub connection at a time: connecting to one stops the background connection to any other.
- The hub's message box is disabled, with a note, while the machine is offline or disconnected.

### Fixed
- A `klark msg` message never mixes into what the person is typing. Their draft is lifted, the message is sent on its own, and the draft is put back unsent. Long messages wait longer before Enter, and a prompt that didn't submit is entered again.
- Copy works on code blocks in the hub.
- The hub's default-password banner hides after 5 seconds.

## [0.9.5] - 2026-10-14

This is a hotfix release for v0.9.4. See the v0.9.4 notes for the full feature release: https://github.com/herdrdev/herdr/releases/tag/v0.9.4

### Fixed
- Prefix shortcuts work again when the terminal sends the next key as plain text. This affected Tern, Chinese, Japanese and Korean input methods on macOS, and Ghostty `text:` keybinds that send the prefix and a key together. Workspace navigation had the same problem. (#5255)
- Codex sessions no longer start with a "clamping Interrupt hook timeout" warning. Herdr no longer installs Codex turn hooks, and Codex status comes from screen detection again. Run `herdr integration install codex` to update. (#5246, #5278)
- Claude Code questions show as blocked in named sessions. (#4573, #5192)
- On Windows, plugin panes start even when a folder on `PATH` has the same name as the plugin's program. (#5267, #5269, thanks @JJLiebig)
- On Windows, Claude Code session tracking works when the user folder name contains non-ASCII characters, such as Korean. (#5253, #5270, thanks @JJLiebig)
- Adding a Windows machine no longer prints raw PowerShell progress output. (#4639, #5282, thanks @JJLiebig)

## [0.9.4] - 2026-10-13

### Added
- `herdr plugin update` updates plugins installed from GitHub, all at once or by name. Running plugin panes keep working on their old files, and new runs pick up the update without a config reload. Locally linked plugins are left alone. (#4245, thanks @JJLiebig)
- Windows notifications stay in Notification Center. Clicking one jumps to its pane and brings the terminal window forward. (#4773, #4803, thanks @JJLiebig)


### Changed
- An elevated Windows server now only accepts administrator clients by default. To let normal clients from the same account in, set `[server] allow_unelevated_clients = true` or start the server with `--allow-unelevated-clients`. Permission errors now say how to fix them, and sessions you can't reach show as unavailable instead of stopped. (#4717, #4769, #4777, #4779, thanks @JJLiebig)
- On Linux and macOS, closing the shell that started Herdr no longer stops the server. Scripts that stopped Herdr with `SIGHUP` should use `herdr server stop` or `SIGTERM`. The server log now says why the server stopped. (#4920, #4965)
- With mouse capture on, plugins that handle a link get first pick when you click it. Turn capture off to use your terminal's own link shortcuts, like Command-click on macOS. (#4874, #5064, thanks @JJLiebig)
- Antigravity and Grok count as idle once they are back at their prompt, even if their own background tasks or subagents are still running. (#3530, #4735, #4959)
- Ctrl+Shift+letter reaches plain shells as the Ctrl key, like in Alacritty and WezTerm. Super, Hyper and Meta shortcuts no longer type escape-code junk into apps that can't read them. (#4356, #5017)

### Fixed
- Restarting a Mac or shutting down Windows keeps your agents' sessions. Herdr saves before the system starts closing apps, so agents come back where they were. (#4414, #5013, #5057, #5092, thanks @JJLiebig)
- Session saves are written to disk before they replace the old file, so a crash or power cut can't leave an unreadable save. (#5150, #5152, thanks @JJLiebig)
- The server keeps running when the machine runs out of processes or threads, instead of taking every pane down with it. (#3324, #4958)
- An out-of-range workspace number returns `workspace_not_found` instead of crashing the server. (#5096, #5171)
- Suspending an agent with Ctrl+Z and bringing it back with `fg` keeps its name and saved conversation. (#1647, #4964)
- Restoring a session stays responsive when a checkout's Git data is slow or missing. Worktree groups survive checkouts that are temporarily unavailable, and opening the same repository twice no longer nests one workspace inside the other. (#4926, #4736, #4945, #4770, #4772, thanks @minatoaquaMK2 and @JJLiebig)
- Closing a workspace's only pane asks first, like closing its last tab already does. Turn this off with `ui.confirm_close = false`. (#5143, #5173)
- Ctrl shortcuts like Ctrl+W work on non-Latin keyboard layouts such as Russian, Greek or Hebrew. Latin layouts and AltGr characters keep their normal meaning. (#1079, #4961)
- Accent keys and AltGr shortcuts work on Windows. (#4688, #5021, thanks @JJLiebig)
- Shift+Enter and other enhanced keys keep working after the outer terminal resets, for example after VS Code's Reload Window. (#4985, #5088)
- Quick Escape taps work on macOS with WezTerm's Kitty keyboard mode. (#1266, #5089)
- Kitty keyboard apps get key releases and F1, F2 and F4 correctly, and Backspace works when the terminal sends Ctrl+H for it. (#4184, #4403, #3244, #5017)
- Keyboard and terminal color replies no longer leak stray characters into pane input, and a half-finished color reply no longer freezes typing. (#4856, #4025, #5052, #5017, #5087)
- Fish no longer repeats prompt fragments while you resize a pane. The same problem with zsh and Powerlevel10k is still open, waiting on a Ghostty fix. (#3672, #4977)
- Apps that ask for pixel mouse coordinates get them, and clicks land in the right place on terminals that only report cells. (#4750, #3675, #5017, #4971)
- Turning off Kitty graphics makes panes stop advertising image support, so apps fall back to text. (#4978, #4979)
- Typing shows up faster, especially in PowerShell. (#4884, #5149, thanks @JJLiebig)
- Big sessions use less CPU on busy agents and idle shells, hidden panes use less memory, and Windows panes need fewer threads. (#4506, #5083, #4845, #4847, #4849, #4850, #4873, #5085, #5091, thanks @JJLiebig)
- New workspaces, tabs and splits start their shell at the right size instead of borrowing another pane's size. (#4419, #4873)
- Forwarded SSH agents are no longer contacted every second, which could eventually break SSH and Git authentication. (#4931, #4962)
- Sidebar width, collapsed groups and agent sorting on remote machines survive reconnects. Switching workspaces quickly while changing machines no longer gets canceled. (#4364, #5019, #4536, #5061, thanks @minatoaquaMK2 and @JJLiebig)
- The sidebar collapse button stays clickable when the agent list has a scrollbar. (#4692, #4734, thanks @minatoaquaMK2)
- The welcome screen shows your configured prefix. (#4745, #4747, thanks @JJLiebig)
- Ctrl+[ leaves workspace navigation. (#1431, #2340, thanks @qaz74107410)
- Keybindings that use `+` survive config reloads, and `/` opens Go To search on layouts where it needs Shift. (#4960, #4963, #4983, #5090, thanks @minatoaquaMK2)
- Pasting from WezTerm on Windows into remote panes no longer types encoded key data. Copying no longer adds duplicate clipboard history entries, and closing a pane no longer hangs on a pending Enter. (#4725, #4730, #4709, #4872, thanks @JJLiebig)
- Windows shells started through Scoop or 32-bit wrappers keep their working directory in new tabs and after restarts. (#4472, #4749, #5062, thanks @JJLiebig)
- Windows ARM64 machines can be used as remote hosts through the x64 build, on a best-effort basis. (#4752)
- Codex reports finished turns through its integration when started with `--no-daemon`, its startup update screen shows as blocked, and Codex and Pi status is recognized in more cases. (#4507, #4811, #4756, #5174, thanks @JJLiebig)
- Antigravity permission, question and workspace-trust dialogs show as blocked, and its thinking spinner shows as working. (#3871, #3419, #3530, #4959)
- Hermes started through its Python installer is recognized, and installing or removing its integration keeps your YAML plugin list intact. (#4910, #4909, #4911, #4984, thanks @minatoaquaMK2)
- On macOS, `pane run` and `agent start` refuse commands too long for a shell that is still starting, instead of silently cutting them off. (#4950, #4988, thanks @minatoaquaMK2)

### Removed
- The experimental `HERDR_WINDOWS_INPUT_BACKEND=crossterm` setting is gone. Windows always uses its native console input. (#5017)

## [0.9.3] - 2026-09-29

This is a hotfix release for v0.9.2. See the v0.9.2 notes for the full feature release: https://github.com/herdrdev/herdr/releases/tag/v0.9.2

### Fixed
- Terminal shortcuts that send Escape followed by a key work again in panes. On macOS, Option+Left/Right and Option+Backspace from Ghostty's defaults or iTerm2's Natural Text Editing preset move and delete by word again, instead of typing `b` and `f` or deleting one character. Escape-based Shift+Enter bindings insert a newline in Claude Code instead of submitting. Clicking a pane still doesn't send a stray Escape. (#4751)
- Alt+[ followed quickly by another key no longer merges into a different key. (#4751)

## [0.9.2] - 2026-09-29

### Breaking Changes
- The Herdr-specific pane graphics API is gone. `pane.graphics.info`, `set`, `clear`, and `stream` now return `unknown_method`. Apps show images by writing standard Kitty graphics to their terminal, which Herdr renders natively. (#4561)

### Added
- Agents can report their own resume command. Herdr then reopens their exact session after a server restart, with no built-in integration needed. Self-reported agents are also cleared once their pane is back at an idle shell. The new [Add Herdr support to your agent](https://herdr.dev/docs/add-herdr-support/) guide covers state, resume, and release for agent authors. (#4687)
- Use more than one prefix key: `prefix = ["ctrl+space", "ctrl+s"]`. Every entry enters the same prefix mode, and `prefix+?` lists them all. (#4653, thanks @JJLiebig)
- Go To shows every agent and terminal as its own row, grouped by workspace, with its status and path. Left and Right jump between workspaces. (#4384)
- Bind `keys.clear_pane` to clear the focused pane's screen and scrollback while keeping the current prompt line. It is unbound by default and leaves full-screen apps such as Vim alone. (#4383)
- `herdr machine status` checks saved machines without prompting. `herdr machine reconnect` finishes SSH authentication, including MFA, in your terminal. Open clients recheck failed machines every 30 seconds, so no restart is needed after fixing a connection. (#3763)
- Interactive `machine add` finds the Herdr sessions already running on the host and lets you pick one. `--label` is optional; the machine is named after its SSH host. (#4204, #4678, thanks @JJLiebig and @dhh)
- `terminal session control` accepts `terminal.mouse` events, so bridge clients can click buttons in apps that enable mouse reporting. (#4685)
- Restored agents start one at a time, 100 ms apart by default, instead of all at once. Change the spacing with `[session] startup_per_agent_delay_ms`. (#4102, thanks @JJLiebig)


### Changed
- Images render faster and more reliably. Local Ghostty receives image data through temporary files instead of terminal output. Popups and notifications crop images around themselves instead of hiding them. Images that scroll out of view stay loaded, so scrolling back no longer resends them. (#4561, #4652, #4686)
- SSH connections request compression. On slow links, remote panes catch up after scrolling in a fraction of the time. (#4340)
- Scrolling output on saved machines sends only the rows that changed, cutting bandwidth for build logs and streaming agents. Older clients and servers keep working with the previous format. (#4711)
- New panes set `TERM_PROGRAM=herdr` and `TERM_PROGRAM_VERSION`. They no longer inherit terminal session IDs, such as iTerm2's, or Claude Code session markers from the terminal that started the server. (#4104)
- Windows panes default to PowerShell 7 (`pwsh`) when it is installed, falling back to Windows PowerShell. An explicit `default_shell` still wins. (#4297, thanks @JJLiebig)
- Closing the last tab of a workspace now asks for confirmation. (#4379, #4409, thanks @minatoaquaMK2)
- Event subscriptions deliver bursts in full. A reader that falls too far behind now gets an `events_lost` error instead of silently skipping events. (#4178, #4225, thanks @minatoaquaMK2)
- On Unix, sending `SIGWINCH` to a Herdr client re-reads the host terminal's colors, so theme switchers that change colors without a light/dark notification can refresh panes. (#4349, thanks @dhh)

### Fixed
- Saved layouts survive host shutdown and failed restores. On Linux with logind, Herdr saves before the system shuts down. Every platform keeps up to 48 layout snapshots in `session-snapshots/` for manual recovery. (#4320)
- Clicking a pane no longer sends a stray Escape that interrupts a working agent. (#3480)
- An agent's first task now counts as done, even when it started with a prompt. Startup, restored sessions, and Pi's `/new` no longer fire false done notifications. Hook-reported status survives live handoff. (#3338, #3990, #3916)
- The server uses far less CPU with many populated panes. The navigator, pane splits, and named targets stay fast in large sessions, and bursts of external events no longer stall rendering. (#4506, #4546, #4426, #4669, #4670, #4671, #4672, thanks @JJLiebig and @minatoaquaMK2)
- Apps that use synchronized output no longer show torn frames while you type. The cursor no longer flickers during status redraws or jumps around an idle Codex on Windows. (#2968, #4303, thanks @JJLiebig)
- The API socket keeps accepting connections after a transient error, so CLI commands and live handoff no longer fail while the server keeps running. (#4601)
- Slow Git operations during worktree lookups no longer freeze typing. (#4492, thanks @JJLiebig)
- `worktree open` no longer takes over the repository's own workspace, so removing the worktree no longer closes it. (#4293)
- Forwarded SSH agents keep working in remote panes after a reconnect. Repeated `--machine` commands open far fewer SSH connections. (#1931, #4252)
- OpenCode V1 panes stay working or blocked while their subagents run. An existing registration in `tui.json` is respected instead of regenerating `tui.jsonc`. (#1362, #4240)
- Codex is no longer reported idle during active output, its mention popups are recognized, and remapped interrupt keys no longer break detection. (#4507, #4196, thanks @JJLiebig and @unmanbearpig)
- Kiro approval prompts are reported as blocked. Grok idle panes settle with custom or disabled OSC titles. (#4203, #4372, #4333, thanks @vinayshah1998)
- Droid's scrollback clears are honored, so its welcome header and old transcript no longer repeat. (#4432, thanks @factory-ain3sh)
- Copy mode stays active while output continues and a movement key is held. (#3812, #4281, thanks @marcomayer)
- Ctrl+Shift+letter keeps Shift in panes that have not enabled enhanced keyboard input, so Ctrl+Shift+C no longer arrives as Ctrl+C. (#4581, #4597, thanks @factory-ain3sh)
- Mouse reports split across reads no longer leak into the shell after a focus switch over SSH. (#4630)
- Windows: multi-line pastes into Claude Code no longer submit at the first newline, and Shift+Enter is preserved. Mouse capture survives focus changes and resizes, Ctrl+Win no longer opens prefix mode with a `ctrl+space` prefix, and remote clipboard image paste works again. (#4251, #4284, #4470, #4314, thanks @JJLiebig)
- Windows: npm-installed OMP and agents launched through hardened runtimes are detected. `machine add` against a Windows host no longer fails as "not ready for saved machines." (#4313, #4579, #4309, thanks @JJLiebig)
- The navigate-mode workspace highlight is visible with `theme = "terminal"`. Session navigator search matches words independently. The sidebar reveals agents selected by cycling or shortcuts. (#4300, #4408, #4273, #4535, #4355, thanks @minatoaquaMK2)
- `session attach` without a terminal explains the problem instead of leaving a new session running. (#4393)
- Socket error responses keep the original request ID, including subscription setup errors. (#4344)
- `plugin install` accepts options before the repository. (#4446)
- Windows panes pick up the host terminal's light or dark colors from the start, so apps no longer default to dark mode inside a light terminal. (#1530, #4369)
- After `herdr update`, Herdr lists which running servers are still on the old version, with the exact commands to restart each one, and reminds you to update your saved SSH machines.

## [0.9.1] - 2026-09-16

### Added
- Control agents, panes, workspaces, and worktrees on saved SSH machines with `herdr --machine <label-or-id>`. Commands use the saved machine's session without needing an open Herdr window. Update Herdr on both machines to use CLI forwarding; failed remote commands never fall back to Local. (#3918)
- Connect to Windows SSH hosts from Linux, macOS, or Windows. Interactive setup can install or update the complete Windows package after confirmation; background reconnects never install updates. (#3651, #3701, #3661, #3687, thanks @JJLiebig)
- Edit names, filters, and search text at the cursor instead of only at the end. Herdr inputs now support character and word movement, Home/End, deletion, and familiar Ctrl+A/E/K/U/W/Y shortcuts, including Unicode text. (#1803, #3698, thanks @markjaquith)
- Added Letta Code detection and native conversation restore, including default conversations. Its experimental integration is installed through `herdr integration install letta`, not the Settings integration list or JSON integration API. (#3106, #3107, thanks @just-cameron)
- Hold Ctrl over a link to highlight it before opening it. Wrapped URLs and OSC 8 links remain clickable even when their beginning or end is outside the viewport. (#1282)
- Sidebar token rules can now hide matching tokens and their separators with `hide = true`; rows disappear when no tokens remain. (#3925)


### Changed
- Workspace keyboard navigation now spans connected machines in sidebar order, with a visible highlight before Enter switches machines. Collapsed machine and worktree groups remain navigable without accidentally sending actions to the wrong machine. (#3754)
- Experimental live handoff can now transfer more than 64 panes when the sending server includes this update. An older running server still has its old limit for the first upgrade; this does not change update installation order or make live handoff non-experimental. (#3393, #3411, thanks @kataokatsuki)
- On Linux and macOS, terminal observers that stop accepting output are disconnected after 30 seconds without write progress. Their pane and other clients keep running; an interrupted stream may end without a final close record. (#3612)
- Windows terminal cleanup now explicitly resets mouse-reporting modes. The remaining standalone Git Bash detach report in #3748 is still under investigation; do not treat this release as a confirmed fix for that report. (#4055, thanks @JJLiebig)

### Fixed
- Remote typing, switching, and popup interaction no longer resend the entire pane screen for small changes. Busy SSH sessions use less bandwidth, and idle attached clients avoid unnecessary redraw work. (#3769, #3745, #3822)
- A stalled SSH machine no longer traps the client away from Local. Clicking a local workspace or agent cancels the unfinished remote switch, and a recovered remote workspace refreshes without an away-and-back selection. Stale screens from before a reconnect are not reused. (#3903, #3842)
- Idle SSH connections use less CPU without losing final output. Repeated connection failures back off instead of reconnecting rapidly, and supported idle bridges clean up without stopping remote panes. (#3728, #4083)
- Large pastes no longer disconnect the client with an output-queue error. (#3833)
- SSH setup now shows authentication instructions and useful errors, including Tailscale login URLs and host-key failures, rather than appearing to hang or only reporting a lost connection. `machine add` also accepts options before the SSH target. (#3606, #3731, #3883)
- Machine and worktree groups collapse correctly without changing the selected workspace. The sidebar respects workspace row gaps, stays stable during resizing, and reveals newly focused workspaces. (#3778, #3738, #3817)
- The agent list keeps its scroll position when switching machines. Current-workspace and current-tab filters distinguish identical IDs on different machines. (#3937, #4101, #3732, thanks @minatoaquaMK2)
- Background machine activation no longer resizes another client's focused pane. Window titles follow each client's own view rather than another client's selection. (#3744, #4091, #4130, thanks @JJLiebig)
- `agent focus` and `pane move --focus` now move attached clients to the requested pane. Moving without focus no longer leaves a client following a deleted tab or later unrelated focus changes. (#3760, #4153, #4171, thanks @minatoaquaMK2)
- Creating a worktree focuses its new workspace again. Partially failed worktree removals can be retried, and worktrees with submodules offer an explicit forced-removal choice rather than failing without a recovery action. (#3766, #3314, #1797)
- Temporary worktree-action error banners expire instead of remaining on screen indefinitely. (#1827, #4063, thanks @JJLiebig)
- The last tab remains fully visible when the tab strip overflows, and the session navigator once again draws connected tree branches. (#4151, #3843)
- Muted sidebar and tab labels remain readable on dark themes, including Windows Terminal. (#2692, #4062, thanks @JJLiebig)
- Mouse drag and copy-mode selections stay active while output continues, even when part of the selection is outside the viewport. Copying uses the current text in the selected range. Selection repainting also avoids building up a backlog of mouse movements. (#3841, #3895)
- Double-click selections remain visible with automatic copy disabled. Holding the second click and dragging extends by whole words, and token selection stops at CJK punctuation. Host selection colors remain visible on transparent backgrounds. (#3847, #1836, #3706, #3798)
- Scrolling no longer combines mismatched terminal snapshots or leaves stale wrapped rows in fullscreen applications such as Neovim. Alternate-screen history reads preserve content across changing headers and scrollbars. (#3900, #3329, #3979)
- Local Kitty graphics keep their direct transport after the first image. Popups and notifications hide only overlapping image placements; uncovered images remain visible. (#3785, #4081)
- Pixel mouse coordinates work independently of image rendering and use the terminal's integer cell size, preventing clicks from drifting across the screen. (#3295, #4140, thanks @JJLiebig)
- Function keys F1–F12 are recognized in Kitty keyboard reports, and F1–F4 also work with parameterized reports from terminals such as foot. (#1809, #2378, #4067, thanks @ashokDevs and @JJLiebig)
- WezTerm control-key reports now preserve Enter, Backspace, Tab, and Escape. Cmd/Super-modified input reaches pane applications with its modifier intact. Modified Enter stays compatible with panes that have not requested enhanced key encoding. (#3589, #3710, #4103, #4110, thanks @minatoaquaMK2)
- Mouse reports split across delayed reads no longer leak their trailing bytes into pane input. Clients reassert mouse reporting after terminal reconnects. (#3911, #4079, thanks @JJLiebig)
- Saved sessions that cannot be loaded are preserved before replacement, rather than silently overwritten. Recovery copies are kept in `session-backups/`; failed preservation leaves the original untouched. (#4125)
- Deleting a session now requires its exact name, including case, on case-insensitive filesystems. Names beginning with a hyphen can be passed after `--`. (#3819, #4233, #3220, thanks @minatoaquaMK2)
- Newly started macOS servers retain access to user lookup and DNS across logout. Existing affected servers need a full session restart; live handoff cannot repair their inherited service context. (#4100)
- Linux process discovery stays responsive around stuck WSL agents and avoids repeatedly scanning an ever-growing process tree. (#2179, #3621, #3674, thanks @dark2momo and @caner-akca)
- Linux desktop notifications identify Herdr as their source. (#3638)
- `pane split` without a target now splits the calling pane when invoked inside Herdr, rather than another client's focused pane. Explicit targets keep their existing behavior. (#4123)
- Live agent names survive temporary process-detection uncertainty instead of leaving an active agent unreachable by name. (#3225, #3574, thanks @caner-akca)
- Windows Codex prompts reliably submit after pasted text instead of losing Enter, including long prompts. (#3187, #3961, thanks @JJLiebig)
- OpenCode V2 reports lifecycle state from the pane displaying the conversation, so shared servers do not mix up panes. Completed and interrupted turns return to idle, while pending permissions, forms, and failed executions remain blocked. V1 remains supported; restart OpenCode after installing the updated integration. (#3757, thanks @markjaquith)
- Codex stays working with static titles, animations disabled, and queued follow-ups. Composer sparkles and old confirmation text no longer make an idle pane appear blocked. (#4092, #4099, #3988, thanks @minatoaquaMK2)
- Claude Code's Unicode activity spinner and Pi's working border are recognized correctly. Cline launcher detection and idle-state reporting are more reliable. (#3949, #3629, #2396)
- Pi records native session paths on Windows. Nested OMP processes no longer replace the parent pane's resumable session, and Windows Kimi npm shims are recognized. (#3726, #2593, #3994, #3317, #4053, thanks @JJLiebig)
- Grok updates its restore reference after `/new`, and its imported Claude-compatible hooks no longer overwrite that reference. Reinstall the Claude integration to adopt the narrower hook matching. (#2681, #4018)
- Integration configuration updates preserve existing files when writes fail. Hermes installation also preserves valid YAML when enabled plugins use an inline list. (#3970, #3839, #4056, thanks @JJLiebig)
- Plugin registry writes preserve symlinks. Plugins keep using the running server's compatible binary after a client-only update, and manual pane navigation emits focus events again. (#3922, #3824, #4077)
- Config files containing a UTF-8 BOM load and save correctly. The default config places `ui.accent` in the right table. (#3678, #3962, #2697, thanks @JJLiebig)
- Windows local and SSH input preserves Alt combinations, Ctrl+S, and enhanced keyboard text instead of dropping keys or inserting garbage. Remote dead-key input no longer adds an extra base character. (#3702, #3910, #3932, #3948, #4133, #4148, thanks @JJLiebig)
- Windows mouse capture preserves SGR coordinates, including past column 95, and reattaching restores mouse reporting. Legacy SSH mouse reports no longer produce phantom characters or block subsequent input. (#4155, #3735, #4080, thanks @JJLiebig)
- Git Bash SSH connections honor host aliases from the user's SSH config. (#3947, #4054, thanks @JJLiebig)
- Windows login-mode panes honor the configured shell and keep PowerShell working-directory reports current. Pane launch paths use consistent directory casing. (#1445, #4060, #4065, #4199, thanks @JJLiebig)

## [0.9.0] - 2026-09-07

### Added
- Manage Local and saved SSH machines from one Herdr window, with a combined agent list, machine-scoped navigation, notifications, and automatic reconnects. Add and manage connections with `herdr machine`; a disconnected machine does not interrupt the others. (#3670)
- Multiple clients can now view different workspaces and tabs independently. Different tabs fit their viewing clients; when clients share a tab, the last one to interact with it controls its size. (#3526)
- Added Muse agent detection for idle, working, approval, and question states. (#2489, thanks @ohk)
- Sidebar text and metadata tokens can now change color, boldness, and dimming based on their values, using ordered text or numeric rules. (#3693)
- Custom themes can now define separate light and dark color overrides when automatic theme switching is enabled. (#2324, thanks @aneym)
- `ui.pane_borders = "always"` can now frame a single pane when outer borders are enabled. `"auto"` keeps split-only borders, `"off"` hides them, and existing boolean values keep working. (#3234, thanks @rsmdt)


### Changed
- Client updates can now leave compatible servers and their running agents untouched. Missing server features disable only the affected action instead of preventing connection. Servers older than endpoint generation 1 need a one-time upgrade. Replacing a remote server asks before stopping its pane processes, with No as the default answer; experimental handoff remains opt-in. (#3509)
- The terminal UI now runs in each client, reducing redraw work in busy multi-client sessions and keeping themes, menus, copy mode, and other presentation settings local to the viewing machine. (#3487)
- Idle terminal scrollback now uses less memory without reducing retained history or changing reads and resizing. (#3556)
- Pane images and the graphics API are now enabled by default in compatible terminals. Set `terminal.kitty_graphics = false` to disable them; the old `experimental.kitty_graphics` setting remains accepted.
- Closing a primary workspace with open worktree workspaces now requires explicit group intent: `workspace close --group` or `workspace.close` with `close_group: true`. Otherwise the whole group stays open. (#2874)
- New lifecycle event subscriptions now start with live events rather than replaying retained history. API clients should subscribe before taking their initial snapshot to avoid missing changes. (#1270)

### Fixed
- Mouse selections now stay visible and copyable while terminal output continues, including with automatic copying disabled. Ctrl+C and Cmd+C copy a selection even before a delayed mouse release, and a failed copy no longer interrupts the agent. Selection highlights also remain visible when host colors are unavailable. (#3100, #2708, #3684, thanks @moret and @Pimpmuckl)
- Wayland clipboard copies no longer freeze Herdr while `wl-copy` serves the selection. (#3014)
- Live handoff now preserves mouse forwarding for running pane applications. (#3000, thanks @xkrogen)
- Interrupted pane exits during host shutdown no longer replace the saved session with an empty session or a new default workspace. (#3415)
- SSH clients whose terminal disappears now detach instead of resizing running panes to a fallback size and triggering expensive history reflow. (#3519)
- Focusing a workspace now scrolls the sidebar to keep it visible. (#3554)
- Removing a background worktree workspace no longer changes focus to its parent. Windows worktrees can also be removed while their agent panes are running, without a replacement shell locking the checkout again. (#3098, #3532)
- Worktree commands can now trust a verified repository for one request with `--trust-repository`, including accessible Windows repositories owned by another SID, without changing global Git configuration. (#3044)
- Oversized Kitty images no longer prevent smaller images from appearing, and image replacements no longer redraw or disappear one row at a time. Direct graphics stay bound to the client that owns them. (#3033, #3166, #3549, thanks @kataokatsuki)
- Pixel mouse coordinates remain correct when pane applications reassert SGR mouse reporting. (#3295)
- Prefix bindings such as `prefix+|` now recognize characters produced by macOS Option and custom keyboard layouts, while exact chords keep priority. Arrow navigation also works when terminals such as Alacritty attach text to special-key reports. (#3079, #3328, thanks @vlcinsky)
- Direct terminal attaches now honor `ui.mouse_capture` and preserve multiline pastes as one paste instead of submitting each line separately. (#2992, #3054)
- `agent prompt` now reliably sends the prompt and Enter before reporting successful submission. With `--wait`, prompts sent to a non-working agent require observed working or blocked activity, so unrelated state changes cannot complete the wait. Pending submissions fail cleanly if the terminal exits. (#3506, #3685)
- Long Codex prompts on Windows now wait long enough for the text to arrive before submitting Enter. Expired queued submissions are rejected before typing starts. (#3187)
- Recent pane reads now include output that has not yet scrolled off the viewport, instead of returning empty text. (#3444)
- `pane report-agent` and `pane report-agent-session` now accept options before the pane ID and `--option=value` arguments. (#2926)
- `herdr agent explain --file` now reports unreadable files as structured JSON rather than raw Rust errors. (#3022)
- Running named servers now pick up detection manifests downloaded by another server without needing a restart. (#2711)
- Agents that set their terminal title or progress once at startup no longer lose that detection signal when first recognized. (#3326, thanks @aneym)
- Claude Code now recognizes visible turn and background-agent activity when terminal titles are unavailable, and remains working while background MCP tasks continue. An idle prompt with only a background shell running no longer stays working. (#1630, #3090, #3414)
- Claude Code MCP questions and Bash approval prompts now stay blocked while waiting for an answer, including different option layouts and cursor positions. (#3283, #3383, #2650, #3615, thanks @caner-akca)
- Claude Code hooks now ignore Cursor's Claude-compatible events, preventing Cursor sessions from being saved as Claude sessions. (#2832)
- Codex no longer appears blocked because earlier output quotes a confirmation prompt, and its startup update dialog now correctly reports blocked. Explicitly resumed sessions are saved before the first prompt, so they survive a server restart. (#3301, #3632, #3517)
- GitHub Copilot CLI now stays working while it waits for background agents. (#3291, #3403, thanks @LaneBirmingham)
- Oh My Pi now stays working through already-scheduled continuations instead of briefly reporting idle and ending `agent wait` early. (#2851, #3122, thanks @caner-akca and @taoeffect)
- OpenCode child-agent permission and question prompts no longer leave the parent pane stuck as blocked after work continues. (#3669, thanks @markjaquith)
- Foreground working-directory reads now follow the foreground process-group leader rather than a descendant, keeping new panes in the intended directory. (#3270, #3386, thanks @caner-akca)
- Oversized or unreadable Git ref files no longer cause repeated heavy status reads or make workspaces use stale ref data. (#3343, #3373, thanks @caner-akca)
- Tab bar status commands no longer display stray ANSI escape fragments, and host palette replies are applied together to avoid redundant updates. (#3001, #3580)
- Unix plugin panes now keep `PWD` aligned with their requested working directory unless explicitly overridden. Windows plugin panes now resolve relative commands from the plugin root and handle launch paths correctly. (#2984, #3024)
- Plugin link handlers now receive matching OSC 8 `file://` clicks; unmatched file links still do not launch the system URL opener. (#2941)
- Windows panes now preserve non-US shifted text, physical modified keys, Ctrl+/, and dead-key composition in Kitty keyboard applications. (#3045, #2954, #3546, #3503)
- Windows OpenSSH sessions now receive mouse input reliably without dropped reports or escape fragments leaking into panes. Remote and LF-only multiline pastes retain their newlines and order. (#2810, #3459, #3209, #3172)
- Windows panes now keep Cursor and bundled Pi launches detected, and PowerShell agent shims accept native arguments. Codex no longer inherits Windows Terminal identity that caused excessive repainting and scroll jumps during resume. (#3032, #3205, #3455, #3127, thanks @Pimpmuckl)
- Antigravity hooks now run correctly on Windows, and Devin integration setup uses the correct Windows config directory. (#3348, #2724)
- Windows installations no longer need a separately installed Visual C++ runtime. Installer paths remain discoverable in OpenSSH sessions, and malformed inherited environment values are rejected safely. (#3089, #3611, #3430)
- Windows users whose endpoint security blocks fileless PowerShell installation can use a local `install.cmd` bootstrap with checksum-verified downloads. (#2751)
- WSL remote sessions can now paste images from the Windows clipboard. (#3376)
- Nix installations now fetch crates through the static CDN, avoiding download failures from the previous endpoint. (#3505)
- The Unix installer now explains that Android/Termux is unsupported instead of installing a Linux binary that cannot run there. (#3571)

### Removed
- Removed the single-process `--no-session` mode. All terminal UI launches now attach to a background server; detach leaves panes running, while `server stop` ends the session.

## [0.8.2] - 2026-08-19

### Added
- CLI help now points coding agents to Herdr's plain-text guide, documentation index, and built-in control skill.
- Added Qwen Code detection for idle, working, and user-confirmation states, plus optional native session restore. (#2730, #2743)
- Herdr now keeps the outer terminal window title in sync with the session through `ui.window_title`, so window managers and terminal tab bars show the active workspace and the host the panes actually run on. (#2627, thanks @dhh)
- The desktop tab bar now has configurable right-aligned status entries for zoom state, hostname, date/time, literal text, and asynchronously refreshed command output.
- Optional `keys.move_tab_previous` and `keys.move_tab_next` bindings now reorder the active tab in place, wrapping at either end. (#2561, thanks @dhh)
- Optional `keys.resize_pane_left`, `keys.resize_pane_down`, `keys.resize_pane_up`, and `keys.resize_pane_right` bindings now resize the focused pane in one keystroke without entering resize mode. (#2558, thanks @dhh)
- Windows clients can now use `herdr --remote` to attach to Herdr servers on Linux and macOS. (#2329)
- Cursor Agent CLI, MastraCode, Hermes Agent, and Grok CLI integrations now install and run natively on Windows.
- Panes can now route normal right-click gestures to mouse-reporting applications through the pane menu, `herdr pane input`, `pane.input.set`, or the `pane split --right-click pane` launch option.
- `ui.pane_outer_borders` can now keep or hide the outside edges of split-pane borders independently from internal dividers. (#2535, thanks @dhh)
- `theme.custom.sidebar_bg` can now give the desktop sidebar its own background without changing built-in theme defaults.
- Settings and `ui.status_indicators = "symbols"` can now use distinct static shapes for blocked, working, done, idle, and unknown agent states. (#2260)
- Navigate-mode selection rows now use a dedicated per-theme cursor color, customizable via `theme.custom.selection_bg`, so the cursor stays distinguishable from the active Space and Agent highlight.
- Copy mode now supports `B`, `E`, and `W` motions over whitespace-delimited big words. (#2270, thanks @jplew)
- The plugin marketplace now discovers valid manifests at repository roots and subdirectories, groups multiple plugins under each repository, and publishes their versions and exact default-branch commits.


### Changed
- Windows support is now generally available through stable releases and uses the stable update channel by default. Existing preview installs stay on preview until explicitly switched.
- Headless servers now use a configurable 120×40 virtual terminal instead of 80×24 when no client is attached, giving newly created panes a practical default size. (#2828)
- Desktop tab labels are now centered in their tabs, so the active-tab highlight has symmetric padding. (#2570, thanks @dhh)
- Experimental pane graphics now support bounded named layers, acknowledged full-RGBA primary-layer direct file frames on audited local terminals, owned BGRA fallback, exact pixel mouse input, and placement-only resize replay.

### Fixed
- Unix CLI commands now exit quietly when a downstream pipe closes instead of panicking with exit 101. (#2994)
- The terminal theme now keeps the active Space row fill visible when the Navigate cursor lands on it, in both expanded and collapsed sidebars. (#2987)
- Busy multi-pane sessions now avoid redundant hidden-pane wakeups and full terminal-state formatting in pane-scaled paths, preventing CPU regressions from high-rate background output, scrollbars, and enhanced keyboard modes. (#2550, #2901, #2962)
- Chinese IME commits now reach panes on macOS when the focused application requests printable key-release events. (#2924)
- Windows now recognizes `Ctrl+1` through `Ctrl+9` keybindings instead of decoding those key records as control characters. (#2910)
- PowerShell panes now keep their process-reported working directory synchronized with the shell's logical location. (#2879, thanks @Pimpmuckl)
- Foreground typing no longer waits behind render cadence consumed by output from panes in hidden tabs. (#2890)
- The Windows ARM64 installer now waits for x64 emulation to release the verified executable before activating the downloaded release. (#2916)
- On Unix, Ctrl-click URL openers are now reaped after they exit, preventing defunct child processes from accumulating on long-running servers. (#2903)
- Windows updates now reuse only verified local packages, avoiding security-tool download blocks while preserving checksum validation. (#2751, #2816, thanks @Pimpmuckl)
- Herdr no longer sends the full OSC 4 palette query burst under WSL, preventing reply fragments from leaking into the shell through ConPTY. (#2440)
- Qwen Code panes now use locale-independent terminal-title states and localized confirmation fallbacks, preventing active or blocked turns from appearing idle. (#2756)
- Claude Code panes now recognize and strip every half-circle title spinner frame, preventing active turns from appearing idle and keeping titles clean. (#2707, #2709, #2760, #2762)
- Copilot prompts now focus the target pane before sending input, so background panes do not silently drop prompts. (#1698, #2734, thanks @xkrogen)
- Agent hooks now invoke the running Herdr binary instead of whichever binary appears first on `PATH`. (#2722, thanks @Pimpmuckl)
- Closing a terminal running `herdr --remote` no longer produces a local client core dump while the remote session stays alive. (#2424)
- Active Space and Agent rows now use dedicated theme colors that remain visible when the host terminal background matches the selected Herdr theme. (#2792)
- `agent prompt` now rejects agents already waiting at approval or question dialogs with `agent_blocked`, without sending text or Enter. (#2788)
- `agent start` now waits for new pane shells and first-run agent prompts to become ready instead of racing them or reporting premature readiness. (#2410, #2537, #2773, #2774, thanks @Pimpmuckl)
- `prefix+e` now preserves logical lines when opening soft-wrapped scrollback in an editor. (#2733)
- Alternate-screen pane reads avoid unnecessary ANSI formatting work, reducing read latency for TUI agents. (#2387, #2426)
- Tab bar clicks are now properly registered when using Ghostty in native fullscreen. (#796, #2736, thanks @HackAttack)
- Prefix keybindings now disambiguate layout-aware shifted punctuation, so a shifted `\` no longer triggers `prefix+|` on keyboard layouts where the same key produces both characters. (#2674)
- Remote clients now continue redrawing at very large terminal sizes instead of freezing when a full ANSI frame exceeds the transport limit. (#2670)
- Windows Git status refreshes now reuse repository configuration instead of repeatedly triggering security scans for WSL repositories. (#2643, #2688, thanks @Pimpmuckl)
- Windows idle agent detection now shares process snapshots across panes, reducing CPU use in sessions with many Git Bash panes. (#2459, #2494, #2642, #2651, thanks @Pimpmuckl)
- Embedded bare repositories now derive the correct repository name and worktree location. (#2657, #2660)
- Root-repository workspaces now retain their saved labels across update restarts. (#2594, #2727)
- Elevated Windows panes no longer expose PowerShell's administrator decoration as the terminal title. (#2632, thanks @Pimpmuckl)
- Modal name inputs now anchor the host IME cursor to the text field instead of the pane behind the dialog. (#1755, #2569, thanks @kataokatsuki)
- Session Navigator movement ignores modified `j`, `k`, and arrow keys instead of consuming unrelated pane input. (#1981, #2377, thanks @atomsbaza)
- OpenCode panes now track the root conversation selected in their own TUI for native restore without adopting activity from attached clients. (#2450)
- Server stop requests now bypass pane and API traffic, preventing busy sessions from blocking shutdown or admitting a client while shutdown is pending. (#2612)
- Fish `Ctrl+Alt` keybindings now work in panes after legacy Alt-prefixed control bytes are decoded with both modifiers. (#2514)
- Windows recent-history reads no longer perform redundant snapshots, restoring `recent` output while reducing read cost. (#962, #2474, thanks @Pimpmuckl)
- The Windows installer now activates releases with an atomic directory swap, preventing interrupted updates from leaving an empty release directory. (#2356, #2530, thanks @Pimpmuckl)
- `herdr config check` now reports unknown built-in theme names instead of silently accepting them. (#2452)
- macOS `herdr --remote` clients now keep the accepted bridge socket blocking, preventing an immediate disconnect after the protocol handshake. (#2478, thanks @mathijshenquet)
- Prefix keybindings now preserve Shift in WezTerm Kitty keyboard mode, so commands such as config reload no longer trigger their unshifted action. (#2435)
- Pane applications now receive modifyOtherKeys releases and shifted alternate reports without dropped releases or leaked Ctrl+Tab sequences. (#2296, #2302, #2303)
- Detaching now restores host keyboard reporting, preventing enhanced keyboard sequences from leaking into the shell after Herdr exits. (#2393, #2395)
- Default mouse reports are decoded instead of leaking escape bytes into the focused pane. (#2309, #2312)
- BEL characters emitted by pane programs now reach the outer terminal so its audible and visual bell settings can react. (#2453)
- Stable direct installs, self-updates, and remote helper downloads now require and verify the SHA-256 digest published for each GitHub release asset.
- `pane read` and `pane wait-output` now accept `--flag=value` and options before or after the pane ID. (#2183, thanks @KyleCo76)
- `pane current`, `pane get`, and `pane layout --current` now resolve the calling pane instead of another client's focused pane. (#2297, #2298)
- Configs containing the retired Herdr-written `ui.agent_panel_scope` setting no longer report it as an unknown key after upgrades. (#2292)
- Claude Code confirmation prompts using `Enter to confirm · Esc to cancel` now report `blocked` instead of `idle`. (#2268)
- Kiro CLI prompts now have positive idle detection instead of remaining in an unknown state. (#2301, thanks @smileynet)
- Cursor's Run Everything footer no longer produces a false blocked state. (#1763, #2220, thanks @Nagi-ovo)
- Versioned Python agent wrappers such as `python3.13` are now detected. (#2188, thanks @plarson)
- Pi state reporting now ignores RPC, JSON, and print-mode helper processes that are not interactive TUI sessions. (#2159, thanks @rhjoh)
- Collapsed workspace and Agent rows keep their status and active indicators visible, including with ten or more workspaces. (#2216, #2239, #2382, thanks @ianks)
- Sidebar agent lists keep scrolling when differently sized clients are attached to the same session. (#2255, thanks @aiworkflowpro)
- The Session Navigator now searches renamed single-tab labels. (#2320)
- New splits return focus to the pane they were opened from. (#2266, thanks @jondkinney)
- Halfwidth Katakana voiced and semi-voiced marks now render in the correct cell. (#2257, thanks @kazunari-kamata)
- Ctrl-clicking a URL no longer forwards its release after the browser takes host focus, preventing duplicate tabs. (#2290, #2291, thanks @kataokatsuki)
- OSC 4 palette overrides now render with the requested color instead of forwarding the palette index. (#2162, thanks @hamidi-dev)
- Host terminal appearance is re-queried when focus returns, keeping automatic light and dark themes current. (#2416, #2417)
- The bundled and installable Herdr agent skill now matches this stable release's CLI and lifecycle behavior. (#2847)
- `pane send-keys` and `agent send-keys` now preserve Shift when sending `shift+tab`, allowing agent permission modes to be cycled programmatically. (#1561, thanks @keinstn and @tomohisa)

## [0.8.0] - 2026-08-03

### Added
- Added `herdr --skill` to print the agent skill bundled with the running Herdr binary.
- Added `ui.pane_scrollbars = false` to hide terminal pane scrollbars and reclaim their reserved column. (#2167)
- Added `ui.tab_bar_position = "bottom"` to place the desktop tab row below terminal panes. (#2117)
- Added live filtering to the keybind help with `/`, Backspace, and `Ctrl+U`. (#1825, #1832, thanks @corrius)
- Added Windows support for `experimental.switch_ascii_input_source_in_prefix` with Korean IMEs. (#1802, #1823, thanks @joonhwan)
- Added Grok CLI session reporting and native restore with `grok --resume <id>`. (#1800, #1807, thanks @carlesso)
- Added Antigravity CLI session reporting and native restore with `agy --conversation <id>`. (#1011, #1571, #2087, thanks @ludoo)
- Added automatic text history reads for idle alternate-screen agents, with the application viewport restored after collection.
- Added `workspace.move_block`, the `workspace.reordered` event, and atomic worktree-group reordering. (#1694)
- Added a Simplified Chinese README. (#1990, thanks @patrick-xin)


### Changed
- Experimental options are no longer exposed in the Settings TUI and remain available through the config file.
- Agent status indicators now use the same static workspace marks across the sidebar, navigator, and mobile views, eliminating continuous spinner rendering while agents work.
- Hidden pane output no longer triggers unnecessary TUI rendering.
- Windows preview downloads now include Herdr and a modern app-local ConPTY runtime in one archive. (#1533, #1644, #1828)
- Worktree parents and children now stay packed together in the sidebar, including while groups are reordered.
- Public documentation now separates stable, preview, and immutable versioned release snapshots.
- Repository and installation links now use `herdrdev/herdr` after the GitHub organization migration.
- Relicensed Herdr from AGPL-3.0-or-later to Apache-2.0.

### Fixed
- Pane applications now receive semantic light/dark query responses and live Mode 2031 updates when the host appearance changes. (#714)
- Remote attach now falls back to `sh` when the login shell cannot perform path discovery. (#1201)
- PTY output continues to be read while pane input is temporarily blocked. (#1295)
- Worktree CLI help and docs no longer advertise the redundant `--json` flag; worktree commands remain JSON-only and continue accepting the flag for compatibility. (#2171)
- OpenCode 2 preview panes now appear as OpenCode agents and use the existing OpenCode status detection. (#2169)
- Pane text copied through VS Code Remote Tunnels now reaches the viewing machine's clipboard instead of overwriting the remote host clipboard. (#2015)
- Windows agent detection now follows Git Bash-launched agents across emulated `exec` process boundaries. (#2107)
- Detached Windows servers and pane processes now survive logout from the OpenSSH session that started them. (#2008)
- Windows `agent start` now launches agents without native arguments instead of timing out on an invalid empty PowerShell argument list. (#2072)
- Headless servers now resume restored agent sessions without waiting for a TUI client to attach. (#2064)
- Vibe and other Kitty-keyboard pane applications now receive shifted letters and punctuation when they request associated text. (#2020)
- Kitty-keyboard pane applications now receive printable key releases without duplicate text input. (#1746)
- Kitty graphics remain visible during host repaints. (#1628)
- Pane applications now receive correct XTWINOPS terminal and cell-size query responses. (#835)
- WSL clients query the host cell size when the terminal ioctl reports no pixels, keeping graphics sharp instead of using the 8x16 fallback. (#2146, #2160, thanks @WakaTaira)
- Linux runtimes without terminal foreground process groups can opt into child-group agent detection with `HERDR_PROCESS_DETECTION=child-groups`. (#1982)
- Installing the Herdr agent skill with the `skills` CLI no longer copies the entire repository. (#2022)
- Nix builds now include the bundled agent skill required by `herdr --skill`. (#1889, #1890, thanks @olafkfreund)
- Agent prompts now wait briefly after sending text before pressing Enter, preventing prompts from remaining in agent composers without starting a turn. (#1878)
- Empty clipboard writes from pane applications no longer erase existing clipboard contents or show a copied confirmation. (#1893)
- Plain mouse movement no longer triggers continuous full renders while preserving Herdr menu hover and pane application mouse tracking. (#1865)
- Extended-button drags now preserve Herdr hover state while applications receive the drag.
- `ui.copy_on_select = false` now retains drag and double-click word selections without copying; `Ctrl+C`, or `Cmd+C` when the host terminal forwards it, copies and clears the selection. (#1782)
- Pane and agent read responses now report `truncated: true` when older terminal rows were omitted. (#1717)
- Pane applications that query OSC 4 palette colors now inherit the host terminal palette. (#1752)
- Ctrl-clicking a pane URL no longer forwards an unmatched mouse release to alternate-screen applications, preventing duplicate browser tabs. (#1761)
- Known-agent integrations now leave pane ownership to confirmed process exit, so restarting Pi with the same saved session restores lifecycle state even with custom working UI. (#1648, #1792)
- Nested or ephemeral Codex sessions no longer replace the owning pane's resumable session. (#1789, #1927, thanks @Pimpmuckl)
- Pi RPC, JSON, and print processes no longer claim pane lifecycle state intended for Pi TUI sessions. (#2159, thanks @rhjoh)
- Hermes state now comes from screen detection while its plugin reports resumable session identity, avoiding stale lifecycle authority from incomplete hooks.
- OMP integration install, status, and uninstall now respect `PI_CONFIG_DIR` when `PI_CODING_AGENT_DIR` is not set, and installation refuses extension-directory collisions with Pi. (#1696)
- OMP integrations now preserve Windows absolute session paths for native restore. (#2092, thanks @art-wiedzmin)
- Claude integration updates preserve existing settings key order and formatting. (#2066)
- Physical Escape key records on native Windows now bypass raw VT report framing, so pane applications receive Escape immediately and reliably. (#1736)
- Native Windows key presses, grouped repeats, and releases now preserve their physical lifecycle and stay with the pane that received the initial press. (#2077)
- Windows `pane send-keys` and `agent send-keys` now deliver semantic Escape as a complete key tap, preventing a following key from being interpreted as an Alt chord.
- Shift+Enter now reaches native Windows pane applications with its modifier intact. (#1743, #1909, thanks @Pimpmuckl)
- Ctrl+_ input bytes now decode as Ctrl+_ instead of Ctrl+-. (#2164, #2165, thanks @Sertug17)
- Prefix and navigate modes now recognize non-US shifted keybindings while retaining legacy US punctuation support. (#1870)
- Closing a non-focused workspace no longer changes the focused workspace. (#1328, #1877, thanks @yianL)
- A background workspace that closes after its last pane exits no longer moves focus or hides the current workspace. (#1621, #1912, thanks @season179)
- Directional pane focus now keeps Navigate mode active. (#1850, #1993, thanks @we11adam)
- Closing a workspace's last tab through the CLI or API now closes the workspace like the TUI does. (#1760, #1899, thanks @season179)
- Linked worktree workspaces retain their labels during Git metadata refreshes.
- Clients repaint after transient terminal resizes instead of leaving stale or missing rows.
- Repeated workspace Git discovery and foreground-cwd checks no longer block rendering or API handling. (#1838, #2206)
- Relative plugin commands now resolve from the plugin root. (#1949)
- Windows installation preserves inherited `PATH` and related environment variables. (#1947)
- Windows agent process discovery preserves the owning parent agent across wrapper processes. (#1514)
- The Rose Pine `surface_dim` color remains visible when the outer terminal uses a matching theme. (#1946, #2002, thanks @brabli)
- CLI socket commands now report a clear `server_not_running` error instead of a raw I/O error. (#1941, #1963, thanks @season179)
- Non-UTF-8 CLI arguments now produce a usage error instead of panicking. (#2207, thanks @VialFlorian)
- Copy-mode `e` now crosses long soft-wrapped CJK lines when a read window ends on a wide glyph. (#2145, thanks @kiakiraki)
- Clients restore terminal state when they receive SIGHUP or SIGTERM. (#2041, thanks @MattJColes)
- Windows now shows `system` notifications and completes MP3 notification sounds without leaving PowerShell players waiting for a timeout. (#1330)

## [0.7.5] - 2026-07-21

### Breaking Changes
- Installed and linked plugins, including their enabled state, are now global to the current user instead of isolated by Herdr session. Plugins installed only in a named session on Herdr 0.7.3 must be installed or linked again. (#1174)

### Added
- Added a live-agent CLI facade with named `start`, atomic `prompt`, logical `send-keys`, and server-owned `wait` workflows. Agent startup targets an existing pane without changing topology, validates the requested interactive agent kind and strict agent name, and accepts native arguments after `--`.
- Added transient declarative Agent view queries through `agent.view.set/clear`; filtered and sorted views now define sidebar, mobile, mouse, and agent-keybind navigation order.
- Added one-shot plugin `[[startup]]` hooks for restoring plugin-owned state after server startup and live handoff.
- Added per-token foreground, bold, and dim styling to expanded Space and Agent sidebar row layouts.
- Added `ui.sidebar_start_collapsed` to launch Herdr with the sidebar collapsed. (#1463)
- Added `ui.prompt_new_workspace_name` to ask for a workspace name before interactive TUI creation.
- Added macOS support for the `HERDR_AGENT=<agent>` foreground-process hint, allowing agents hidden behind host-visible wrappers such as `nono` to use the named agent's screen manifest. (#679)


### Changed
- Agent commands now accept only a unique live agent name or the pane ID currently hosting that agent. Names are cleared when the occupant exits, is released, or is replaced. The old top-level `wait` commands were replaced by `agent wait` and `pane wait-output`, and `agent send` was replaced by `agent send-keys`.
- The session navigator now uses connected tree glyphs, groups matches by workspace, and automatically selects the first result when a search begins. (#1611)

### Fixed
- CLI requests now return a machine-readable `protocol_mismatch` error when the client and server protocols differ, while recovery commands remain available. (#1435)
- Linux sound notifications now terminate and reap audio players that do not exit, preventing unavailable audio from leaving CPU-bound `mpg123` processes behind. (#1622)
- Oversized bracketed text pastes are now rejected with a client-local notification instead of disconnecting the client. (#1665)
- Agent prompt waits now report `agent_prompt_stalled` after five seconds without an observed state change instead of waiting indefinitely after an ineffective submission.
- `herdr config check` now reports unknown config keys with their full paths instead of treating ignored typos as valid configuration. (#1573)
- Codex panes with customized static terminal titles now fall back to the live working footer instead of remaining idle, while OSC activity remains preferred. (#1563)
- Grok panes now preserve working and blocked state from terminal signals and pinned background-work status instead of falling back to idle mid-turn.
- OpenCode lifecycle reports are now serialized so out-of-order plugin events cannot leave an idle pane marked working. (#1519)
- Kimi question prompts now report blocked until the user answers or dismisses them.
- Pi lifecycle reporting now uses settled events, preventing transient message boundaries from publishing an idle state mid-turn.
- The Pi, OMP, OpenCode, and Kilo Code integrations can now be installed on Windows and report lifecycle state and native session identity through Herdr's named-pipe API. (#1531)
- Named agent prompts now honor live bracketed-paste mode before sending Enter, preserving OpenCode text such as `A != B` instead of triggering shell mode. (#1525)
- New panes, tabs, layouts, and workspaces using `new_cwd = "follow"` now inherit the foreground process-group leader's working directory instead of an unrelated helper process directory. (#1472)
- Cached pane working directories no longer trigger repeated filesystem checks, avoiding slow sidebar rendering on network filesystems such as Ceph. (#1603)
- Windows foreground-process snapshots are now shared across panes, reducing idle CPU use in sessions with many panes. (#1158)
- Terminal diff streams now batch contiguous writes, reducing the visible wave effect while scrolling pane history. (#283)
- A standalone Escape arriving beside another key is now preserved as its own input instead of being combined into a fabricated Alt chord. (#541)
- Pane viewports that were following live output now continue following after a resize.
- Mouse selections now remain visible when `ui.copy_on_select = false` while clipboard writes stay disabled. (#1471)
- Workspace close confirmation now shows the current workspace name instead of a stale or unrelated label. (#1364)
- Plugin command arrays now preserve whitespace-only arguments. (#1594, #1613)
- Plugins can now be installed or linked while no Herdr server is running. (#1670)
- Remote attach now discovers Herdr installed in mise's canonical tool path before offering to install a sidecar binary. (#1201)
- Noninteractive update, plugin, integration, sound, custom-command, and Git subprocesses no longer flash console windows on Windows. (#1468)
- Live handoff now preserves installed plugins and no longer lets the next plugin installation overwrite the existing registry. (#893)
- `herdr agent wait` now returns `agent_not_running` promptly when its target pane closes instead of waiting for the full timeout. (#1439)
- Pane graphics streams now shut down cleanly when a client disconnect races stream teardown.

## [0.7.4] - 2026-07-15

### Added
- Added session-modal popup floating terminal panes for `type = "popup"` custom command keybindings and plugin panes, with optional cell or percentage sizing and no changes to the tiled tab layout. (#1125)
- Added `ui.copy_on_select` to disable automatic clipboard copying after mouse selection while keeping the selection visible.
- Added configurable row layouts for expanded Space and Agent sidebar entries, including built-in display tokens, per-agent overrides, custom metadata tokens, and pane/workspace metadata reporting through the CLI and socket API.
- Added independent `row_gap` settings for expanded Space and Agent sidebar entries.
- Copy mode now supports literal smart-case search with `/` and `?`, repeating with `n` and `N`, match highlighting, and tmux-style cross-line `w`/`b`/`e` word motions. (#1230)
- Added Maki agent support. (#1301, #1302, thanks @tontinton)
- Added a searchable, version-matched configuration reference and a troubleshooting guide covering duplicate terminal key events, modified-arrow shell bindings, updates, remote access, and logs. (#1116, #1370)


### Changed
- Expanded Space and Agent sidebar entries now use a packed layout by default; set the corresponding `row_gap` to `1` to restore the previous spacing.
- Refreshed the bundled Herdr agent skill for current public workspace, tab, and pane ids and the current CLI/API workflow. (#1297)
- Expanded Japanese and Simplified Chinese CLI documentation with shell completion setup and API schema usage. (#1151)

### Fixed
- Collapsed Agent sidebar rows now follow the same ordering and click targets as the expanded panel, and their shortcut numbers are assigned by visible list position instead of repeating across workspaces. (#1168, #1344)
- Shifted indexed bindings such as `prefix+shift+1..9` now match terminals that report the corresponding punctuation characters. (#1184)
- Plugin-driven tab renames now immediately refresh tab-bar geometry and labels. (#1111, #1179, thanks @kovalov)
- New tabs, splits, layouts, and workspaces configured to follow the foreground directory now start from the focused pane's current working directory. (#1245)
- Amp, Codex, and Claude Code detection now recognizes current active-turn UI variants, including reordered Codex title spinners and Claude `/btw` turns. (#1208, #1281, #1366)
- Pi lifecycle state now reanchors after native session replacement, avoiding working panes that remain idle or tied to an abandoned session. (#943, #1189, thanks @dmmulroy)
- OMP lifecycle reports are now retried when startup races drop the first report. (#1310)
- WSL now uses Herdr's drawn cursor by default, matching the native Windows workaround for host cursor flicker. (#930)
- Live handoff now preserves explicit named-session socket paths, waits for slower server shutdowns, and flushes API responses before the old server exits. (#1180, thanks @dvic)
- The Windows installer no longer rewrites an existing config file or creates a duplicate onboarding line during first-run setup. (#1162)
- Config diagnostics now reach CLI-only and attached-client startup paths reliably and clearly identify fallback configuration behavior.
- Detached custom command children are now reaped after exit instead of accumulating zombie processes. (#1360)
- Renamed single tabs now remain visible in the Agents sidebar instead of losing their tab label. (#1369)
- Documentation search results are now scoped to the active locale and stable or preview channel.
- Horizontal wheel and trackpad events now reach pane applications that enable mouse reporting. (#1349)
- Copy mode `$` and End now stop at the final visible character on the row instead of jumping to the pane edge. (#1405)
- Split SGR mouse reports are now reassembled across input reads, and a preceding standalone Escape is preserved instead of being swallowed or leaked as mouse bytes. (#1334, #1382)
- Linux foreground-process discovery now stays within Herdr pane process trees instead of scanning unrelated host processes, reducing CPU use on busy multi-user systems. (#1399)
- Single-codepoint emoji chosen from the Windows emoji picker now reach panes when WezTerm's kitty keyboard support sends them as CSI-u events with associated text. (#1404)
- Outer-terminal focus gained and lost reports now reach the focused pane when its application enables focus reporting, restoring Neovim file autoreload and other focus-aware terminal behavior. (#1337)
- Native Windows servers now detach from the terminal console that launched them, so closing WezTerm, Windows Terminal, or another host terminal no longer stops persistent pane processes. (#1329)
- Windows API clients now remain connected while waiting for initial named-pipe request bytes, so `status server`, `api snapshot`, and other socket commands no longer intermittently fail with BrokenPipe. (#1279)
- `herdr --remote` now installs remote helper binaries without routing the binary stream through a multiline `/bin/sh -c` command, fixing installs for non-POSIX login shells such as xonsh. (#1203, thanks @nhumrich)

## [0.7.3] - 2026-07-08

### Fixed
- The session navigator now keeps the active search query when leaving and re-entering search focus, and its footer now shows shortcuts for the current input mode. (#1115, #1140, thanks @liby)
- Re-focusing an already-focused done agent or pane through the socket API now marks it seen instead of leaving stale done status in API responses.
- Windows foreground-process detection now ignores cyclic process-parent snapshots instead of growing memory until the server aborts. (#1083)
- Terminal redraws now hide the cursor inside synchronized output, reducing focused-pane cursor flicker during active redraws. (#967)
- Headless render streams no longer scan visible plain-text URLs during rendering, reducing redraw work while preserving OSC 8 hyperlink metadata.
- The workspace picker once again honors navigate-mode workspace up/down keys, including custom bindings, after `prefix+w`. (#1149)

## [0.7.2] - 2026-07-07

### Added
- Added MastraCode integration support with lifecycle state reports and native thread restore. (#337, #788, thanks @wardpeet)
- Added `ui.sidebar_collapsed_mode = "hidden"` to make a collapsed sidebar use zero width while keeping the existing compact rail as the default. (#842)
- Added `herdr completion <shell>` / `herdr completions <shell>` to generate shell completion scripts for bash, elvish, fish, PowerShell, and zsh. (#435)
- Added `session.snapshot` to bootstrap client runtime state in one socket API response before subscribing to events.
- Added `herdr api schema` to inspect the bundled socket API schema, with `--json` for the full JSON Schema document and `--output PATH` for file output.
- Added `layout.updated` socket events so protocol clients can keep tab layout snapshots current after pane split, resize, swap, move, zoom, and layout mutations.
- Added pane scroll metrics to pane socket API responses and `pane.scroll_changed` subscriptions for clients that need to show when a pane is scrolled back.
- Added `herdr terminal session observe` for read-only live ANSI terminal streams that bridge processes can consume as newline-delimited JSON.
- Added `herdr terminal session control` for bridge processes that need live ANSI frames plus input, resize, scroll, release, and takeover authority.
- Added `ui.hide_tab_bar_when_single_tab` to hide the tab row when a workspace has one tab. (#448)
- Added Japanese and Simplified Chinese website docs.


### Changed
- The mobile switcher now starts from an agents-first summary and renders worktrees as a tree, making narrow terminals easier to scan.
- macOS prefix input-source switching now runs on the foreground client, so non-Latin input sources are restored reliably after prefix mode. (#774, #1016, thanks @ppggff)
- Nix packaging now uses `xcbuild` instead of custom Apple SDK wrappers for Darwin builds. (#995, thanks @arunoruto)

### Fixed
- Windows clients now send shifted punctuation such as `!`, `?`, and `:` as literal text to Kitty-keyboard-mode pane apps, fixing Kiro CLI TUI prompts while preserving modified key chords. (#1066, #1105)
- Alt-Shift letter chords are now preserved instead of being collapsed into plain uppercase input. (#1088)
- Antigravity background-task waits are now detected even when the UI does not show a `/tasks` hint. (#755)
- `herdr --remote` now prints clean remote attach failures and SSH authentication guidance instead of Rust Debug-formatted I/O errors when SSH authentication is denied. (#1034)
- `herdr server stop` now stops Windows named-pipe servers instead of failing with `named pipes do not support I/O timeouts`. (#1113)
- `herdr server stop` now waits until both server sockets are unreachable before returning, avoiding an immediate first-start failure when restarting right after replacing the binary.
- macOS `herdr --remote` clients now bridge Finder-dropped image files to the remote pane instead of forwarding the local file path as typed text. (#828)
- Grok Build agent detection now tracks the current Grok Build UI: panes report working while responses, tools, and subagents run, and blocked on permission prompts and question dialogs, instead of falling back to idle mid-turn. (#1017, #1055, thanks @TonyxSun)
- GitHub Copilot CLI detection now recognizes the newer Esc interrupt prompt as working. (#1119, #1120, thanks @LaneBirmingham)
- Unix local Herdr clients no longer treat empty bracketed paste as a clipboard-image bridge; `herdr --remote` keeps using it for local-desktop image paste over SSH. (#986)
- Custom command keybindings now run through `cmd.exe /d /c` on Windows instead of `/bin/sh`, so `type = "pane"` and `type = "shell"` bindings can launch native Windows commands. (#1041)
- Plain PageUp/PageDown now reach primary-screen pager apps such as `less -X` and Git diff when they enter application cursor mode, while shell transcripts still use Herdr pane scrollback. (#953)
- Copy mode now supports Ctrl-page navigation, keeps the Herdr prefix key available while copying, and restores the copy context correctly after prefix commands. (#681, #885, #1092, thanks @reobin)
- `prefix+e` scrollback editor panes now open on Windows without trying to run `/bin/sh`; Windows uses `VISUAL`, then `EDITOR`, then `notepad.exe` as the fallback editor. (#914)
- `herdr pane split --current` now resolves to the calling Herdr pane instead of the UI-focused pane when run inside a pane. (#902)
- Native Windows clients running inside Alacritty now preserve mouse reports and `ctrl+j` input instead of leaking mouse escape sequences into panes. `shift+enter` remains dependent on whether the outer terminal reports it as a distinct modified Enter key. (#792)
- Windows clients now preserve bracketed paste, Backspace, modifier-only keys, host cursor drawing, native clipboard copies, recent pane reads, and wait connections across the native input path. (#670, #795, #907, #920, #930, #962, #963, #1067)
- New tabs and workspaces now follow the focused pane's current directory more reliably, including PowerShell panes that report cwd through prompt shell integration on Windows. (#912, #919)
- Pi and OMP integration state now survives internal session reloads, recovers after resumed sessions such as `omp -c`, and reports Ask/tool approval waits as blocked instead of leaving the pane working or stuck on the previous session. (#800, #879, #984, thanks @dmmulroy)
- Pi state socket reports are now retried, reducing stale sidebar state when the report races server startup. (#1049)
- OpenCode now reports subagent permission prompts as blocked and handles object-form `session.status` events. (#838, thanks @soar)
- Remote attach now discovers compatible Homebrew, mise, and Nix profile installs before offering to install a sidecar binary to `~/.local/bin/herdr`. (#840)
- `herdr --remote` sessions now keep the remote server in its own login-independent session and preserve compatible running servers after helper binary updates, so network drops should disconnect only the client instead of killing remote panes.
- `herdr --remote` now reuses one OpenSSH connection across setup probes, installs, server checks, and the final bridge when `[remote].manage_ssh_config` is enabled, so password-based hosts prompt once instead of once per setup command. (#888)
- Foreground agent session reports can now replace stale saved session references, so resumed panes do not stay tied to an older agent session. (#943)
- Kitty graphics panes now repaint streaming image updates reliably and delete replaced host images instead of leaking them. (#947, #948, thanks @DevSrSouza)
- Pane apps that query OSC 12 cursor color now receive a response. (#806)
- ANSI undercurl styles now render in panes. (#895)
- CJK pane border labels, compact keybinding help ranges, and active auto-named tabs now measure by display width, avoiding broken alignment and unreadable labels. (#799, #810, #817, #829)
- Ctrl+/ is now encoded as Ctrl+_, matching terminal expectations for pane apps. (#847)
- PowerShell panes now stay alive after agent Ctrl+C. (#860)
- SGR mouse reports no longer leak into pane input after host-side handling. (#939)
- Wrapped pane links now preserve their target instead of being truncated across soft-wrapped lines. (#1098)
- Linux foreground process-group scans are cached, reducing idle CPU in large sessions. (#936)
- Session autosaves now run off the main loop, reducing UI stalls in busy sessions.
- Worktree removal now focuses the parent workspace after closing the worktree workspace. (#1004)
- Closing a tab from the context menu now exits the menu cleanly. (#945)
- Copy feedback now stays visible above retained pane updates. (#555)
- Windows ARM64 installer fallback now works when the normal checksum path is unavailable. (#897)

## [0.7.1] - 2026-06-24

### Added
- Added `[update].version_check` and `[update].manifest_check` so background Herdr version checks and remote agent-detection manifest checks can be disabled independently. Manual `herdr update` and bundled/local detection manifests still work when the background checks are disabled. (#677)
- Added `HERDR_AGENT=<agent>` as a Linux foreground-process hint for agents hidden behind wrappers such as VMs, Bubblewrap, or `fence`, allowing Herdr to use the named agent's screen manifest when `/proc` cannot expose the real command. (#679)
- Added `ui.pane_borders` and `ui.pane_gaps` to make split pane dividers and spacing configurable. (#271)


### Changed
- Removed the Agents panel workspace/all filter. The panel now always shows all agents, defaults to grouped-by-space ordering, and can switch to priority ordering with `ui.agent_panel_sort = "priority"`. (#318)
- User keybindings now displace conflicting built-in defaults during config load, so overriding a default binding no longer leaves both actions attached to the same key. (#747)
- Worktree creation now checks out an existing local branch when the requested branch already exists instead of failing by trying to create it again. (#729)
- Worktree operations started through the socket API and plugin/UI flows now defer long-running Git work until the app runtime can drive it, keeping clients responsive and preserving plugin lifecycle events for worktree-created panes. (#657, #662, #686)
- OMP, OpenCode, Pi, Devin, and other official hook integrations now scope lifecycle and session reports to the intended root agent process more reliably, reducing stale or cross-process session adoption after restarts, nested commands, and new sessions. (#614, #712, #719, #765)

### Fixed
- Windows Terminal multiline text paste now reaches pane apps as one bracketed paste, so OMP, Pi, and similar prompts no longer submit each pasted line separately. Plain Esc, Shift+Enter, mouse, focus, resize, and Unicode paste handling are preserved on the Windows client path. (#670)
- Local Herdr clients no longer treat raw `Ctrl+V` as a clipboard-image paste trigger, so pane apps such as Vim and Neovim receive block-visual `Ctrl+V` even when the desktop clipboard contains an image. `herdr --remote` keeps `keys.remote_image_paste = "ctrl+v"` by default. (#647)
- Herdr now refreshes cached host terminal colors when terminals report a light/dark color-scheme change, so pane apps that query OSC 10/11 no longer need detach/attach to see updated default colors. Opt-in `[theme].auto_switch` can also switch Herdr's own UI between configured `dark_name` and `light_name` themes. (#675)
- Full-lifecycle hook agents can now recover when an old release/report sequence belongs to a previous agent generation. Herdr keeps process-exit validation active under lifecycle authority and re-anchors hook sequence guards after fresh session references or proven process exits. (#684)
- OMP now reports a native session reference, so an OMP pane reappears in the Agents panel after exiting and rerunning `omp` in the same pane, and Herdr can resume it with `omp --resume=<session>`. Previously the released lifecycle hook stayed suppressed until a server restart. (#614)
- Host terminal color query (OSC 10/11) replies that arrive split at their escape introducer no longer leak as text like `11;rgb:...` into the focused pane, most visible when launching agents that probe terminal colors on startup. (#549)
- Long CJK Git branch names in the sidebar now truncate by display width instead of overflowing or cutting at the wrong cell boundary. (#644)
- Temporary pane commands launched from API flows no longer steal focus from the previously focused pane after they finish. (#658)
- Root agent session restore now ignores child process reports that would otherwise overwrite the saved session for the owning pane. (#712)
- Kitty file-transfer media queries are now answered, allowing pane apps that rely on kitty graphics file support to detect image/file media capability correctly. (#732)
- Idle or slow clients no longer block server writes to other clients while the blocked client is waiting for output. (#726)
- GitHub Copilot CLI `ask_user` accept prompts are now detected as blocked so the Agents panel shows that the pane is waiting for input. (#725)
- Pane reads now skip wide-character spacer cells, avoiding duplicated or malformed output around double-width characters. (#698)
- Split pane border intersections now use the active pane color consistently. (#742, thanks @cullendotdev)
- The Windows installer checksum fallback no longer depends on `Get-FileHash`, improving compatibility with constrained PowerShell environments. (#751)
- Pi launched through npm wrappers on Windows is now detected as Pi instead of a generic wrapped process. (#754)
- Windows builds now force the system ConPTY path through a vendored `portable-pty` patch, avoiding the bundled-path startup failure seen in affected Windows environments. (#761)
- Key release events that fall back to encoded input no longer double-send text into pane apps. (#769)
- Remote clients now allow a longer initial handshake, improving `herdr --remote` startup over high-latency links. (#753)

## [0.7.0] - 2026-06-15

### Added
- Added local plugin v1 support with `plugin.link/list/unlink/enable/disable`, manifest-declared actions, event hooks, managed plugin panes, link handlers, command logs, keybinding integration, and authoring docs under Preview docs.
- Added `herdr plugin install <owner>/<repo>[/subdir...]`, `plugin uninstall`, source metadata in `plugin.list`, offline registry fallback, and a human-readable default `plugin list` with `--json` for scripts.
- Added `herdr plugin config-dir <id>` and automatic plugin config/state directory creation so plugin setup docs can point users at a stable config path.
- Added Devin CLI automatic detection plus `herdr integration install devin` hooks that report session ids for restore with `devin --resume <id>`. Devin state remains screen-detected because Devin hooks do not cover every permission cancellation and user interrupt transition. (#606, #622, thanks @minatoaquaMK2)
- Added supporting plugin host APIs for `pane.current`, `pane.process_info`, `client.window_title.set/clear`, `layout.export/apply`, plugin pane placement, plugin invocation context/env injection, and plugin pane ownership across `pane.move`.
- Added `pane.move` and `herdr pane move` to relocate a running pane into another tab, a new tab, or a new workspace without restarting its terminal process. (#299)
- Tabs containing a zoomed pane are now marked in the tab bar so the zoom state is visible from other tabs.


### Changed
- Bumped the client/server protocol version to 14 for `pane.move` compatibility. (#299)
- Public workspace, tab, and pane ids are now short stable handles such as `w1`, `w1:t1`, and `w1:p1`; closed tab and pane ids no longer retarget later resources. (#569)

### Fixed
- `pane.send_keys` and `pane.send_input.keys` now accept Herdr key-combo strings such as `ctrl+h`, `ctrl+j`, `ctrl+k`, and `ctrl+l`. (#613, thanks @dmmulroy)
- Config startup and reload now warn about unknown top-level table sections, including a `[toast]` hint that points to `[ui.toast]`, instead of silently ignoring them.
- Claude Code session restore now accepts real `/clear`, `/resume`, and compacted session identity changes while still ignoring nested `claude -p` startup sessions that inherit the pane environment. (#620)
- Auto-named tab labels now stay compact after closing, moving, or creating tabs while public tab ids remain stable.
- F1-F4 key presses sent as `ESC[11~` through `ESC[14~` now reach pane apps instead of being dropped. (#574)
- Numeric keypad keys sent through the kitty keyboard protocol now enter their digits and operators instead of being dropped. (#570)
- Pane resize keybindings now shrink panes again instead of only being able to grow them. (#562)
- Windows pane cursor rendering is now stable instead of showing a misplaced or flickering cursor. (#556)
- Tab identity is now preserved across restored sessions.
- Idle panes now poll their PTY less frequently, reducing CPU use while sessions are inactive.
- Captured pane URL clicks, including plugin link handlers, now use Ctrl-click on macOS too because captured terminal mouse reports do not expose Cmd-click separately from plain click. (#307)

## [0.6.10] - 2026-06-11

This is a hotfix release for v0.6.9. See the v0.6.9 notes for the full feature release.

### Fixed
- Lifecycle-authority agent integrations such as Pi and OpenCode no longer trigger a repeated detection reset loop that could flood logs, drive high CPU, and make the UI lag or stop responding. (#560, #565, thanks @dzevs)

## [0.6.9] - 2026-06-10

### Fixed
- Copy mode page scrolling now stops at the same top and bottom boundaries as normal pane scrolling instead of overshooting or getting stuck near the edges. (#459, #460, thanks @reobin)
- Clipboard-copy feedback no longer stays visible after the related selection state has gone stale. (#443)
- The session navigator now uses live workspace labels, so renamed workspaces and cwd-derived labels stay current while navigating. (#377)
- Hermes Agent integration installs now preserve flat plugin-list settings instead of rewriting them into nested lists. (#479)
- Host-terminal focus redraws now stay pending until the client can send them, so panes refresh after focus returns even when redraw delivery was briefly busy.
- Numeric keypad keys that send VT100 application-keypad escape sequences now enter their digits and operators instead of being dropped. (#493)
- Codex panes now stay marked working when the live status header uses reasoning-summary text such as `Investigating code output` instead of the literal `Working` label. (#501)
- Codex blocker detection now ignores stale prompt text outside the live prompt region, reducing false blocked states from old scrollback.
- Native pane URL clicks now use Cmd-click on macOS and Ctrl-click on other platforms. (#307)
- Worktree open, create, and remove actions now work from bare repositories instead of assuming a normal checkout. (#497)
- Pane mouse handling no longer sends empty PTY writes for mouse events that produce no terminal input. (#496)
- Pane output now renders flag emoji and other multi-codepoint grapheme clusters as complete symbols instead of blank cells. (#243)
- Starting Herdr with no restored workspaces, or closing the last workspace, now opens a default workspace instead of leaving the client on an empty screen where direct keybindings such as `cmd+n` were shown but ignored. (#366)
- Resizing restored panes no longer aborts the server when libghostty-vt reflows a terminal whose pre-resize cursor row is past the new height. (#465)
- Full-screen TUIs such as Neovim now receive resize-generated terminal responses after Herdr internal pane resizes, so grown panes redraw without waiting for extra input. (#471)
- Nested agent session reports from child terminals no longer overwrite the owning pane's restored agent session id. (#511)
- Headless servers now avoid repeated scrollback rendering work for inactive panes, reducing CPU in large sessions. (#512)
- Mouse-click handling now respects `ui.prompt_new_tab_name`, so mouse-created tabs follow the same naming prompt setting as keyboard-created tabs. (#521, thanks @imrajyavardhan12)
- Pasting now works in modal text inputs, including rename prompts, command prompts, and worktree dialogs. (#302)
- Linux clipboard image reads now validate image payloads before accepting them, preventing malformed clipboard data from reaching pane image paste flows. (#534)

### Added
- Added remote auto-updates for agent detection manifests, with per-agent validation, local override precedence, `herdr server agent-manifests` diagnostics, and explain output showing remote manifest status.
- Added `herdr server update-agent-manifests` to fetch remote agent detection manifests immediately, reload the running server, and print the updated manifest status.
- Added `herdr agent explain` to show the manifest source, matched rule, evaluated matcher and region evidence, visible evidence flags, skipped-update reason, and idle fallback reason for live panes or saved screen fixtures.
- Added `herdr integration install kimi` for Kimi Code CLI hooks that report lifecycle state and session ids through Herdr's socket API. When native agent session restore is enabled, Herdr can resume Kimi panes with `kimi --session <id>`. (#431, #463, thanks @wbxl2000)
- Added `herdr integration install droid` for Factory Droid hooks that report session ids through Herdr's socket API. When native agent session restore is enabled, Herdr can resume Droid panes with `droid --resume <id>`.
- Added `herdr integration install kilo` for Kilo Code CLI plugins that report lifecycle state and session ids through Herdr's socket API. When native agent session restore is enabled, Herdr can resume Kilo panes with `kilo --session <id>`.
- Added `herdr integration install cursor` for Cursor Agent CLI hooks that report session ids through Herdr's socket API. When native agent session restore is enabled, Herdr can resume Cursor panes with `cursor-agent --resume <id>`. (#506, thanks @udirom)
- Added directional pane swap with `prefix+shift+h/j/k/l`, a pane context-menu swap action, pane layout/neighbor/edge/focus/resize socket APIs, matching CLI commands, and optional `pane split --ratio` support. (#330, #421)
- Added `herdr pane zoom` and the `pane.zoom` socket API to toggle, set, or clear tab-local pane zoom from scripts and integrations.
- Added toast ergonomics controls for delayed agent notifications, in-app toast placement, copied-to-clipboard feedback, and the `notification.show` socket API with `herdr notification show` and optional `none`, `done`, or `request` sounds. (#486)


### Changed
- OpenCode installed with the current Herdr plugin now reports lifecycle state directly instead of relying on screen manifest detection. Kimi Code CLI `0.14.0` or newer now reports full lifecycle state through hooks, including interrupts. Droid and Qoder CLI now report native session identity while leaving lifecycle state to screen manifest detection.

## [0.6.8] - 2026-06-04

This is a hotfix release for v0.6.7, prioritizing a server-crash fix for panes that print complex Unicode or emoji output.

### Fixed
- Fixed a Herdr server crash triggered by pane output containing complex Unicode, emoji, or decomposed accent graphemes. Affected sessions could lose running pane processes or crash again after restore if the same saved pane output was replayed. (#453)
- Direct installs managed by mise now update through the mise install path instead of failing to replace the active binary.
- Claude Code panes that are actively thinking or streaming no longer flicker to blocked because of custom status text. (#409)
- Claude Code panes now detect running shell-command status more reliably.
- OpenCode installed through pnpm is now detected as `opencode` instead of being missed because the packaged executable is named `opencode.exe`. (#447)

### Added
- Added opt-in macOS input-source switching during prefix mode with `experimental.switch_ascii_input_source_in_prefix`, so users typing with a non-Latin IME can run prefix commands through an ASCII-capable input source and return to the previous input source when prefix mode ends. (#400, #434, thanks @sf-jin-ku)

## [0.6.7] - 2026-06-03

### Added
- Added a compact collapse control to the expanded sidebar so mouse users can collapse and expand the sidebar from visible controls. (#278, #291, thanks @turgaybulut)
- Added an opt-in preview update channel with `herdr channel set preview`, `[update].channel`, automated preview manifests, and GitHub prerelease publishing for users who want fixes before stable releases as Herdr transitions toward less frequent, more stable releases.
- Added a remote SSH bridge keepalive fallback. `herdr --remote` now generates a temporary SSH config that includes the user's SSH config first, then adds `ServerAliveInterval` and `ServerAliveCountMax` only when the user has not already configured keepalives. Set `[remote].manage_ssh_config = false` to disable this. (#354, #355, thanks @SunskyXH)
- Added `ui.right_click_passthrough_modifier` so a configured modifier such as `ctrl` can forward right-click hold and drag gestures to mouse-reporting pane apps while normal right-click still opens Herdr's pane menu. (#148)
- Added Kilo Code CLI automatic detection for idle, working, and blocked terminal states. (#270)
- Added `herdr integration install copilot` for GitHub Copilot CLI hooks that report native session ids through Herdr's socket API. Copilot state still comes from Herdr's screen detection because Copilot hooks do not provide complete lifecycle coverage. When native agent session restore is enabled, Herdr can resume Copilot panes with `copilot --resume=<id>`. (#232, #386, thanks @LaneBirmingham)


### Changed
- Native agent session restore is now enabled by default for supported panes with current official integrations. Set `[session] resume_agents_on_restore = false` to disable it.
- Claude Code, Codex, GitHub Copilot CLI, Droid, Kimi Code CLI, and Qoder CLI integrations now report session identity only. Native state for those agents comes from Herdr's screen detection, while Pi, OMP, OpenCode, Kilo Code CLI, Hermes Agent, and custom socket integrations can still report state.

### Fixed
- Large long-running sessions no longer hit the frame-streaming crash fixed by the vendored libghostty-vt update. (#276)
- Copy mode now preserves linewise selection after `shift+v` while moving the cursor. (#360, #389, thanks @reobin)
- Leaving copy mode now restores the previous scroll position, or returns to the bottom when copy mode started at the bottom. (#398, #410, thanks @reobin)
- Git branch labels now resolve correctly in repositories that use Git's reftable ref format instead of showing `.invalid`. (#384, #423, thanks @LaneBirmingham)
- The official Nix flake now builds on macOS by providing Darwin SDK discovery helpers and Darwin cctools to the vendored libghostty-vt build. (#405, #407, thanks @DeevsDeevs)
- Commands launched after `--`, such as `herdr agent start ... -- opencode --session <id>`, now preserve child argv flags instead of parsing them as Herdr flags. (#383)
- Pane apps that request any-motion mouse tracking now receive hover/move events, making Textual-style TUI mouse interaction more reliable inside Herdr. (#419)
- Claude Code background-agent wait text in scrollback no longer keeps an idle pane marked working after the background agent has completed.
- Claude Code and Codex transcript or expanded-detail viewers no longer publish a false idle state while the pane is still showing active agent status.
- Claude Code question prompts that use the arrow-glyph selector are now detected as blocked.
- Kiro sub-agent tool approval prompts are now detected as blocked instead of working. (#388)
- Shift-letter prefix bindings such as `prefix+shift+n` now work in legacy SSH terminal sessions that send uppercase letters without separate Shift metadata. (#312)
- Idle panes now avoid repeated full foreground-process scans, reducing idle CPU on sessions with many panes. (#439)
- Restored native agent sessions now resume across background workspaces and tabs after the first client provides terminal context instead of waiting until each pane is focused.
- Pane input no longer waits behind the PTY actor's idle read poll, restoring responsive typing at quiet shell prompts. (#379)
- Pane apps that query OSC 4 ANSI palette colors now receive the active terminal palette response, so OpenCode and similar TUIs can enable system-theme behavior inside Herdr. (#387)
- Pane apps that query terminal capabilities with XTGETTCAP now receive supported capability responses, improving feature detection in Neovim and similar terminal apps. (#393)
- Pane text selection now derives its highlight colors from the host terminal or active Herdr palette instead of forcing the theme's blue accent. (#298)
- `herdr channel set preview` and `herdr channel set stable` now update direct installs from the selected channel immediately, reject preview on Homebrew and Nix installs before changing config, and show package-manager guidance for managed installs.
- Plain `herdr update` and remote binary replacement now ask before stopping running sessions, avoid protocol-heavy prompt text, and leave the current install untouched when the user chooses not to stop active pane processes. Explicit `--handoff` update flows try live handoff without a second handoff prompt.
- Remote bootstrap now uses the remote shell only for PATH discovery and runs internal probes through `/bin/sh`, so `herdr --remote` can detect existing installs when the remote login shell is fish. (#396)

## [0.6.6] - 2026-05-31

### Added
- Custom command keybindings now accept an optional `description` field to provide user-defined descriptions shown in the keybind help panel instead of the default `'custom command'` label. (#362)

### Fixed
- The OpenCode integration no longer treats `session.created` or `session.updated` plugin events as idle signals, so active sessions stay marked working until OpenCode reports `session.status` or `session.idle`. (#351)
- New interactive panes now use login-shell startup on macOS by default so Homebrew and other login PATH setup is available, with `terminal.shell_mode = "non_login"` as an opt-out. (#350)
- Claude Code panes no longer stay blocked after stale permission-prompt reports when the visible screen has returned to idle or working state. (#349)
- Codex panes no longer stay working because stale `esc to interrupt` text remains above a visible idle prompt, and visible approval-review work is now preserved as working. (#352)
- Sidebar Git status refresh now deduplicates workspaces from the same checkout and reuses cached ahead/behind results when refs have not changed, reducing idle CPU from repeated `git` polling. (#353)
- Update prompts, toasts, and docs now distinguish installing a new binary from stopping or reattaching a running Herdr session to use it.
- Large restored sessions no longer leave restored or newly split panes without shells after startup, and live handoff keeps PTY ownership bounded to one master fd per pane. (#357)
- Pane shutdown no longer warns that a pane is still alive after the direct child has already exited and been reaped. (#338)
- Closing the last pane or tab in a parent worktree workspace now shows the existing confirmation before closing the whole worktree group. (#369)

## [0.6.5] - 2026-05-29

### Added
- Added pane copy mode at `prefix+[` with keyboard navigation, visual selection, and clipboard yank support. (#231)
- Added `foreground_cwd` to pane and agent API/CLI responses so integrations can inspect the active foreground process directory without changing the existing pane/workspace `cwd` semantics. (#345)
- Added read-only `agent_session` metadata to pane and agent API/CLI responses when official integrations report native session references.

### Fixed
- Live handoff now preserves terminal state when transferring supported running panes to a replacement server.
- WSL clipboard writes now prefer OSC 52 before WSLg clipboard tools, so mouse selection and double-click copy populate Windows clipboard history in Windows Terminal. (#333)
- Incomplete host terminal OSC default-color replies no longer get misread as Alt-key input and forwarded into panes, preventing interactive prompts such as `gh auth login --web` from aborting on split `ESC ]` input. (#279, #306, #344)
- Workspace rename prompts and background notifications now use live cwd-derived workspace labels instead of stale session labels. (#332)
- `herdr session stop` no longer fails on zero-duration socket timeouts when the stop deadline is nearly exhausted.
- Update preview instructions now wrap long package-manager commands instead of truncating the shell command suffix.
- Restored native agent resume panes now fall back to a shell when the resumed agent exits instead of closing the whole pane.

## [0.6.4] - 2026-05-27

### Fixed
- Fixed macOS server startup with large restored sessions by raising the server file descriptor soft limit, preventing new panes from failing with `dup of fd N failed` or `Too many open files` around 40 live panes. (#327)

This is a hotfix for v0.6.3. See the v0.6.3 notes for the full feature release.

## [0.6.3] - 2026-05-27

### Added
- Added native agent session restore behind `[session] resume_agents_on_restore`, allowing supported Pi, Claude Code, Codex, OpenCode, and Hermes panes with current official integrations to restart into their previous agent conversation after a Herdr server restart. (#233)
- Added opt-in pane screen history across full server restarts with `[experimental] pane_history = true` and Settings > Experiments > pane screen history. (#217, #248, thanks @icedac)
- Added a session navigator at `prefix+g` with a searchable workspace/tab/pane tree, agent state filters, mouse switching, and keyboard navigation. (#157)
- Added configurable navigate-mode movement bindings for workspace and pane navigation keys. (#193)
- Added a configurable `last_pane` keybinding action for tmux-style back-and-forth navigation to the last focused pane across workspaces and tabs. It is unset by default. (#287)
- Added scrollback support to direct agent terminal attaches. Mouse wheel and plain PageUp/PageDown now scroll the attached terminal viewport, while terminal apps that request mouse or alternate-scroll input still receive those events. The client/server protocol is now version 11.
- Added `ui.redraw_on_focus_gained` to keep the existing full redraw on outer-terminal focus gain by default while allowing users to opt out of the visible refresh. (#282)
- Added `ui.mobile_width_threshold` to configure the terminal width at which Herdr switches to the mobile single-column layout. (#317)
- Added `--handoff` for `herdr update` and `herdr --remote` to opt into live server handoff for supported running servers. Plain update and remote attach use the normal restart/stop flow by default.
- Added `pane.report_metadata` and `herdr pane report-metadata` so user hooks can customize pane titles, displayed agent names, compact status labels, and visible state labels without taking over integration-owned lifecycle or session state. (#36)
- Added tmux-style double-click token copy in panes, with temporary copy feedback and mouse passthrough preserved for terminal apps that request mouse input. (#142, #296, thanks @babymastodon)
- Added Ctrl-click URL opening inside panes for OSC 8 hyperlinks and visible `http://` or `https://` URLs when the host terminal sends the modified click to Herdr. (#307)
- Added Qoder CLI detection, terminal state heuristics, and `herdr integration install qodercli` hook support. (#308, #309, thanks @wayneleelwc)

### Fixed
- Remote bootstrap now downloads exact-version release assets for Homebrew and Nix clients instead of copying package-manager-managed local binaries into `~/.local/bin/herdr`.
- `website/latest.json` now stores asset URLs for archived releases under `releases[version].assets`, so remote bootstrap can fetch the current client version even when Homebrew and the top-level latest release are temporarily out of sync.
- App and server event queues no longer stall under load, improving delivery of pane and agent state updates. (#265)
- Agent status subscriptions now deliver already-matching states and event-hub notifications reliably for waits and automation. (#288, #295)
- Codex background terminal waits are detected more reliably, and idle agent checking uses less CPU. (#300)
- Split OSC 10/11 host color replies are buffered correctly, so terminal apps still receive host foreground/background color responses when replies arrive in chunks. (#306, #310)
- `herdr session stop` is more reliable when the server closes the socket early or stops without sending a full response.
- The OpenCode integration now releases pane ownership on plugin dispose, preventing stale integration state after OpenCode exits. (#314)
- Linux sound alerts no longer fall back to `aplay` for mp3 files, preventing static noise on systems without `paplay`. Herdr now tries mp3-capable players such as `pw-play`, `ffplay`, `mpg123`, and `mpv` instead. (#290)

## [0.6.2] - 2026-05-23

### Added
- Added optional Nix flake support for building, running, installing, and developing Herdr with Nix. (#208, #221, #264)
- Added `terminal.new_cwd` to choose whether new panes, tabs, and workspaces follow the source pane/workspace, start in `$HOME`, use Herdr's process directory, or use a fixed path.
- Added `herdr integration install omp` for OMP's `.omp` extension directory. The extension reports OMP pane state through Herdr's socket API without relying on native `omp` process detection.
- Added CLI and socket API support for Git worktrees with `herdr worktree list/create/open/remove`, optional worktree provenance on workspace responses, and client/server protocol version 10.

### Fixed
- GitHub Copilot CLI sessions now use tested terminal heuristics for approval prompts, freeform input, plan review, and thinking states in the Agents panel. (#232, #256, thanks @LaneBirmingham)
- Kiro approval prompts are now detected as blocked in the Agents panel. (#255)
- Workspace labels now follow the live pane working directory after directory changes.
- Remote clients using local keybindings no longer show stale server keybinding warnings from the remote host.

## [0.6.1] - 2026-05-22

### Added
- Added `ui.mouse_scroll_lines` to configure how many pane scrollback lines each mouse wheel notch scrolls. The default remains 3. (#236)
- Added `--remote-keybindings local|server` for `herdr --remote`. Remote attach now uses the launching client's local keybindings by default without copying config files to the remote host; use `--remote-keybindings server` to keep the remote server's keybindings. The client/server protocol is now version 9.
- Added `experimental.reveal_hidden_cursor_for_cjk_ime = false` (opt-in), `experimental.cjk_ime_agents = []` (optional allow-list), and `experimental.cjk_ime_cursor_shape = "steady_block"` to expose the focused pane's cursor anchor to the outer terminal even when the pane requested `?25l`, restoring macOS IME candidate-window tracking for TUIs that paint their own cursor (Claude Code, pi, codex). When `cjk_ime_agents` is non-empty, the reveal applies only to focused panes whose detected agent matches one of the listed names. When the pane reports no cursor position, the anchor falls back to the pane's top-left so a stable IME hint is always available. Trade-off when enabled: an extra hardware cursor may appear in the outer terminal for apps that hide the cursor without painting a replacement. (#149, thanks @ChihGodlee)
- Added explicit sidebar Git worktree groups plus native worktree creation, existing checkout open, and safe checkout cleanup flows, configured by `[worktrees].directory`, `keys.new_worktree`, optional `keys.open_worktree`, and optional `keys.remove_worktree`. (#137)
- Added named-session reattach and stop command hints so detach and update guidance point back to the active session. (#199, thanks @Golden-Pigeon)

### Fixed
- Pane apps that query OSC 10/11 default foreground/background colors now receive the host terminal colors, so OpenCode and similar TUIs can detect light terminal themes inside Herdr. (#253)
- Codex Plan mode question prompts now override stale integration `working` reports when the visible terminal UI is clearly waiting for an answer, stale hook authority is cleared when foreground process detection sees Codex exit back to the shell, and Claude Code cancellations now recover from stale hook `working` reports when the idle prompt returns. (#249)
- Keybinding parsing now accepts non-ASCII printable keys such as `ö`, `é`, and `ğ`, including UTF-8 Alt chords. (#247)
- Kimi Code CLI sessions now use structural terminal detection for approval prompts and live thinking/tool status, improving working and blocked state reporting in the Agents panel. (#215)
- Antigravity CLI (`agy`) sessions are now detected, and their terminal UI now reports working and blocked states in the Agents panel. (#207)
- Cursor Agent sessions launched as `cursor-agent` or symlink aliases such as `agent` are now detected, and their terminal UI now reports working and blocked states in the Agents panel. (#225)
- Agent detection now ignores runtime argument strings when identifying foreground processes, reducing false positives from helper commands and wrapped processes. (#238)
- In-app notifications now stay below interactive floating overlays, so dialogs and menus remain readable and clickable while a toast is visible. (#228)
- `herdr --remote` now offers to restart the remote server after installing or replacing a remote binary, or when the running server version differs, even if the client/server protocol is still compatible.

## [0.6.0] - 2026-05-20

### Added
- Added keybinding v2 with explicit `prefix+...` syntax, array bindings per action, configurable prefix-mode pane focus, tab switching, and direct modified chords for users who opt in. (#154, #201, #202, #219)
- Added `herdr config reset-keys` to back up `config.toml` and remove custom keybindings so built-in v2 defaults apply on restart or config reload. (#154)
- Added an integrations tab in settings and first-run onboarding so users can install recommended agent integrations from inside Herdr.
- Added update badges on the sidebar menu, settings menu item, and integrations settings tab when installed integrations are outdated.
- Added `terminal.default_shell` to choose the executable used for new interactive panes. When unset, Herdr still falls back to `$SHELL`, then `/bin/sh`. (#196)
- Added native Kiro CLI detection with idle and working state heuristics. (#185)

### Fixed
- Keybinding conflict warnings now stay visible and show one readable yellow row per conflicting binding.
- Update prompts that need to stop a running server now default Enter to yes and show `[Y/n]`.
- Pending release notes no longer open automatically on startup; the latest notes remain available from the menu.
- Running `herdr server` directly now prints socket and log paths and explains that normal TUI users should run `herdr`.
- Kitty graphics virtual Unicode placeholders now render image placements instead of leaving placeholder cells behind. (#136)
- Clipboard image reads are now capped to Herdr's image payload limit, preventing oversized local clipboard images from being read into memory.
- The install script now reads Herdr's public latest-release manifest, so fresh installs use the same binary URLs as `herdr update`.
- The Claude Code integration no longer lets subagent completion hooks report durable `working`, preventing delayed recap or subagent completion events from reviving an idle pane. (#198)
- Remote clients now bridge local clipboard images into the remote pane by staging them as temporary image files and pasting the remote path, so Claude Code image paste works over `herdr --remote`. (#205)

### Breaking Changes
- Removed the separate `keys.quit` binding. Use `keys.detach`, which detaches in server mode and exits in `--no-session` mode. The default detach binding is now `prefix+q`.
- Keybindings now use explicit trigger syntax: `prefix+c` means prefix mode, while `ctrl+alt+c` is direct. Bare printable direct bindings such as `new_tab = "c"` are rejected with diagnostics because they intercept normal typing. The default keymap now gives tmux-style tab actions to `prefix+c`, `prefix+n`/`prefix+p`, and `prefix+1..9`, uses `prefix+w` for workspace navigation, and moves pane focus to `prefix+h/j/k/l`. (#154)
- The client/server protocol is now version 8. Stop and restart any running v0.5.12 server before attaching with this release.

## [0.5.12] - 2026-05-19

### Fixed
- The Claude Code integration no longer reports successful or failed post-tool hooks as `working`, and installing the updated integration removes Herdr's deprecated post-tool hook entries from existing Claude settings. (#198)
- The Codex integration now reports native `PermissionRequest` hooks as `blocked`, so permission prompts no longer stay pinned as `working` after a tool-use hook. (#198)
- Workspace and tab rename prompts now handle Backspace, Ctrl+Backspace, Alt+Backspace, Cmd+Backspace, Ctrl+H, Ctrl+W, and Ctrl+U as editing shortcuts instead of inserting stray characters or clearing unexpectedly. (#204)

## [0.5.11] - 2026-05-19

### Added
- Added the `terminal` built-in theme, which uses the host terminal's ANSI palette for Herdr UI colors. (#140, #146, thanks @babymastodon)
- Added Hermes Agent foreground-process detection with basic idle, working, and blocked heuristics. (#144)
- Added a Hermes Agent plugin integration for direct state reporting. (#144)
- Added `ui.sidebar_min_width` and `ui.sidebar_max_width` to configure the sidebar's expanded resize bounds. Defaults remain 18 and 36 columns; existing configs are unchanged. (#132, #135, thanks @ChihGodlee)

### Fixed
- Running the internal `herdr client` command from inside Herdr now respects the nested-launch guard, and the command is no longer advertised in root help. (#187)
- The Herdr agent skill now refuses to claim pane ownership unless it is running inside Herdr. (#152)
- Terminal-style docs code blocks now keep their copy button in the top-right corner. (#190)
- The sidebar `new` workspace button now aligns with the sidebar's left padding. (#189)
- Herdr now preserves `session.json` symlinks when saving persistent session state. (#139, #147, thanks @cloudmanic)
- Alt+Backspace is now preserved when forwarded into panes. (#155, #165)
- Directional pane focus now works while a tab is zoomed. (#151, #167)
- Agent detection now prefers the foreground process group leader, reducing false matches from child helper processes. (#161, #172)
- Remote attach now uses a matching `herdr` already available on the remote `PATH` before installing a new copy. (#170)
- Modified Enter input such as Shift+Enter is now preserved in supported terminals. (#168)
- Sidebar agent entries now show user-assigned agent names when available. (#145)

### Breaking Changes
- The client/server protocol is now version 7. Stop and restart any running v0.5.10 server before attaching with this release.

## [0.5.10] - 2026-05-17

### Added
- Added indexed keybind families under `[keys.indexed]` for jumping directly to workspace, tab, or visible agent positions 1-9.
- Added hook-owned custom agent status labels, so integrations can show short visual states like `indexing` without changing semantic agent status.
- Added terminal-backed agent commands and socket API methods for listing, reading, sending to, renaming, focusing, waiting on, attaching to, and starting agent terminals.
- Added direct terminal attach with `herdr agent attach <target>` and `herdr terminal attach <terminal_id>`.
- Added `ui.prompt_new_tab_name = false` for creating new tabs immediately with generated names instead of opening the rename dialog. (#123)
- Added optional `keys.edit_scrollback` to open the focused pane's retained scrollback in `$EDITOR` inside a temporary zoomed pane. (#122)


### Changed
- Renamed the focused pane fullscreen keybinding to `keys.zoom`; `keys.fullscreen` remains supported as a legacy alias.

### Fixed
- Grok Build is now detected as `grok`, with basic working, blocked, and idle state detection. Conflicting known-agent hook labels are ignored once native foreground-process detection identifies a different known agent. (#133)
- Terminal cursor shapes now forward through attached clients. (#116)
- Herdr now redraws immediately when the outer terminal regains focus.
- GitHub Copilot is now correctly detected when its process name is `copilot`. (#118)
- Integration installs now respect `PI_CODING_AGENT_DIR`, `CLAUDE_CONFIG_DIR`, and `CODEX_HOME` when choosing Pi, Claude Code, and Codex config paths. (#121)
- Split pane resize hit areas no longer overlap the first content column or row, making text selection work from the start of right and bottom panes. (#120)
- Dragging text selections near pane edges now autoscrolls into scrollback, and selection state now clears correctly when switching workspaces, tabs, or panes. (#128, #129, thanks @leeeanh)
- Zoomed panes now keep their border visible in tabs that contain multiple panes. (#115)

## [0.5.9] - 2026-05-15

### Added
- Added experimental Kitty graphics rendering for local panes and attached clients behind `experimental.kitty_graphics`, including support for larger graphics frames.
- Added `ui.toast.delivery = "system"` for OS-level background notifications, using `notify-send` on Linux and `terminal-notifier` or `osascript` on macOS.
- Added light variants for Catppuccin, Tokyo Night, Gruvbox, One, Solarized, Kanagawa, and Rosé Pine themes.
- Added `ui.mouse_capture = false` for tmux-style mouse behavior, letting the terminal handle normal clicks while still forwarding mouse input to pane apps that request it.


### Changed
- Moved experimental settings into `[experimental]`.

### Fixed
- PageUp and PageDown now scroll Herdr pane scrollback for normal panes while still forwarding keys to full-screen or mouse-reporting apps.
- Enhanced tilde key sequences now parse correctly, improving compatibility with terminals that emit them.
- `herdr integration install codex` now enables the current Codex `[features] hooks = true` flag and migrates the deprecated top-level `codex_hooks` flag.

### Breaking Changes
- `advanced.allow_nested` has moved to `experimental.allow_nested`; update configs that allow nested Herdr launches.
- The client/server protocol is now version 5. Stop and restart any running v0.5.8 server before attaching with this release.

## [0.5.8] - 2026-05-12

### Added
- Added manual pane labels through `herdr pane rename`, the `pane.rename` socket API, an optional `keys.rename_pane` binding, and the right-click pane menu.
- Added `ui.show_agent_labels_on_pane_borders`, which can show detected or reported agent names in split pane borders when no manual pane label is set.
- Added `herdr integration status [--outdated-only]` so installed agent integrations can be checked for legacy or outdated versions.
- Added an optional `keys.open_notification_target` binding for jumping to the pane behind the current notification.
- Added optional `keys.previous_agent` and `keys.next_agent` bindings for cycling through sidebar agent entries.


### Changed
- Scrolling over the tab bar now switches tabs directly, including overflowing tab bars.

### Fixed
- Indexed terminal palette colors now render correctly for 256-color terminal apps.
- Hook-based agent integrations now reject stale out-of-order reports and base notifications on effective agent state, reducing duplicate or stuck state changes.
- Background tabs now resize when the outer terminal size changes, preventing stale pane dimensions when switching back to them.
- Client shutdown now drains queued control messages more reliably.
- Pane cursors are now hidden while scrolled back, and omitted while the mobile switcher is open.
- Mobile agent switcher entries now include tab context, making agents easier to identify on narrow terminals.
- macOS foreground job detection now uses process groups, improving agent state tracking for foreground commands.
- Remote SSH no longer fails before connecting when macOS temporary bridge socket paths exceed Unix socket length limits. (#103, thanks @moonsphere)
- Nix-wrapped agent commands are now detected by their underlying agent entrypoint.
- Pane renames made through the socket API now rerender immediately.

## [0.5.7] - 2026-05-10

### Added
- Added ANSI-formatted pane reads to the CLI and socket API with `herdr pane read --format ansi` / `--ansi`, preserving colors and styles for visible and recent pane output.


### Changed
- The agents panel now highlights the currently focused agent entry, matching the active workspace styling. (#84, thanks @soomtong)

### Fixed
- Git branch and ahead/behind refreshes now run off the main loop, preventing slow Git status checks from freezing the UI.
- Update and startup flows now detect incompatible running servers earlier and give clear stop/restart guidance instead of trying to attach with a mismatched client/server protocol.
- `herdr update` now downloads and prepares the new binary before stopping a running server, reducing the chance of interrupting an active session when download or install preparation fails.

## [0.5.6] - 2026-05-09

### Added
- Added the `vesper` built-in theme. (#71, thanks @nexxeln)
- Added `herdr --remote <ssh-target>`, so you can use Herdr as a thin client for remote servers without SSHing in first. Herdr connects over SSH, bootstraps a matching remote `herdr` binary when needed, starts the remote server automatically, and streams an efficient terminal view back to your local terminal.


### Changed
- Updated the bundled `libghostty-vt` engine and removed the custom Linux C++ runtime link workaround from static builds.
- CLI workspace, tab, and pane creation now preserve the current focus by default; pass `--focus` to switch to the newly created item.

### Fixed
- OSC 8 hyperlinks emitted inside panes now remain clickable after Herdr renders them, including titled markdown-style links.
- Agent panel scope now defaults to `all` and is saved to config when changed, so choosing `current` or `all` survives session resets and upgrades.
- Native agent hook state now clears when the detected native agent exits, preventing stale hook-reported status from sticking to a pane.
- Clicking an in-app agent toast now jumps to the relevant pane and clears the toast after focus.

## [0.5.5] - 2026-05-06

### Added
- Added a mobile layout for narrow terminals, making it practical to SSH into your machine and run herdr from your phone.

### Fixed
- Non-ASCII terminal input is no longer dropped when UTF-8 characters arrive split across multiple reads.
- Native agent detection now clears agents after their foreground process exits and control returns to the shell, preventing stale agent status in the sidebar.
- Pane contents no longer shift horizontally when scrollback appears, keeping the scrollbar gutter stable.

## [0.5.4] - 2026-05-03

### Fixed
- Visible active-tab panes that finish while the outer terminal is unfocused are now marked as seen when you return to herdr, preventing stale done/attention indicators.
- IME candidate windows and mobile SSH cursor tracking now stay anchored to the focused pane during client redraws, including apps that hide the cursor, instead of drifting to sidebar or repaint positions.

## [0.5.3] - 2026-04-30

### Added
- Added named persistent sessions, so you can keep separate herdr environments for different projects or contexts while sharing the same global config. See the docs for the full session CLI. (#57, thanks @fbettag)
- Added `herdr status`, `herdr status server`, and `herdr status client` to inspect the local client, running server, protocol compatibility, socket path, and whether a restart is needed.


### Changed
- Focused panes can now still alert you through terminal notifications when the herdr terminal window is unfocused, so active work does not go quiet just because you switched to another app.

### Fixed
- Dragging pane split borders now works when the app inside the pane has mouse reporting enabled, including Claude Code no-flicker mode. (#61, thanks @EYH0602)
- Pressing the prefix key twice now forwards a literal prefix key into the focused pane in client mode again.
- `herdr integration install` and `herdr integration uninstall` now work without requiring a running herdr server.
- Pane PTYs now keep their last attached size while detached, preventing detached output from being resized or rewrapped to fallback dimensions.

## [0.5.2] - 2026-04-27

### Added
- Config can now be reloaded in the running app/server from the global menu or with `herdr server reload-config`, applying safe live settings without restarting the persistent server.

### Fixed
- Persistent server startup now surfaces config diagnostics in attached clients instead of silently hiding parse or validation errors.
- Pane backgrounds now stay transparent when the host terminal background color is unknown, while explicit terminal cell backgrounds still render correctly.
- Persistent-session toast and sound notifications now target the foreground attached client instead of firing across every connected client.
- Claude Code subagent hook events no longer make the parent Claude pane look idle or released when a subagent finishes, and permissioned tool-call completion keeps the pane in the correct working state.

## [0.5.1] - 2026-04-25

### Added
- Toast notifications can now be delivered through the outer terminal as desktop notifications. Configure this with `ui.toast.delivery = "terminal"`; see the [configuration docs](https://herdr.dev/docs/configuration/) for details.
- Herdr now writes separate capped support logs for app, client, and server modes, making persistent-session issue reports easier to diagnose without unbounded log growth.
- The bundled opencode plugin now reports question prompts as blocked while waiting for user input, then returns to working or idle when answered or dismissed. Question prompts are also detected by the default terminal-screen heuristics. (#51, thanks @mspiegel31)


### Changed
- Routine API request traces now log at debug level by default, making normal support logs smaller and easier to read while preserving detailed traces when debug logging is enabled.

### Fixed
- Pasted text and other reverse-video terminal content now stays readable when pane backgrounds are transparent. (#45, thanks @EYH0602)
- Panes now advertise a stable `TERM=xterm-256color` and `COLORTERM=truecolor` by default, improving redraw and cursor behavior in shells and remote sessions.
- Pane scrollbars once again reserve their own rightmost column instead of overlaying terminal content in persistent session mode.
- Terminal-delivered toast notifications now use the server-approved delivery decision in persistent session mode, so attaching clients do not incorrectly suppress them.
- In-app toast delivery now stays inside herdr instead of also forwarding a terminal/desktop notification.

## [0.5.0] - 2026-04-21

### Breaking Changes Please Read
- herdr now defaults to a persistent server/client session model. running `herdr` starts or reattaches to a background session server instead of launching the old single-process UI.
- quitting the UI in default mode now detaches the current client and leaves the shared session running. use `herdr server stop` to stop the background server explicitly.
- the old monolithic behavior is still available as an escape hatch with `herdr --no-session`.

### Added
- Persistent sessions are now the default product behavior. You can detach and reattach without stopping pane processes.
- Added the thin client and headless server as first-class product components, including auto-detect launch, explicit `herdr client`, and `herdr server stop`.
- Sessions now restore cleanly after full restart, preserving workspaces, tabs, panes, and running process state.
- Multi-client attach is now supported. Multiple clients can connect to the same shared session.


### Changed
- In persistence mode, in-app quit actions now detach the current client by default instead of shutting down the whole background server.
- The current persistence model is a shared session view across attached clients. It is not yet full tmux-style per-client independent navigation.
- Restored sessions now land in terminal mode, while fresh sessions still start in navigate mode.

## [0.4.11] - 2026-04-16

### Breaking Changes Please Read
- The update flow changes in `0.4.11`. Herdr no longer installs updates silently in the background. Starting with this release, herdr only checks for updates and shows them in the UI. To install a new release, quit herdr and then run `herdr update` manually in your shell.
- This prepares the upcoming `0.5.0` persistence release. Herdr is moving from the old single-binary update model toward a persistent server/client session model, so your workspace can keep running while clients attach, detach, and reconnect.
- The reason for this change is upgrade safety. Herdr needs to stop the old running process cleanly before the new client/server model takes over, so manual update avoids mixed-version states during the transition.

### Added
- Hook-reported agent state can now use custom agent labels, so integrations are no longer limited to herdr’s built-in agent names. Custom labels now flow through pane/workspace UI and the socket API anywhere agent names are shown.

## [0.4.10] - 2026-04-14

### Added
- Prefix mode now supports custom command keybindings via `[[keys.command]]`, so you can launch detached shell helpers or open temporary overlay panes from inside herdr using the active workspace, tab, pane, and cwd context.
- Pressing the prefix key twice now forwards a literal prefix keystroke into the focused pane, which makes nested tools and terminal apps that use the same prefix easier to control.

### Fixed
- App-level key handling now normalizes enhanced keyboard reporting consistently, so shifted bindings and text like `?` and uppercase characters work correctly in navigate mode and text-entry UI.
- Ctrl+letter input is now encoded correctly when pane apps enable kitty keyboard mode, improving compatibility with terminal programs that expect CSI-u style key reporting.
- The collapsed sidebar now keeps the active workspace visibly highlighted even while you stay in terminal mode.
- Droid Mission Control screens are now treated as idle instead of active work, reducing false busy-state detection.

## [0.4.9] - 2026-04-13

### Fixed
- Droid's primary-screen redraws no longer erase pane scrollback inside herdr, while normal scrollback-clear behavior is preserved elsewhere.
- `q` is now dedicated to quitting in navigate mode instead of also acting as a generic cancel key in modals and overlays, reducing accidental quits.
- Tab bar scrolling is tighter: the scroll-right button and new-tab button now sit directly adjacent to the last visible tab without a gap, and manual scroll no longer overscrolls past the last tab.

## [0.4.8] - 2026-04-12

### Added
- Themes can now set `panel_bg = "reset"` to let herdr’s panel chrome inherit the host terminal background instead of painting an opaque panel fill. This also accepts the aliases `default`, `none`, and `transparent`.
- Ghostty-backed panes now preserve the host terminal’s default background when it matches the outer terminal theme, so terminal window transparency can show through pane content instead of being repainted as an opaque color.

### Fixed
- Clipboard writes now prefer native platform clipboard tools (`pbcopy`, `wl-copy`, `xclip`, or `xsel`) before falling back to OSC 52, which makes copy operations from panes more reliable across terminal setups.

## [0.4.7] - 2026-04-10

### Added
- The tab bar now handles large tab sets better: you can scroll overflowing tabs with the mouse controls or wheel, and reorder tabs by dragging them.
- `workspace create` and `tab create` now return the created root pane in their JSON response, so automation can act on the new pane immediately without an extra lookup.

### Fixed
- Background panes that start idle no longer show up as `done` or trigger finished-state attention until they have actually transitioned from working or blocked to idle.
- Left-click now focuses panes and right-click now opens the pane context menu even when the inner TUI has mouse reporting enabled, fixing apps like Claude Code. (#25, thanks @othavioquiliao)
- OSC 52 clipboard writes from apps running inside panes now reach the host clipboard correctly, including copy requests emitted by child processes inside the pane.
- `pane close` now removes only the targeted tab when other tabs still exist in the workspace, instead of closing the whole workspace.
- Amp approval prompts are now detected more reliably as blocked, including tool-call, command, and file edit/create approval screens.

### Breaking Changes
- Socket API clients that match `result.type` exactly need to handle `workspace_created` and `tab_created` for `workspace.create` and `tab.create`; these calls no longer return `workspace_info` and `tab_info`.

## [0.4.6] - 2026-04-09

### Fixed
- Agent state detection is now more reliable when panes are scrolled back, when Codex is running in narrow panes, and when Claude opens slash-command or settings menus, reducing false blocked or idle states.
- Mouse-driven terminal text selection now autoscrolls into pane scrollback and clears cleanly after copy, so selecting beyond the visible viewport works as expected.
- Pane terminal colors now return to the outer terminal theme after fullscreen TUIs exit, fixing cases like Droid leaving stale background colors behind. This restore path now also works correctly on macOS.

## [0.4.5] - 2026-04-09

### Added
- `herdr workspace create` and `herdr tab create` now support `--label`, so scripts and agents can name new workspaces and tabs immediately instead of creating them first and renaming them afterward.
- The global menu now includes a manual **reload keybinds** action, so you can apply `config.toml` keybinding changes without restarting herdr.
- The socket API and CLI now expose a `done` agent status, including `herdr wait agent-status --status done`, so automation can distinguish finished agent runs from panes that are merely idle.


### Changed
- Session state is now saved automatically with a debounce while you work, so recent workspace, tab, pane, and sidebar changes are preserved more reliably even if herdr exits unexpectedly.

### Fixed
- Only the focused pane now owns the terminal cursor, which removes stray cursor blocks from unfocused panes.
- In-app **What's New** / release notes now render inline code spans and fenced code blocks correctly.
- Default numbered tabs now stay auto-named when you keep or rename them back to their numeric label, so generated tab numbering stays compact and predictable.

## [0.4.4] - 2026-04-08


### Changed
- The expanded sidebar can now be split into resizable workspace and agent sections with a draggable divider, and that section sizing is preserved across restarts.

### Fixed
- IME input now works properly for Chinese and other UTF-8 input methods in pane terminals, so candidate selection no longer falls back to typing raw digit keys. (#9, thanks @Edmund-a7)
- `herdr pane run ...` now uses the bracketed-paste-aware input path, improving compatibility with shells and terminal apps that expect pasted command text to arrive atomically.
- The local socket API is more robust and secure: its Unix socket is now restricted to the current user, and long-running output waits and subscriptions stop cleanly on disconnect or shutdown instead of hanging indefinitely.

## [0.4.3] - 2026-04-07

### Fixed
- Update checks and in-app **What's New** release notes no longer depend on GitHub’s release API, which avoids the transient 403 failures from the previous update path.
- `herdr pane run ...` now submits the full command atomically in one request, fixing cases where scripted commands did not reliably execute because the final Enter was sent separately.
- Bare line-feed input is now preserved in raw terminal input instead of being normalized to Enter, fixing Linux terminal cases where inputs like Shift+Enter or Ctrl+J could be interpreted incorrectly.

## [0.4.2] - 2026-04-07

### Added
- The expanded sidebar agent panel can now switch between the current workspace and all workspaces, so you can scan and jump to agents across the whole session.
- The collapsed sidebar now shows compact per-pane agent indicators, so you can keep an eye on agent activity without reopening the full sidebar.


### Changed
- The sidebar now handles larger workspace sets more cleanly: the workspace section has headers, its own scrolling, better-aligned drag/drop slots, and manual width changes persist across restarts. Double-clicking the divider resets it to the configured default width.
- Pane scrollback is now configured with `advanced.scrollback_limit_bytes`, matching Ghostty's byte-based scrollback limit. Set it to `0` to disable pane scrollback entirely. The old `advanced.scrollback_lines` key is still accepted as an alias, but it now uses the same byte-based value.
- Linux release binaries now ship with libghostty SIMD enabled again without reintroducing the musl startup issue, restoring the optimized Linux build path.

### Fixed
- Typing in pane terminals on macOS is responsive again after the Ghostty migration, by keeping a persistent per-pane Ghostty key encoder instead of rebuilding it on every keypress.
- The collapsed sidebar expand toggle works again.
- Creating a new tab now waits until you confirm the dialog, so cancelling the new-tab flow no longer leaves behind an unwanted tab.
- Copying selected pane text now uses Ghostty's native selection extraction, which preserves wrapped text and wide characters more accurately.
- Session restore is more tolerant of older and current snapshot formats, including pre-tab session files.

## [0.4.1] - 2026-04-06

### Fixed
- Fixed Linux release binaries crashing on startup.

## [0.4.0] - 2026-04-05

### Major Changes
- Herdr now uses a Ghostty-backed terminal engine as its pane runtime.
- The legacy vt100 pane backend has been removed, making Ghostty the single terminal backend going forward.

### UX and Interaction
- Workspaces can now be reordered by dragging them in the sidebar.
- Notification sounds now support custom mp3 file overrides, with either one shared file or separate files for finished vs needs-attention alerts.

### API and Integration
- Workspace API ids are now stable, making socket and CLI automation more predictable across workspace changes and restores.

### Packaging and Runtime
- macOS builds now statically link the vendored `libghostty-vt`, preserving the single-binary install and update flow.

## [0.3.2] - 2026-04-03


### Changed
- The global launcher now surfaces update-related actions more clearly: when release notes are available you can open **What's New**, and when an update has been downloaded you can **quit to apply update** directly from the menu.
- Release notes are now retained as the latest available notes after you dismiss the startup modal, so you can reopen them later from the UI instead of only seeing them once.

### Fixed
- Fixed held-key repeat in terminal panes on macOS terminals that send explicit repeat events through the enhanced keyboard protocol, restoring continuous backspace, character, and arrow-key repeat without letting modal close/confirm key repeats leak into the shell.

## [0.3.1] - 2026-04-03

### Added
- New tabs now open directly into the rename flow, with the default tab name prefilled and replaced on first type so you can name tabs as you create them.


### Changed
- Polished modal layout and spacing across onboarding, settings, keybind help, and release notes so overlays feel more consistent and their content/actions line up more cleanly.
- Debug builds now use separate runtime/config paths from normal releases, which avoids local development sessions colliding with your main herdr install.

### Fixed
- Starting a second herdr instance against an active socket now fails fast with a clear error instead of clobbering the running session.
- Fixed pane and agent state updates being dropped under internal event queue pressure, which could leave a pane showing stale status after work finished.
- Fixed onboarding modal sizing and click targets, and corrected release-notes scroll calculations when a scrollbar is present.

## [0.3.0] - 2026-04-03

### Major Changes
- Added tabs within workspaces, so a single workspace can now hold multiple terminal tab contexts with their own pane layouts.
- Added first-class tab support to the local socket API and CLI wrappers, including `herdr tab ...` commands and tab ids like `1:2` alongside workspace-scoped pane ids.
- Added built-in direct integrations for pi, claude code, codex, and opencode, plus authoritative hook-driven state reporting so supported agents can report semantic state directly instead of relying only on screen heuristics.
- Added a post-update release-notes screen so herdr can explain what changed after an update is installed.

### UX and Controls
- Added optional direct pane-focus keybindings for terminal mode, so you can switch panes with modifier shortcuts like `alt+h` or `alt+right` without entering navigate mode first.
- Reworked keybind discoverability so the in-app keybind help now shows all supported actions, including optional bindings that are currently unset.
- Keybind help now uses a centered scrollable modal with mouse and keyboard scrolling, matching the release-notes interaction model more closely.
- Popups and action-button interactions now use more consistent modal geometry and button semantics across the UI.
- Polished the sidebar agent section so it focuses on detected agents only and uses clearer two-line agent cards with more breathing room.

### Behavior Fixes
- Hook-driven agent state updates now stay correct in tabbed workspaces.
- Modifier-only keypresses no longer leak into panes as stray input.
- Multi-tab agent labels now include tab names when that extra context matters.
- Workspace identity now follows the first tab's root pane again instead of stale creation-time cwd.
- Background notification suppression is now tab-aware rather than workspace-wide, so background tabs in the current workspace can still alert correctly.

### Documentation
- Updated the README, configuration guide, integrations guide, skill, and socket API docs to reflect tabs, direct integrations, unset optional keybindings, direct terminal-mode navigation examples, workspace-scoped pane ids, and the current workspace identity/sidebar model.

## [0.2.4] - 2026-04-01

### Fixed
- Fixed a macOS-only startup misdetection where pi could briefly appear as codex in the sidebar because process environment entries were being parsed as command-line arguments.

## [0.2.3] - 2026-03-31


### Changed
- Mouse wheel handling now follows the tmux/Ghostty model more closely: fullscreen apps receive wheel input when they own scrolling, while herdr keeps host scrollback for panes that are behaving like a normal terminal transcript.
- Pane scrollbars now only appear when herdr has real host scrollback for that pane, instead of implying a host-managed scroll position for app-owned scrolling.

### Fixed
- Fixed Codex and pi panes becoming unscrollable in herdr by preserving recoverable host history for top-anchored normal-screen output, without relying on alternate-screen scrollback retention.
- Fixed pane wheel routing so apps using mouse reporting or alternate-scroll behavior can receive scroll input directly instead of having herdr always intercept it.

## [0.2.2] - 2026-03-31

### Fixed
- Fixed pane scrollbars so they reserve their own lane instead of drawing over terminal content, which makes scrolling and scrollbar dragging behave more cleanly in narrow panes.
- Fixed alternate-screen scrollback handling so full-screen terminal apps can preserve recoverable history inside herdr panes instead of losing rows that scroll off.
- Fixed Codex in herdr panes losing transcript/history while running in alternate screen, so past output remains scrollable instead of disappearing as the session grows.
- Hid the rendered terminal cursor while a pane is scrolled back, avoiding stray cursor blocks appearing in the wrong place during history navigation.

## [0.2.1] - 2026-03-31

### Added
- Herdr now checks for updates at startup and periodically while it stays open, so long-running sessions can still discover new releases without a restart cycle.
- Added a lightweight bottom-right toast when an update has been downloaded and is ready, with a simple restart-to-use-it flow.


### Changed
- Rendering is now driven more directly by app events instead of relying as much on polling, which makes the UI feel snappier and cuts unnecessary redraw work.

### Fixed
- Restored smooth fast spinner animation for working agents.
- Closing a pane or workspace now reliably terminates the processes running inside that pane session instead of leaving shells or child processes behind.
- Fixed bracketed paste handling so incomplete paste sequences are preserved across read timeouts instead of being dropped or misread.

## [0.2.0] - 2026-03-30

### Added
- Added a local Unix socket API for controlling running herdr sessions, including workspace and pane management, pane reads, text/key input, pane splitting, and output waits.
- Added event subscriptions over the socket API for workspace and pane lifecycle events, pane output matches, and agent state changes.
- Added CLI wrappers on top of the socket API with `herdr workspace ...`, `herdr pane ...`, and `herdr wait ...`, using compact public ids for scripting and agent orchestration.
- Added a settings popup with mouse support for changing themes, sound alerts, and toast notifications from inside herdr.
- Added 9 built-in themes: catppuccin, tokyo night, dracula, nord, gruvbox, one dark, solarized, kanagawa, and rosé pine.
- Added interactive pane scrollbars, manual sidebar resizing, and upstream git ahead/behind indicators in the workspace sidebar.


### Changed
- Redesigned the sidebar into a two-section layout that separates workspace-level triage from per-agent detail, making it easier to supervise multiple agents in parallel.
- Agent state names exposed in the UI and integration surfaces now use `working` and `blocked`.
- Herdr now blocks nested launches by default when started inside a herdr-managed pane; set `advanced.allow_nested = true` to opt back in.

### Fixed
- Improved terminal keyboard protocol parsing and input forwarding across terminal variants, including better handling for shifted printable keys.
- Fixed Ghostty on macOS misparsing some arrow-key and modifier/enhanced key sequences.
- Refined sidebar rollups and pane ordering so workspace status and agent lists stay more stable and predictable.

### Documentation
- Refreshed the README, socket API reference, and reusable agent skill docs to better explain herdr's agent multiplexer model and integration surface.

## [0.1.2] - 2026-03-28

### Added
- Added first-run onboarding flow that lets you choose notification preferences (sound and toast) on startup.
- Added optional visual toast notifications in the top-right corner for background workspace events (completion and attention-needed alerts).
- Added configurable keybindings for all navigate mode actions: new workspace, rename workspace, close workspace, resize mode, and toggle sidebar. See the [configuration docs](https://herdr.dev/docs/configuration/) for the full key reference.
- Added configuration validation with startup diagnostics. Invalid key combinations or duplicate bindings now fall back to safe defaults with a visible warning.


### Changed
- **Breaking:** Default prefix key changed from `ctrl+s` to `ctrl+b` to avoid common terminal flow control conflicts.
- Workspaces now derive their identity from the repository or folder of their root pane, updating automatically as you navigate. Custom names act as overrides rather than static labels.
- Sidebar now shows workspace numbers again in expanded view.
- Refined sidebar presentation with consistent marker/name/state ordering and comma-separated agent summaries.
- Keybinding parser now accepts special keys (`enter`, `esc`, `tab`, `backspace`, `space`) and function keys (`f1`–`f12`).

### Documentation
- Split configuration reference into dedicated configuration docs with full keybinding documentation and config diagnostics explanation.

## [0.1.1] - 2026-03-28

### Added
- Added optional sound notifications for agent state changes, including a completion chime when background work finishes and an alert when an agent needs input.
- Added per-agent sound overrides under `[ui.sound.agents]`, so you can mute or enable notifications by agent instead of using one global setting. Droid notifications are muted by default.


### Changed
- Request alerts now play even when the agent is in the active workspace, while completion sounds remain limited to background workspaces.

### Fixed
- Improved foreground job detection on Linux and macOS so herdr can recognize agents that run through wrapper processes or generic runtimes, including cases like Codex running under `node`.
- Made Claude Code state detection more stable by handling more spinner variants and smoothing short busy/idle flicker during screen updates.

## [0.1.0] - 2026-03-27

### Added
- Initial release.
