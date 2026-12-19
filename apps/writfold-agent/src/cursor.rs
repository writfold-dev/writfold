//! The cursor's two escape sequences, in a file of their own so the
//! terminal's panic-restore check (`examples/panic_restore.rs`) can build the
//! real `terminal.rs` without the rest of the viewport.
pub(crate) const HIDE_CURSOR: &str = "\x1b[?25l";
pub(crate) const SHOW_CURSOR: &str = "\x1b[?25h";
