# Palette

The harness paints with twenty tones and five fills. Three of the tones are for the model's
text, three are the heat of a day cell and four are the tabs of the decision box (below). The names are the code's (`Tone` and `Fill` in
[`line.rs`](../../crates/writfold-harness-view/src/line.rs)); a tone says what a part of a row
means, and the terminal theme decides how it looks.

## Tones

Hex values are the 24-bit colours the code paints, and the ones the SVGs here use. The writfold.dev
screens use the same hexes.

| Tone | Name in the site's CSS | Meaning | Hex |
|---|---|---|---|
| `Plain` | `--t-fg` | Body text | the terminal's own foreground (site: `#E8E4DA`) |
| `Strong` | `--t-hi` | A tool's name, the main agent, a sent prompt | the terminal's foreground, bold (site: `#FAF8F2`) |
| `Dim` | `--t-dim` | Secondary text: tool output, hints, statuses, the rule's file | `#918D84` |
| `Faint` | `--t-faint` | Chrome: gutters, rules, box corners, an idle meter cell | `#66625B` |
| `Accent` | `--t-accent` | The harness's own voice: `❯`, the text bullet, `»`, the model's name | `#D97757` |
| `Good` | `--t-ok` | A call that returned, `complete`, a finished child | `#5DBB74` |
| `Bad` | `--t-err` | A failed or refused call, `✗`, a removed diff row's mark | `#FF6B80` |
| `Warn` | `--t-warn` | `next:`, `owes:`, `N uncertain calls`, a box that stops you | `#E5B454` |
| `Host` | `--t-host` | What the harness did itself (`◆`), or will do when the prompt is sent (a picked path) | `#A9B4F4` |
| `Amber` | `--t-amber` | A running call, a child's name, a `partial` receipt, the meter's filled cells | `#E8B98A` |

### Three tones for the model's text

Added by the [markdown RFC](../rfcs/2026-12-22-markdown-in-the-transcript.md) as amended on
22 December 2026 and built with #948. One is a colour; two are the terminal's own text with an
attribute, as `Strong` is.

| Tone | Meaning | Paints |
|---|---|---|
| `Code` | Inline code in the model's text, where the backticks were | `#7CC4D0`; cyan in 16 colours |
| `Subhead` | A heading of the third level and deeper | `Dim`'s `#918D84`, bold |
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
| `Heat1` | A day that reached the first quarter of the busiest day | `#6E5440` |
| `Heat2` | The second quarter | `#A07653` |
| `Heat3` | The third quarter | `#C99A6E` |
| `Amber` (existing) | The fourth quarter | `#E8B98A` |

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

| Fill | Meaning | Background | Text on it |
|---|---|---|---|
| `Band` | The operator's own messages | `#302E2A` | `#E8E4DA` |
| `Focus` | The row the operator has focused (agent list, a box option) | `#302E2A` | `#E8E4DA` |
| `Added` | A diff's added row | `#1E3B28` | `#C9EFD2` |
| `Removed` | A diff's removed row | `#4B2328` | `#FFD3D4` |

### Four fills for tabs

For the [approval box](approval.md) ([#966](https://github.com/writfold-dev/writfold/issues/966)). These
fills stand behind words, not behind a row: the label of a tab and two cells on each side.

| Fill | Meaning | Background | Text on it | Contrast |
|---|---|---|---|---|
| `TabOpen` | The tab that is open | `#D97757` (`Accent`) | `#1A1917`, bold | 5.6:1 |
| `TabWait` | A request with no answer yet, and Review | `#3B3832` | `#E8E4DA` | 9.2:1 |
| `TabYes` | A kept yes, or an answered question | `#1E3B28` (as `Added`) | `#C9EFD2` | 9.8:1 |
| `TabNo` | A kept no | `#4B2328` (as `Removed`) | `#FFD3D4` | 9.9:1 |

Only the open tab is bright. A tab also has a sign (`!`, `?`, `✓`, `✗`), so the fill is never the
only thing that says its state. In sixteen colours the open tab is black on yellow and the others
have no fill. Without colour the open tab has square brackets. The panel of the direction that was
not chosen (`#262420`) is in `render.py` only.

### One fill for the open mode

Planned with the [approval modes](modes.md). It stands behind the words of the mode without a sandbox
on the status line, and behind its name in the frame of the prompt.

| Fill | Meaning | Background | Text on it | Contrast |
|---|---|---|---|---|
| `ModeOpen` | The session has no sandbox and asks nothing | `#E5B454` (`Warn`) | `#1A1917`, bold | 9.2:1 |

It is used for that mode alone and is never dimmed, so a yellow ground always means the same thing.
The words stand on the yellow because yellow words are weak on a light terminal. In sixteen colours it
is black on bright yellow; without colour it is square brackets, and the name is in capitals. The mode
that asks less than the default has the fill of `TabWait`.

## Themes

The harness has two tables of the same tones: the dark one above, which is the default, and a light
one for a terminal with a white ground. The two tones that use the terminal's own foreground
(`Plain`, `Strong`) are the same in both.

### A light terminal

On white the dark tones
have too little contrast to read: `Warn` 1.9:1, `Amber` 1.8:1, `Host` 2.0:1, `Code` 2.0:1, `Good`
2.4:1, `Bad` 2.7:1, `Accent` 3.1:1, `Dim` 3.3:1. A second table has the same tones in the same hues,
each darkened until it has 4.5:1 on white. It adds no tone and changes no meaning
([#1433](https://github.com/writfold-dev/writfold/issues/1433); the tones of code are in
[syntax.md](syntax.md)).

| Tone | Dark terminal | Light terminal | On white |
|---|---|---|---|
| `Dim` | `#918D84` | `#77736B` | 4.7:1 |
| `Faint` | `#66625B` | `#A39E94` | 2.7:1 (chrome, lighter than `Dim` as on the dark ground) |
| `Accent` | `#D97757` | `#C2512C` | 4.7:1 |
| `Good` | `#5DBB74` | `#378349` | 4.7:1 |
| `Bad` | `#FF6B80` | `#D3233F` | 5.1:1 |
| `Warn` | `#E5B454` | `#986D17` | 4.6:1 |
| `Host` | `#A9B4F4` | `#5369E9` | 4.6:1 |
| `Amber` | `#E8B98A` | `#A66421` | 4.7:1 |
| `Code` | `#7CC4D0` | `#327E8B` | 4.7:1 |
| `Heat1`, `Heat2`, `Heat3` | `#6E5440`, `#A07653`, `#C99A6E` | `#E3C3A4`, `#CF9C6C`, `#BA7C40` | the ramp runs the other way: the busiest day is the darkest |

`Plain` and `Strong` stay the terminal's own foreground. The fills stay as they are: each brings its
own text colour, so it reads on any ground, and a tone on a fill is the dark one in both tables. `[screen] theme = "dark" | "light"` chooses the table,
and `WRITFOLD_THEME` goes before it; the default is `dark`. Asking the terminal for its ground is
not part of this. In 256 colours a tone takes the nearest step, except `Good`, `Code`, `SynType` and
`SynFunction`, whose nearest is under 4.5:1: they take a darker one. In 16 colours the light table
uses the normal colours, never the bright ones. In `render.py` the table is `PAPER`, and a scene with the flag `paper` is drawn
with it ([statusline.md](statusline.md#idle)).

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
- **The status box.** The site's older frames painted the branch green and `ctx`, `agents` and `auto`
  in an ink of their own (`#B7B3A8`). The code is the design: the model is accent, the branch, `auto`,
  `ctx` and `agents` are `Dim`, and the session id is `Faint`. A branch is not an outcome, so it is not
  green. The frames here follow `status.rs`.
