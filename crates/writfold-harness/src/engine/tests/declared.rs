//! The tools' stand-in for this crate's tests: what a call does, read from
//! its kind and arguments as the host's tools declare it.
use crate::tool::{Call, Kind};
use crate::wants::{Act, At, Want, Wants};

fn flag(args: &str, key: &str) -> bool {
    args.contains(&format!("\"{key}\":true"))
}

fn listed(args: &str, key: &str) -> bool {
    args.contains(&format!("\"{key}\":["))
}

fn words(line: &str) -> Vec<String> {
    crate::argv::words(line).unwrap_or_else(|| vec![line.to_owned()])
}

/// The folders a command asks for: as the host resolved them, or one that
/// was not resolved.
fn folders(call: &Call) -> Vec<Want> {
    let folder = |write: bool, signin: bool| {
        let act = if write { Act::Write } else { Act::Read };
        let at = if signin { At::Guarded } else { At::Beyond };
        Want::new(act, at, Vec::new())
    };
    if !call.shows.is_empty() {
        let each = call.shows.iter();
        return each
            .map(|shown| folder(shown.write, shown.signin))
            .collect();
    }
    let asked = [("read", false), ("write", true)].into_iter();
    asked
        .filter(|(key, _)| listed(&call.args, key))
        .map(|(_, write)| folder(write, false))
        .collect()
}

fn shell(call: &Call) -> Wants {
    let name = words(&call.subject);
    let free = Want::new(Act::Run, At::Guarded, name.clone());
    let mut must = vec![Want::new(Act::Run, At::Tree, name.clone())];
    if crate::standings::posts(&call.subject) {
        must.push(Want::tree(Act::Publish));
    }
    let outside = flag(&call.args, "outside");
    if outside {
        must.push(free.clone());
    }
    if flag(&call.args, "network") {
        must.push(Want::new(Act::Reach, At::Beyond, name));
    }
    must.extend(folders(call));
    if call.args.contains("\"write\"") && !call.args.contains("\"write\":false") {
        must.push(Want::tree(Act::Write));
    }
    let would = (!outside).then_some(free);
    Wants {
        must,
        would: would.into_iter().collect(),
    }
}

pub(crate) fn of(call: &Call) -> Wants {
    match call.kind {
        Kind::Shell => shell(call),
        Kind::Write => Wants::one(Act::Write),
        Kind::Worktree => worktree(call),
        Kind::Kb if call.net => Wants::must(vec![
            Want::tree(Act::Gate),
            Want::new(Act::Reach, At::Beyond, Vec::new()),
        ]),
        Kind::Deliver => Wants::one(Act::Deliver),
        Kind::Publish => Wants::one(Act::Publish),
        Kind::Push => {
            let name = call
                .commit
                .as_ref()
                .and_then(|plan| plan.push.as_ref())
                .map(|push| vec![push.remote.clone(), push.branch.clone()])
                .unwrap_or_else(|| vec![call.subject.clone()]);
            Wants::must(vec![Want::new(Act::Push, At::Beyond, name)])
        }
        Kind::Commit | Kind::Forward => {
            let branch = call.commit.as_ref().and_then(|plan| plan.branch.clone());
            let name = branch.into_iter().collect();
            Wants::must(vec![Want::new(Act::Commit, At::Tree, name)])
        }
        Kind::Web => {
            let origin = crate::web::origin_of(&call.subject);
            let name = origin.into_iter().collect();
            Wants::must(vec![Want::new(Act::Fetch, At::Beyond, name)])
        }
        Kind::Read => Wants::one(Act::Read),
        Kind::Kb => Wants::one(match call.subject.split_whitespace().next() {
            Some("gate") => Act::Gate,
            Some("plan" | "checkpoint") => Act::Plan,
            _ => Act::Kb,
        }),
        Kind::Skill => Wants::one(Act::Skill),
        Kind::Spawn => Wants::one(Act::Spawn),
        Kind::Mail => Wants::one(Act::Mail),
        Kind::Ask => Wants::one(Act::Ask),
        Kind::Report => Wants::one(Act::Report),
    }
}

fn worktree(call: &Call) -> Wants {
    let made = (call.commit.as_deref()).and_then(|plan| plan.made.as_ref());
    let folder = made.map_or_else(Vec::new, |made| {
        made.path.split('/').map(str::to_owned).collect()
    });
    Wants::must(vec![Want::new(Act::Write, At::Beyond, folder)])
}
