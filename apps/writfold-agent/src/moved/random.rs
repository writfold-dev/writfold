//! Random sessions, the same in every run, for the painters' test.
use crate::theme::cells as measure;
use writfold_harness_view::{
    line::{Fill, Line, Tone},
    live::Frame,
};

/// A small generator: the same numbers in every run.
pub struct Dice(u64);

impl Dice {
    pub fn upto(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let most = u64::try_from(most).unwrap_or(1).max(1);
        usize::try_from(self.0.checked_rem(most).unwrap_or(0)).unwrap_or(0)
    }

    pub fn small(&mut self, least: u16, more: usize) -> u16 {
        least.saturating_add(u16::try_from(self.upto(more)).unwrap_or(0))
    }

    pub fn one_in(&mut self, many: usize) -> bool {
        self.upto(many) == 0
    }

    pub fn of<T: Copy>(&mut self, these: &[T], or: T) -> T {
        these.get(self.upto(these.len())).copied().unwrap_or(or)
    }
}

const TONES: [Tone; 6] = [
    Tone::Plain,
    Tone::Dim,
    Tone::Strong,
    Tone::Slant,
    Tone::Code,
    Tone::TabYes,
];
const FILLS: [Fill; 5] = [Fill::None, Fill::None, Fill::None, Fill::Band, Fill::Added];
/// Plain words, wide letters, a letter with a mark of its own, a joined
/// picture, a flag, a picture that a selector turns, a joiner alone.
const PARTS: [&str; 14] = [
    "word ",
    "it waits ",
    "a",
    "● ",
    "— ",
    "é",
    "e\u{301}",
    "漢字",
    "かな ",
    "👩\u{200d}👩\u{200d}👧",
    "🇩🇪",
    "❤\u{fe0f}",
    "\u{200d}",
    "👍🏽 ",
];

fn wide(text: &str) -> usize {
    text.chars().map(measure).sum()
}

/// Text laid out no wider than `width`, as rows are.
fn grow(dice: &mut Dice, line: &mut Line, width: usize) {
    let part = dice.of(&PARTS, "a");
    if wide(&line.text).saturating_add(wide(part)) <= width {
        let tone = match dice.one_in(3) {
            true => dice.of(&TONES, Tone::Plain),
            false => Tone::Plain,
        };
        line.push(tone, part);
    }
}

fn line(dice: &mut Dice, width: usize) -> Line {
    let mut line = Line::new(dice.of(&TONES, Tone::Plain), "");
    for _ in 0..dice.upto(9) {
        grow(dice, &mut line, width);
    }
    line.filled(dice.of(&FILLS, Fill::None))
}

/// A session as the composer gives it: rows that are open, and rows fixed
/// under them.
pub struct Session {
    pub dice: Dice,
    open: Vec<Line>,
    chrome: Vec<Line>,
}

impl Session {
    pub fn new(seed: u64) -> Self {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let chrome = (0..3).map(|_| line(&mut dice, 15)).collect();
        Session {
            dice,
            open: Vec::new(),
            chrome,
        }
    }

    /// One thing that happens to the rows.
    fn change(&mut self, width: usize) {
        let dice = &mut self.dice;
        match dice.upto(12) {
            0..=4 => {
                if let Some(last) = self.open.last_mut() {
                    grow(dice, last, width);
                }
            }
            5..=7 => self.open.push(line(dice, width)),
            8 => self.open.push(Line::new(Tone::Plain, "")),
            9 => {
                let at = dice.upto(self.open.len());
                if let Some(row) = self.open.get_mut(at) {
                    *row = line(dice, width);
                }
            }
            10 => {
                let at = dice.upto(self.chrome.len());
                if let Some(row) = self.chrome.get_mut(at) {
                    grow(dice, row, width);
                }
            }
            _ => match dice.upto(3) {
                0 if self.chrome.len() < 5 => self.chrome.push(line(dice, width)),
                1 => self.chrome.truncate(1),
                _ => {
                    let len = self.open.len().saturating_add(1);
                    self.open.truncate(dice.upto(len));
                }
            },
        }
    }

    /// What happens between two frames, and the frame of it, whose live
    /// rows are at most `room`.
    pub fn next(&mut self, width: usize, room: usize) -> Frame {
        for _ in 0..self.dice.upto(4) {
            self.change(width);
        }
        let dice = &mut self.dice;
        for row in self.open.iter_mut().chain(&mut self.chrome) {
            if wide(&row.text) > width {
                *row = line(dice, width);
            }
        }
        let gone = match dice.upto(12) {
            0 => dice.upto(self.open.len().min(6)),
            _ => 0,
        };
        let commit = self.open.drain(..gone).collect();
        // As the composer cuts them: the last rows, under one that says so.
        let rows = room.saturating_sub(self.chrome.len()).max(1);
        let hidden = self.open.len().saturating_sub(rows);
        let mut live: Vec<Line> = self.open.iter().skip(hidden).cloned().collect();
        if let Some(first) = live.first_mut().filter(|_| hidden > 0) {
            *first = Line::new(Tone::Dim, format!("… {hidden} rows above"));
        }
        live.extend(self.chrome.iter().cloned());
        let last = live.len().saturating_sub(1);
        Frame {
            commit,
            live,
            fixed: self.chrome.len(),
            cursor: (!dice.one_in(4)).then_some((last, 2)),
        }
    }
}
