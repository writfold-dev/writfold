//! What a frame costs, counted (#1806): the bytes it writes and what it
//! allocates, on the thread that paints it. No clock is read, so a busy
//! machine changes nothing. The budgets are `tests/screen_budget.json`'s.
use super::{
    load_tests::{Table, turned},
    *,
};
use crossterm::event::KeyCode;
use std::collections::BTreeMap;
use writfold_harness::{event::View, id::CallId, tool::Status, turn::Ended};

const BUDGET: &str = include_str!("../../tests/screen_budget.json");
const SIZE: Size = Size {
    width: 120,
    height: 50,
};
const MAIN: AgentId = AgentId::MAIN;

/// One turn of a session: five blocks, of the kinds a transcript is made of.
fn turn(nth: u64) -> Vec<View> {
    let call = CallId(nth.saturating_add(1));
    let text = |text: &str| View::Text {
        agent: MAIN,
        text: text.to_owned(),
    };
    vec![
        View::Prompt {
            agent: MAIN,
            text: format!("look at part {nth} and say what it does"),
            places: Vec::new(),
            blocks: Vec::new(),
        },
        text(&format!("I read part {nth} first.\n")),
        View::CallStarted {
            agent: MAIN,
            call,
            tool: "read".to_owned(),
            subject: format!("src/part_{nth}.rs"),
        },
        View::CallOutput {
            call,
            chunk: "fn part() {\n    let ms = 5;\n}\n".to_owned(),
        },
        View::CallFinished {
            pictures: Vec::new(),
            call,
            status: Status::Ok,
            trailer: "complete".to_owned(),
            did: Vec::new(),
        },
        text(
            "It waits five milliseconds and then asks again, until the answer is there or it has asked three times. **Nothing** else calls it.\n",
        ),
        View::TurnEnded {
            agent: MAIN,
            how: Ended::Settled,
        },
    ]
}

struct Counted {
    table: Table,
    now: u64,
}

impl Counted {
    /// A session of `blocks` blocks that is on the screen, a turn running.
    fn session(blocks: usize, full: bool) -> io::Result<Self> {
        let mut table = turned("look")?;
        if full {
            table.screen.full = Some(crate::full::Page::new(SIZE.height, crate::theme::cells));
        }
        // As in a session: the terminal was asked where it begins.
        table.screen.starts_at(1, SIZE.height);
        for nth in 0.. {
            if table.scene.blocks.len() >= blocks {
                break;
            }
            for view in turn(nth) {
                table.scene.apply(&view);
            }
        }
        table.scene.apply(&View::Prompt {
            agent: MAIN,
            text: "and the last one?".to_owned(),
            places: Vec::new(),
            blocks: Vec::new(),
        });
        let mut counted = Counted { table, now: 1_000 };
        counted.says("It is the one that ");
        for _ in 0..3 {
            counted.frame(SIZE)?;
        }
        Ok(counted)
    }

    fn says(&mut self, text: &str) {
        self.table.scene.apply(&View::Delta {
            agent: MAIN,
            text: text.to_owned(),
        });
    }

    /// The next frame's bytes and allocations. The clock stands within one
    /// second, so that the turn's time is the same row.
    fn frame(&mut self, size: Size) -> io::Result<(u64, u64)> {
        self.now = self.now.saturating_add(20);
        self.table.present.clock.mark(Cause::Input);
        let mut wrote = Ok(None);
        let (table, now) = (&mut self.table, self.now);
        let counted = allocation_counter::measure(|| {
            wrote = (table.present).paint(now, &mut table.screen, &table.scene, size);
        });
        let bytes = wrote?.ok_or_else(|| io::Error::other("no frame was due"))?;
        Ok((bytes.try_into().unwrap_or(u64::MAX), counted.count_total))
    }
}

type Rows = BTreeMap<String, u64>;

fn measured(full: bool) -> io::Result<Rows> {
    let at = if full { "full" } else { "inline" };
    let mut rows = Rows::new();
    let mut row = |what: String, (bytes, allocations): (u64, u64)| {
        rows.insert(format!("{at} {what} bytes"), bytes);
        rows.insert(format!("{at} {what} allocations"), allocations);
    };
    for blocks in [100, 1_000, 5_000] {
        let mut session = Counted::session(blocks, full)?;
        let same = session.frame(SIZE)?;
        row(format!("{blocks} unchanged"), same);
        session.table.key(KeyCode::Char('a'))?;
        row(format!("{blocks} key"), session.frame(SIZE)?);
        session.says("waits ");
        row(format!("{blocks} token"), session.frame(SIZE)?);
    }
    let mut session = Counted::session(5_000, full)?;
    let narrow = Size { width: 100, ..SIZE };
    row("5000 width".to_owned(), session.frame(narrow)?);
    let mut session = Counted::session(5, full)?;
    session.says(&"One paragraph of a long answer.\n\n".repeat(4_000));
    session.frame(SIZE)?;
    session.table.key(KeyCode::Char('a'))?;
    row("long answer key".to_owned(), session.frame(SIZE)?);
    let mut bytes = 0_u64;
    let mut session = Counted::session(5, full)?;
    for word in 0..600_u32 {
        session.says(&format!("w{word:03} "));
        if word % 3 == 2 {
            bytes = bytes.saturating_add(session.frame(SIZE)?.0);
        }
    }
    rows.insert(format!("{at} 600 words, 3 a frame bytes"), bytes);
    Ok(rows)
}

/// The rows over their budget, or that one side does not name.
fn over(rows: &Rows, budget: &Rows) -> Vec<String> {
    let names = rows.keys().chain(budget.keys());
    let names: std::collections::BTreeSet<&String> = names.collect();
    (names.into_iter())
        .filter_map(|name| match (rows.get(name), budget.get(name)) {
            (Some(is), Some(most)) if is <= most => None,
            (is, most) => Some(format!("{name}: {is:?}, budget {most:?}")),
        })
        .collect()
}

#[test]
fn a_frame_costs_no_more_than_its_budget() -> io::Result<()> {
    let mut rows = measured(true)?;
    rows.extend(measured(false)?);
    let budget: serde_json::Value = serde_json::from_str(BUDGET)?;
    let budget: Rows = serde_json::from_value(budget["frame"].clone())?;
    let over = over(&rows, &budget);
    assert!(over.is_empty(), "{over:#?}\nmeasured: {rows:#?}");
    Ok(())
}

#[test]
fn a_row_over_its_budget_or_with_none_is_named() {
    let rows = |rows: &[(&str, u64)]| -> Rows {
        rows.iter()
            .map(|(name, n)| ((*name).to_owned(), *n))
            .collect()
    };
    let budget = rows(&[("a", 10), ("b", 10)]);
    assert!(over(&rows(&[("a", 10), ("b", 9)]), &budget).is_empty());
    assert_eq!(over(&rows(&[("a", 11), ("c", 1)]), &budget).len(), 3);
}
