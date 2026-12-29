//! Checker of finished frames (#1399, RFC `docs/rfcs/2026-12-24-layout-kernel.md`):
//! verifies every row against `width`, `measure`, and optional `Declared`
//! invariants (texts that must stay, tables whose columns must align).
//! Tested-only: every rule has a test that fails if the rule is removed.
use super::{Measure, Room};
use crate::line::Line;

/// One declared table in a frame: `(row_index, column_start_cells)` for each
/// row belonging to the table. Every row must start column `k` at the same
/// cell offset as the first row in the table.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Table {
    pub rows: Vec<(usize, Vec<usize>)>,
}

/// Optional invariants a screen declares about its finished frame.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Declared<'a> {
    /// Texts declared as kept that must appear in at least one row.
    pub keep: &'a [&'a str],
    /// Tables whose columns must start at the same cell on every row.
    pub tables: &'a [Table],
}

/// One violation found in a finished frame.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Finding {
    /// Row `row` measures `cells` wide, past `width`.
    TooWide {
        row: usize,
        cells: usize,
        width: usize,
    },
    /// Row `row` holds character `ch` at cell offset `col` that the terminal
    /// measure does not cover (control, raw tab, direction control, or a
    /// zero-width character that is not a combining mark).
    Uncovered { row: usize, col: usize, ch: char },
    /// Text declared in `Declared::keep` is absent from every row.
    MissingKept { text: String },
    /// In table `table`, row `row` starts column `column` at `actual`
    /// instead of `expected`.
    Misaligned {
        table: usize,
        row: usize,
        column: usize,
        expected: usize,
        actual: usize,
    },
}

/// Whether `c` is a Unicode combining mark (non-spacing / enclosing / combining
/// diacritical blocks) that legitimately occupies zero cells over a base glyph.
fn is_combining(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036f}'
            | '\u{0483}'..='\u{0489}'
            | '\u{0591}'..='\u{05bd}'
            | '\u{05bf}'
            | '\u{05c1}'..='\u{05c2}'
            | '\u{05c4}'..='\u{05c5}'
            | '\u{05c7}'
            | '\u{0610}'..='\u{061a}'
            | '\u{064b}'..='\u{065f}'
            | '\u{0670}'
            | '\u{06d6}'..='\u{06dc}'
            | '\u{06df}'..='\u{06e4}'
            | '\u{06e7}'..='\u{06e8}'
            | '\u{06ea}'..='\u{06ed}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
    )
}

/// Whether `c` is a character the terminal measure does not cover: a control
/// character (including raw tab `\t`), a direction control, or a zero-width
/// character that is not a combining mark.
pub fn uncovered(c: char, measure: Measure) -> bool {
    if c.is_control()
        || matches!(
            c,
            '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
    {
        return true;
    }
    measure(c) == 0 && !is_combining(c)
}

/// Check a finished frame's rows against `width`, `measure`, and `declared`.
pub fn check(
    rows: &[Line],
    width: usize,
    measure: Measure,
    declared: &Declared<'_>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (row_idx, line) in rows.iter().enumerate() {
        let mut used = 0_usize;
        for ch in line.text.chars() {
            if uncovered(ch, measure) {
                findings.push(Finding::Uncovered {
                    row: row_idx,
                    col: used,
                    ch,
                });
            }
            used = used.saturating_add(measure(ch));
        }
        if used > width {
            findings.push(Finding::TooWide {
                row: row_idx,
                cells: used,
                width,
            });
        }
    }
    for &wanted in declared.keep {
        if !rows.iter().any(|line| line.text.contains(wanted)) {
            findings.push(Finding::MissingKept {
                text: wanted.to_owned(),
            });
        }
    }
    for (table_idx, table) in declared.tables.iter().enumerate() {
        let Some((_, first)) = table.rows.first() else {
            continue;
        };
        for (row_idx, starts) in table.rows.iter().skip(1) {
            for (col_idx, (&expected, &actual)) in first.iter().zip(starts.iter()).enumerate() {
                if actual != expected {
                    findings.push(Finding::Misaligned {
                        table: table_idx,
                        row: *row_idx,
                        column: col_idx,
                        expected,
                        actual,
                    });
                }
            }
        }
    }
    findings
}

/// Assert in debug builds that a finished frame has no `check` findings.
pub fn assert_frame(rows: &[Line], room: Room, declared: &Declared<'_>) {
    if cfg!(debug_assertions) {
        let findings = check(rows, room.width, room.measure, declared);
        debug_assert!(
            findings.is_empty(),
            "frame check failed at width {}: {findings:?}",
            room.width
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Tone;

    fn one(_: char) -> usize {
        1
    }

    fn realistic(c: char) -> usize {
        if c.is_control() || matches!(c, '\u{200b}' | '\u{0301}') {
            0
        } else if c == '界' {
            2
        } else {
            1
        }
    }

    #[test]
    fn rule_too_wide_catches_overflow_and_accepts_fit() {
        let rows = [
            Line::new(Tone::Plain, "hello"),
            Line::new(Tone::Plain, "界界"),
        ];
        assert!(check(&rows, 5, realistic, &Declared::default()).is_empty());
        let found = check(&rows, 4, realistic, &Declared::default());
        assert_eq!(
            found,
            vec![Finding::TooWide {
                row: 0,
                cells: 5,
                width: 4,
            }]
        );
    }

    #[test]
    fn rule_uncovered_catches_control_tab_bidi_and_non_combining_zero_width() {
        let rows = [
            Line::new(Tone::Plain, "a\tb"),
            Line::new(Tone::Plain, "a\x1bb"),
            Line::new(Tone::Plain, "a\u{202e}b"),
            Line::new(Tone::Plain, "a\u{200b}b"),
            Line::new(Tone::Plain, "e\u{0301}"),
        ];
        let found = check(&rows, 20, realistic, &Declared::default());
        assert_eq!(
            found,
            vec![
                Finding::Uncovered {
                    row: 0,
                    col: 1,
                    ch: '\t',
                },
                Finding::Uncovered {
                    row: 1,
                    col: 1,
                    ch: '\x1b',
                },
                Finding::Uncovered {
                    row: 2,
                    col: 1,
                    ch: '\u{202e}',
                },
                Finding::Uncovered {
                    row: 3,
                    col: 1,
                    ch: '\u{200b}',
                },
            ]
        );
    }

    #[test]
    fn rule_missing_kept_catches_absent_text() {
        let rows = [Line::new(Tone::Plain, "esc cancel · enter ok")];
        let ok = Declared {
            keep: &["esc"],
            tables: &[],
        };
        assert!(check(&rows, 40, one, &ok).is_empty());
        let missing = Declared {
            keep: &["esc", "open"],
            tables: &[],
        };
        assert_eq!(
            check(&rows, 40, one, &missing),
            vec![Finding::MissingKept {
                text: "open".to_owned(),
            }]
        );
    }

    #[test]
    fn rule_misaligned_catches_shifted_table_column() {
        let rows = [
            Line::new(Tone::Plain, "a   10"),
            Line::new(Tone::Plain, "bb   20"),
        ];
        let aligned = Table {
            rows: vec![(0, vec![0, 4]), (1, vec![0, 4])],
        };
        assert!(
            check(
                &rows,
                20,
                one,
                &Declared {
                    keep: &[],
                    tables: &[aligned],
                }
            )
            .is_empty()
        );
        let shifted = Table {
            rows: vec![(0, vec![0, 4]), (1, vec![0, 5])],
        };
        assert_eq!(
            check(
                &rows,
                20,
                one,
                &Declared {
                    keep: &[],
                    tables: &[shifted],
                }
            ),
            vec![Finding::Misaligned {
                table: 0,
                row: 1,
                column: 1,
                expected: 4,
                actual: 5,
            }]
        );
    }
}
