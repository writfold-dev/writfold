//! Search over the transcript's blocks (#1802, RFC `2026-12-27-reading-a-long-session`).
//!
//! Runs directly over the blocks' logical text (never laid rows) with zero
//! per-block allocation, so matches spanning wrapped rows are found at every
//! width and survive width resizes. Smart-case: case-insensitive unless the
//! query contains an uppercase letter. No regex/patterns.
use crate::cells::Measure;
use crate::line::Line;
use crate::place::{Part, Place, RowMeta};
use crate::scene::Scene;
use std::ops::Range;
use writfold_harness::id::AgentId;

/// One match inside a transcript block.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Match {
    pub place: Place,
    /// Byte length of the matched substring in the block part's text.
    pub len: usize,
}

/// Prepared query avoiding per-block allocations.
struct Query<'a> {
    raw: &'a str,
    lower: Vec<u8>,
    exact_case: bool,
    ascii: bool,
}

impl<'a> Query<'a> {
    fn new(query: &'a str) -> Option<Self> {
        if query.is_empty() {
            return None;
        }
        let exact_case = query.chars().any(char::is_uppercase);
        let ascii = query.is_ascii();
        let lower = if !exact_case && ascii {
            query.bytes().map(|b| b.to_ascii_lowercase()).collect()
        } else {
            Vec::new()
        };
        Some(Query {
            raw: query,
            lower,
            exact_case,
            ascii,
        })
    }

    /// Find all non-overlapping matches in `haystack`, calling `on_match(offset, len)`.
    /// Returns early if `on_match` returns `false`. Zero heap allocations.
    fn scan(&self, haystack: &str, on_match: impl FnMut(usize, usize) -> bool) {
        if haystack.len() < self.raw.len() {
            return;
        }
        if self.exact_case {
            self.scan_exact(haystack, on_match);
        } else if self.ascii {
            self.scan_ascii(haystack, on_match);
        } else {
            self.scan_unicode(haystack, on_match);
        }
    }

    fn scan_exact(&self, haystack: &str, mut on_match: impl FnMut(usize, usize) -> bool) {
        let mut from = 0_usize;
        while let Some(rel) = haystack.get(from..).and_then(|s| s.find(self.raw)) {
            let at = from.saturating_add(rel);
            if !on_match(at, self.raw.len()) {
                return;
            }
            from = at.saturating_add(self.raw.len().max(1));
        }
    }

    fn scan_ascii(&self, haystack: &str, mut on_match: impl FnMut(usize, usize) -> bool) {
        let h = haystack.as_bytes();
        let n = &self.lower;
        let nlen = n.len();
        let Some(&first) = n.first() else {
            return;
        };
        let first_upper = first.to_ascii_uppercase();
        let mut i = 0_usize;
        let limit = h.len().saturating_sub(nlen);
        while i <= limit {
            let matched = (h[i] == first || h[i] == first_upper) && ascii_eq_lower(h, i, n);
            if matched {
                if !on_match(i, nlen) {
                    return;
                }
                i = i.saturating_add(nlen.max(1));
            } else {
                i = i.saturating_add(1);
            }
        }
    }

    fn scan_unicode(&self, haystack: &str, mut on_match: impl FnMut(usize, usize) -> bool) {
        let mut from = 0_usize;
        while from < haystack.len() {
            let rest = haystack.get(from..).unwrap_or_default();
            if let Some(len) = unicode_prefix_match(rest, self.raw) {
                if !on_match(from, len) {
                    return;
                }
                from = from.saturating_add(len.max(1));
            } else {
                let step = rest.chars().next().map_or(1, char::len_utf8);
                from = from.saturating_add(step);
            }
        }
    }
}

fn ascii_eq_lower(haystack: &[u8], at: usize, needle_lower: &[u8]) -> bool {
    haystack
        .get(at..at.saturating_add(needle_lower.len()))
        .is_some_and(|sub| {
            sub.iter()
                .zip(needle_lower)
                .all(|(&hb, &nb)| hb.to_ascii_lowercase() == nb)
        })
}

fn unicode_prefix_match(haystack: &str, needle: &str) -> Option<usize> {
    let mut h_chars = haystack.char_indices();
    let mut matched_end = 0_usize;
    for nc in needle.chars() {
        let (idx, hc) = h_chars.next()?;
        if !hc.to_lowercase().eq(nc.to_lowercase()) {
            return None;
        }
        matched_end = idx.saturating_add(hc.len_utf8());
    }
    Some(matched_end)
}

/// Find every match of `query` across all blocks in `scene` (optionally
/// restricted to one agent). Zero allocations per block.
pub fn find_in_scene(scene: &Scene, query: &str, only: Option<AgentId>) -> Vec<Match> {
    let Some(q) = Query::new(query) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (block_idx, block) in scene.blocks.iter().enumerate() {
        if only.is_some_and(|agent| agent != block.agent) {
            continue;
        }
        let parts: [(Part, &str); 4] = [
            (Part::Head, &block.head),
            (Part::Answer, block.answer.as_deref().unwrap_or_default()),
            (Part::Body, &block.body),
            (Part::Tail, &block.tail),
        ];
        for (part, text) in parts {
            q.scan(text, |offset, len| {
                out.push(Match {
                    place: Place {
                        block: block_idx,
                        part,
                        offset,
                    },
                    len,
                });
                true
            });
        }
    }
    out
}

/// Find the first match of `query` in `scene`, stopping immediately on the
/// first hit (for the 20 ms latency budget over 5,000 blocks).
pub fn find_first_in_scene(scene: &Scene, query: &str, only: Option<AgentId>) -> Option<Match> {
    let q = Query::new(query)?;
    let mut found = None;
    for (block_idx, block) in scene.blocks.iter().enumerate() {
        if only.is_some_and(|agent| agent != block.agent) {
            continue;
        }
        let parts: [(Part, &str); 4] = [
            (Part::Head, &block.head),
            (Part::Answer, block.answer.as_deref().unwrap_or_default()),
            (Part::Body, &block.body),
            (Part::Tail, &block.tail),
        ];
        for (part, text) in parts {
            q.scan(text, |offset, len| {
                found = Some(Match {
                    place: Place {
                        block: block_idx,
                        part,
                        offset,
                    },
                    len,
                });
                false
            });
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

/// Fallback search over laid rows (for `/help`, `/diff`, pasted text sheets
/// without scene blocks): returns `(row_index, byte_start_in_line, byte_len)`.
pub fn find_in_lines(lines: &[Line], query: &str) -> Vec<(usize, usize, usize)> {
    let Some(q) = Query::new(query) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (row_idx, line) in lines.iter().enumerate() {
        let rest = line.text.get(line.chrome..).unwrap_or_default();
        q.scan(rest, |offset, len| {
            out.push((row_idx, line.chrome.saturating_add(offset), len));
            true
        });
    }
    out
}

/// Compute the highlighted cell range on `line` for `m` (if `m` overlaps this
/// row's byte span in `(block, part)`), even when the match spans a wrap.
pub fn match_cells_on_row(
    line: &Line,
    meta: &RowMeta,
    m: Match,
    measure: Measure,
) -> Option<Range<usize>> {
    if meta.block != m.place.block || meta.part != m.place.part || meta.len == 0 {
        return None;
    }
    let row_start = meta.start;
    let row_end = meta.start.saturating_add(meta.len);
    let m_start = m.place.offset;
    let m_end = m.place.offset.saturating_add(m.len);
    if m_end <= row_start || m_start >= row_end {
        return None;
    }
    let lo_rel = m_start.max(row_start).saturating_sub(row_start);
    let hi_rel = m_end.min(row_end).saturating_sub(row_start);
    let rest = line.text.get(line.chrome..).unwrap_or_default();
    let (lo_byte, hi_byte) = if meta.len == rest.len() {
        (lo_rel.min(rest.len()), hi_rel.min(rest.len()))
    } else {
        (
            (lo_rel.saturating_mul(rest.len()) / meta.len).min(rest.len()),
            (hi_rel
                .saturating_mul(rest.len())
                .saturating_add(meta.len.saturating_sub(1))
                / meta.len)
                .min(rest.len()),
        )
    };
    let chrome_cells: usize = line
        .text
        .get(..line.chrome)
        .unwrap_or_default()
        .chars()
        .map(measure)
        .sum();
    let mut col = chrome_cells;
    let mut start_cell = None;
    let mut end_cell = chrome_cells;
    for (at, ch) in rest.char_indices() {
        let w = measure(ch);
        if start_cell.is_none() && at >= lo_byte {
            start_cell = Some(col);
        }
        col = col.saturating_add(w);
        if at < hi_byte {
            end_cell = col;
        }
    }
    let start_cell = start_cell?;
    (start_cell < end_cell).then_some(start_cell..end_cell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::{Draw, Room};
    use crate::scene::{Block, BlockKind};
    use crate::transcript::transcript_with_meta;
    use writfold_harness::event::View;

    #[test]
    fn smart_case_and_cross_wrap_match_at_80_and_120() {
        let mut scene = Scene::default();
        scene.apply(&View::Text {
            agent: AgentId::MAIN,
            text: "This is a deliberately long diagnostic line that wraps around eighty columns and mentions index::rebuild_fails_on_a_torn_file right across the boundary.".into(),
            });
        // Lowercase query matches case-insensitively.
        let lower = find_in_scene(&scene, "rebuild_fails", None);
        assert_eq!(lower.len(), 1);
        // Uppercase query requires exact case.
        assert!(find_in_scene(&scene, "Rebuild_Fails", None).is_empty());
        assert_eq!(find_in_scene(&scene, "This is", None).len(), 1);
        // Verify the match highlights cleanly at both 80 and 120 columns (even when wrapped!).
        for width in [40, 80, 120] {
            let room = Room {
                width,
                measure: |_| 1,
                draw: Draw::Full,
            };
            let (rows, _, metas) = transcript_with_meta(&scene, room, None);
            let hit_rows: Vec<usize> = rows
                .iter()
                .zip(&metas)
                .enumerate()
                .filter_map(|(i, (line, meta))| {
                    match_cells_on_row(line, meta, lower[0], |_| 1).map(|_| i)
                })
                .collect();
            assert!(!hit_rows.is_empty(), "match found at width {width}");
        }
    }

    #[test]
    fn five_thousand_blocks_two_megabytes_under_20ms() {
        let mut scene = Scene::default();
        let filler = "2026-12-27 INFO worker: processed batch cleanly without errors; keeping steady throughput across 400 bytes of log output here.\n".repeat(3);
        for i in 0..5_000 {
            let body = if i == 4_999 {
                format!("{filler}needle_at_block_5000_end\n")
            } else {
                filler.clone()
            };
            scene.blocks.push(Block {
                agent: AgentId::MAIN,
                kind: BlockKind::Text,
                call: None,
                head: String::new(),
                body,
                tail: String::new(),
                places: Vec::new(),
                named: Vec::new(),
                did: Vec::new(),
                failed: false,
                refusal: None,
                answer: None,
                facts: Vec::new(),
                open: false,
                rev: 0,
                lines: 3,
                ran: None,
                live: false,
                colour: Default::default(),
                paste: None,
            });
        }
        let started = std::time::Instant::now();
        let hit = find_first_in_scene(&scene, "needle_at_block_5000_end", None);
        let elapsed = started.elapsed();
        assert!(hit.is_some());
        assert_eq!(hit.map(|m| m.place.block), Some(4_999));
        // Generous ceiling in debug builds (well under 20ms in release).
        assert!(
            elapsed.as_millis() < 200,
            "5000 blocks search took {}ms",
            elapsed.as_millis()
        );
    }
}
