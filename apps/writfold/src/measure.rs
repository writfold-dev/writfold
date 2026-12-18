//! Display measures for `kb`'s own output: a character's width in cells
//! and the terminal's width, without a terminal library (#487).
use unicode_width::UnicodeWidthStr;

/// The cells `c` takes in a terminal (wide characters take two). Measured
/// as a one-character string, as the earlier viewer's text layout did, so
/// control characters keep the width they had.
pub fn cell(c: char) -> usize {
    let mut bytes = [0; 4];
    UnicodeWidthStr::width(&*c.encode_utf8(&mut bytes))
}

/// The terminal's width in columns, when one is attached: the controlling
/// terminal first, then standard output.
pub fn columns() -> Option<usize> {
    let size = std::fs::File::open("/dev/tty")
        .ok()
        .and_then(|tty| rustix::termios::tcgetwinsize(&tty).ok())
        .or_else(|| rustix::termios::tcgetwinsize(std::io::stdout()).ok())?;
    Some(usize::from(size.ws_col)).filter(|w| *w > 0)
}
