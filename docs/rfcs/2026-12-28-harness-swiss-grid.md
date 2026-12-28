---
rfc: "2026-12-28-harness-swiss-grid"
title: "Harness visual design: Crisp Swiss Grid palette, native light fills, danger approvals and compact micro-labels"
status: accepted
implementation: complete
authors:
  - tarek
created: 2026-12-28
updated: 2026-12-28
issue: "https://github.com/writfold-dev/writfold/issues/1900"
milestone: "v0.6.0-dev.91.8"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Harness visual design: Crisp Swiss Grid

## Summary

Adopt Direction C (*Crisp Swiss Grid / Mono-Accent*) as the default visual
design of `writfold-agent`, amending
[`2026-12-18-harness-final-design.md`](2026-12-18-harness-final-design.md) and
[`docs/design/palette.md`](../design/palette.md):

1. **Obsidian Graphite dark table and Cotton Paper light table** with a single
   sharp Signal Orange accent (`#F05D3B` dark, `#C83918` light), cool neutral
   chrome (`#858B98` dim, `#505562` faint), and desaturated Swiss code syntax
   tones replacing neon Monokai.
2. **Native light-paper fills and tabs** when `[screen] theme = "light"`
   (`Theme::on_paper(true)`), replacing dark charcoal/forest/burgundy bars on
   light terminals while keeping WCAG ≥ 4.5:1 contrast across 24-bit and
   256-colour terminals.
3. **One new closed-palette tone: `Tone::TabDanger`** (`#F4586A` on `#131417`
   dark; `#CA2036` on `#FFFFFF` light) paired with a `Tone::Bad` upper-left
   border rail (`┌─ `, `│`) for sandbox-escape (`outside`) and publishing
   (`publish`) approval requests.
4. **Square geometry and quiet rails**: square box corners (`┌`, `├`, `└`),
   square meters (`▪`/`▫`), `▸ ` model text gutter, and `  │ ` continuation
   rails for multi-line call output (reserving `  ⎿ ` for the closing receipt,
   running status, and child cost).
5. **Tight, uppercase Swiss micro-labels and compact narrow layout**:
   - Approval boxes: tight zero-gap body, `├───` hairline divider above
     choices, uppercase tab labels (`✓ COMMIT`, `! OUTSIDE · main`,
     `? QUESTION · docs`, `REVIEW`), uppercase fact labels (`REACHES`, `WHY`,
     `WITHOUT`, `SCOPE`, etc.), and `[1] YES` / `[2] NO` / `[3] OTHER` with
     `▸ ` focus.
   - Status footer: `NΔ` changed-file count, uppercase modes (`CONFIRM`,
     `AUTO`, `FLOW`, `OPEN`), compact `WK` / `CTX` share labels without
     ` left` (reclaiming ~10 cells at 60 columns so `↓ fleet` survives on
     narrow panes), uppercase `PLAN` / `GOAL` prefix, and compact key hints
     (`ESC`, `S-TAB`, `^O`, `↓ fleet`).
   - Fleet rows: a quiet faint divider between the status footer and `● main`,
     uppercase `WAIT` / `RUN` / `BG` state prefixes, and active-child bullet
     differentiation.

## Proof obligations and tested boundary

This RFC changes no Core decision logic (`crates/writfold-core`), no schema
name, no record kind, and no guard or approval semantics. Permission boxes
still open on No, keep 300 ms / 1000 ms arming, require reading every row of a
long command before Yes, and never turn a rule's deny into a box.

What is tested (and remains unproved, as pure terminal presentation):

- **WCAG 2 contrast**: `apps/writfold-agent/src/theme.rs` verifies every word
  tone in the light table reaches ≥ 4.5:1 on white in both 24-bit and
  256-colour modes, and verifies light fills and tabs paint from the light
  table under `Theme::on_paper(true)`.
- **Glyph and ASCII completeness**: `crates/writfold-harness-view/src/glyph.rs`
  verifies every emitted glyph (`┌`, `├`, `└`, `▪`, `▫`, `▸`, `Δ`, etc.) has an
  ASCII fallback and accurate cell width.
- **Deterministic layout and golden tapes**: `writfold-harness-view` golden
  tapes (`tests/tapes.rs`, `tests/columns.rs`), `status` / `decide` / `rows`
  unit tests, and `writfold-agent` full/inline/surface tests verify exact
  cell widths, wrapping, tones, and fills.
- **Design documentation parity**: `python3 docs/design/render.py --check`
  verifies `docs/design/` SVGs and pages stay synchronized with `palette.md`,
  `syntax.md`, `language.md`, and `render.py`.

## Palette

### Tones

| Tone | Dark (`#131417`) | Light (`#FAFAFB`) | Light on white | 256-colour light override |
|---|---|---|---|---|
| `Plain` | terminal fg (`#E5E7EC`) | terminal fg (`#16181D`) | — | — |
| `Strong` | terminal fg, bold | terminal fg, bold | — | — |
| `Dim` / `Subhead` | `#858B98` | `#5C6370` | 6.1:1 | — |
| `Faint` | `#505562` | `#979EAB` | 2.7:1 (chrome) | — |
| `Accent` | `#F05D3B` | `#C83918` | 5.2:1 | step `130` (5.0:1) |
| `Amber` | `#D4A366` | `#9A5B14` | 5.4:1 | — |
| `Good` | `#4EC07A` | `#1E7A45` | 5.4:1 | — |
| `Bad` | `#F4586A` | `#CA2036` | 5.6:1 | — |
| `Warn` | `#EAB642` | `#946400` | 5.1:1 | — |
| `Host` | `#7E9EF0` | `#3557C7` | 6.3:1 | — |
| `Code` | `#66C5DB` | `#1A6D82` | 5.9:1 | — |
| `Heat1` / `Heat2` / `Heat3` | `#5A392E` / `#9C4E38` / `#D96848` | `#E8C4B8` / `#DC8A72` / `#CE5432` | — | — |

### Code syntax tones

| Tone | Dark | Light | Light on white |
|---|---|---|---|
| `SynText` | `#E5E7EC` | terminal fg | — |
| `SynComment` | `#6E7483` (`#8E94A3` on diff fill) | `#5C6370` | 6.1:1 |
| `SynKeyword` | `#E37080` | `#B8224A` | 6.2:1 |
| `SynFunction` | `#6ED995` | `#165732` | 8.6:1 (step `22`) |
| `SynVariable` | `#D4A366` | `#9A5B14` | 5.4:1 |
| `SynString` | `#89C98E` | `#256E3E` | 6.2:1 |
| `SynNumber` | `#B39BF0` | `#5D38BD` | 7.6:1 |
| `SynType` | `#6AC4D8` | `#186A7E` | 6.2:1 |

### Fills and tabs (dark and native light-paper)

| Fill / Tab | Dark (bg / fg) | Light (bg / fg) |
|---|---|---|
| `Band` | `#1B1D22` / `#E5E7EC` | `#EFF1F5` / `#16181D` |
| `Focus` | `#23262E` / `#E5E7EC` | `#E4E8F0` / `#16181D` |
| `Added` | `#163022` / `#C3F0D4` | `#E4F4EB` / `#134B2B` |
| `Removed` | `#3D1C22` / `#FFCFD5` | `#FCE6E9` / `#821525` |
| `TabOpen` | `#F05D3B` / `#131417` bold | `#C83918` / `#FFFFFF` bold |
| `TabDanger` *(new)* | `#F4586A` / `#131417` bold | `#CA2036` / `#FFFFFF` bold |
| `TabWait` | `#24272F` / `#D5D8E0` | `#E6E9F0` / `#16181D` |
| `TabYes` | `#163022` / `#C3F0D4` | `#DCF1E5` / `#134B2B` |
| `TabNo` | `#3D1C22` / `#FFCFD5` | `#FCE6E9` / `#821525` |
| `ModeOpen` | `#EAB642` / `#131417` bold | `#EAB642` / `#16181D` bold |

When `Theme::on_paper(true)` is active, tones painted on a light fill use the
light table (so every tone reads on `#EFF1F5`, `#E4F4EB`, and `#FCE6E9`). In
16-colour mode `TabDanger` paints bright white on red (`\x1b[1;97;41m`).

## Decision log

- **2026-12-28 (owner):** Selected Direction C (*Crisp Swiss Grid /
  Mono-Accent*) verbatim from the harness exploration mocks as the new default
  visual design, including uppercase micro-labels (`WK`, `CTX`, `2Δ`,
  `AUTO`/`CONFIRM`/`FLOW`/`OPEN`, `REACHES`/`WHY`/`WITHOUT`/`SCOPE`,
  `[1] YES`/`[2] NO`/`[3] OTHER`, `PLAN`, `WAIT`/`RUN`/`BG`). Marked
  `accepted` and tracked under
  [#1900](https://github.com/writfold-dev/writfold/issues/1900).
