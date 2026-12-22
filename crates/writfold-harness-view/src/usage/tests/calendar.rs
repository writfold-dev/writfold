//! The calendar's and the table's laws (#884). Each names the deliberate
//! break that must fail it.
use super::{Dice, past, room, wide};
use crate::{
    line::Tone,
    usage::{Cells, Past, Record, days, models},
};

const DRAWINGS: [Cells; 3] = [Cells::Tones, Cells::Bars, Cells::Digits];

/// Break: round down, which draws a used day as a dot.
#[test]
fn the_level_is_honest_at_its_ends() {
    let mut dice = Dice(0x71);
    for _ in 0..2_000 {
        let busiest = 1 + dice.count().unwrap_or(7);
        let (less, more) = (dice.roll(busiest + 1), dice.roll(busiest + 1));
        let (less, more) = (less.min(more), less.max(more));
        assert_eq!(days::level(0, busiest), 0);
        assert_eq!(days::level(busiest, busiest), 4);
        assert_eq!(
            days::level(more, busiest) == 0,
            more == 0,
            "{more}/{busiest}"
        );
        assert!(days::level(less, busiest) <= days::level(more, busiest));
        assert!(days::level(more, busiest) <= 4);
    }
}

/// Without the tone, two levels a reader must tell apart are two glyphs.
/// Break: one square for every level.
#[test]
fn the_level_is_in_the_shape() {
    for how in DRAWINGS {
        let glyph = |level| days::cell(level, how).0;
        for low in 0..=4_usize {
            for high in low + 1..=4 {
                let apart = how != Cells::Tones || low == 0 || (low <= 2 && high >= 3);
                if apart {
                    assert_ne!(glyph(low), glyph(high), "{how:?} {low} {high}");
                }
            }
        }
    }
    for level in 0..=4 {
        let tone = days::cell(level, Cells::Bars).1;
        assert!(
            matches!(tone, Tone::Amber | Tone::Faint),
            "no heat in 16 colours"
        );
    }
}

/// The legend says of level `k` "to `bound(k)`": a day is at most level `k`
/// exactly when it holds no more. Break: round the bound up.
#[test]
fn the_legends_bounds_are_the_ones_the_cells_were_drawn_with() {
    let mut dice = Dice(0x99);
    for _ in 0..2_000 {
        let busiest = 1 + dice.count().unwrap_or(9);
        let level = 1 + usize::try_from(dice.roll(4)).unwrap_or(0);
        let bound = days::bound(level, busiest);
        for tokens in [bound, bound + 1, dice.roll(busiest + 1)] {
            let drawn = days::level(tokens.min(busiest), busiest);
            assert_eq!(
                drawn <= level,
                tokens.min(busiest) <= bound,
                "{tokens}/{busiest}"
            );
        }
        assert_eq!(days::bound(4, busiest), busiest);
    }
}

/// Break: round every share on its own.
#[test]
fn the_shares_are_of_one_total_and_sum_to_it() {
    let mut dice = Dice(0x4242);
    for _ in 0..2_000 {
        let tokens: Vec<u64> = (0..dice.roll(9))
            .map(|_| dice.count().unwrap_or(0))
            .collect();
        let shares = models::shares(&tokens);
        let total: u64 = tokens.iter().sum();
        assert_eq!(shares.iter().sum::<u64>(), if total == 0 { 0 } else { 100 });
        for (count, share) in tokens.iter().zip(&shares) {
            let exact = u128::from(*count) * 100 / u128::from(total.max(1));
            assert!(
                u128::from(*share) - exact <= 1,
                "{count} of {total}: {share}"
            );
        }
    }
    // Each meter: nothing lit only at none, all lit only at all of it.
    for _ in 0..200 {
        let mut held: Past = past(&mut dice);
        held.first = Some(held.today);
        let total: u64 = held.models.iter().map(crate::usage::ByModel::tokens).sum();
        let many = models::largest(&held);
        let rows = models::rows(&Record::Read(held.clone()), room(100, wide));
        let meters = (rows.iter()).filter(|row| row.text.contains(['▰', '▱']));
        for (row, model) in meters.zip(many) {
            let lit = row.text.matches('▰').count();
            assert_eq!(lit == 0, model.tokens() == 0, "{:?}", row.text);
            assert_eq!(
                lit == 16,
                total > 0 && model.tokens() == total,
                "{:?}",
                row.text
            );
        }
    }
}

fn row_of(rows: &[crate::line::Line], name: &str) -> String {
    let found = rows.iter().find(|row| row.text.starts_with(name));
    found.map(|row| row.text.clone()).unwrap_or_default()
}

/// Before the record, a recorded day with no use, and the future are told
/// apart: blank, a dot, blank. Break: a dot for every day of the grid.
#[test]
fn the_three_kinds_of_empty_are_told_apart() {
    // Thursday 17 December 2026 is day 20,804; the record began the day
    // before, and nothing was used on either.
    let today = 20_804;
    let held = Past {
        today,
        first: Some(today - 1),
        ..Past::default()
    };
    let rows = days::calendar(&held, today - 1, Cells::Tones, room(80, wide));
    let cell = |name: &str| row_of(&rows, name).chars().skip(6).collect::<String>();
    assert_eq!(cell("Mon"), "", "before the record");
    assert_eq!(cell("Fri"), "", "to come");
    assert_eq!(cell("Wed"), "·", "recorded, with no use");
    assert_eq!(super::super::date::civil(today), (2026, 12, 17));
    assert_eq!(super::super::date::monday(today), today - 3);
}
