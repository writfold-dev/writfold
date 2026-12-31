use super::*;
use crate::cells::{Draw, Room};
use crate::layout;
use writfold_harness::id::AgentId;

fn measure(c: char) -> usize {
    if c == '界' { 2 } else { 1 }
}

fn text_block(body: &str) -> Block {
    Block {
        agent: AgentId::MAIN,
        kind: BlockKind::Text,
        call: None,
        head: String::new(),
        body: body.to_owned(),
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
        lines: body.lines().count(),
        ran: None,
        live: false,
        colour: Default::default(),
        paste: None,
    }
}

#[test]
fn place_survives_width_resize_120_to_60_to_120() -> Result<(), String> {
    let body = "The quick brown fox jumps over the lazy dog repeatedly in a long paragraph that wraps cleanly at sixty columns and forty columns without losing its place.";
    let block = text_block(body);
    let target_offset = body.find("repeatedly").unwrap_or(0);
    let place = Place {
        block: 0,
        part: Part::Body,
        offset: target_offset,
    };
    for width in [120, 60, 40, 100, 120] {
        let room = Room {
            width,
            measure,
            draw: Draw::Full,
        };
        let laid = crate::cache::text_rows(body, true, room);
        let lines: Vec<Line> = laid
            .iter()
            .enumerate()
            .map(|(i, r)| layout::text_line(i, &r.line))
            .collect();
        let starts: Vec<usize> = laid.iter().map(|r| r.start).collect();
        let metas = meta_for_block(0, &block, &lines, Some(&starts), &[]);
        let (row, cell) = place_to_spot_indexed(
            lines.len(),
            &|i| lines.get(i),
            &|i| metas.get(i),
            place,
            measure,
        )
        .ok_or_else(|| format!("place missing at width {width}"))?;
        assert!(
            lines[row].text.contains("repeatedly"),
            "width {width}: row {row} = {:?} should contain target word",
            lines[row].text
        );
        let round = row_to_place(&lines[row], &metas[row], cell, measure);
        assert_eq!(round.block, 0);
        assert_eq!(round.part, Part::Body);
        assert!(
            round.offset.abs_diff(target_offset) <= 1,
            "width {width}: round {} vs target {}",
            round.offset,
            target_offset
        );
    }
    Ok(())
}

#[test]
fn settle_and_keep_selection_laws() {
    assert_eq!(settle_offset(10, 20), 10);
    assert_eq!(settle_offset(25, 20), 20);
    assert!(keep_selection("hello", "hello world"));
    assert!(!keep_selection("hello", "other world"));
}
