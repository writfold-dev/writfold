//! This sitting's mode (#1297): the command line's word, the files' and the
//! ceiling they make.
use super::Where;
use std::{io, path::PathBuf};
use writfold_core::native::mode;
use writfold_harness::standings::{ModeSet, Standings};

/// What the harness files say of this folder's mode.
fn mode_files(at: &Where) -> io::Result<crate::standings::ModeFiles> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let files = [
        at.cwd.join(".writfold/harness.toml"),
        at.kb.join(".writfold/harness.toml"),
    ];
    crate::standings::modes(&files, home.as_deref(), &at.cwd).map_err(io::Error::other)
}

/// This sitting's word on the mode (#1297).
fn sitting(at: &Where, present: bool, resumed: bool) -> io::Result<ModeSet> {
    let files = mode_files(at)?;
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
    let mut standings = super::standings(at)?;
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
