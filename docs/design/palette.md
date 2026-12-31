# Palette

The harness paints with thirty tones and five fills (Crisp Swiss Grid,
[RFC 2026-12-28](../rfcs/2026-12-28-harness-swiss-grid.md), #1900): ten core tones, three for the
model's text, three steps of heat for a day cell, six tabs and mode fills (`TabOpen`, `TabDanger`,
`TabWait`, `TabYes`, `TabNo`, `ModeOpen`), and eight code syntax tones. The names are the code's
(`Tone` and `Fill` in [`line.rs`](../../crates/writfold-harness-view/src/line.rs)); a tone says
what a part of a row means, and the terminal theme decides how it looks.

## Tones

Hex values are the 24-bit colours the code paints on the dark Obsidian Graphite (`#131417`) canvas,
and the ones the SVGs here use. The writfold.dev screens use the same hexes.

| Tone | Name in the site's CSS | Meaning | Hex |
|---|---|---|---|
| `Plain` | `--t-fg` | Body text | the terminal's own foreground (site: `#E5E7EC`) |
| `Strong` | `--t-hi` | A tool's name, the main agent, a sent prompt | the terminal's foreground, bold (site: `#F5F6F9`) |
| `Dim` | `--t-dim` | Secondary text: tool output, hints, statuses, the rule's file | `#858B98` |
| `Faint` | `--t-faint` | Chrome: gutters, rules, square box corners, an idle meter cell | `#505562` |
| `Accent` | `--t-accent` | The harness's own voice: `❯`, the text chevron `▸`, focus `▸`, acting `/commands` & `/skills`, `PLAN` | `#F05D3B` |
| `Good` | `--t-ok` | A call that returned, `complete`, a finished child, `AUTO` | `#4EC07A` |
| `Bad` | `--t-err` | A failed or refused call, `✗`, a danger approval rail | `#F4586A` |
| `Warn` | `--t-warn` | `next:`, `owes:`, `N uncertain calls`, low shares, `OPEN` | `#EAB642` |
| `Host` | `--t-host` | What the harness did itself (`◆`), picked `@paths`, `CONFIRM` | `#7E9EF0` |
| `Amber` | `--t-amber` | A running call, an active child, `partial`, `WAIT`/`RUN`, lit meter cells | `#D4A366` |

### Three tones for the model's text

Added by the [markdown RFC](../rfcs/2026-12-22-markdown-in-the-transcript.md) as amended on
22 December 2026 and built with #948. One is a colour; two are the terminal's own text with an
attribute, as `Strong` is.

| Tone | Meaning | Paints |
|---|---|---|
| `Code` | Inline code in the model's text, where the backticks were | `#66C5DB`; cyan in 16 colours |
| `Subhead` | A heading of the third level and deeper | `Dim`'s `#858B98`, bold |
| `Slant` | `*emphasis*` in the model's text | the terminal's foreground, slanted (SGR 3) |

`Code` is the one hue the ten did not use: it is not an outcome (green, red, yellow), not the
harness (coral, periwinkle) and not something running (amber). It means "these are the model's
literal characters", and it is used nowhere else: not for a tool's subject, a path in a receipt or
a command in a box, which have their own places.

### Three steps of heat

Added by the [usage limits RFC](../rfcs/2026-12-22-usage-limits-and-activity.md) as amended on
22 December 2026 (#884). A sequential ramp of one hue for the level of a day in the
calendar of `/usage`; its top step is `Amber`, which already means "the meter's filled cells".

| Tone | Meaning | Hex |
|---|---|---|
| `Heat1` | A day that reached the first quarter of the busiest day | `#5A392E` |
| `Heat2` | The second quarter | `#9C4E38` |
| `Heat3` | The third quarter | `#D96848` |
| `Amber` (existing) | The fourth quarter | `#D4A366` |

One hue, with lightness rising in even steps on the dark ground. They are used for a day cell and
nowhere else, and never alone: a cell's size also says light or heavy, and where the terminal has
sixteen colours or none the cell is a bar of four heights in one tone instead
([usage.md](usage.md#cells)). On a light terminal the darkest step has the most contrast, which
is why the size is there.

### The tones on the status line

Planned with [#1380](https://github.com/writfold-dev/writfold/issues/1380). No tone is new; four get
one more use there, and one loses a use. Each of these uses has a word or a sign beside it, so the
tone is never the only thing that says it.

| Tone | Its use on the status line |
|---|---|
| `Host` | The mode `confirm`; news of what Writfold did (`◆ restart to update`) |
| `Good` | The mode `auto`; `✓ copied` |
| `Amber` | The effort `high`; the lit cells of a meter |
| `Accent` | The efforts `xhigh` and `max`; the question of a stop |
| `Warn`, `Bad` | A share from 20% left, and from 5% left; `Warn` for what is owed or failed |
| `Strong` | The model's name and the folder's last name. The model's name is no longer `Accent` |

The 16-colour fallback maps Dim and Faint to bright black, Accent and Amber to yellow, Good to
green, Bad to bright red, Warn to bright yellow, Host to bright blue (`ansi16` in `theme/palette.rs`). The
256-colour fallback is the nearest cube or grey step. `NO_COLOR` paints none.

## Code

Eight tones for code (#1457), used only on the text of a fenced block and of a diff's rows:
`SynText` (the rest of a row on a diff's fill), `SynComment`, `SynKeyword`, `SynFunction`,
`SynVariable`, `SynString`, `SynNumber` and `SynType`. Their values, and what each paints, are in
[syntax.md](syntax.md).

## Fills

A fill is a background for a whole row; plain text on it takes the fill's own foreground.

| Fill | Meaning | Dark (bg / fg) | Light Cotton Paper (bg / fg) |
|---|---|---|---|
| `Band` | The operator's own messages, danger approval commands | `#1B1D22` / `#E5E7EC` | `#EFF1F5` / `#16181D` |
| `Focus` | The row the operator has focused (agent list, a box option) | `#23262E` / `#E5E7EC` | `#E4E8F0` / `#16181D` |
| `Added` | A diff's added row | `#163022` / `#C3F0D4` | `#E4F4EB` / `#134B2B` |
| `Removed` | A diff's removed row | `#3D1C22` / `#FFCFD5` | `#FCE6E9` / `#821525` |

### Five fills for tabs

For the [approval box](approval.md) ([#966](https://github.com/writfold-dev/writfold/issues/966),
[#1900](https://github.com/writfold-dev/writfold/issues/1900)). These fills stand behind words,
not behind a row: the label of a tab and two cells on each side.

| Fill | Meaning | Dark (bg / fg) | Light Cotton Paper (bg / fg) |
|---|---|---|---|
| `TabOpen` | The tab that is open | `#F05D3B` / `#131417`, bold | `#BD3212` / `#FFFFFF`, bold |
| `TabDanger` | An open `OUTSIDE` or `PUBLISH` tab (paired with a `Bad` upper-left rail) | `#F4586A` / `#131417`, bold | `#CA2036` / `#FFFFFF`, bold |
| `TabWait` | A request with no answer yet, `REVIEW`, and `FLOW` | `#24272F` / `#D5D8E0` | `#E6E9F0` / `#16181D` |
| `TabYes` | A kept yes, or an answered question | `#163022` / `#C3F0D4` | `#DCF1E5` / `#134B2B` |
| `TabNo` | A kept no | `#3D1C22` / `#FFCFD5` | `#FCE6E9` / `#821525` |

Only the open tab is bright. A tab also has a sign (`!`, `?`, `✓`, `✗`), so the fill is never the
only thing that says its state. In sixteen colours `TabOpen` is black on yellow, `TabDanger` is
bright white on red, and the others have no fill. Without colour the open tab has square brackets.

### One fill for the open mode

Planned with the [approval modes](modes.md). It stands behind the words of the mode without a sandbox
on the status line, and behind its name in the frame of the prompt.

| Fill | Meaning | Dark (bg / fg) | Light Cotton Paper (bg / fg) |
|---|---|---|---|
| `ModeOpen` | The session has no sandbox and asks nothing | `#EAB642` / `#131417`, bold | `#EAB642` / `#16181D`, bold |

It is used for that mode alone and is never dimmed, so a yellow ground always means the same thing.
The words stand on the yellow because yellow words are weak on a light terminal. In sixteen colours it
is black on bright yellow; without colour it is square brackets, and the name is in capitals. The mode
that asks less than the default has the fill of `TabWait`.

## Themes

The harness has two tables of the same tones, fills and tabs: the dark Obsidian Graphite table
above, which is the default, and the light Cotton Paper table for a terminal with a light ground.
The two tones that use the terminal's own foreground (`Plain`, `Strong`) are the same in both.

### A light terminal

On white the dark tones have too little contrast to read, so the Cotton Paper table darkens every
word tone until it reaches ≥ 4.5:1 on white in both 24-bit and 256-colour modes
([#1433](https://github.com/writfold-dev/writfold/issues/1433),
[#1900](https://github.com/writfold-dev/writfold/issues/1900); code tones are in
[syntax.md](syntax.md)), and replaces the dark row fills and tabs with native light-paper tints.

| Tone | Dark terminal (`#131417`) | Light terminal (`#FAFAFB`) | On white |
|---|---|---|---|
| `Dim` | `#858B98` | `#5C6370` | 6.1:1 |
| `Faint` | `#505562` | `#979EAB` | 2.7:1 (chrome, lighter than `Dim` as on the dark ground) |
| `Accent` | `#F05D3B` | `#BD3212` | 5.8:1 (≥ 4.7:1 on `Focus`; 256-colour step `130`, 4.7:1) |
| `Good` | `#4EC07A` | `#18713E` | 6.1:1 (≥ 4.9:1 on `Focus`) |
| `Bad` | `#F4586A` | `#CA2036` | 5.6:1 (≥ 4.5:1 on `Focus`) |
| `Warn` | `#EAB642` | `#865A00` | 6.0:1 (≥ 4.9:1 on `Focus`) |
| `Host` | `#7E9EF0` | `#3557C7` | 6.3:1 (≥ 5.1:1 on `Focus`) |
| `Amber` | `#D4A366` | `#925510` | 5.9:1 (≥ 4.8:1 on `Focus`) |
| `Code` | `#66C5DB` | `#1A6D82` | 5.9:1 |
| `Heat1`, `Heat2`, `Heat3` | `#5A392E`, `#9C4E38`, `#D96848` | `#E8C4B8`, `#DC8A72`, `#CE5432` | the ramp runs the other way: the busiest day is the darkest |

`Plain` and `Strong` stay the terminal's own foreground. Under `[screen] theme = "light"`
(`WRITFOLD_THEME=light`), fills and tabs use the Cotton Paper table above, and tones painted on a
fill use the light table as well so every row reads cleanly without heavy dark slabs. In 256
colours a tone takes the nearest step, except `Accent` (step `130`) and `SynFunction` (step `22`).
In 16 colours the light table uses the normal colours, never the bright ones. In `render.py` the
light table is `PAPER`, `PAPER_FILL` and `PAPER_TAB`, and a scene with the flag `paper` is drawn
with them ([statusline.md](statusline.md#idle)).

The website has three page themes (light, dark, paper-dark), but its terminal windows are always the
dark palette above, so the table has one hex column. For reference, the page's own roles (not
harness tones) are:

| Role | Light | Dark |
|---|---|---|
| Page background `--paper` | `#F7F4ED` | `#16221E` |
| Raised surface `--paper-raised` | `#FDFBF6` | `#293830` |
| Text `--ink` | `#1C2B25` | `#F4F2E9` |
| Accent `--accent` | `#B95324` | `#EF9262` |
| Terminal background | `#FDFBF6` | `#1A1917` |
| Terminal foreground | `#1D2320` | `#E4DFD5` |
| Terminal green, yellow | `#2F6548`, `#855C0E` | `#8FCBA6`, `#E0B04E` |

Paper-dark uses the dark values on a paper background. These are the site's badge colours; do not
use them for harness tones.

## Where it lives

| What | Where |
|---|---|
| Tone and fill names, and what each means | `crates/writfold-harness-view/src/line.rs` (`Tone`, `Fill`) |
| Hex values, 256 and 16-colour fallbacks, `NO_COLOR`, ASCII detection | `apps/writfold-agent/src/theme/palette.rs` (`rgb`, `fill_rgb`, `ansi16`), `theme.rs` (`Theme::detect`) |
| Glyphs and their ASCII map | `crates/writfold-harness-view/src/glyph.rs` |
| The SVGs on these pages | `render.py` (`PAL`, `FILL`, `TAB`), kept equal to `theme/palette.rs` |

## Checked against the website

Compared on 21 December 2026 with the site's terminal variables (`--t-*` in `assets/preview.css`
of writfold-dev.github.io) and its row painter: every hex in the tone and fill tables is identical
in code and on the site. Two differences:

- **`Plain` and `Strong`, deliberate.** The site paints them `#E8E4DA` and `#FAF8F2`; the code uses
  the terminal's own foreground (bold for `Strong`), because bright white would vanish on a light
  terminal (`theme.rs`). The frames here are what the harness looks like on a dark terminal.
- **The status line.** The site's older frames drew a rounded status box and painted the model in
  `Accent`, the branch green, and `auto`/`ctx`/`agents` in `#B7B3A8`. Under Direction C (*Crisp
  Swiss Grid*, #1900) the status line is frameless in three columns: the model is `Strong`, `AUTO`
  is `Good`, `CONFIRM` is `Host`, `FLOW` is `TabWait`, `OPEN` is `ModeOpen`, `WK`/`CTX` labels are
  `Dim` with `Amber` `▪` on `Faint` `▫` meters, and keys are `Plain` with `Dim` verbs. The frames
  here follow `status.rs`.
