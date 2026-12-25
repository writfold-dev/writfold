//! The folders a call asks for, as the host resolves them (#981): when the
//! call arrives, so the box names canonical paths and a session approval is
//! judged on them, and again before the run, which must find the same ones.
use super::{args, sandbox};
use crate::roots::signin::{holds_signin, places};
use crate::work::Session;
use std::path::{Path, PathBuf};
use writfold_core::native::approval::workable;
use writfold_harness::event::Shown;
use writfold_harness::tool::Call;

/// The folders `want` names, resolved: those to read, then those to write.
pub fn resolved(want: &args::Asked, home: Option<&Path>) -> Result<sandbox::Folders, String> {
    let resolve = |names: &[String]| {
        names
            .iter()
            .map(|name| sandbox::resolve(name, home).map_err(|why| format!("error: {why}\nnext: name a folder that exists, such as its parent, or create it inside the work tree")))
            .collect::<Result<Vec<_>, _>>()
    };
    Ok(sandbox::Folders {
        read: resolve(&want.read)?,
        write: resolve(&want.folders)?,
        work: Vec::new(),
        keep: Vec::new(),
    })
}

/// What a call with these arguments asks to have shown. Empty when one
/// folder cannot be resolved, so that nothing is covered or offered.
pub fn shown(args: &str, session: Session<'_>) -> Vec<Shown> {
    let Session {
        home, roots, kb, ..
    } = session;
    let Ok(more) = args::parse(args).and_then(|want| resolved(&want, home)) else {
        return Vec::new();
    };
    let places = places(home, &roots.signin);
    // With the operator's file unread, what they added is unknown.
    let unknown = roots.problem.is_some();
    let read = more.read.iter().map(|path| (path, false));
    let write = more.write.iter().map(|path| (path, true));
    let each = read.chain(write).map(|(path, write)| {
        // A folder to write may become a work folder: it is looked through
        // for that.
        let mut place = crate::work::place(path, session);
        let mut repos = 0;
        // A yes on a box takes no folder with a link to Writfold's own: only
        // a folder the operator names does, and it is said then.
        place.reserved |= write && crate::roots::own::written(path, home);
        if write && workable(place) {
            let found = super::repositories(path, kb);
            (place.unlooked, repos) = (found.cut, found.count);
        }
        Some(Shown {
            path: path.to_str()?.to_owned(),
            write,
            signin: unknown || holds_signin(path, &places),
            place,
            repos,
            own: write && crate::roots::own::held_in(path, session.home),
        })
    });
    each.collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// Refuse a run whose folders do not resolve to the ones that were judged:
/// a link was swapped in after the box, or after the grant.
pub fn as_judged(call: &Call, more: &sandbox::Folders) -> Result<(), String> {
    let now = |folders: &[PathBuf], write: bool| {
        let judged = call.shows.iter().filter(|shown| shown.write == write);
        judged
            .map(|shown| Path::new(&shown.path))
            .eq(folders.iter().map(PathBuf::as_path))
    };
    if now(&more.read, false) && now(&more.write, true) {
        return Ok(());
    }
    Err("error: a folder named here does not lead where it did when this call was judged, so it was not run\nnext: ask again".into())
}
