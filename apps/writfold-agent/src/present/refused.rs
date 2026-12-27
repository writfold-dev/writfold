//! What is said of a paste that did not go in (#1461, #1462): under the
//! prompt, where the lists stand, wrapped and never cut.
use writfold_harness_view::cells::{Room, cells as text_cells};
use writfold_harness_view::line::{Line, Tone};

pub(super) const NOT_TEXT: &str = "not pasted: it is not text";

/// The size as a person says it: `300 KB`, `1.2 MB`.
fn size(bytes: usize) -> String {
    match bytes.div_ceil(1024) {
        kib @ ..1000 => format!("{kib} KB"),
        kib => {
            let tenths = kib.saturating_mul(10).div_ceil(1024);
            format!("{}.{} MB", tenths / 10, tenths % 10)
        }
    }
}

pub(super) fn too_large(bytes: usize) -> String {
    format!(
        "not pasted: {} · a prompt holds {} · put it in a file and name it with @",
        size(bytes),
        size(crate::editor::MOST),
    )
}

/// A draft of `bytes`, brought back, is more than a prompt holds.
pub(super) fn over(bytes: usize) -> String {
    format!(
        "not sent: the prompt is {} · a prompt holds {} · remove some of it",
        size(bytes),
        size(crate::editor::MOST),
    )
}

/// `words` on as many rows as they take: a row breaks between words.
pub(super) fn rows(words: &str, room: Room) -> Vec<Line> {
    let mut rows = vec![String::from("  ✗")];
    for word in words.split(' ') {
        match rows.last_mut() {
            Some(row)
                if text_cells(row, room.measure) + 1 + text_cells(word, room.measure)
                    <= room.width =>
            {
                row.push(' ');
                row.push_str(word);
            }
            _ => rows.push(format!("    {word}")),
        }
    }
    rows.into_iter()
        .map(|row| Line::new(Tone::Warn, row))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(width: usize) -> Vec<String> {
        let room = Room {
            draw: writfold_harness_view::cells::Draw::Full,
            width,
            measure: crate::theme::cells,
        };
        rows(&too_large(1_200_000), room)
            .into_iter()
            .map(|line| line.text)
            .collect()
    }

    #[test]
    fn the_refusal_says_what_why_and_the_way_on_and_is_never_cut() {
        assert_eq!(
            at(119),
            [
                "  ✗ not pasted: 1.2 MB · a prompt holds 256 KB · put it in a file and name it with @"
            ]
        );
        assert_eq!(
            at(60),
            [
                "  ✗ not pasted: 1.2 MB · a prompt holds 256 KB · put it in a",
                "    file and name it with @",
            ]
        );
        for width in 12..=200 {
            let said = at(width).join(" ");
            assert!(
                said.split_whitespace()
                    .eq(format!("✗ {}", too_large(1_200_000)).split_whitespace())
            );
        }
    }
}
