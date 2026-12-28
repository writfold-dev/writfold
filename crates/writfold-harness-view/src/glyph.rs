//! The glyphs the view draws and what a terminal without UTF-8 shows for
//! each (#561). Every glyph the view can emit has an entry; a row is laid
//! out by what its glyphs map to (see [`mapped_cells`]), so a fallback of
//! more than one cell never makes a row too wide.

/// What a glyph is written as without UTF-8, or `None` when it is not one
/// of the view's glyphs. One cell for one cell wherever it can be.
///
/// `↑` is written `up/` because the view only draws it before `↓` (`↑↓`
/// reads `up/down`).
pub fn plain_str(letter: char) -> Option<&'static str> {
    Some(match letter {
        '●' => "*",
        '○' => "o",
        '◆' => "+",
        '✗' => "x",
        '✓' => "v",
        '❯' | '»' | '›' | '▎' | '▸' => ">",
        '⎿' | '│' => "|",
        '┆' => ":",
        '╭' | '╰' | '┌' | '├' | '└' | '┼' => "+",
        '─' | '–' | '·' => "-",
        '▰' | '▪' | '■' => "#",
        '▁' => "1",
        '▃' => "2",
        '▅' => "3",
        '▇' => "4",
        '▱' | '▫' => ".",
        'Δ' => "d",
        '█' => "_",
        '…' => "~",
        '✉' => "@",
        '✢' | '✳' | '✶' | '✻' | '✽' => "*",
        '▼' => "v",
        '→' => "->",
        '←' => "<-",
        '↑' => "up/",
        '↓' => "down",
        _ => return None,
    })
}

/// How many cells `letter` takes once mapped, for a glyph with a
/// fallback. A terminal in ASCII mode measures with this.
pub fn mapped_cells(letter: char) -> Option<usize> {
    plain_str(letter).map(str::len)
}

/// Every glyph the view can draw.
pub const GLYPHS: [char; 41] = [
    '●', '○', '◆', '✗', '✓', '❯', '»', '›', '▸', '⎿', '│', '┆', '╭', '╰', '┌', '├', '└', '─', '–',
    '·', '▰', '▱', '█', '…', '✉', '✢', '✳', '✶', '✻', '✽', '▪', '▫', '■', '▁', '▃', '▅', '▇', '┼',
    '▎', '▼', 'Δ',
];

/// `text` with every glyph the view draws written as its fallback.
pub fn plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match plain_str(letter) {
            Some(plain) => out.push_str(plain),
            None => out.push(letter),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_an_ascii_fallback_and_a_width() {
        for letter in GLYPHS.into_iter().chain(['→', '←', '↑', '↓']) {
            let plain = plain_str(letter);
            assert!(
                plain.is_some_and(|p| p.is_ascii() && !p.is_empty()),
                "{letter}"
            );
            assert_eq!(mapped_cells(letter), plain.map(str::len));
        }
    }

    #[test]
    fn the_arrows_read_as_words_in_hints() {
        assert_eq!(plain_text("↑↓ move"), "up/down move");
        assert_eq!(plain_text("a → b"), "a -> b");
        assert_eq!(plain_text("界"), "界");
    }
}
