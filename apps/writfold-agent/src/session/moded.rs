//! This sitting's mode (#1297): the command line's word, the files' and the
//! ceiling they make.
use super::Where;
use std::io;
use writfold_core::native::mode;
use writfold_harness::standings::{ModeSet, Standings};

/// This sitting's word on the mode (#1297).
fn sitting(at: &Where, present: bool, resumed: bool) -> io::Result<ModeSet> {
    let files = at.settings()?.modes;
    Ok(ModeSet {
        flag: at.mode,
        file: files.start,
        ceiling: mode::ceiling(files.folder, files.project, present),
        kept: files.kept,
        resumed,
    })
}

/// Why a session with this flag may not start here, if it may not.
/// The standings of this sitting, the mode's word with them.
pub(super) fn standings(at: &Where, present: bool, resumed: bool) -> io::Result<Standings> {
    let mut standings = at.settings()?.standings.clone();
    standings.modes = sitting(at, present, resumed)?;
    Ok(standings)
}

pub(crate) fn mode_refused(at: &Where, present: bool) -> io::Result<Option<String>> {
    let set = sitting(at, present, false)?;
    if mode::start(set.flag, set.file, set.ceiling).is_some() {
        return Ok(None);
    }
    let asked = set.flag.map_or("that mode", crate::journal::mode_name);
    let most = crate::journal::mode_name(set.ceiling);
    Ok(Some(match present {
        true => format!("{asked} is refused: this folder or project allows at most {most}"),
        false => format!("{asked} is refused: it needs a person at the terminal"),
    }))
}
