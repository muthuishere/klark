---
title: Themes
description: Pick a theme, follow your terminal's light or dark mode, and set your own colours.
---

The default theme is `catppuccin`.

:::tip[Say to your agent]
Switch klark to the nord theme in its config, then reload the config.
:::

An agent can edit the file for you. The settings are below.

## Pick a theme

Press `ctrl+b s` and open the theme settings, or set it in [config.toml](/customize/config/):

```toml
[theme]
name = "tokyo-night"
```

Then run `klark server reload-config`.

![The theme tab in settings](../../../assets/terminal/settings.png)

## Built-in themes

| dark | light partner |
|---|---|
| `catppuccin` | `catppuccin-latte` |
| `tokyo-night` | `tokyo-night-day` |
| `gruvbox` | `gruvbox-light` |
| `one-dark` | `one-light` |
| `solarized` | `solarized-light` |
| `kanagawa` | `kanagawa-lotus` |
| `rose-pine` | `rose-pine-dawn` |

Themes without a partner:

| theme | look |
|---|---|
| `paper` | light, off-white with a blue accent |
| `teal`, `indigo`, `forest`, `dusk` | dark |
| `dracula`, `nord`, `vesper` | dark |
| `terminal` | uses your terminal's own colours |

An unknown name falls back to the default, and `klark config check` lists the valid names.

The light `paper` theme, in a terminal with a light background:

![klark in the paper theme](../../../assets/terminal/theme-paper.png)

## Follow light and dark mode

```toml
[theme]
name = "gruvbox"
auto_switch = true
```

klark follows the appearance your terminal reports, or guesses it from the background colour. If it cannot
tell, it uses dark. With a paired theme, `name` is enough: the example switches between `gruvbox` and
`gruvbox-light`. To choose both yourself:

```toml
[theme]
auto_switch = true
dark_name = "dracula"
light_name = "paper"
```

A theme without a partner is used for both modes unless you set `dark_name` or `light_name`.

Picking a theme in settings turns `auto_switch` off.

## Custom colours

Override single colours on top of the theme.

```toml
[theme.custom]
accent = "#f5c2e7"
sidebar_bg = "#181825"
panel_bg = "reset"
```

| token | |
|---|---|
| main | `accent`, `text`, `subtext0` |
| backgrounds | `panel_bg`, `sidebar_bg`, `active_row_bg`, `selection_bg` |
| surfaces | `surface0`, `surface1`, `surface_dim`, `overlay0`, `overlay1` |
| colours | `red`, `green`, `yellow`, `blue`, `mauve`, `teal`, `peach` |

A value can be:

- hex: `#rrggbb` or `#rgb`
- `rgb(245, 194, 231)`
- a name: `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, `gray`, `darkgray`,
  `lightred`, `lightgreen`, `lightyellow`, `lightblue`, `lightmagenta`, `lightcyan`
- `reset`, to use the terminal's default

A value klark cannot read becomes cyan.

With `auto_switch` on, you can also set colours for one mode. These are applied last.

```toml
[theme.custom.light]
text = "#4c4f69"

[theme.custom.dark]
text = "#cdd6f4"
```

There is also an older `ui.accent` setting. If you set it to anything other than `cyan`, it replaces the
theme's accent unless `theme.custom.accent` is set.

## Status indicators

The mark next to each agent shows its state.

```toml
[ui]
status_indicators = "symbols"
```

| state | `dots` (default) | `symbols` |
|---|---|---|
| blocked | `●` | `×` |
| working | `●` | `◐` |
| done | `●` | `✓` |
| idle | `○` | `○` |
| unknown | `·` | `·` |

With `dots`, blocked, working and done differ by colour only. Use `symbols` if colours are hard to tell
apart.
