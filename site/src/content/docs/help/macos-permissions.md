---
title: macOS permissions
description: Check and grant the permissions klark needs, so macOS stops asking.
---

The klark server runs apart from your terminal app. So macOS holds **klark**, not
the terminal, responsible for what programs in panes do. Grant the permissions to
klark. Linux and Windows users can skip this page.

## Check with klark doctor

```sh
klark doctor
```

If all is well it prints one line. If something is missing, it opens a local page
with a button for each missing permission. Each card turns green when you switch
it on. The command ends when everything is granted, or after 4 minutes without
activity.

| option | does |
|---|---|
| `--no-browser` | print what is missing and how to fix it |
| `--json` | print the result for scripts |

It exits 0 when all is good and 1 when something is missing or could not be
checked. Over SSH it prints text instead of opening a page.

## Which permissions, and why

| permission | why programs in panes need it |
|---|---|
| Screen Recording | screenshots, screen video and window titles |
| Accessibility | moving windows, clicking and typing |
| Full Disk Access | files in Documents, Desktop, Downloads and other apps' folders, without a prompt for each |

If you only want the folder prompts to stop, Full Disk Access is the one that
does it. Grant the others if your agents work with the screen.

## Grant Full Disk Access

```sh
klark setup permissions
```

This opens System Settings at Full Disk Access and shows the klark binary in
Finder. Drag it into the list, or press **+** and pick it, then switch it on.
klark waits up to 5 minutes for the switch. A klark server must be running,
because only the server can tell whether klark has access.

## If klark is not listed

1. Open **System Settings > Privacy & Security**, then the permission.
2. Press **+**, then `Cmd-Shift-G`.
3. Paste the binary path that `klark doctor --no-browser` prints.

## If it is on but still missing

The entry belongs to an older klark. Select it, remove it with **-**, and add the
current binary again. macOS ties a grant to the binary you switch on, so grant the
klark you actually run. `klark doctor` notes when the server was started from a
different binary from the one it checked.

Signed releases keep their grants across updates. A klark you build yourself
without a signing certificate looks like a new app to macOS after each build.

## Turn the reminder off

klark shows a short notice when a new build is missing a permission, or when the
server starts without Full Disk Access.

```sh
klark setup permissions --never     # stop the reminders
klark setup permissions --remind    # turn them back on
```
