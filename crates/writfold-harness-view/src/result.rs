//! A tool result's two closing parts (#559): an edit's numbered rows and
//! the receipt line.
//!
//! ```text
//!       92 -         .unwrap_or(Duration::from_millis(50))
//!       92 +         .unwrap_or(Duration::from_millis(5))
//!   ⎿ partial · L90-L95 · 178 lines left · #4
//! ```
//!
//! The receipt line is a pure function of the trailer the model was given
//! (`# coverage=… source=… record=…`): coverage first, then the extent or
//! source, what is left, the ledger record's number. It states only what
//! the trailer states; a trailer that does not parse is printed as it is.
//! The edit tool gives each row its line number; nothing is counted here.
use crate::{
    layout::{self, Look, Room},
    line::{Fill, Line, Tone},
    scene::Block,
};
use writfold_harness::tool::{Coverage, Receipt};

/// Cells of an edit row's line number.
const NUMBER: usize = 6;

/// An edit's output row `92 - text`: its number, sign and text.
fn numbered(row: &str) -> Option<(&str, char, &str)> {
    let (number, rest) = row.split_once(' ')?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (sign, text) = (rest.get(..1)?, rest.get(2..).unwrap_or_default());
    let sign = sign.chars().next().filter(|s| matches!(s, '-' | '+'))?;
    (rest.get(1..2) == Some(" ")).then_some((number, sign, text))
}

/// One of an edit's output rows: `<line> - <old>` on the removed fill or
/// `<line> + <new>` on the added fill, the number right-aligned. A row
/// that is not numbered is `None`.
pub fn diff_rows(out: &mut Vec<Line>, row: &str, room: Room) -> Option<()> {
    let (number, sign, text) = numbered(row)?;
    let pad = NUMBER.saturating_sub(number.chars().count());
    let lead = format!("  {}{number} {sign} ", " ".repeat(pad));
    // A wrapped row keeps its sign: without colour it is still added or
    // removed.
    let hang = format!("  {} {sign} ", " ".repeat(NUMBER));
    let mut look = Look::new(&lead, &hang, Tone::Plain, Tone::Plain);
    look.fill = if sign == '-' {
        Fill::Removed
    } else {
        Fill::Added
    };
    layout::rows(out, look, text, room);
    Some(())
}

/// The ledger record's number: `#4` of `ledger:s-1#4`; a record with no
/// number is shown as it is.
fn record(record: &str) -> String {
    match record.rsplit_once('#') {
        Some((_, number)) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => {
            format!("#{number}")
        }
        _ => record.to_owned(),
    }
}

/// The extent of the source: its line range (`L90-L95`) when it has one,
/// else the source as written.
fn extent(source: &str) -> &str {
    source.rsplit_once('#').map_or(source, |(_, lines)| lines)
}

fn plural(count: u64) -> &'static str {
    if count == 1 { "line" } else { "lines" }
}

/// The receipt line's words and tone for `trailer`, or `None` when it does
/// not parse. `unwritten` says a failed edit wrote nothing.
pub fn receipt(trailer: &str, unwritten: bool) -> Option<(Tone, String)> {
    let parsed = Receipt::parse(trailer)?;
    let (word, tone) = match parsed.coverage {
        Coverage::Whole => ("complete", Tone::Good),
        Coverage::Partial { .. } => ("partial", Tone::Amber),
        Coverage::Unknown => ("unknown", Tone::Dim),
    };
    let mut fields: Vec<String> = vec![word.to_owned()];
    if let Some(source) = parsed.source.as_deref() {
        fields.push(extent(source).to_owned());
    }
    if let Coverage::Partial { left } = parsed.coverage {
        fields.push(format!("{left} {} left", plural(left)));
    }
    if unwritten {
        fields.push("nothing written".to_owned());
    }
    if let Some(at) = parsed.record.as_deref() {
        fields.push(record(at));
    }
    Some((tone, fields.join(" · ")))
}

/// A call's closing rows: the receipt line, or the trailer as it is when
/// it does not parse. With `trailer`, the raw trailer follows the receipt
/// line, cut by cell so no byte is lost (the pager).
pub fn closing(block: &Block, room: Room, trailer: bool, out: &mut Vec<Line>) {
    if block.tail.is_empty() {
        return;
    }
    let unwritten = block.failed && block.head.starts_with("Edit(");
    let Some((tone, words)) = receipt(&block.tail, unwritten) else {
        let tone = if block.failed { Tone::Bad } else { Tone::Dim };
        layout::rows(
            out,
            Look::new("  ⎿ ", "    ", Tone::Faint, tone),
            &block.tail,
            room,
        );
        return;
    };
    // Wrapped, never cut: the record and what is left stay on screen.
    layout::rows(
        out,
        Look::new("  ⎿ ", "    ", Tone::Faint, tone),
        &words,
        room,
    );
    if trailer {
        raw(out, &block.tail, room);
    }
}

/// `text` in rows of exactly the room's width under a four-cell gutter,
/// cut by cell: the rows joined are the text, byte for byte.
pub(crate) fn raw(out: &mut Vec<Line>, text: &str, room: Room) {
    let inner = room.width.saturating_sub(4).max(1);
    let (mut row, mut used) = (String::new(), 0_usize);
    for letter in text.chars() {
        let wide = (room.measure)(letter);
        if used.saturating_add(wide) > inner && !row.is_empty() {
            out.push(Line::parts(&[
                (Tone::Faint, "    "),
                (Tone::Dim, &std::mem::take(&mut row)),
            ]));
            used = 0;
        }
        row.push(letter);
        used = used.saturating_add(wide);
    }
    out.push(Line::parts(&[(Tone::Faint, "    "), (Tone::Dim, &row)]));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::BlockKind;
    use writfold_harness::{
        id::AgentId,
        tool::{Outcome, Status},
    };

    fn one(_: char) -> usize {
        1
    }

    fn block(tail: &str) -> Block {
        Block {
            agent: AgentId::MAIN,
            kind: BlockKind::Call,
            call: None,
            head: "Read(a.rs)".into(),
            body: String::new(),
            tail: tail.to_owned(),
            failed: false,
            refusal: None,
            facts: Vec::new(),
            open: false,
            rev: 0,
            lines: 0,
            live: false,
        }
    }

    /// Every trailer the tools can write reads back as the same coverage
    /// word and the same count of what is left.
    #[test]
    fn the_receipt_line_names_the_trailers_own_coverage_and_left() {
        for coverage in [
            Coverage::Whole,
            Coverage::Partial { left: 1 },
            Coverage::Partial { left: 178 },
            Coverage::Unknown,
        ] {
            for source in [
                None,
                Some("a.rs@1a2b#L1-L4"),
                Some("run:cargo@4f2a+worktree"),
            ] {
                for record in [None, Some("ledger:s-1#7")] {
                    let trailer = Outcome {
                        status: Status::Ok,
                        text: String::new(),
                        receipt: Receipt {
                            record: record.map(str::to_owned),
                            source: source.map(str::to_owned),
                            coverage,
                            lines: None,
                        },
                    }
                    .trailer();
                    let words =
                        receipt(&trailer, false).map_or_else(String::new, |(_, words)| words);
                    let (word, left) = match coverage {
                        Coverage::Whole => ("complete", None),
                        Coverage::Partial { left } => ("partial", Some(left)),
                        Coverage::Unknown => ("unknown", None),
                    };
                    assert!(words.starts_with(word), "{words} for {trailer}");
                    assert_eq!(words.contains(" left"), left.is_some(), "{words}");
                    if let Some(left) = left {
                        assert!(words.contains(&format!("{left} line")), "{words}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_trailer_that_does_not_parse_is_printed_as_it_is() {
        assert!(receipt("# coverage=whole source=a record=b", false).is_none());
        let mut rows = Vec::new();
        let room = Room {
            width: 80,
            measure: one,
        };
        closing(&block("no trailer"), room, true, &mut rows);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows.first().map(|r| r.text.as_str()),
            Some("  ⎿ no trailer")
        );
    }

    /// The pager's trailer rows, joined, are the trailer byte for byte.
    #[test]
    fn the_pager_prints_the_trailer_unchanged_at_any_width() {
        let trailer =
            "# coverage=partial left=178 source=src/config.rs@4f2a91c#L90-L95 record=ledger:s-1#4";
        for width in 6..120 {
            let room = Room {
                width,
                measure: one,
            };
            let mut rows = Vec::new();
            closing(&block(trailer), room, true, &mut rows);
            let mut shown = Vec::new();
            closing(&block(trailer), room, false, &mut shown);
            let raw: String = (rows.iter().skip(shown.len()))
                .map(|row| row.text.get(4..).unwrap_or_default())
                .collect();
            assert_eq!(raw, trailer, "width {width}");
            let mut live = Vec::new();
            closing(&block(trailer), room, false, &mut live);
            assert!(
                live.iter().all(|row| !row.text.contains("coverage=")),
                "{width}"
            );
        }
    }
}
