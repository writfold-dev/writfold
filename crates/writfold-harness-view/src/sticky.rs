//! Sticky prompt bar formatting and anchor tracking (#1908, RFC 2026-12-29-sticky-prompt).
//!
//! Re-exports the proved layout kernel from `writfold_cells::sticky` and adds
//! transcript anchor tracking and 2-row header formatting over Writfold's
//! closed Direction C palette (zero new tones or fills).
use crate::{
    cells::{Room, cells, fit_line},
    layout::places,
    line::{Fill, Join, Line, Tone},
    scene::{Block, BlockKind},
};

pub use writfold_cells::sticky::{
    Layout, MIN_VIEWPORT, STICKY_HEIGHT, Span, is_pre_cut, latest_above, next_prompt, prev_prompt,
    resolve,
};

/// Prefix of a rewind notice emitted by `Scene::rewound`.
const REWIND_PREFIX: &str = "rewound: the conversation is back before prompt ";

/// Metadata for one user prompt in a laid-out transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Anchor {
    /// Transcript row span `[start, end)` of this prompt block.
    pub span: Span,
    /// 1-based chronological turn number in the transcript.
    pub turn: usize,
    /// First logical line of the prompt (`block.head.split('\n').next()`).
    pub first_line: String,
    /// Byte ranges of picked `@paths` within `first_line` (`Tone::Host`).
    pub places: Vec<(usize, usize)>,
    /// Byte ranges of escaped control characters within `first_line` (`Tone::Warn`).
    pub named: Vec<(usize, usize)>,
    /// Total logical lines in the prompt (`block.head.split('\n').count()`).
    pub line_count: usize,
    /// Whether a subsequent rewind rolled back past this prompt.
    pub rewound: bool,
}

impl Anchor {
    /// Build an anchor from a `BlockKind::Prompt` block placed at `span`.
    pub fn from_block(block: &Block, span: Span, turn: usize) -> Self {
        let first_line = block.head.split('\n').next().unwrap_or_default().to_owned();
        let limit = first_line.len();
        let clip = |ranges: &[(usize, usize)]| -> Vec<(usize, usize)> {
            ranges
                .iter()
                .filter_map(|&(a, b)| {
                    let end = b.min(limit);
                    (a < end).then_some((a, end))
                })
                .collect()
        };
        Anchor {
            span,
            turn,
            first_line,
            places: clip(&block.places),
            named: clip(&block.named),
            line_count: block.head.split('\n').count().max(1),
            rewound: false,
        }
    }
}

/// Prompt anchors and latest compaction cut for a laid-out transcript.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Anchors {
    pub prompts: Vec<Anchor>,
    pub spans: Vec<Span>,
    pub latest_cut: Option<usize>,
}

impl Anchors {
    pub fn clear(&mut self) {
        self.prompts.clear();
        self.spans.clear();
        self.latest_cut = None;
    }

    /// Record one main-agent block placed at transcript rows `[start, start + len)`.
    pub fn record_block(&mut self, block: &Block, start: usize, len: usize) {
        match block.kind {
            BlockKind::Prompt if len > 0 => {
                let span = Span {
                    start,
                    end: start.saturating_add(len),
                };
                let turn = self.prompts.len().saturating_add(1);
                self.prompts.push(Anchor::from_block(block, span, turn));
                self.spans.push(span);
            }
            BlockKind::Report if len > 0 && block.head.starts_with("context cut") => {
                self.latest_cut = Some(start.saturating_add(len));
            }
            BlockKind::Notice => {
                if let Some(keep) = rewind_keep(&block.head) {
                    self.mark_rewound(keep);
                }
            }
            _ => {}
        }
    }

    /// Mark every currently active prompt at active index `>= keep` as rewound.
    pub fn mark_rewound(&mut self, keep: usize) {
        let mut active = 0_usize;
        for anchor in &mut self.prompts {
            if !anchor.rewound {
                if active >= keep {
                    anchor.rewound = true;
                }
                active = active.saturating_add(1);
            }
        }
    }

    /// Resolve sticky layout for `(top, viewport_rows)` via the proved kernel.
    pub fn resolve(&self, top: usize, viewport_rows: usize) -> Layout {
        resolve(&self.spans, top, viewport_rows)
    }

    /// Render the 2-row sticky header when `layout` pins a prompt.
    pub fn header(&self, layout: Layout, room: Room) -> Option<[Line; 2]> {
        let idx = layout.pinned?;
        let anchor = self.prompts.get(idx)?;
        let pre_cut = is_pre_cut(anchor.span, self.latest_cut);
        Some(render(anchor, layout.scrolled_past, pre_cut, room))
    }

    /// Jump target for `Alt+Up` / `[`.
    pub fn prev_prompt(&self, top: usize) -> Option<usize> {
        prev_prompt(&self.spans, top)
    }

    /// Jump target for `Alt+Down` / `]`.
    pub fn next_prompt(&self, top: usize) -> Option<usize> {
        next_prompt(&self.spans, top)
    }

    /// Start row of the currently pinned prompt, if any (for click-to-jump).
    pub fn pinned_start(&self, top: usize, viewport_rows: usize) -> Option<usize> {
        let idx = self.resolve(top, viewport_rows).pinned?;
        self.spans.get(idx).map(|span| span.start)
    }
}

/// Extract `keep` (0-based active prompt count kept) from a rewind notice head.
pub fn rewind_keep(head: &str) -> Option<usize> {
    let rest = head.strip_prefix(REWIND_PREFIX)?;
    let num: usize = rest.trim().parse().ok()?;
    num.checked_sub(1)
}

/// Measure the cell width of the right-aligned badge without allocating.
fn badge_width(
    anchor: &Anchor,
    scrolled_past: usize,
    pre_cut: bool,
    width: usize,
    measure: crate::cells::Measure,
) -> usize {
    let digits = |mut n: usize| -> usize {
        let mut count = 1_usize;
        while n >= 10 {
            n /= 10;
            count = count.saturating_add(1);
        }
        count
    };
    let dot = cells(" · ", measure);
    let d_turn = digits(anchor.turn);
    let d_past = digits(scrolled_past);
    if width >= 100 {
        let mut w = cells("TURN ", measure)
            .saturating_add(d_turn)
            .saturating_add(dot)
            .saturating_add(d_past)
            .saturating_add(cells(" above", measure));
        if anchor.line_count > 1 {
            w = w
                .saturating_add(dot)
                .saturating_add(digits(anchor.line_count))
                .saturating_add(1);
        }
        if anchor.rewound || pre_cut {
            w = w.saturating_add(dot).saturating_add(7);
        }
        w
    } else if width >= 80 {
        let mut w = 1_usize
            .saturating_add(d_turn)
            .saturating_add(dot)
            .saturating_add(d_past)
            .saturating_add(cells(" above", measure));
        if anchor.rewound {
            w = w.saturating_add(dot).saturating_add(7);
        } else if pre_cut {
            w = w.saturating_add(dot).saturating_add(3);
        }
        w
    } else if width >= 60 {
        let tail = if anchor.rewound || pre_cut {
            3
        } else {
            1_usize.saturating_add(d_past)
        };
        1_usize
            .saturating_add(d_turn)
            .saturating_add(dot)
            .saturating_add(tail)
    } else {
        1_usize
            .saturating_add(d_turn)
            .saturating_add(usize::from(anchor.rewound || pre_cut))
    }
}

/// Append a `usize` directly onto `line` in `tone` without heap allocation.
fn push_usize(line: &mut Line, tone: Tone, mut n: usize) {
    let mut buf = [0_u8; 20];
    let mut len = 0_usize;
    loop {
        if let Some(slot) = buf.get_mut(len) {
            *slot = b'0'.saturating_add((n % 10) as u8);
            len = len.saturating_add(1);
        }
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if let Some(slice) = buf.get_mut(..len) {
        slice.reverse();
        if let Ok(text) = std::str::from_utf8(slice) {
            line.push(tone, text);
        }
    }
}

/// Append the right-aligned Swiss micro-badge directly onto `row0`.
fn push_badge(row0: &mut Line, anchor: &Anchor, scrolled_past: usize, pre_cut: bool, width: usize) {
    if width >= 100 {
        row0.push(Tone::Dim, "TURN ");
        push_usize(row0, Tone::Dim, anchor.turn);
        if anchor.line_count > 1 {
            row0.push(Tone::Faint, " · ");
            push_usize(row0, Tone::Dim, anchor.line_count);
            row0.push(Tone::Dim, "L");
        }
        if anchor.rewound {
            row0.push(Tone::Faint, " · ");
            row0.push(Tone::Warn, "REWOUND");
        } else if pre_cut {
            row0.push(Tone::Faint, " · ");
            row0.push(Tone::Warn, "PRE-CUT");
        }
        row0.push(Tone::Faint, " · ");
        push_usize(row0, Tone::Dim, scrolled_past);
        row0.push(Tone::Dim, " above");
    } else if width >= 80 {
        row0.push(Tone::Dim, "T");
        push_usize(row0, Tone::Dim, anchor.turn);
        if anchor.rewound {
            row0.push(Tone::Faint, " · ");
            row0.push(Tone::Warn, "REWOUND");
        } else if pre_cut {
            row0.push(Tone::Faint, " · ");
            row0.push(Tone::Warn, "CUT");
        }
        row0.push(Tone::Faint, " · ");
        push_usize(row0, Tone::Dim, scrolled_past);
        row0.push(Tone::Dim, " above");
    } else if width >= 60 {
        row0.push(Tone::Dim, "T");
        push_usize(row0, Tone::Dim, anchor.turn);
        row0.push(Tone::Faint, " · ");
        if anchor.rewound {
            row0.push(Tone::Warn, "RWD");
        } else if pre_cut {
            row0.push(Tone::Warn, "CUT");
        } else {
            row0.push(Tone::Dim, "+");
            push_usize(row0, Tone::Dim, scrolled_past);
        }
    } else {
        row0.push(Tone::Dim, "T");
        push_usize(row0, Tone::Dim, anchor.turn);
        if anchor.rewound || pre_cut {
            row0.push(Tone::Warn, "!");
        }
    }
}

/// Truncate `text` on the right via the proved `writfold_cells::cut::keep`,
/// using a stack buffer for short lines to avoid per-frame heap allocation.
fn truncate_right(text: &str, budget: usize, room: Room) -> (usize, bool) {
    let mark = (room.measure)('…');
    let mut stack = [0_usize; 128];
    let mut len = 0_usize;
    let kept = 'keep: {
        for ch in text.chars() {
            let Some(slot) = stack.get_mut(len) else {
                let widths: Vec<usize> = text.chars().map(room.measure).collect();
                break 'keep writfold_cells::cut::keep(
                    &widths,
                    budget,
                    mark,
                    writfold_cells::cut::End::Back,
                );
            };
            *slot = (room.measure)(ch);
            len = len.saturating_add(1);
        }
        writfold_cells::cut::keep(
            stack.get(..len).unwrap_or(&[]),
            budget,
            mark,
            writfold_cells::cut::End::Back,
        )
    };
    let cut_byte = text
        .char_indices()
        .nth(kept.count)
        .map_or(text.len(), |(at, _)| at);
    (cut_byte, kept.marked)
}

/// Render the 2-row sticky prompt header (row 0 band + row 1 hairline rule).
pub fn render(anchor: &Anchor, scrolled_past: usize, pre_cut: bool, room: Room) -> [Line; 2] {
    let lead = "❯ ";
    let lead_tone = if anchor.rewound {
        Tone::Dim
    } else {
        Tone::Accent
    };
    let text_tone = if anchor.rewound {
        Tone::Dim
    } else {
        Tone::Strong
    };
    let lead_cells = cells(lead, room.measure);
    let badge_cells = badge_width(anchor, scrolled_past, pre_cut, room.width, room.measure);
    let overhead = lead_cells
        .saturating_add(2)
        .saturating_add(badge_cells)
        .saturating_add(1);

    let mut row0 = Line::new(
        lead_tone,
        String::with_capacity(room.width.saturating_add(16)),
    );
    row0.push(lead_tone, lead);
    row0.chrome = lead.len();
    if room.width >= overhead {
        let budget = room.width.saturating_sub(overhead);
        let (cut_byte, marked) = truncate_right(&anchor.first_line, budget, room);
        let shown = anchor.first_line.get(..cut_byte).unwrap_or_default();
        row0.push(text_tone, shown);
        if !anchor.rewound && (!anchor.places.is_empty() || !anchor.named.is_empty()) {
            let mut slice = [row0];
            places::tone(&mut slice, &anchor.first_line, &anchor.places, Tone::Host);
            places::tone(&mut slice, &anchor.first_line, &anchor.named, Tone::Warn);
            let [toned] = slice;
            row0 = toned;
        }
        if marked {
            row0.push(Tone::Faint, "…");
        }
        let used = cells(&row0.text, room.measure);
        let gap = room
            .width
            .saturating_sub(used)
            .saturating_sub(badge_cells)
            .saturating_sub(1);
        if gap > 0 {
            const SPACES: &str = "                                                                ";
            let mut rem = gap;
            while rem > 0 {
                let take = rem.min(SPACES.len());
                if let Some(chunk) = SPACES.get(..take) {
                    row0.push(Tone::Plain, chunk);
                }
                rem = rem.saturating_sub(take);
            }
        }
        push_badge(&mut row0, anchor, scrolled_past, pre_cut, room.width);
        row0.push(Tone::Plain, " ");
    } else {
        row0.push(text_tone, &anchor.first_line);
        row0 = fit_line(row0, room);
    }
    let chrome = row0.text.len();
    let row0 = row0.filled(Fill::Band).laid(chrome, Join::Added);
    let row1 = Line::new(Tone::Faint, "─".repeat(room.width)).laid(0, Join::Added);
    [row0, row1]
}

#[cfg(test)]
mod tests;
