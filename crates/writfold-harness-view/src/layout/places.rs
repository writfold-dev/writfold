//! The picked paths of a prompt, toned where its rows show them (#1050).
use crate::line::{Line, Tone};

/// Tone `places`, byte ranges of `text`, on the rows laid from it: a picked
/// path, or a character named as text.
/// Each row
/// past its chrome is a run of `text`, found in order; a path that wraps is
/// toned on both rows.
pub fn tone(rows: &mut [Line], text: &str, places: &[(usize, usize)], tone: Tone) {
    let mut from = 0_usize;
    for row in rows {
        let shown = row.text.get(row.chrome..).unwrap_or_default();
        let Some(at) = text.get(from..).and_then(|rest| rest.find(shown)) else {
            continue;
        };
        let start = from.saturating_add(at);
        from = start.saturating_add(shown.len());
        let within: Vec<(usize, usize)> = (places.iter())
            .filter(|(a, b)| *a < from && *b > start)
            .map(|&(a, b)| {
                let inside = |byte: usize| byte.clamp(start, from).saturating_sub(start);
                (inside(a), inside(b))
            })
            .collect();
        paint(row, &within, tone);
    }
}

/// Tone prompt tokens by kind (#1917): acting `/command` and `/skill` ranges
/// in [`Tone::Accent`], and picked `@path` ranges in [`Tone::Host`].
pub fn tone_tokens(rows: &mut [Line], text: &str, places: &[(usize, usize)]) {
    let mut acts = Vec::new();
    let mut paths = Vec::new();
    for &(a, b) in places {
        if text.get(a..b).is_some_and(|tok| tok.starts_with('/')) {
            acts.push((a, b));
        } else {
            paths.push((a, b));
        }
    }
    if !paths.is_empty() {
        tone(rows, text, &paths, Tone::Host);
    }
    if !acts.is_empty() {
        tone(rows, text, &acts, Tone::Accent);
    }
}

/// Paint `ranges`, bytes of the row past its chrome, in `tone`.
fn paint(row: &mut Line, ranges: &[(usize, usize)], tone: Tone) {
    for &(a, b) in ranges {
        let (a, b) = (a.saturating_add(row.chrome), b.saturating_add(row.chrome));
        if a >= b || row.text.get(a..b).is_none() {
            continue;
        }
        // The tone that stood where the path ends goes on after it.
        let after = (row.marks.iter())
            .rev()
            .find(|(at, _)| *at <= b)
            .map_or(row.tone, |(_, tone)| *tone);
        row.marks.retain(|(at, _)| *at < a || *at > b);
        let next = row.marks.iter().position(|(at, _)| *at > b);
        let next = next.unwrap_or(row.marks.len());
        row.marks.insert(next, (a, tone));
        if b < row.text.len() {
            row.marks.insert(next.saturating_add(1), (b, after));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The row with what is in the host tone in brackets.
    fn toned(row: &Line) -> String {
        let mut out = String::new();
        let (mut tone, mut host) = (row.tone, false);
        for (at, letter) in row.text.char_indices() {
            if let Some((_, next)) = row.marks.iter().find(|(from, _)| *from == at) {
                tone = *next;
            }
            if (tone == Tone::Host) != host {
                host = !host;
                out.push(if host { '[' } else { ']' });
            }
            out.push(letter);
        }
        if host {
            out.push(']');
        }
        out
    }

    #[test]
    fn a_picked_path_is_toned_and_a_pasted_twin_is_not() {
        let text = "@a.rs and @a.rs then @src/long/name.rs";
        let mut rows: Vec<Line> = [
            ("❯ ", "@a.rs and @a.rs"),
            ("  ", "then @src/long/"),
            ("  ", "name.rs"),
        ]
        .iter()
        .map(|(gutter, rest)| {
            let mut line = Line::new(Tone::Dim, *gutter);
            line.chrome = gutter.len();
            line.push(Tone::Strong, rest);
            line
        })
        .collect();
        // The first `@a.rs` was picked, the second pasted.
        tone(&mut rows, text, &[(0, 5), (21, 38)], Tone::Host);
        let shown: Vec<String> = rows.iter().map(toned).collect();
        assert_eq!(
            shown,
            ["❯ [@a.rs] and @a.rs", "  then [@src/long/]", "  [name.rs]"]
        );
    }
}
