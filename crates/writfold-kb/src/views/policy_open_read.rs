//! Reading each KB-wide place a default can be closed (#394): the
//! delivery guard's `unclassified`, the guard site's `posture`, the run
//! policy's `close_requires`, the required file's `unskippable`, and each
//! mode file's `waivable` and `min_citations`. Each returns whether its
//! file read; a file that does not parse leaves the listing partial
//! (`left_open=unknown`). Tested, not proved.
use super::policy_open::Place;
use std::path::Path;

fn push(out: &mut Vec<Place>, key: &'static str, (name, path): (&str, &str), value: &str) {
    out.push(Place {
        key,
        name: name.to_owned(),
        path: path.to_owned(),
        value: value.to_owned(),
    });
}

/// `unclassified` in `.writfold/deliveries/guard.toml`, listed only when
/// the file exists.
pub fn delivery(root: &Path, out: &mut Vec<Place>) -> bool {
    match crate::deliver::config::guard(root) {
        Err(_) => false,
        Ok(None) => true,
        Ok(Some(g)) => {
            let value = g.unclassified.map_or("absent", |u| u.name());
            push(out, "unclassified", ("delivery guard", &g.path), value);
            true
        }
    }
}

/// `posture` in `.writfold/guards.toml`, KB-wide.
pub fn site(root: &Path, out: &mut Vec<Place>) -> bool {
    let file = crate::guard::posture::FILE;
    match crate::guard::posture::read(root) {
        Err(_) => false,
        Ok(None) => {
            push(out, "posture", ("guard site", file), "absent");
            true
        }
        Ok(Some(site)) => {
            push(out, "posture", ("guard site", file), site.posture.name());
            true
        }
    }
}

/// `close_requires` in `.writfold/runs.toml`, KB-wide.
pub fn runs(root: &Path, out: &mut Vec<Place>) -> bool {
    let file = crate::runs::policy::FILE;
    let value = match crate::runs::policy::read(root) {
        Err(_) => return false,
        Ok(None) => "absent",
        Ok(Some(p)) if p.close_requires.is_empty() => "empty",
        Ok(Some(_)) => "listed",
    };
    push(out, "close_requires", ("run policy", file), value);
    true
}

/// `unskippable` in the required file, listed only when there is one.
pub fn required(root: &Path, cwd: &Path, out: &mut Vec<Place>) -> bool {
    let top = crate::defs::files::enclosing(root, cwd);
    let repo = top.as_deref().map(|t| (t, ""));
    let Ok(required) = crate::plan::required::find(root, repo) else {
        return false;
    };
    if let Some(source) = &required.source {
        let value = match required.unskippable.is_empty() {
            true => "absent",
            false => "listed",
        };
        push(out, "unskippable", ("required steps", source), value);
    }
    true
}

/// `waivable` and `min_citations` of each mode file (a built-in mode has
/// no file to write them in, and is not listed).
pub fn modes(root: &Path, out: &mut Vec<Place>) -> bool {
    let mut whole = true;
    for name in crate::deliver::modes::names(root) {
        let mode = match crate::deliver::config::mode(root, &name) {
            Ok(mode) => mode,
            Err(_) => {
                whole = false;
                continue;
            }
        };
        if mode.source == "built-in" {
            continue;
        }
        let at = (name.as_str(), mode.source.as_str());
        let waivable = mode.waivable.as_ref().map_or("absent", |_| "listed");
        push(out, "waivable", at, waivable);
        let accounted = mode
            .checks
            .iter()
            .any(|c| c == crate::deliver::config::ACCOUNTED);
        let cited = match mode.min_citations == 0 && !accounted {
            true => "absent",
            false => "written",
        };
        push(out, "min_citations", at, cited);
    }
    whole
}
