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
//! (`# coverage=… source=… record=…`) and of what the tool stated that the
//! call did (#908): what happened first, then the coverage where there is
//! one, the extent or source, what is left, the ledger record's number. It
//! states only what the model was given; a trailer that does not parse is printed as it is.
//! The edit tool gives each row its line number; nothing is counted here.
use crate::cells::Room;
use crate::cells::{Look, rows};
use crate::drawn::numbered;
use crate::{
    line::{Fill, Join, Line, Tone},
    scene::Block,
    working::lasted,
};
use writfold_harness::{
    did::Did,
    engine::{STOPPED_READ, UNCERTAIN},
    tool::{Coverage, Receipt},
};

/// How the source of a `report` result starts: `report:<id>`.
const DRAFT: &str = "report:";

/// Cells of an edit row's line number.
const NUMBER: usize = 6;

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
    // The number is the file's; only its alignment is the layout's.
    look.chrome = lead.len().saturating_sub(number.len().saturating_add(3));
    look.fill = if sign == '-' {
        Fill::Removed
    } else {
        Fill::Added
    };
    rows(out, look, text, room);
    Some(())
}

/// What a child cost, from the line the model was given about it
/// (`# agent=tester calls=4 … requests=3/20 tokens=9.9k`):
/// `tester · 4 calls · 3/20 requests · 1m 05s · 9.9k tokens`. A count of
/// zero is left out, and so is a time that was not measured.
pub(crate) fn child(row: &str, ran: Option<u64>) -> Option<String> {
    let fields: Vec<(&str, &str)> = (row.strip_prefix("# ")?.split(' '))
        .filter_map(|field| field.split_once('='))
        .collect();
    let field = |name: &str| (fields.iter().find(|(key, _)| *key == name)).map(|(_, value)| *value);
    let count = |name: &str| field(name).filter(|value| *value != "0");
    let calls = count("calls").map(|n| format!("{n} call{}", if n == "1" { "" } else { "s" }));
    let parts = [
        Some(field("agent")?.to_owned()),
        calls,
        count("uncertain").map(|n| format!("{n} uncertain")),
        field("requests").map(|n| format!("{n} requests")),
        ran.map(lasted),
        count("tokens").map(|n| format!("{n} tokens")),
    ];
    Some(parts.into_iter().flatten().collect::<Vec<_>>().join(" · "))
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

/// One thing the call did, as the operator reads it: they are who
/// "the operator" is.
fn act(did: Did) -> String {
    match did {
        Did::Stopped => "stopped by you".to_owned(),
        Did::Answered => "answered by you".to_owned(),
        Did::Created { .. } => did.words().replacen(": ", " \u{b7} ", 1),
        Did::Exit(_)
        | Did::TimedOut { .. }
        | Did::Edited { .. }
        | Did::Changed { .. }
        | Did::Unknown
        | Did::Unobserved
        | Did::Unattributed
        | Did::Unanswered => did.words(),
    }
}

/// The receipt line's words and tone for `trailer` and what the call did,
/// or `None` when the trailer does not parse. What happened comes first;
/// the coverage is stated where the tool has one, so `unknown` never stands
/// for a command or an edit (#908).
pub fn receipt(trailer: &str, did: &[Did], failed: bool, edit: bool) -> Option<(Tone, String)> {
    let parsed = Receipt::parse(trailer)?;
    let mut fields: Vec<String> = did.iter().map(|did| act(*did)).collect();
    let stated = !fields.is_empty();
    if failed && edit {
        fields.push("nothing written".to_owned());
    }
    let (word, mut tone) = match parsed.coverage {
        Coverage::Whole => ("complete", Tone::Good),
        Coverage::Partial { .. } => ("partial", Tone::Amber),
        Coverage::Unknown => ("unknown", Tone::Dim),
    };
    // An answer is the whole of what was asked, and its source is the box.
    let answer = (did.iter()).any(|did| matches!(did, Did::Answered | Did::Unanswered));
    if !answer && (parsed.coverage != Coverage::Unknown || !(stated || failed)) {
        fields.push(word.to_owned());
    }
    if failed && stated {
        tone = Tone::Bad;
    }
    // A new file's extent is its lines, already said.
    let new = did.iter().any(|did| matches!(did, Did::Created { .. }));
    if let Some(source) = parsed.source.as_deref().filter(|_| !new && !answer) {
        // A draft's source is the draft; what the operator needs is that it
        // stayed, and where to read it.
        match source.starts_with(DRAFT) {
            true => fields.push("kept on this machine, not sent \u{b7} /reports".to_owned()),
            false => fields.push(extent(source).to_owned()),
        }
    }
    if let Coverage::Partial { left } = parsed.coverage {
        fields.push(format!("{left} {} left", plural(left)));
    }
    if let Some(at) = parsed.record.as_deref() {
        fields.push(record(at));
    }
    Some((tone, fields.join(" · ")))
}

fn stopped_read_label(head: &str) -> &'static str {
    if head.starts_with("Compose(") {
        "a script was cut off: nothing was changed"
    } else if head.starts_with("Spawn(") {
        "stopped with its parent"
    } else {
        "interrupted · it could not write; output unknown"
    }
}

/// A call's closing rows: the receipt line, or the trailer as it is when
/// it does not parse. With `trailer`, the raw trailer follows the receipt
/// line, cut by cell so no byte is lost (the pager).
pub fn closing(block: &Block, room: Room, trailer: bool, out: &mut Vec<Line>) {
    if block.tail.is_empty() {
        return;
    }
    let edit = block.head.starts_with("Edit(");
    if block.tail == STOPPED_READ {
        let look = Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Dim);
        rows(out, look, stopped_read_label(&block.head), room);
        if trailer {
            raw(out, &block.tail, room);
        }
        return;
    }
    if block.tail == UNCERTAIN {
        let look = Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Bad);
        rows(out, look, "interrupted · changes unknown", room);
        if trailer {
            raw(out, &block.tail, room);
        }
        return;
    }
    let filed = (block.tail.strip_prefix(crate::scene::RECONCILED))
        .map(|receipt| format!("interrupted · its gate filed {receipt}"));
    let failed = || "interrupted · its attempt was recorded as failed".to_owned();
    let given_up = (block.tail == crate::scene::ABANDONED).then(failed);
    if let Some(words) = filed.or(given_up) {
        let look = Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Dim);
        rows(out, look, &words, room);
        if trailer {
            raw(out, &block.tail, room);
        }
        return;
    }
    if let Some(rest) = block.tail.strip_prefix(crate::scene::PICTURE_PREFIX) {
        let (rows_text, raw_trailer) = rest.split_once('\0').unwrap_or((rest, ""));
        for line in rows_text.lines() {
            rows(
                out,
                Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Dim),
                line,
                room,
            );
        }
        if trailer && !raw_trailer.is_empty() {
            raw(out, raw_trailer, room);
        }
        return;
    }
    let Some((tone, words)) = receipt(&block.tail, &block.did, block.failed, edit) else {
        let tone = if block.failed { Tone::Bad } else { Tone::Dim };
        rows(
            out,
            Look::new("  ⎿ ", "    ", Tone::Faint, tone),
            &block.tail,
            room,
        );
        return;
    };
    // A failed call with no record has nothing to add to its reason.
    if words.is_empty() {
        return;
    }
    // Wrapped, never cut: the record and what is left stay on screen.
    rows(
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
    let mut joins = Join::Break;
    let drawn =
        |row: &str, joins| Line::parts(&[(Tone::Faint, "    "), (Tone::Dim, row)]).laid(4, joins);
    for letter in text.chars() {
        let wide = (room.measure)(letter);
        if used.saturating_add(wide) > inner && !row.is_empty() {
            out.push(drawn(&std::mem::take(&mut row), joins));
            joins = Join::Cut;
            used = 0;
        }
        row.push(letter);
        used = used.saturating_add(wide);
    }
    out.push(drawn(&row, joins));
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
            places: Vec::new(),
            named: Vec::new(),
            did: Vec::new(),
            failed: false,
            refusal: None,
            answer: None,
            facts: Vec::new(),
            open: false,
            rev: 0,
            lines: 0,
            ran: None,
            live: false,
            colour: Default::default(),
            paste: None,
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
                        did: Vec::new(),
                        pictures: Vec::new(),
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
                    let words = receipt(&trailer, &[], false, false)
                        .map_or_else(String::new, |(_, words)| words);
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
        assert!(receipt("# coverage=whole source=a record=b", &[], false, false).is_none());
        let mut rows = Vec::new();
        let room = Room {
            draw: crate::cells::Draw::Full,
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
                draw: crate::cells::Draw::Full,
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
