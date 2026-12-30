---
title: Move around
description: Find agents and workspaces, read scrollback, and use the mouse to select, copy and open links.
---

Find a terminal, read what scrolled past, and copy it.

## Go to anything

`ctrl+b g` lists every open terminal, grouped by workspace, with each agent's
state.

![The Go to list: five terminals grouped by workspace, each with its agent and state](../../../assets/terminal/goto.png)

| in the list | keys |
|---|---|
| move | `↑` `↓` or `j` `k` |
| move 8 rows | `ctrl+d` / `ctrl+u` |
| previous / next workspace | `←` / `→` |
| search | `/`, then type |
| show only blocked / working / idle / done agents | `b` / `w` / `i` / `d` |
| show all again | `a` |
| go there | `enter` |
| leave search, then close | `esc` |

Press `b` to see who is waiting for you:

![The Go to list showing only the one blocked agent](../../../assets/terminal/goto-blocked.png)

## Workspace picker

Press `ctrl+b w`, highlight a workspace with `↑` `↓` and press `enter`. Keys
`1` to `9` switch at once. See [navigate mode](/start/keys/#navigate-mode).

![Navigate mode: the bottom bar shows its keys](../../../assets/terminal/picker.png)

## Sidebar

| do this | to |
|---|---|
| `ctrl+b b` or click the toggle | show or collapse the sidebar |
| click a workspace or agent | go there |
| drag a workspace | reorder it |
| drag the sidebar edge | change the width |
| double-click the edge | reset the width |
| click the sort label over the agents | group by workspace or sort by priority |
| click **new** | make a workspace |
| click **menu** | settings, jobs, keys, reload, add machine, detach |
| right-click a workspace | rename, close, worktree actions |

To change what the rows show, see [Sidebar](/customize/sidebar/).

## Jump to an agent

Click it in the sidebar, or find it with `ctrl+b g`. Press `b` there to see only
agents that wait for you. From a shell:

```sh
klark agent focus reviewer
```

To step through agents from the keyboard, bind
[next_agent](/start/keys/#actions-with-no-default-key).

## Open a notification's target

While an in-app notification shows, click it or press `ctrl+b o` to go to its
pane. In-app notifications are off by default:

```toml
[ui.toast]
delivery = "klark"
```

See [Notifications](/customize/notifications/).

## Read scrollback

- Turn the mouse wheel over a pane, or drag its scrollbar.
- `ctrl+b e` opens the scrollback in `$EDITOR` (`vi` if unset).
- `ctrl+b [` starts copy mode, to move, search and copy with the keyboard.

| in copy mode | keys |
|---|---|
| move | arrows or `h` `j` `k` `l` |
| word forward / back / end | `w` / `b` / `e` |
| line start / first character / end | `0` / `^` / `$` |
| previous / next paragraph | `{` / `}` |
| page up / down | `ctrl+b` / `ctrl+f` |
| half page up / down | `ctrl+u` / `ctrl+d` |
| top / bottom | `g` / `G` |
| search forward / back | `/` / `?`, then `n` / `N` |
| select characters / lines | `v` or `space` / `V` |
| copy and leave | `y` or `enter` |
| leave | `q` |

`esc` first clears the selection or search, then leaves. If `ctrl+b` is your
prefix, it starts a prefix command, so use `PageUp` to page up.

## Select and copy with the mouse

Drag over text and release: it is copied. Double-click copies a word, and
dragging from the second click selects more words.

To keep the selection until you press `ctrl+c` (or `cmd+c`, if your terminal
passes it on):

```toml
[ui]
copy_on_select = false
```

## Open links

Point at an `http` or `https` link and it is underlined. Click it to open it.
`ctrl+click` works too.

### Open paths

File and folder paths that a pane prints work too. Point at one and, if it
exists, it is underlined; click it to open it. Relative paths are read from the
pane's current folder; `~`, `file://` links, quoted names with spaces,
`path:12:5` and paths wrapped over several rows are understood.

| what you click | what happens |
|---|---|
| text, code, Markdown | a read-only preview in a popup, at the line if one is given |
| PNG, JPEG, WebP, GIF (first frame) | the picture in the popup; its size only, where pictures cannot be shown |
| folder | a new tab in the workspace, in that folder |
| anything else | its name, type and size |

In the preview, scroll with the arrows, `PageUp`, `PageDown`, `j` `k`, `g` `G`
or the wheel, search with `/` then `n` `N`, and close with `q` or `esc`. When you
are at the pane's machine (not over SSH or `klark --remote`), `r` shows the file
in the file manager and `o` opens it with the default app. `o` is offered only
for documents, pictures and media, and for source files that open in an editor:
never for programs, scripts, app bundles or files with the execute bit. Files
over 10 MB, pictures over 40 megapixels and files that look like credentials are
not shown.

A path opens a third of a second after the click, so that a double-click can
still select the word under it and open nothing; typing, scrolling or dragging
in that moment calls the open off too.

A drag that starts on a path selects text as usual. A program that uses the
mouse itself (`vim`, `lazygit`) keeps its clicks: right-click the path there to
preview it, copy it or show it in the file manager.

To hand clicked paths to the system's default app instead, or to switch this off:

```toml
[terminal]
path_clicks = "system"   # or "off"; the default is "preview"
```

The same preview works from a shell: `klark preview src/main.rs:40`.

## More mouse actions

| do this | to |
|---|---|
| click a pane or tab | focus it |
| drag a split border | resize panes |
| drag a tab | reorder it |
| turn the wheel over the tabs | switch tabs |
| right-click a tab or pane | rename, close, split, zoom |
| right-click a path in a pane | preview, copy path, show in file manager |

A program that uses the mouse itself receives clicks inside its pane. To let your
terminal handle the mouse instead, set `mouse_capture = false` under `[ui]`.
