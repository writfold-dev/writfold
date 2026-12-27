//! The head row of a call or a message, and where its tones change.
use crate::cells::{Look, rows};
use crate::cells::{Room, cells, spans};
use crate::line::{Line, Tone};

/// A head row `● Tool(subject) rest`: the glyph in `glyph`, the tool's
/// name bold, its subject plain, anything after it dim. The subject ends at
/// the last `)` of the whole head, whichever row that stands on. A head that
/// is not of that shape, or whose name does not end on its first row, is
/// plain after its glyph.
pub(crate) fn head(out: &mut Vec<Line>, glyph: (&str, Tone), text: &str, room: Room) {
    let top = out.len();
    let look = Look::new(glyph.0, "  ", glyph.1, Tone::Plain);
    rows(out, look, text, room);
    let Some(open) = text.find('(').filter(|at| *at > 0) else {
        return;
    };
    let close =
        (text.rfind(')').filter(|at| *at > open)).map_or(text.len(), |at| at.saturating_add(1));
    // The rows again, as `rows` wrapped them, for where each one starts.
    let inner = (room.width).saturating_sub(cells(glyph.0, room.measure));
    let wrapped = spans(text, inner, room.measure);
    if wrapped.first().is_none_or(|(_, row)| open >= row.len()) {
        return;
    }
    for (index, ((start, row), line)) in wrapped
        .into_iter()
        .zip(out.iter_mut().skip(top))
        .enumerate()
    {
        let (gutter, tone) = match index {
            0 => glyph,
            _ => ("  ", Tone::Faint),
        };
        let within = |at: usize| at.saturating_sub(start).min(row.len());
        let name = if index == 0 { within(open) } else { 0 };
        let (tool, rest) = row.split_at(name);
        let (subject, after) = rest.split_at(within(close).saturating_sub(name));
        *line = Line::parts(&[
            (tone, gutter),
            (Tone::Strong, tool),
            (Tone::Plain, subject),
            (Tone::Dim, after),
        ])
        .laid(line.chrome, line.joins);
    }
}

/// The row of a choice, `◆ effort high · ID · …`: the value after the first
/// word is bold, what follows it dim.
pub(crate) fn chosen(out: &mut Vec<Line>, text: &str, room: Room) {
    const GLYPH: &str = "◆ ";
    let top = out.len();
    rows(
        out,
        Look::new(GLYPH, "  ", Tone::Host, Tone::Plain),
        text,
        room,
    );
    let value = text.find(' ').map_or(0, |at| at.saturating_add(1));
    let rest = text.find(" ·").unwrap_or(text.len());
    let inner = (room.width).saturating_sub(cells(GLYPH, room.measure));
    let wrapped = spans(text, inner, room.measure);
    for (index, ((start, row), line)) in (wrapped.into_iter())
        .zip(out.iter_mut().skip(top))
        .enumerate()
    {
        let (gutter, tone) = match index {
            0 => (GLYPH, Tone::Host),
            _ => ("  ", Tone::Faint),
        };
        let within = |at: usize| at.saturating_sub(start).min(row.len());
        let (plain, after) = row.split_at(within(value));
        let (bold, dim) = after.split_at(within(rest).saturating_sub(within(value)));
        *line = Line::parts(&[
            (tone, gutter),
            (Tone::Plain, plain),
            (Tone::Strong, bold),
            (Tone::Dim, dim),
        ])
        .laid(line.chrome, line.joins);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::Draw;

    fn one(_: char) -> usize {
        1
    }

    /// The tones of each row of a head, without its glyph.
    fn head_tones(text: &str, width: usize) -> Vec<Vec<(Tone, String)>> {
        let room = Room {
            width,
            measure: one,
            draw: Draw::Full,
        };
        let mut out = Vec::new();
        head(&mut out, ("● ", Tone::Bad), text, room);
        (out.iter())
            .map(|line| {
                (line.runs().skip(1))
                    .map(|(tone, text)| (tone, text.to_owned()))
                    .collect()
            })
            .collect()
    }

    fn dim(rows: &[Vec<(Tone, String)>]) -> Vec<(usize, &str)> {
        (rows.iter().enumerate())
            .flat_map(|(at, row)| row.iter().map(move |run| (at, run)))
            .filter(|(_, (tone, _))| *tone == Tone::Dim)
            .map(|(at, (_, text))| (at, text.as_str()))
            .collect()
    }

    /// A `)` in the first row of a wrapped subject does not end it (#1308).
    #[test]
    fn a_wrapped_subject_is_plain_on_every_row() {
        let text = "Run(test \"$(git branch --show-current)\" = topic && git merge --ff-only \
                    origin/main && make check)";
        let rows = head_tones(text, 60);
        assert!(rows.len() > 1);
        assert_eq!(dim(&rows), []);
        assert!(rows.iter().all(|row| {
            row.iter()
                .all(|(tone, _)| matches!(tone, Tone::Plain | Tone::Strong))
        }));
    }

    #[test]
    fn what_follows_a_wrapped_subject_is_dim_on_its_row() {
        let rows = head_tones("Mail(a → b) · delivered with this request", 20);
        assert!(rows.len() > 1);
        let said: Vec<(usize, &str)> = dim(&rows);
        assert_eq!(said.first(), Some(&(0, " ·")));
        assert!(said.iter().any(|(at, _)| *at > 0), "{said:?}");
        // The subject's own row holds nothing dim before the `)`.
        assert_eq!(rows[0][1], (Tone::Plain, "(a → b)".to_owned()));
    }
}
