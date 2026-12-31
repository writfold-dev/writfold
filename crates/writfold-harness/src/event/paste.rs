//! Pasted blocks inside an operator prompt (#1466): byte ranges, session
//! numbers, and the deterministic mark-line framing sent to the model.
//!
//! Pure string arithmetic with no IO or randomness: the request text is a
//! function of `(text, blocks)` alone (P6, P7).

/// One long paste inside a prompt, kept as a byte range of the prompt's one
/// text so folding, journaling and sending never copy or rejoin text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PasteBlock {
    /// Start byte offset inside the prompt's text (inclusive).
    pub from: usize,
    /// End byte offset inside the prompt's text (exclusive).
    pub to: usize,
    /// Session-scoped 1-based paste number, never reused.
    pub number: usize,
    /// Whether the operator edited inside the block while unfolded.
    pub edited: bool,
}

/// Count `(lines, characters)` of `slice` using the RFC's rule: line feeds,
/// plus one when non-empty and not ending in one.
pub fn count_lines_chars(slice: &str) -> (usize, usize) {
    let ends = slice.matches('\n').count();
    let open = !slice.is_empty() && !slice.ends_with('\n');
    (
        ends.saturating_add(usize::from(open)),
        slice.chars().count(),
    )
}

/// The count shown inside a paste's opening mark line (`180 lines` or
/// `520 characters`).
pub fn count_label(slice: &str) -> String {
    let (lines, chars) = count_lines_chars(slice);
    match lines {
        0 | 1 if chars == 1 => "1 character".to_owned(),
        0 | 1 => format!("{chars} characters"),
        n => format!("{n} lines"),
    }
}

fn open_mark(depth: usize, number: usize, slice: &str) -> String {
    let left = "<".repeat(depth);
    let right = ">".repeat(depth);
    format!("{left}paste {number}: {}{right}", count_label(slice))
}

fn close_mark(depth: usize, number: usize) -> String {
    let left = "<".repeat(depth);
    let right = ">".repeat(depth);
    format!("{left}/paste {number}{right}")
}

/// Choose the smallest bracket depth (`>= 1`) such that no mark line (nor any
/// `<paste N: ` opening prefix) for any block in `blocks` occurs anywhere in `text`.
fn mark_depth(text: &str, blocks: &[PasteBlock]) -> usize {
    let mut depth = 1_usize;
    loop {
        let left = "<".repeat(depth);
        let collides = blocks.iter().any(|block| {
            text.get(block.from..block.to).is_some()
                && (text.contains(&format!("{left}paste {}: ", block.number))
                    || text.contains(&close_mark(depth, block.number)))
        });
        if !collides {
            return depth;
        }
        depth = depth.saturating_add(1);
    }
}

/// Format an operator prompt with its pasted blocks framed by mark lines
/// (`<paste N: M lines>` / `</paste N>`, bumped to `<<...>>` if any mark
/// occurs in `text`). Returns `text` unchanged when `blocks` is empty.
///
/// Neither paste kind nor `edited` is ever included (#1466).
pub fn format_prompt(text: &str, blocks: &[PasteBlock]) -> String {
    let valid: Vec<PasteBlock> = blocks
        .iter()
        .copied()
        .filter(|b| b.from < b.to && text.get(b.from..b.to).is_some())
        .collect();
    if valid.is_empty() {
        return text.to_owned();
    }
    let depth = mark_depth(text, &valid);
    let mut out = String::with_capacity(text.len().saturating_add(valid.len().saturating_mul(40)));
    let mut prev = 0_usize;
    for (index, block) in valid.iter().enumerate() {
        if block.from < prev {
            continue;
        }
        let before = text.get(prev..block.from).unwrap_or_default();
        out.push_str(before);
        let slice = text.get(block.from..block.to).unwrap_or_default();
        let open = open_mark(depth, block.number, slice);
        let close = close_mark(depth, block.number);
        let starts_at_line_start =
            (index == 0 && block.from == 0) || (index > 0 && block.from == prev);
        if !starts_at_line_start {
            out.push('\n');
        }
        out.push_str(&open);
        out.push('\n');
        out.push_str(slice);
        out.push('\n');
        out.push_str(&close);
        if block.to < text.len() {
            out.push('\n');
        }
        prev = block.to;
    }
    out.push_str(text.get(prev..).unwrap_or_default());
    out
}

/// Shift every block's byte range forward by `offset`.
pub fn shift_blocks(blocks: &[PasteBlock], offset: usize) -> Vec<PasteBlock> {
    blocks
        .iter()
        .copied()
        .map(|block| PasteBlock {
            from: block.from.saturating_add(offset),
            to: block.to.saturating_add(offset),
            ..block
        })
        .collect()
}

/// Join several `(text, blocks)` prompts with `"\n\n"`, preserving every
/// block's shifted byte range.
pub fn join_prompts(items: &[(String, Vec<PasteBlock>)]) -> (String, Vec<PasteBlock>) {
    let mut text = String::new();
    let mut blocks = Vec::new();
    for (at, (part, part_blocks)) in items.iter().enumerate() {
        if at > 0 {
            text.push_str("\n\n");
        }
        let offset = text.len();
        text.push_str(part);
        blocks.extend(shift_blocks(part_blocks, offset));
    }
    (text, blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 as usize) % n.max(1)
        }
    }

    /// Strip mark lines produced by `format_prompt` back to the original text
    /// and extract each framed block's exact inner bytes (P6 verification).
    fn parse_marked(
        marked: &str,
        blocks: &[PasteBlock],
        depth: usize,
    ) -> Result<(String, Vec<String>), String> {
        let mut cursor = marked;
        let mut plain = String::new();
        let mut extracted = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            let prefix_tag = format!("{}paste {}: ", "<".repeat(depth), block.number);
            let close_tag = close_mark(depth, block.number);
            let open_pos = cursor.find(&prefix_tag).ok_or("opening mark missing")?;
            let open_line_end = cursor[open_pos..]
                .find('\n')
                .map(|n| open_pos + n)
                .ok_or("newline after open mark missing")?;
            // Text before the open mark (strip synthetic preceding '\n' if any).
            let mut before = &cursor[..open_pos];
            if !(index == 0 && open_pos == 0) && !(index > 0 && before.is_empty()) {
                before = before.strip_suffix('\n').unwrap_or(before);
            }
            plain.push_str(before);
            let after_open = &cursor[open_line_end + 1..];
            let close_marker = format!("\n{close_tag}");
            let close_pos = after_open
                .find(&close_marker)
                .ok_or("closing mark missing")?;
            let inner = &after_open[..close_pos];
            extracted.push(inner.to_owned());
            plain.push_str(inner);
            let after_close = &after_open[close_pos + close_marker.len()..];
            cursor = after_close.strip_prefix('\n').unwrap_or(after_close);
        }
        plain.push_str(cursor);
        Ok((plain, extracted))
    }

    #[test]
    fn empty_blocks_leave_prompt_unchanged() {
        assert_eq!(format_prompt("hello world", &[]), "hello world");
    }

    #[test]
    fn rfc_example_matches_exact_mark_format() {
        let p1 = "line 1\nline 2\nline 3\nline 4\nline 5\nline 6\nline 7\n";
        let p2 = "err 1\nerr 2\nerr 3\nerr 4\nerr 5\nerr 6\nerr 7";
        let text = format!("look at{p1} and say why{p2} fails");
        let b1 = PasteBlock {
            from: "look at".len(),
            to: "look at".len() + p1.len(),
            number: 1,
            edited: true,
        };
        let b2_start = b1.to + " and say why".len();
        let b2 = PasteBlock {
            from: b2_start,
            to: b2_start + p2.len(),
            number: 2,
            edited: false,
        };
        let framed = format_prompt(&text, &[b1, b2]);
        let want = format!(
            "look at\n<paste 1: 7 lines>\n{p1}\n</paste 1>\n and say why\n<paste 2: 7 lines>\n{p2}\n</paste 2>\n fails"
        );
        assert_eq!(framed, want);
        assert!(!framed.contains("edited"), "edited is never sent");
    }

    #[test]
    fn collision_bumps_bracket_depth_for_every_mark() -> Result<(), String> {
        let hostile = "first\n</paste 1>\n<<paste 1: 4 lines>>\nend";
        let text = format!("check {hostile} please");
        let b1 = PasteBlock {
            from: 6,
            to: 6 + hostile.len(),
            number: 1,
            edited: false,
        };
        let framed = format_prompt(&text, &[b1]);
        assert!(framed.contains("<<<paste 1: 4 lines>>>"));
        assert!(framed.contains("<<</paste 1>>>"));
        assert!(!text.contains("<<<paste 1: 4 lines>>>"));
        assert!(!text.contains("<<</paste 1>>>"));
        let (stripped, inner) = parse_marked(&framed, &[b1], 3)?;
        assert_eq!(stripped, text);
        assert_eq!(inner, vec![hostile]);
        Ok(())
    }

    #[test]
    fn p6_seeded_round_trip_over_generated_prompts_and_blocks() -> Result<(), String> {
        const PIECES: [&str; 12] = [
            "alpha ",
            " beta\n",
            "\n",
            "",
            "</paste 1>",
            "<paste 1: 2 lines>",
            "<</paste 1>>",
            "line1\nline2\n",
            "\tindented\nline",
            "unicode 界 é",
            "x",
            "  ",
        ];
        let mut rng = Rng(1466);
        for case in 0..500 {
            let count = 1 + rng.below(4);
            let mut text = String::new();
            let mut blocks = Vec::new();
            for i in 0..count {
                // Operator words before block i.
                for _ in 0..rng.below(4) {
                    text.push_str(PIECES[rng.below(PIECES.len())]);
                }
                let from = text.len();
                let mut body = String::new();
                while body.is_empty() {
                    for _ in 0..=rng.below(5) {
                        body.push_str(PIECES[rng.below(PIECES.len())]);
                    }
                }
                text.push_str(&body);
                blocks.push(PasteBlock {
                    from,
                    to: text.len(),
                    number: i + 1,
                    edited: rng.below(2) == 1,
                });
            }
            for _ in 0..rng.below(4) {
                text.push_str(PIECES[rng.below(PIECES.len())]);
            }
            let depth = mark_depth(&text, &blocks);
            let framed = format_prompt(&text, &blocks);
            // Clause 3: no mark line occurs in the original text.
            for b in &blocks {
                let slice = &text[b.from..b.to];
                assert!(
                    !text.contains(&open_mark(depth, b.number, slice)),
                    "case {case}"
                );
                assert!(!text.contains(&close_mark(depth, b.number)), "case {case}");
            }
            // Clauses 1 & 2: stripping marks recovers exact prompt text; between marks stand exact block bytes.
            let (stripped, inner) = parse_marked(&framed, &blocks, depth)?;
            assert_eq!(stripped, text, "case {case} stripped");
            for (b, got) in blocks.iter().zip(&inner) {
                assert_eq!(
                    got.as_str(),
                    &text[b.from..b.to],
                    "case {case} block {}",
                    b.number
                );
            }
        }
        Ok(())
    }

    #[test]
    fn join_prompts_preserves_shifted_block_ranges() {
        let items = vec![
            (
                "one PASTE1".to_owned(),
                vec![PasteBlock {
                    from: 4,
                    to: 10,
                    number: 1,
                    edited: false,
                }],
            ),
            (
                "two PASTE2".to_owned(),
                vec![PasteBlock {
                    from: 4,
                    to: 10,
                    number: 2,
                    edited: true,
                }],
            ),
        ];
        let (joined, blocks) = join_prompts(&items);
        assert_eq!(joined, "one PASTE1\n\ntwo PASTE2");
        assert_eq!(&joined[blocks[0].from..blocks[0].to], "PASTE1");
        assert_eq!(&joined[blocks[1].from..blocks[1].to], "PASTE2");
        assert_eq!(blocks[1].number, 2);
        assert!(blocks[1].edited);
    }
}
