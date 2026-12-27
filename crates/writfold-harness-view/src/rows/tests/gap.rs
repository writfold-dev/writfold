//! The blank cells between a row's words and its numbers (#1130).
use super::*;
use crate::cells::cells;

/// A terminal where the cut's mark takes three cells.
fn dots(letter: char) -> usize {
    match letter {
        '…' => 3,
        _ => 1,
    }
}

/// At least two blank cells stand between a row's words and its numbers,
/// however wide the mark of a cut is. Break: count the mark as one cell.
#[test]
fn the_words_never_run_into_the_numbers() {
    let mut cut = 0;
    for (seed, measure) in (0..80).flat_map(|seed| {
        let measures: [fn(char) -> usize; 2] = [one, dots];
        measures.map(|measure| (seed, measure))
    }) {
        let scene = modelled(seed);
        for width in 20..=200 {
            scene.held.take();
            let lines = agent_rows(&scene, room(width, measure), None);
            for line in &lines {
                let cells: usize = cells(&line.text, measure);
                assert!(cells <= width, "{seed} at {width}: {}", line.text);
                let Some((at, words)) = (scene.agents.iter()).find_map(|row| {
                    let head: String = row.status.chars().take(3).collect();
                    let at = line.text.find(&head)?;
                    Some((at, &row.status))
                }) else {
                    continue;
                };
                let rest = &line.text[at..];
                let after = match rest.strip_prefix(words.as_str()) {
                    Some(after) => after,
                    None => {
                        cut += 1;
                        rest.split_once('…').map_or("", |(_, after)| after)
                    }
                };
                assert!(
                    after.is_empty() || after.starts_with("  "),
                    "{seed} at {width}: {}",
                    line.text
                );
            }
        }
    }
    assert!(cut > 1_000, "{cut}");
}
