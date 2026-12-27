//! The painters against a terminal that is not ours (`vt100`), over many
//! random sessions: a terminal that got the frames with rows moved shows,
//! and keeps in its scrollback, what one shows that got every row whole.
use super::random::{Dice, Session};
use crate::{
    full::Move,
    inline::Inline,
    select::{Picking, Unit},
    theme::cells as measure,
};
use std::io;

const KEPT: usize = 4_000;

/// Each row of the screen with its look, the rows above it, and the cursor
/// if it is shown.
type Shows = (Vec<Vec<u8>>, (usize, Vec<String>), Option<(u16, u16)>);

/// A terminal and the painter that writes to it.
struct Terminal {
    screen: Inline<Vec<u8>>,
    shown: vt100::Parser,
    /// How much of what the painter wrote the terminal has.
    given: usize,
    first: String,
    /// How many rows were above its screen at the last look.
    kept: usize,
}

impl Terminal {
    fn new(moves: bool, (width, height): (u16, u16)) -> Self {
        let mut screen = Inline::new(Vec::new());
        screen.moves = moves;
        Terminal {
            screen,
            shown: vt100::Parser::new(height, width, KEPT),
            given: 0,
            first: String::new(),
            kept: 0,
        }
    }

    /// What stands there when the session begins.
    fn before(&mut self, text: &str) {
        self.shown.process(text.as_bytes());
        self.first = text.to_owned();
    }

    /// Write what the terminal was sent, for another terminal
    /// (`tests/moved_rows_tmux.py`).
    fn keep(&self, name: &str) -> io::Result<()> {
        let Some(folder) = std::env::var_os("WRITFOLD_MOVED_STREAMS") else {
            return Ok(());
        };
        let way = if self.screen.moves { "moved" } else { "whole" };
        let (rows, columns) = self.shown.screen().size();
        let name = format!("{name}.{columns}x{rows}.{way}");
        let sent = [self.first.as_bytes(), self.screen.wrote()].concat();
        std::fs::write(std::path::Path::new(&folder).join(name), sent)
    }

    fn give(&mut self) {
        let wrote = self.screen.wrote().get(self.given..).unwrap_or_default();
        self.shown.process(wrote);
        self.given = self.screen.wrote().len();
    }

    fn all(&mut self) -> io::Result<Shows> {
        let screen = self.shown.screen();
        let (rows, width) = screen.size();
        let shown = screen.rows_formatted(0, width).collect();
        let cursor = (!screen.hide_cursor()).then(|| screen.cursor_position());
        // The emulator shows one screen of what is above, so a step may
        // put no more than that there: then all of it is compared.
        self.shown.set_scrollback(KEPT);
        let kept = self.shown.screen().scrollback();
        self.shown.set_scrollback(kept.min(rows.into()));
        let above = self.shown.screen().rows(0, width).collect();
        self.shown.set_scrollback(0);
        let new = kept.saturating_sub(std::mem::replace(&mut self.kept, kept));
        if new > rows.into() || kept >= KEPT {
            return Err(io::Error::other(format!("{new} rows unseen")));
        }
        Ok((shown, (kept, above), cursor))
    }
}

/// Whether both terminals show and keep the same.
fn agree([moved, whole]: &mut [Terminal; 2], what: &str) -> io::Result<()> {
    moved.give();
    whole.give();
    let (shows, should) = (moved.all()?, whole.all()?);
    if shows == should {
        return Ok(());
    }
    let rows = shows.0.iter().zip(&should.0).enumerate();
    let row = rows
        .filter(|(_, (one, other))| one != other)
        .map(|(at, (one, other))| {
            let text = |row: &[u8]| String::from_utf8_lossy(row).into_owned();
            format!("row {at}: {:?}\nnot    {:?}", text(one), text(other))
        });
    Err(io::Error::other(format!(
        "{what}\n{}\n{:?}\n{:?}",
        row.collect::<Vec<_>>().join("\n"),
        (shows.1, shows.2),
        (should.1, should.2)
    )))
}

/// The bytes of the two ways.
fn bytes([moved, whole]: &[Terminal; 2]) -> (usize, usize) {
    (moved.given, whole.given)
}

/// One session in the shell's scrollback.
fn inline(seed: u64) -> io::Result<(usize, usize)> {
    let mut session = Session::new(seed);
    let size = (session.dice.small(20, 60), session.dice.small(8, 30));
    let height = usize::from(size.1);
    let mut both = [true, false].map(|moves| Terminal::new(moves, size));
    // Somewhere down the screen, or where nobody knows.
    let starts = session.dice.upto(height);
    let known = !session.dice.one_in(5);
    for one in &mut both {
        one.before(&"shell\r\n".repeat(starts));
        if known {
            one.screen.starts_at(starts, height);
        }
    }
    for step in 0..60 {
        let columns = usize::from(size.0).saturating_sub(1);
        let frame = session.next(columns, height.min(16));
        // Something else may have written in the live region.
        let foreign = session.dice.one_in(60);
        for one in &mut both {
            if foreign {
                one.screen.raw("\rfrom elsewhere\r\n")?;
                one.screen.resized()?;
            }
            one.screen.paint(frame.clone())?;
        }
        agree(&mut both, &format!("inline, seed {seed}, step {step}"))?;
    }
    for one in &both {
        one.keep(&format!("inline-{seed}"))?;
    }
    Ok(bytes(&both))
}

/// What the operator does between two frames of the full screen.
struct Hand {
    scrolls: Option<Move>,
    selects: Option<[(usize, usize); 2]>,
    drops: bool,
    size: Option<(u16, u16)>,
    /// Whether the new size has another width.
    relaid: bool,
}

impl Hand {
    fn next(dice: &mut Dice, (width, height): (u16, u16)) -> Self {
        let ways = [
            Move::Up(3),
            Move::Down(3),
            Move::HalfUp,
            Move::HalfDown,
            Move::Top,
            Move::End,
        ];
        let by = dice.of(&ways, Move::End);
        let spots = [(); 2].map(|()| (dice.upto(height.into()), dice.upto(width.into())));
        // Narrower, the row that counts the new rows would wrap.
        let mut size = (dice.small(30, 50), dice.small(8, 30));
        if dice.one_in(2) {
            size.0 = width;
        }
        Hand {
            scrolls: dice.one_in(3).then_some(by),
            selects: dice.one_in(6).then_some(spots),
            drops: dice.one_in(6),
            size: dice.one_in(20).then_some(size),
            relaid: size.0 != width,
        }
    }

    fn does(&self, one: &mut Terminal) {
        if let Some((width, height)) = self.size {
            one.shown.set_size(height, width);
            one.screen.sized(height.into());
            // As the presenter does when the width is another one.
            if let Some(page) = one.screen.full.as_mut().filter(|_| self.relaid) {
                page.forget();
            }
        }
        let Some(page) = one.screen.full.as_mut() else {
            return;
        };
        if let Some(by) = self.scrolls {
            page.scroll(by);
        }
        if let Some([from, to]) = self.selects {
            page.press(from, Unit::Cell);
            page.drag(to);
        } else if self.drops {
            page.unpick();
        }
    }
}

/// One on the full screen, which also scrolls, is selected in and resized.
fn full(seed: u64) -> io::Result<(usize, usize)> {
    let mut session = Session::new(seed);
    let mut size = (50_u16, 20_u16);
    let mut resized = false;
    let mut both = [true, false].map(|moves| Terminal::new(moves, size));
    for one in &mut both {
        one.before("$ writfold\r\n");
        one.screen.full = Some(crate::full::Page::new(size.1.into(), measure));
        one.screen.raw(crate::terminal::ENTER_OVERLAY)?;
    }
    for step in 0..60 {
        let hand = Hand::next(&mut session.dice, size);
        if let Some(other) = hand.size {
            size = other;
            resized = true;
        }
        let frame = session.next(usize::from(size.0).saturating_sub(1), 400);
        for one in &mut both {
            hand.does(one);
            one.screen.paint(frame.clone())?;
        }
        agree(&mut both, &format!("full, seed {seed}, step {step}"))?;
    }
    // The bytes alone do not say when the size changed.
    for one in both.iter().filter(|_| !resized) {
        one.keep(&format!("full-{seed}"))?;
    }
    Ok(bytes(&both))
}

#[test]
fn a_terminal_shows_the_same_whether_rows_are_moved_or_written() -> io::Result<()> {
    for run in [inline, full] {
        let (mut moved, mut whole) = (0_usize, 0_usize);
        for seed in 1..=150 {
            let (fewer, more) = run(seed)?;
            moved = moved.saturating_add(fewer);
            whole = whole.saturating_add(more);
        }
        println!("{moved} of {whole} bytes");
        // Else nothing was moved, and nothing was tested.
        let less = moved.saturating_mul(20) < whole.saturating_mul(19);
        assert!(less, "{moved} of {whole}");
    }
    Ok(())
}
