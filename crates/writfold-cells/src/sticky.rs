//! Sticky prompt header layout and jump-target kernel (#1907, RFC 2026-12-29-sticky-prompt).
//!
//! Pure integer arithmetic over sorted, non-overlapping prompt row spans; never
//! sees text, terminal state, or IO. Proved in `proofs/cells/Cells/Sticky.lean`:
//! - `resolve_total`: `resolve` terminates for every `top + 2 <= usize::MAX`.
//! - `height_conserved`: `sticky_rows + body_rows == viewport_rows` and
//!   `pinned.is_some() <-> sticky_rows == 2`.
//! - `body_floor`: when pinned, `body_rows >= 6` and `viewport_rows >= 8`.
//! - `pinned_is_strictly_above`: pinned span ends at or before `top` with
//!   `scrolled_past == top - span.start >= 1`.
//! - `no_duplicate_with_visible_prompt`: pinned span ends at or before `body_start`.
//! - `never_occludes_any_prompt`: every span either ends at or before `top`,
//!   or starts at or after `top + sticky_rows`.
//! - `nearest_above_maximality`: pinned index is the largest span ending `<= top`.
//! - `monotone_in_scroll`: pinned index is monotone non-decreasing in `top`.
//! - `zero_jitter_stability`: `body_start == top + sticky_rows`, and any span
//!   starting at `<= top + 1` with `end > top` forces `pinned == None`.
//! - `empty_and_top_unpinned`: empty spans, `top == 0`, or `viewport_rows < 8`
//!   always yield `pinned == None` and `sticky_rows == 0`.
//! - `jump_lands_unpinned` and `pre_cut_iff`: `prev_prompt` / `next_prompt`
//!   land strictly before / after `top` with `resolve` unpinned, and
//!   `is_pre_cut(span, Some(cut))` holds iff `span.end <= cut`.

/// Minimum viewport rows required before the sticky prompt bar may appear.
pub const MIN_VIEWPORT: usize = 8;

/// Height in screen rows of the sticky prompt bar (prompt band + hairline rule).
pub const STICKY_HEIGHT: usize = 2;

/// Inclusive-start, exclusive-end transcript row span of a single user prompt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Pure sticky layout decision for `(spans, top, viewport_rows)`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub pinned: Option<usize>,
    pub sticky_rows: usize,
    pub body_start: usize,
    pub body_rows: usize,
    pub scrolled_past: usize,
}

/// Largest index `i < spans.len()` with `spans[i].end <= top`.
pub fn latest_above(spans: &[Span], top: usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut i: usize = 0;
    while i < spans.len() {
        if spans[i].end <= top {
            best = Some(i);
        }
        i += 1;
    }
    best
}

/// Pure sticky layout decision for `(spans, top, viewport_rows)`.
pub fn resolve(spans: &[Span], top: usize, viewport_rows: usize) -> Layout {
    let unpinned = Layout {
        pinned: None,
        sticky_rows: 0,
        body_start: top,
        body_rows: viewport_rows,
        scrolled_past: 0,
    };
    if viewport_rows < MIN_VIEWPORT || top == 0 {
        return unpinned;
    }
    let idx = match latest_above(spans, top) {
        Some(i) => i,
        None => return unpinned,
    };
    let body_start = top + STICKY_HEIGHT;
    let next_idx = idx + 1;
    let blocked = if next_idx < spans.len() {
        spans[next_idx].start < body_start
    } else {
        false
    };
    if blocked {
        return unpinned;
    }
    Layout {
        pinned: Some(idx),
        sticky_rows: STICKY_HEIGHT,
        body_start,
        body_rows: viewport_rows - STICKY_HEIGHT,
        scrolled_past: top.saturating_sub(spans[idx].start),
    }
}

/// Jump target for `Alt+Up` / `[`: latest `span.start < top`.
pub fn prev_prompt(spans: &[Span], top: usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut i: usize = 0;
    while i < spans.len() {
        if spans[i].start < top {
            best = Some(spans[i].start);
        }
        i += 1;
    }
    best
}

/// Jump target for `Alt+Down` / `]`: earliest `span.start > top`.
pub fn next_prompt(spans: &[Span], top: usize) -> Option<usize> {
    let mut found: Option<usize> = None;
    let mut go = true;
    let mut i: usize = 0;
    while go && i < spans.len() {
        if spans[i].start > top {
            found = Some(spans[i].start);
            go = false;
        }
        i += 1;
    }
    found
}

/// Whether a prompt predates the latest compaction cut (`span.end <= cut`).
pub fn is_pre_cut(span: Span, latest_cut: Option<usize>) -> bool {
    match latest_cut {
        Some(cut) => span.end <= cut,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Layout, MIN_VIEWPORT, STICKY_HEIGHT, Span, is_pre_cut, latest_above, next_prompt,
        prev_prompt, resolve,
    };

    #[test]
    fn empty_top_zero_and_short_viewport_are_unpinned() {
        let spans = [Span { start: 0, end: 2 }, Span { start: 10, end: 12 }];
        assert_eq!(
            resolve(&[], 5, 20),
            Layout {
                pinned: None,
                sticky_rows: 0,
                body_start: 5,
                body_rows: 20,
                scrolled_past: 0,
            }
        );
        assert_eq!(resolve(&spans, 0, 20).pinned, None);
        assert_eq!(resolve(&spans, 5, MIN_VIEWPORT - 1).pinned, None);
        assert_eq!(resolve(&spans, 5, MIN_VIEWPORT - 1).sticky_rows, 0);
        assert_eq!(resolve(&spans, 5, MIN_VIEWPORT - 1).body_rows, 7);
    }

    #[test]
    fn pins_strictly_above_and_yields_for_arriving_next_prompt() {
        let spans = [
            Span { start: 0, end: 2 },
            Span { start: 10, end: 13 },
            Span { start: 25, end: 26 },
        ];
        assert_eq!(resolve(&spans, 1, 20).pinned, None);
        assert_eq!(
            resolve(&spans, 2, 20),
            Layout {
                pinned: Some(0),
                sticky_rows: STICKY_HEIGHT,
                body_start: 4,
                body_rows: 18,
                scrolled_past: 2,
            }
        );
        assert_eq!(resolve(&spans, 8, 20).pinned, Some(0));
        assert_eq!(resolve(&spans, 9, 20).pinned, None);
        assert_eq!(resolve(&spans, 10, 20).pinned, None);
        assert_eq!(resolve(&spans, 11, 20).pinned, None);
        assert_eq!(resolve(&spans, 12, 20).pinned, None);
        assert_eq!(
            resolve(&spans, 13, 20),
            Layout {
                pinned: Some(1),
                sticky_rows: STICKY_HEIGHT,
                body_start: 15,
                body_rows: 18,
                scrolled_past: 3,
            }
        );
        assert_eq!(resolve(&spans, 23, 20).pinned, Some(1));
        assert_eq!(resolve(&spans, 24, 20).pinned, None);
        assert_eq!(resolve(&spans, 26, 20).pinned, Some(2));
    }

    #[test]
    fn jumps_and_pre_cut_follow_laws() {
        let spans = [
            Span { start: 0, end: 2 },
            Span { start: 10, end: 12 },
            Span { start: 25, end: 28 },
        ];
        assert_eq!(latest_above(&spans, 1), None);
        assert_eq!(latest_above(&spans, 12), Some(1));
        assert_eq!(prev_prompt(&spans, 0), None);
        assert_eq!(prev_prompt(&spans, 10), Some(0));
        assert_eq!(prev_prompt(&spans, 15), Some(10));
        assert_eq!(prev_prompt(&spans, 30), Some(25));
        assert_eq!(next_prompt(&spans, 0), Some(10));
        assert_eq!(next_prompt(&spans, 10), Some(25));
        assert_eq!(next_prompt(&spans, 25), None);
        for top in 0..=30 {
            if let Some(s) = prev_prompt(&spans, top) {
                assert!(s < top);
                assert_eq!(resolve(&spans, s, 20).pinned, None);
            }
            if let Some(s) = next_prompt(&spans, top) {
                assert!(s > top);
                assert_eq!(resolve(&spans, s, 20).pinned, None);
            }
        }
        assert!(!is_pre_cut(spans[0], None));
        assert!(is_pre_cut(spans[0], Some(2)));
        assert!(is_pre_cut(spans[0], Some(15)));
        assert!(!is_pre_cut(spans[1], Some(11)));
        assert!(is_pre_cut(spans[1], Some(12)));
    }
}
