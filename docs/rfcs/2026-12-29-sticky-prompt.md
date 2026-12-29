---
rfc: "2026-12-29-sticky-prompt"
title: "Sticky prompt bar for full-screen and pager transcript scrolling"
status: accepted
implementation: not-started
authors:
  - tarek
created: 2026-12-29
updated: 2026-12-29
issue: "https://github.com/writfold-dev/writfold/issues/1907"
milestone: "v0.7.0-dev.2"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Sticky prompt bar for full-screen and pager transcript scrolling

Amends [`2026-12-18-harness-final-design.md`](2026-12-18-harness-final-design.md),
[`2026-12-24-layout-kernel.md`](2026-12-24-layout-kernel.md), and
[`2026-12-28-harness-swiss-grid.md`](2026-12-28-harness-swiss-grid.md)
(Direction C, *Crisp Swiss Grid*). Adds zero new palette tones or fills.

## Summary

When scrolling through a long multi-turn session in `writfold-agent` full-screen
mode or the `Ctrl+O` output pager, a turn's user prompt scrolls off the top of
the viewport, leaving the operator reading tool calls and diffs without seeing
which prompt produced them.

This RFC adds a **2-row sticky prompt header** pinned to the top of the
transcript viewport (`screen rows 0..2`) whenever the active turn's prompt has
scrolled strictly above the viewport:

1. **Zero new tones or fills** — uses Writfold's closed Direction C palette
   (`Fill::Band`, `Tone::Accent` `❯`, `Tone::Strong` / `Tone::Dim` prompt text,
   `Tone::Host` picked `@paths`, `Tone::Warn` for `PRE-CUT` / `REWOUND` badges,
   `Tone::Faint` `─` hairline rule).
2. **Zero scroll jitter and zero feedback loops** — uses **fixed-coordinate
   overlay projection**: the canonical scroll offset `top` and bottom limit
   `last_top` never depend on `sticky_rows`. Every visible transcript body row
   `r` always renders at screen row `r - top`, regardless of whether the sticky
   bar is visible.
3. **All-or-nothing 2-row clearance** — whenever the *next* prompt begins within
   `[top, top + 2)`, the sticky bar yields (`sticky_rows = 0`), preventing both
   occlusion of arriving prompts and touching `Fill::Band` rows.
4. **Proofs first** — all visibility, nearest-above, height-conservation,
   non-occlusion, monotonicity, zero-jitter, compaction, and jump-target
   decisions live in a pure `no_std` kernel `crates/writfold-cells/src/sticky.rs`,
   extracted via Charon/Aeneas and proved in Lean 4
   (`proofs/cells/Cells/Sticky.lean`), plus bounded Kani checks
   (`crates/writfold-cells/src/bounded.rs`).

## Proof obligations

All layout and scroll-geometry decisions belong in `crates/writfold-cells`
(proved in its own Lake project `proofs/cells/` and checked by
`scripts/cells_proofs.py check`, #1400). This RFC changes no Core decision
logic (`crates/writfold-core`), no schema name, no record kind, and no guard or
approval semantics.

### 1. Pure decision kernel (`crates/writfold-cells/src/sticky.rs`)

No IO, no strings, `#![no_std]`, Charon/Aeneas-friendly `while` loops (matching
`cut.rs` and `row.rs`):

```rust
pub const MIN_VIEWPORT: usize = 8;
pub const STICKY_HEIGHT: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub pinned: Option<usize>,
    pub sticky_rows: usize,
    pub body_start: usize,
    pub body_rows: usize,
    pub scrolled_past: usize,
}

/// Largest index `i < spans.len()` with `spans[i].end <= top`.
pub fn latest_above(spans: &[Span], top: usize) -> Option<usize>;

/// Pure sticky layout decision for `(spans, top, viewport_rows)`.
pub fn resolve(spans: &[Span], top: usize, viewport_rows: usize) -> Layout;

/// Jump target for Alt+Up / `[`: latest `span.start < top`.
pub fn prev_prompt(spans: &[Span], top: usize) -> Option<usize>;

/// Jump target for Alt+Down / `]`: earliest `span.start > top`.
pub fn next_prompt(spans: &[Span], top: usize) -> Option<usize>;

/// Whether a prompt predates the latest compaction cut (`span.end <= cut`).
pub fn is_pre_cut(span: Span, latest_cut: Option<usize>) -> bool;
```

### 2. Lean 4 theorems (`proofs/cells/Cells/Sticky.lean`)

Assuming `ValidSpans (spans : List sticky.Span)`:
- `∀ i < spans.length, spans[i].start.val < spans[i].end.val`
- `∀ i j, i < j → j < spans.length → spans[i].end.val ≤ spans[j].start.val`

All 11 headline theorems audited in `proofs/cells/Audit.lean`
(axioms ⊆ `{propext, Classical.choice, Quot.sound}`):

1. `resolve_total`:
   `top.val + 2 ≤ Usize.max → sticky.resolve spans top vp ⦃ _ => True ⦄`
2. `height_conserved`:
   `r.sticky_rows.val + r.body_rows.val = vp.val ∧ (r.pinned.isSome ↔ r.sticky_rows.val = 2) ∧ (r.pinned.isNone ↔ r.sticky_rows.val = 0)`
3. `body_floor`:
   `r.pinned.isSome → 6 ≤ r.body_rows.val ∧ 8 ≤ vp.val`
4. `pinned_is_strictly_above`:
   `r.pinned = some i → i.val < spans.val.length ∧ spans.val[i.val].end.val ≤ top.val ∧ r.scrolled_past.val = top.val - spans.val[i.val].start.val ∧ 1 ≤ r.scrolled_past.val`
5. `no_duplicate_with_visible_prompt`:
   `r.pinned = some i → spans.val[i.val].end.val ≤ r.body_start.val`
6. `never_occludes_any_prompt`:
   `∀ j < spans.val.length, spans.val[j].end.val ≤ top.val ∨ top.val + r.sticky_rows.val ≤ spans.val[j].start.val`
7. `nearest_above_maximality`:
   `r.pinned = some i → ∀ j < spans.val.length, spans.val[j].end.val ≤ top.val → j ≤ i.val`
8. `monotone_in_scroll`:
   `top₁.val ≤ top₂.val → resolve(top₁).pinned = some i₁ → resolve(top₂).pinned = some i₂ → i₁.val ≤ i₂.val`
9. `zero_jitter_stability`:
   `r.body_start.val = top.val + r.sticky_rows.val`, and
   `∀ k < spans.val.length, spans.val[k].start.val ≤ top.val + 1 → top.val < spans.val[k].end.val → r.pinned = none`
10. `empty_and_top_unpinned`:
    `(spans.val = [] ∨ top.val = 0 ∨ vp.val < 8) → r.pinned = none ∧ r.sticky_rows.val = 0`
11. `jump_lands_unpinned` and `pre_cut_iff`:
    `prev_prompt` / `next_prompt` returns `some s` strictly `< top` / `> top`
    with `resolve(spans, s, vp).pinned = none`; and
    `is_pre_cut span (some c) = true ↔ span.end.val ≤ c.val`.

Bounded Kani checks in `crates/writfold-cells/src/bounded.rs` additionally
verify `resolve`, `prev_prompt`, and `next_prompt` for up to 4 spans and row
coordinates up to 32.

### 3. Tested and unproved boundary

- Line formatting (`crates/writfold-harness-view/src/sticky.rs`), anchor
  recording in `live.rs` / `transcript.rs` / `scene/rewind.rs`, terminal scroll
  region shifting (`apps/writfold-agent/src/full/page.rs`), click/selection
  routing, and key bindings stay tested-only via golden and property tests in
  `apps/writfold-agent/src/full/tests.rs` and `docs/design/src/sticky.txt`.

## Visual and interaction design

### Anatomy of the 2-row sticky header

- **Row 0 (`Fill::Band`, full width):**
  - **Left lead (2 cells):** `❯ ` in `Tone::Accent` (`#F05D3B` dark / `#C83918`
    light) for active turns; `Tone::Dim` for rewound turns. Using `Tone::Accent`
    (while in-flow sent prompts use `Tone::Dim`) plus the right-aligned badge
    and hairline rule distinguishes pinned chrome from an in-flow prompt at
    row 0.
  - **Prompt text (single line):** first line of the prompt block
    (`block.head.split('\n').next()`), truncated on the right via
    `writfold_cells::cut::keep(..., End::Back)` with `…` (`~` in ASCII) to
    `room.width - 2 - 2 - badge_cells - 1`. Active turns render in
    `Tone::Strong`, preserving `@path` spans (`Tone::Host`) and escaped control
    characters (`Tone::Warn`); rewound turns render in `Tone::Dim`.
  - **Right-aligned Swiss micro-badge** (minimum 2-cell gap from prompt text,
    1-cell right margin): uses `K above` (or `+K` below 80 cols) rather than
    standalone `↑K` so `WRITFOLD_ASCII=1` (`'↑' => "up/"`) never renders broken
    `up/42`. Deterministic width tiers:
    - `width ≥ 100`: `TURN N · [STATE · ]K above` (e.g. `TURN 3 · 42 above`,
      `TURN 4 · 4L · 28 above`, `TURN 2 · PRE-CUT · 38 above`,
      `TURN 3 · REWOUND · 51 above`)
    - `80 ≤ width < 100`: `TN · [STATE · ]K above` (e.g. `T3 · 42 above`,
      `T2 · CUT · 38 above`, `T3 · REWOUND · 51 above`)
    - `60 ≤ width < 80`: `TN · +K` (or `TN · CUT` / `TN · RWD` when flagged)
    - `width < 60`: `TN` (or `TN!` when `REWOUND`/`PRE-CUT`)
  - Badge tones: `TURN N` / `4L` / `K above` in `Tone::Dim`, `·` dots in
    `Tone::Faint`, `PRE-CUT` / `CUT` / `REWOUND` / `RWD` in `Tone::Warn`.
- **Row 1 (`Fill::None`, full width):**
  - Full-width `─` hairline rule in `Tone::Faint` (`---` in ASCII), providing
    non-colour separation under `NO_COLOR` and `Depth::Ansi16`. Never uses
    `Tone::Warn`.

### Row budget and zero-jitter projection

- `STICKY_HEIGHT = 2`, `MIN_VIEWPORT = 8` (guaranteeing at least 6 visible body
  rows, or 5 when `Full::below()` occupies the bottom viewport row).
- `top ∈ [0, total.saturating_sub(page)]` and `last_top` never depend on
  `sticky_rows`.
- When `resolve` returns `Pinned(i)`, screen rows `0..2` show the sticky header
  and screen rows `2..page` show transcript rows `(top + 2)..(top + page)`, so
  every visible body row `r` stays at screen row `r - top`.
- Whenever the next prompt begins within `[top, top + 2)` (including while a
  multi-line prompt straddles `top`), `sticky_rows = 0` so two `Fill::Band`
  rows never touch and no arriving prompt is occluded.
- Terminal scroll-region shifts in `full/page.rs` operate strictly on
  `sticky_rows..page` so the pinned header never flickers during scroll.

### Compaction, rewind, and empty transcripts

- **Compaction (`/compact`):** `latest_cut` tracks the end row of the latest
  compaction report block. Any pinned prompt with `span.end <= cut` shows
  `PRE-CUT` (`CUT` at 80–99 cols) in `Tone::Warn`.
- **Rewind (`esc esc`):** prompts preceding a rewind notice with turn index
  `>= keep` carry `rewound = true` (dimmed text + `REWOUND` in `Tone::Warn`).
- **Empty / top / short viewport:** `spans.is_empty()`, `top == 0`, or
  `page < 8` always yield `sticky_rows = 0`.

### Surfaces and affordances

- **Enabled on:** Full screen (`apps/writfold-agent/src/full.rs`) and the
  `Ctrl+O` output pager (`apps/writfold-agent/src/pager.rs`).
- **Not applicable on:** Inline mode (native scrollback) and opened child-agent
  panes (fixed 1-row task breadcrumb at row 0).
- **Click to jump:** clicking screen row `0` when `sticky_rows > 0` jumps to
  `top = spans[idx].start`, revealing the full prompt unpinned at row 0.
  Clicking row `1` is a no-op.
- **Mouse drag selection:** screen rows `0..sticky_rows` are non-selectable
  chrome (`Full::at(screen)` returns `None` for `screen < sticky_rows`);
  dragging up to `row <= sticky_rows` auto-scrolls up.
- **Keyboard jumps:** `Alt+↑` / `Alt+↓` in full screen and `[` / `]` (plus
  `Alt+↑` / `Alt+↓`) in the `Ctrl+O` pager, backed by `sticky::prev_prompt` and
  `sticky::next_prompt`.
- **Resize:** today width resize re-lays blocks and rebuilds `Anchor` spans.
  Once [`2026-12-27-a-place-in-the-transcript.md`](2026-12-27-a-place-in-the-transcript.md)
  (#1798) lands in `v0.7.0-dev.10`, `Place` preserves scroll position across
  resize and `sticky::resolve` recomputes deterministically from the re-laid
  spans.

## Core or harness

Harness and layout kernel only (`crates/writfold-cells`,
`crates/writfold-harness-view`, `apps/writfold-agent`, `proofs/cells/`,
`docs/design/`). Zero changes to Core (`writfold`, `writfold-core`,
`writfold-kb`).

## Rollout

Scheduled on the `v0.7.0` train in milestone **`v0.7.0-dev.2`**:

1. **#1907 (proofs first):** `crates/writfold-cells/src/sticky.rs`,
   `proofs/cells/Cells/Sticky.lean`, `proofs/cells/Audit.lean`, and Kani
   bounded harness in `crates/writfold-cells/src/bounded.rs`.
2. **#1908 (wiring and design docs):** `writfold-harness-view::sticky` and
   anchor tracking, `writfold-agent` full-screen & `Ctrl+O` pager integration,
   jump shortcuts & click-to-jump, tests, and `docs/design/src/sticky.txt`
   rendered via `python3 docs/design/render.py`.

## Decision log

- 2026-12-29: Visual mocks and interactive simulator reviewed and approved by
  the owner; marked `accepted` and scheduled on `v0.7.0-dev.2` (#1907, #1908).
