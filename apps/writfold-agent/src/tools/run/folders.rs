//! The folders a call asks for, as the host resolves them (#981): when the
//! call arrives, so the box names canonical paths and a session approval is
//! judged on them, and again before the run, which must find the same ones.
use super::{args, sandbox};
use std::path::{Path, PathBuf};
use writfold_harness::event::Shown;
use writfold_harness::tool::Call;

/// Places under the home folder that may hold a sign-in. The operator's
/// `[run] signin` adds to them; nothing removes one.
const SIGNIN: [&str; 15] = [
    ".aws",
    ".azure",
    ".cargo/credentials.toml",
    ".config/gcloud",
    ".config/gh",
    ".config/writfold",
    ".docker",
    ".git-credentials",
    ".gnupg",
    ".kube",
    ".local/share/keyrings",
    ".netrc",
    ".npmrc",
    ".password-store",
    ".ssh",
];

/// Whether `folder` may hold a sign-in: it is one of `places`, lies under
/// one, or holds one that is there.
fn holds_signin(folder: &Path, places: &[PathBuf]) -> bool {
    places.iter().any(|place| {
        let real = std::fs::canonicalize(place);
        let at = real.as_ref().unwrap_or(place);
        folder.starts_with(place)
            || folder.starts_with(at)
            || (real.is_ok() && at.starts_with(folder))
    })
}

fn places(home: Option<&Path>, roots: &crate::roots::Roots) -> Vec<PathBuf> {
    let fixed = home.into_iter().flat_map(|home| {
        let under = SIGNIN.iter().map(|place| home.join(place));
        under.collect::<Vec<_>>()
    });
    let config = std::env::var_os("XDG_CONFIG_HOME").map(|dir| PathBuf::from(dir).join("writfold"));
    fixed
        .chain(config)
        .chain(roots.signin.iter().cloned())
        .collect()
}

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
    })
}

/// What a call with these arguments asks to have shown. Empty when one
/// folder cannot be resolved, so that nothing is covered or offered.
pub fn shown(args: &str, home: Option<&Path>, roots: &crate::roots::Roots) -> Vec<Shown> {
    let Ok(more) = args::parse(args).and_then(|want| resolved(&want, home)) else {
        return Vec::new();
    };
    let places = places(home, roots);
    // With the operator's file unread, what they added is unknown.
    let unknown = roots.problem.is_some();
    let read = more.read.iter().map(|path| (path, false));
    let write = more.write.iter().map(|path| (path, true));
    let each = read.chain(write).map(|(path, write)| {
        Some(Shown {
            path: path.to_str()?.to_owned(),
            write,
            signin: unknown || holds_signin(path, &places),
        })
    });
    each.collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// Refuse a run whose folders do not resolve to the ones that were judged:
/// a link was swapped in after the box, or after the grant.
pub fn as_judged(call: &Call, more: &sandbox::Folders) -> Result<(), String> {
    if call.shows.is_empty() {
        return Ok(());
    }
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
