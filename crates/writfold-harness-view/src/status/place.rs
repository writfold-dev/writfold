//! The status box's first line (#949): the folder, the branch, how many
//! paths differ from `HEAD` and how far the branch is from its upstream.
use super::{Fields, cells_of, cut};
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
};
use writfold_harness::event::Tree;

/// The fewest characters a branch is cut to before the count goes.
const BRANCH: usize = 12;
const HOME: &str = "your home folder, not a project";
const NONE: &str = "not a repository";

/// How much of the line is kept, from everything to the least.
#[derive(Clone, Copy)]
struct Keep {
    session: bool,
    upstream: bool,
    /// The whole folder, or its last name.
    path: bool,
    /// How many characters of the branch, `None` for all of it.
    branch: Option<usize>,
    changes: bool,
}

/// What stands in place of the branch when the session is somewhere it
/// should not be.
fn warning(fields: &Fields) -> Option<&'static str> {
    if fields.home {
        Some(HOME)
    } else {
        (fields.branch.is_none() && fields.folder.is_some()).then_some(NONE)
    }
}

/// The changes, then the upstream's two counts: what is known and kept.
fn counts(tree: Tree, keep: Keep) -> Vec<String> {
    match tree {
        Tree::Unknown => Vec::new(),
        Tree::Uncounted => (keep.changes.then(|| "changes not counted".to_owned()))
            .into_iter()
            .collect(),
        Tree::Counted {
            changed,
            ahead,
            behind,
        } => {
            let changes = match changed {
                0 => "clean".to_owned(),
                more => format!("{more} changed"),
            };
            let away = |words: &str, count: u64| {
                (count > 0 && keep.upstream).then(|| format!("{words} {count}"))
            };
            [
                keep.changes.then_some(changes),
                away("ahead", ahead),
                away("behind", behind),
            ]
            .into_iter()
            .flatten()
            .collect()
        }
    }
}

fn left(fields: &Fields, keep: Keep) -> Line {
    let mut line = Line::new(Tone::Faint, "╭─");
    let mut first = true;
    let mut part = |tone: Tone, text: &str| {
        line.push(Tone::Faint, if first { " " } else { " · " });
        line.push(tone, text);
        first = false;
    };
    if let Some(folder) = &fields.folder {
        let name = match folder.rsplit_once('/') {
            Some((_, last)) if !keep.path && !last.is_empty() => last,
            _ => folder,
        };
        part(Tone::Plain, name);
    }
    if let Some(words) = warning(fields) {
        part(Tone::Warn, words);
        return line;
    }
    if let Some(branch) = (fields.branch.as_ref()).filter(|_| keep.branch != Some(0)) {
        part(Tone::Dim, &cut(branch, keep.branch));
    }
    for words in counts(fields.tree, keep) {
        part(Tone::Dim, &words);
    }
    // Never dropped: it says where commands may write.
    match fields.folders {
        0 => {}
        1 => part(Tone::Dim, "+1 folder"),
        more => part(Tone::Dim, &format!("+{more} folders")),
    }
    line
}

/// The keeps tried in order: each drops more than the one before.
fn keeps(fields: &Fields) -> Vec<Keep> {
    let mut keep = Keep {
        session: true,
        upstream: true,
        path: true,
        branch: None,
        changes: true,
    };
    let mut out = vec![keep];
    keep.session = false;
    out.push(keep);
    keep.upstream = false;
    out.push(keep);
    keep.path = false;
    out.push(keep);
    let long = (fields.branch.as_ref()).map_or(0, |branch| branch.chars().count());
    for chars in (BRANCH..long).rev() {
        keep.branch = Some(chars);
        out.push(keep);
    }
    keep.changes = false;
    out.push(keep);
    keep.branch = Some(0);
    out.push(keep);
    out
}

/// The line for `room`: never wider than it, and what warns is never
/// dropped. Below the last keep the folder gives way to the warning.
pub fn place(fields: &Fields, room: Room) -> Line {
    let id = fields.session.as_deref();
    for keep in keeps(fields) {
        let mut line = left(fields, keep);
        let used = cells_of(&line.text, room);
        let tail = id.filter(|_| keep.session);
        let needs = tail.map_or(0, |id| cells_of(id, room).saturating_add(2));
        if used.saturating_add(needs) <= room.width {
            if let Some(id) = tail {
                let gap = (room.width)
                    .saturating_sub(used)
                    .saturating_sub(cells_of(id, room));
                line.push(Tone::Plain, &" ".repeat(gap));
                line.push(Tone::Faint, id);
            }
            return line;
        }
    }
    let least = keeps(fields).pop();
    let line = least.map_or_else(|| Line::new(Tone::Faint, "╭─"), |keep| left(fields, keep));
    match warning(fields) {
        Some(words) => {
            let lone = Line::parts(&[(Tone::Faint, "╭─ "), (Tone::Warn, words)]);
            layout::fit_line(lone, room)
        }
        None => layout::fit_line(line, room),
    }
}
