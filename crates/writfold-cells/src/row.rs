//! Placing a row's parts inside a width (#1400).
//!
//! Pure integer arithmetic over part widths, reserves, gaps, kinds and ranks.
//! Proved in `proofs/cells/Cells/Row.lean`:
//! - `place_total`: returns a placement vector of length `parts.len()` for every input.
//! - `place_within`: every placed span ends at or before `width`.
//! - `place_apart`: placed spans are ordered, disjoint, and separated by `gap`.
//! - `place_stays`: every staying part is placed whenever staying parts alone fit.
//! - `place_order`: a part is shortened or dropped only when every lower-rank part
//!   has already given way.
//! - `place_still`: changing `want` within a part's `reserve` moves no start.
use alloc::vec::Vec;

/// How a part responds to tight or spare room.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// Keeps its slot width; does not shrink, only drops if not staying.
    Fixed,
    /// Keeps at least its slot width and takes remaining slack when the row fits.
    Grows,
    /// May shorten down to `least` before being dropped.
    Yields,
}

/// One candidate part of a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Part {
    /// Desired width of the content in cells.
    pub want: usize,
    /// Least width accepted when shortened (`Kind::Yields`).
    pub least: usize,
    /// Reserved room in cells; content widths up to `reserve` share one slot.
    pub reserve: usize,
    /// Blank cells before this part when another placed part precedes it.
    pub gap: usize,
    pub kind: Kind,
    /// Giving-way rank: strictly smaller rank gives way first.
    pub rank: u8,
    /// Whether this part stays whenever all staying parts fit.
    pub stays: bool,
}

/// Where a placed part stands on the row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub start: usize,
    pub width: usize,
}

/// Full slot width of `part`: the larger of `want` and `reserve`.
pub fn slot_width(part: &Part) -> usize {
    if part.want >= part.reserve {
        part.want
    } else {
        part.reserve
    }
}

/// Minimum width of `part` when kept: `min(least, slot)` for `Yields`, else `slot`.
pub fn min_width(part: &Part) -> usize {
    let slot = slot_width(part);
    match part.kind {
        Kind::Yields => {
            if part.least <= slot {
                part.least
            } else {
                slot
            }
        }
        Kind::Fixed | Kind::Grows => slot,
    }
}

/// Whether `part` at `current` width can still give way (shorten or drop).
pub fn can_give_way(part: &Part, current: Option<usize>) -> bool {
    match current {
        None => false,
        Some(w) => {
            if matches!(part.kind, Kind::Yields) && w > min_width(part) {
                true
            } else {
                !part.stays
            }
        }
    }
}

/// Total cells used by `widths` (with gaps between placed parts), or `None`
/// if they exceed `width`.
pub fn measure(width: usize, parts: &[Part], widths: &[Option<usize>]) -> Option<usize> {
    let len = parts.len();
    if widths.len() != len {
        return None;
    }
    let mut used: usize = 0;
    let mut has_prev = false;
    let mut ok = true;
    let mut i: usize = 0;
    while ok && i < len {
        let cur = widths[i];
        if let Some(w) = cur {
            let g = if has_prev { parts[i].gap } else { 0 };
            if g > width - used {
                ok = false;
            } else {
                used += g;
                if w > width - used {
                    ok = false;
                } else {
                    used += w;
                    has_prev = true;
                }
            }
        }
        i += 1;
    }
    if ok { Some(used) } else { None }
}

/// Starting widths: every part placed at its full slot width.
pub fn initial_widths(parts: &[Part]) -> Vec<Option<usize>> {
    let mut out = Vec::new();
    let mut i: usize = 0;
    while i < parts.len() {
        out.push(Some(slot_width(&parts[i])));
        i += 1;
    }
    out
}

/// Copy `widths` with position `idx` replaced by `val`.
pub fn set_at(widths: &[Option<usize>], idx: usize, val: Option<usize>) -> Vec<Option<usize>> {
    let mut out = Vec::new();
    let mut i: usize = 0;
    while i < widths.len() {
        if i == idx {
            out.push(val);
        } else {
            out.push(widths[i]);
        }
        i += 1;
    }
    out
}

/// Index of the next part to give way: among all parts that can still give
/// way, the rightmost one of strictly minimal rank.
pub fn pick_victim(parts: &[Part], widths: &[Option<usize>]) -> Option<usize> {
    let len = parts.len();
    if widths.len() != len {
        return None;
    }
    let mut best: Option<usize> = None;
    let mut best_rank: u8 = 0;
    let mut i: usize = 0;
    while i < len {
        if can_give_way(&parts[i], widths[i]) {
            let take = match best {
                None => true,
                Some(_) => parts[i].rank <= best_rank,
            };
            if take {
                best = Some(i);
                best_rank = parts[i].rank;
            }
        }
        i += 1;
    }
    best
}

/// Apply one giving-way step to `victim`: shorten a `Yields` part (keeping
/// as much room as fits, down to `min_width`), or drop a non-staying part.
pub fn step_victim(
    width: usize,
    parts: &[Part],
    widths: &[Option<usize>],
    victim: usize,
) -> Vec<Option<usize>> {
    if victim >= parts.len() || widths.len() != parts.len() {
        return set_at(widths, widths.len(), None);
    }
    let part = &parts[victim];
    let cur = widths[victim];
    match cur {
        None => set_at(widths, widths.len(), None),
        Some(w) => {
            let min_w = min_width(part);
            if matches!(part.kind, Kind::Yields) && w > min_w {
                let shrunk = set_at(widths, victim, Some(min_w));
                match measure(width, parts, &shrunk) {
                    Some(used_at_min) => {
                        let slack = width - used_at_min;
                        let diff = w - min_w;
                        let add = if slack < diff { slack } else { 0 };
                        set_at(widths, victim, Some(min_w + add))
                    }
                    None => shrunk,
                }
            } else {
                set_at(widths, victim, None)
            }
        }
    }
}

/// Convert a fitting `widths` vector (total `used <= width`) into placed spans,
/// giving any leftover `width - used` slack to the first placed `Kind::Grows` part.
pub fn emit_spans(
    width: usize,
    parts: &[Part],
    widths: &[Option<usize>],
    used: usize,
) -> Vec<Option<Span>> {
    let slack = width.saturating_sub(used);
    let mut out = Vec::new();
    let mut cursor: usize = 0;
    let mut has_prev = false;
    let mut grew = false;
    let mut i: usize = 0;
    while i < parts.len() {
        if i < widths.len() {
            let cur = widths[i];
            match cur {
                None => out.push(None),
                Some(w) => {
                    let g = if has_prev { parts[i].gap } else { 0 };
                    let start = if g <= width - cursor {
                        cursor + g
                    } else {
                        width
                    };
                    let extra = if !grew && matches!(parts[i].kind, Kind::Grows) {
                        grew = true;
                        slack
                    } else {
                        0
                    };
                    let avail = width - start;
                    let target = if w <= avail && extra <= avail - w {
                        w + extra
                    } else {
                        avail
                    };
                    out.push(Some(Span {
                        start,
                        width: target,
                    }));
                    cursor = start + target;
                    has_prev = true;
                }
            }
        } else {
            out.push(None);
        }
        i += 1;
    }
    out
}

/// Fallback when even the staying parts alone exceed `width`: place staying
/// parts left-to-right as long as their gap fits, clipping a `Yields` part
/// to the remaining room.
pub fn fallback_stays(width: usize, parts: &[Part]) -> Vec<Option<Span>> {
    let mut out = Vec::new();
    let mut cursor: usize = 0;
    let mut has_prev = false;
    let mut i: usize = 0;
    while i < parts.len() {
        let part = &parts[i];
        if !part.stays {
            out.push(None);
        } else {
            let g = if has_prev { part.gap } else { 0 };
            if g <= width - cursor {
                let start = cursor + g;
                let avail = width - start;
                let min_w = min_width(part);
                if min_w <= avail {
                    let slot = slot_width(part);
                    let take = if slot <= avail { slot } else { avail };
                    out.push(Some(Span { start, width: take }));
                    cursor = start + take;
                    has_prev = true;
                } else if matches!(part.kind, Kind::Yields) {
                    out.push(Some(Span {
                        start,
                        width: avail,
                    }));
                    cursor = start + avail;
                    has_prev = true;
                } else {
                    out.push(None);
                }
            } else {
                out.push(None);
            }
        }
        i += 1;
    }
    out
}

/// Place `parts` into a row of `width` cells.
pub fn place(width: usize, parts: &[Part]) -> Vec<Option<Span>> {
    let mut widths = initial_widths(parts);
    let mut done = false;
    let mut found: Option<usize> = None;
    while !done {
        match measure(width, parts, &widths) {
            Some(used) => {
                found = Some(used);
                done = true;
            }
            None => match pick_victim(parts, &widths) {
                Some(victim) => {
                    widths = step_victim(width, parts, &widths, victim);
                }
                None => {
                    done = true;
                }
            },
        }
    }
    match found {
        Some(used) => emit_spans(width, parts, &widths, used),
        None => fallback_stays(width, parts),
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Part, Span, place};

    fn fixed(want: usize, gap: usize, rank: u8, stays: bool) -> Part {
        Part {
            want,
            least: want,
            reserve: 0,
            gap,
            kind: Kind::Fixed,
            rank,
            stays,
        }
    }

    #[test]
    fn places_in_order_and_gives_way_by_rank() {
        let parts = [
            Part {
                want: 8,
                least: 8,
                reserve: 12,
                gap: 0,
                kind: Kind::Fixed,
                rank: 3,
                stays: true,
            },
            fixed(10, 3, 2, false),
            fixed(10, 3, 0, false),
        ];
        // All fit in 38: 12 + 3 + 10 + 3 + 10 = 38
        assert_eq!(
            place(38, &parts),
            alloc::vec![
                Some(Span {
                    start: 0,
                    width: 12
                }),
                Some(Span {
                    start: 15,
                    width: 10
                }),
                Some(Span {
                    start: 28,
                    width: 10
                }),
            ]
        );
        // At 30, rank 0 drops first; rank 2 stays.
        assert_eq!(
            place(30, &parts),
            alloc::vec![
                Some(Span {
                    start: 0,
                    width: 12
                }),
                Some(Span {
                    start: 15,
                    width: 10
                }),
                None,
            ]
        );
        // Changing `want` inside `reserve` (8 -> 11) moves no start.
        let mut moved = parts;
        moved[0].want = 11;
        assert_eq!(place(30, &moved), place(30, &parts));
    }

    #[test]
    fn yields_shortens_tightly_to_width() {
        let parts = [
            Part {
                want: 20,
                least: 4,
                reserve: 0,
                gap: 0,
                kind: Kind::Yields,
                rank: 1,
                stays: true,
            },
            fixed(5, 2, 2, true),
            fixed(6, 2, 0, false),
        ];
        // At 20: rank 0 (`away`) drops first; then `branch` shrinks from 20 to 13 (13 + 2 + 5 = 20).
        assert_eq!(
            place(20, &parts),
            alloc::vec![
                Some(Span {
                    start: 0,
                    width: 13
                }),
                Some(Span {
                    start: 15,
                    width: 5
                }),
                None,
            ]
        );
    }
}
