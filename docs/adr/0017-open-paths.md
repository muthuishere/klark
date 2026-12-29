# ADR 0017: clicking a path in a pane opens it

- Status: accepted (2026-12-29).

## Context

Panes are full of paths: compiler errors, `ls`, agents saying which file they
wrote. Only `http` and `https` links could be clicked. Reading a file meant
typing its path into an editor, and a picture could not be looked at at all.

## Decision

**Two new methods; the link ones are unchanged.** `pane.path.resolve` takes the
same parameters as `pane.link.resolve` and answers with the viewport cells of an
existing path and what it is (`file`, `image`, `dir`, `other`, and whether the
default app could only show it). `pane.path.open` opens the preview popup for an
absolute path. Neither is on the hub's allow-list. A client asks only a server
that advertises them, so an older server sees nothing new.

**The server reads the line, off its loop.** It joins soft-wrapped rows, tries
the readings of the text under the pointer (quoted, with `:line:column`,
`~`, `file://`, OSC 8 `file://` links) against the pane's foreground directory,
and keeps the first that exists. The line is copied on the app loop; every stat
runs on its own thread with a two second deadline, and at most four lookups may
be stuck at once. Text never leads to a network share path (`\\\\host\\share`): on
Windows either slash counts, as do the `\\\\?\\` and `\\\\.\\` prefixes, `file://` links that
decode to any of these and `~` followed by one. The one exception is a relative
name read from a pane whose folder is already on that share.

**Stats happen only for a click, a menu, or a pointer that has rested** for
150 ms. Nothing on the render or PTY paths looks at the filesystem.

**The client never takes a mouse event from the pane.** A press selects and
drags as before; a release where it started asks to open. An app that reads the
mouse keeps its clicks, and the pane's right-click menu is the way in there. Web
links keep winning: where the client thinks a click may be on one, a path is
opened only after the server has said it is not.

**A click waits out the double-click window.** A path opens 350 ms after the
press, the window in which a second press selects a word; the time the server
spent looking counts towards it. A second press, a drag, a key, the wheel, an
overlay or changed cells call it off, so a double-click selects and opens
nothing. Folder tabs and `system` mode wait the same way. Choosing Preview from
the menu does not wait.

**The preview is a program, `klark preview`, run in the popup pane.** It runs
where the file is, so it works for remote machines, and images use the Kitty
graphics protocol panes already support. It neutralises control and direction
override characters, reads only regular files, at most 10 MB, sizes a picture
from its header before decoding (at most 40 megapixels), and does not show
credential-like files (`klark_link::files::credential_like`, checked on the name
and on a symlink's target).

**Running something is never one click away.** The default app is offered only
for an allow list of document, picture, media and source extensions (and names
without one), never for a file with an execute bit, a directory that looks like
a bundle, or a link to any of these. An allow list, because a list of everything
that runs cannot be complete. Scripts such as `.py` and `.js` are left out even
where the default app is an editor.

**Locality is the client's to say.** `r`, `o`, `path_clicks = "system"` and
"Show in file manager" need the local endpoint, no SSH variables and no
`klark --remote`.

**`image` is a new dependency** of the klark crate, with only the `png`, `jpeg`,
`gif` and `webp` features. `png` alone, already a dependency, cannot read the
other three, and writing decoders is not worth it. It is pure Rust.

## Consequences

- The popup belongs to the server, so a second client looking at the same tab
  sees it. If the first client was local, that second client can press `r` or
  `o`, which acts on the pane's machine. Anyone who can reach that popup can
  already type in the panes.
- A click on a name that exists opens it, including a word such as `docs` in
  prose when the folder is there. `path_clicks = "off"` turns this off.
- A click opens 350 ms after the press, not at once (see above).
- Unquoted names with spaces, and paths a program broke over lines itself
  (not soft-wrapped), are not recognised.
