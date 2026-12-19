//! Which rows of the live region changed between two frames.
use crate::line::Line;

/// One change to the painted live region.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Patch {
    /// Row `row` now reads `line`.
    Set { row: usize, line: Line },
    /// The region is now `rows` long; what was below is cleared.
    Truncate { rows: usize },
}

/// The rows that differ. Applying the patches to `before` gives `after`.
pub fn diff(before: &[Line], after: &[Line]) -> Vec<Patch> {
    let mut patches = Vec::new();
    for (row, line) in after.iter().enumerate() {
        if before.get(row) != Some(line) {
            patches.push(Patch::Set {
                row,
                line: line.clone(),
            });
        }
    }
    if after.len() < before.len() {
        patches.push(Patch::Truncate { rows: after.len() });
    }
    patches
}

/// Apply patches to a painted region: what a terminal does with them.
pub fn apply(painted: &mut Vec<Line>, patches: &[Patch]) {
    for patch in patches {
        match patch {
            Patch::Set { row, line } => match painted.get_mut(*row) {
                Some(slot) => *slot = line.clone(),
                None => painted.push(line.clone()),
            },
            Patch::Truncate { rows } => painted.truncate(*rows),
        }
    }
}

#[cfg(any(test, kani))]
mod bounded;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Tone;

    fn region(rows: &[&str]) -> Vec<Line> {
        rows.iter()
            .map(|row| Line::new(Tone::Plain, *row))
            .collect()
    }

    #[test]
    fn patches_rebuild_the_next_frame_from_the_last() {
        let frames = [
            region(&[]),
            region(&["a"]),
            region(&["a", "b", "c"]),
            region(&["a", "B", "c"]),
            region(&["x"]),
            region(&[]),
        ];
        for pair in frames.windows(2) {
            let mut painted = pair[0].clone();
            apply(&mut painted, &diff(&pair[0], &pair[1]));
            assert_eq!(painted, pair[1]);
        }
    }

    #[test]
    fn an_unchanged_region_costs_nothing_and_a_streaming_tail_costs_one_row() {
        let before = region(&["head", "body", "tail"]);
        assert!(diff(&before, &before).is_empty());
        let after = region(&["head", "body", "tail grows"]);
        assert_eq!(diff(&before, &after).len(), 1);
    }
}
