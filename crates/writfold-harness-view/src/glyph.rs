//! The glyphs the view draws and what a terminal without UTF-8 shows for
//! each, one cell for one cell.

/// A glyph a terminal without UTF-8 can show, one cell for one cell.
pub fn plain(letter: char) -> char {
    match letter {
        '●' => '*',
        '○' => 'o',
        '◆' => '+',
        '✗' => 'x',
        '❯' | '»' => '>',
        '⎿' => '|',
        '╭' | '╰' => '+',
        '─' => '-',
        '▰' => '#',
        '▱' => '.',
        '…' => '~',
        '·' => '-',
        other => other,
    }
}

/// `text` with every glyph mapped by [`plain`].
pub fn plain_text(text: &str) -> String {
    text.chars().map(plain).collect()
}
