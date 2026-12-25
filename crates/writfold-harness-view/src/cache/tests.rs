use super::*;
use crate::markdown::Draw;
use crate::scene::Block;
use writfold_harness::id::AgentId;

fn one(_: char) -> usize {
    1
}

fn wide(letter: char) -> usize {
    if letter == '界' { 2 } else { 1 }
}

fn text_block(body: &str, rev: u32) -> Block {
    Block {
        places: Vec::new(),
        named: Vec::new(),
        did: Vec::new(),
        agent: AgentId::MAIN,
        kind: BlockKind::Text,
        call: None,
        head: String::new(),
        body: body.to_owned(),
        tail: String::new(),
        failed: false,
        refusal: None,
        answer: None,
        facts: Vec::new(),
        open: true,
        rev,
        lines: 0,
        since: None,
        ran_s: 0,
        live: false,
        colour: Default::default(),
    }
}

/// A small deterministic generator, so the property runs the same way
/// every time without a dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        let at = usize::try_from(self.next() % from.len() as u64).unwrap_or(0);
        from.get(at).copied().unwrap_or("")
    }
}

/// Appending text a piece at a time gives exactly the rows of laying the
/// whole text out at once, at every width, with wide letters, double
/// spaces, long words cut across rows and paragraphs.
#[test]
fn a_growing_text_keeps_its_head_and_matches_a_whole_layout() {
    let pieces = [
        "a",
        "bb ",
        "word ",
        " ",
        "  ",
        "\n",
        "界",
        "界界 ",
        "supercalifragilistic",
        "x",
        "\n\n",
        "end. ",
        "z ",
    ];
    for seed in 1..40_u64 {
        for width in [3, 4, 7, 11, 23, 60] {
            for measure in [one as fn(char) -> usize, wide] {
                let room = Room {
                    width,
                    measure,
                    draw: Draw::Full,
                };
                let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
                let mut cache = LineCache::default();
                let mut body = String::new();
                for rev in 0..60_u32 {
                    body.push_str(rng.pick(&pieces));
                    let block = text_block(&body, rev);
                    let grown = cache.rows(0, &block, room).to_vec();
                    let fresh = layout::lines(&block, room);
                    assert_eq!(grown, fresh, "seed {seed} width {width} at {body:?}");
                }
            }
        }
    }
}

#[test]
fn a_token_wraps_only_the_tail() {
    let room = Room {
        draw: crate::markdown::Draw::Full,
        width: 40,
        measure: one,
    };
    let mut cache = LineCache::default();
    let mut body = String::new();
    for rev in 0..2_000_u32 {
        body.push_str("token ");
        cache.rows(0, &text_block(&body, rev), room);
    }
    let whole: u64 = (1..=2_000_u64).map(|n| n * 6).sum();
    assert!(
        cache.wrapped_bytes * 100 < whole,
        "{} bytes wrapped against {whole} for whole layouts",
        cache.wrapped_bytes
    );
}

#[test]
fn a_changed_width_or_a_rewritten_text_is_laid_out_whole() {
    let mut cache = LineCache::default();
    let narrow = Room {
        draw: crate::markdown::Draw::Full,
        width: 6,
        measure: one,
    };
    let wider = Room {
        draw: crate::markdown::Draw::Full,
        width: 12,
        measure: one,
    };
    cache.rows(0, &text_block("one two three", 0), narrow);
    let rows = cache
        .rows(0, &text_block("one two three", 1), wider)
        .to_vec();
    assert_eq!(rows, layout::lines(&text_block("one two three", 1), wider));
    let rows = cache.rows(0, &text_block("other", 2), wider).to_vec();
    assert_eq!(rows, layout::lines(&text_block("other", 2), wider));
}

/// The same with every piece of markdown, at each way of drawing it, and
/// when the block closes: a table that ended the text is laid out then.
#[test]
fn a_growing_answer_with_markdown_matches_a_whole_layout() {
    use crate::markdown::tests::text;
    for seed in 1..160_u64 {
        let full = text(seed, 60);
        for (width, draw) in [
            (9, Draw::Full),
            (24, Draw::Full),
            (60, Draw::Full),
            (24, Draw::Marks),
            (24, Draw::Written),
        ] {
            let room = Room {
                width,
                measure: wide,
                draw,
            };
            let mut cache = LineCache::default();
            let ends = (full.char_indices().map(|(at, _)| at)).chain([full.len()]);
            for (rev, end) in (0_u32..).zip(ends.step_by(3)) {
                let mut block = text_block(full.get(..end).unwrap_or_default(), rev);
                let grown = cache.rows(0, &block, room).to_vec();
                assert_eq!(
                    grown,
                    layout::lines(&block, room),
                    "seed {seed} width {width} {draw:?} at {:?}",
                    block.body
                );
                if rev % 7 == 0 {
                    block.open = false;
                    let mut closing = LineCache::default();
                    closing.rows(0, &text_block(&block.body, rev), room);
                    block.rev = rev.wrapping_add(1);
                    let closed = closing.rows(0, &block, room).to_vec();
                    assert_eq!(closed, layout::lines(&block, room), "{:?}", block.body);
                }
            }
        }
    }
}

/// Text whose last mark takes an earlier one back, so what was drawn
/// without its marks gets them again: laid out as it grows, a character at
/// a time.
#[test]
fn a_mark_taken_back_by_what_follows_is_laid_again() {
    let cases = [
        "2. ---``界*.py ```",
        ":***- **a `b` c***",
        "one two *three*four",
        "a\n### \n# 界",
        ">  [a b](u.r_l) \n```\n",
        "   * `code` `**`code` **a `b`c-`",
    ];
    for (case, width) in cases.iter().flat_map(|case| [(case, 9), (case, 24)]) {
        let room = Room {
            width,
            measure: wide,
            draw: Draw::Full,
        };
        let mut cache = LineCache::default();
        let ends = (case.char_indices().map(|(at, _)| at)).chain([case.len()]);
        for (rev, end) in (0_u32..).zip(ends) {
            let block = text_block(case.get(..end).unwrap_or_default(), rev);
            let grown = cache.rows(0, &block, room).to_vec();
            assert_eq!(
                grown,
                layout::lines(&block, room),
                "{:?} at {width}",
                block.body
            );
        }
    }
}
