//! A line on standard error that may be the last one (#1548). `eprintln!`
//! panics where the write fails, on a full device, a pipe nobody reads or a
//! closed terminal, and the program would end with another code than its
//! own: the line is dropped instead.
use std::{fmt::Display, io::Write as _};

pub(crate) fn say(line: impl Display) {
    writeln!(std::io::stderr(), "{line}").unwrap_or_default();
}
