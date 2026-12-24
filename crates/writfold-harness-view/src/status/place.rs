//! The place (#949, #1380): the folder, the branch, how many paths differ
//! from `HEAD`, the work folders and how far the branch is from its upstream.
use super::{
    cells::{self, Columns, Form},
    row::{Row, cells as wide, cut},
};
use crate::{layout::Measure, layout::Room, line::Tone};
use writfold_harness::event::Tree;

const HOME: &str = "your home folder, not a project";
const NONE: &str = "not a repository";

/// Where the session works.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Place {
    /// The session's folder, the home folder written `~`.
    pub folder: Option<String>,
    /// The session works in the home folder itself.
    pub home: bool,
    /// None with a folder: it is not in a repository.
    pub branch: Option<String>,
    pub tree: Tree,
    /// The work folders besides the work tree.
    pub folders: usize,
}

impl Place {
    /// What stands in place of the branch when the session is somewhere it
    /// should not be.
    fn warning(&self) -> Option<&'static str> {
        if self.home {
            Some(HOME)
        } else {
            (self.branch.is_none() && self.folder.is_some()).then_some(NONE)
        }
    }

    fn count(&self) -> String {
        match self.tree {
            Tree::Unknown => String::new(),
            Tree::Uncounted => "changes not counted".to_owned(),
            Tree::Counted { changed: 0, .. } => "clean".to_owned(),
            Tree::Counted { changed, .. } => format!("{changed} changed"),
        }
    }

    /// `ahead N  behind N`, or nothing: both or neither.
    fn away(&self) -> String {
        let Tree::Counted { ahead, behind, .. } = self.tree else {
            return String::new();
        };
        let part = |word: &str, count: u64| (count > 0).then(|| format!("{word} {count}"));
        let parts = [part("ahead", ahead), part("behind", behind)];
        parts.into_iter().flatten().collect::<Vec<_>>().join("  ")
    }

    fn more(&self) -> String {
        match self.folders {
            0 => String::new(),
            1 => "+1 folder".to_owned(),
            more => format!("+{more} folders"),
        }
    }
}

/// The folder as it shows in `room`: the whole path, else `…/` and as many
/// last names as fit, else its last name, else that cut.
fn shortened(folder: &str, room: usize, measure: Measure) -> String {
    let names: Vec<usize> = (folder.match_indices('/'))
        .map(|(at, _)| at.saturating_add(1))
        .filter(|at| *at < folder.len())
        .collect();
    let tails = names.iter().filter_map(|at| folder.get(*at..));
    let mut forms = vec![folder.to_owned()];
    forms.extend(tails.clone().map(|tail| format!("…/{tail}")));
    forms.push(tails.last().unwrap_or(folder).to_owned());
    let widths: Vec<usize> = forms.iter().map(|form| wide(form, measure)).collect();
    match cells::first_fit(&widths, room).and_then(|at| forms.get(at)) {
        Some(form) => form.clone(),
        None => cut(forms.last().map_or(folder, String::as_str), room, measure),
    }
}

/// The folder in two tones: its last name stands out.
fn folder(row: &mut Row, shown: &str) {
    let at = match shown.trim_end_matches('/').rfind('/') {
        Some(at) => at.saturating_add(1),
        None => 0,
    };
    let (path, name) = shown.split_at_checked(at).unwrap_or(("", shown));
    row.push(Tone::Dim, path);
    row.push(Tone::Strong, name);
}

/// What follows the folder's row or cell: the branch and its counts, or the
/// warning.
fn branch(row: &mut Row, place: &Place, (at, end): (usize, usize), measure: Measure) {
    let room = end.saturating_sub(at);
    row.to(at);
    if let Some(words) = place.warning() {
        row.push(Tone::Warn, &cut(words, room, measure));
        return;
    }
    let (count, more, away) = (place.count(), place.more(), place.away());
    let widths = (wide(&count, measure), wide(&more, measure));
    let name = place.branch.as_deref().unwrap_or("");
    let kept = cells::branch(room, wide(name, measure), widths.0, widths.1);
    let name = cut(name, kept, measure);
    row.push(Tone::Plain, &name);
    let mut used = wide(&name, measure);
    let parts = [(count, true), (more, true), (away, false)];
    for (words, always) in parts {
        let gap = if used == 0 { 0 } else { cells::PART };
        let need = gap.saturating_add(wide(&words, measure));
        if words.is_empty() || (!always && used.saturating_add(need) > room) {
            continue;
        }
        row.to(at.saturating_add(used).saturating_add(gap));
        row.push(Tone::Dim, &words);
        used = used.saturating_add(need);
    }
}

/// The left column of the first two rows. With three columns the folder is
/// the first row's and the branch the second's; with fewer both are the
/// first row's.
pub(super) fn draw(rows: (&mut Row, &mut Row), place: &Place, columns: Columns, room: Room) {
    let measure = room.measure;
    let end = columns.left_end();
    let wide_room = end.saturating_sub(cells::LEFT);
    let one_row = matches!(columns.form, Form::Two | Form::One);
    let (first, second) = rows;
    if !one_row {
        if let Some(path) = &place.folder {
            first.to(cells::LEFT);
            folder(first, &shortened(path, wide_room, measure));
        }
        branch(second, place, (cells::LEFT, end), measure);
        return;
    }
    let mut at = cells::LEFT;
    if let Some(path) = &place.folder {
        let name = wide(place.branch.as_deref().unwrap_or(""), measure);
        let more = wide(&place.more(), measure);
        let rest = match place.warning() {
            Some(words) => wide(words, measure).saturating_add(cells::PART),
            None => {
                let parts = [name, wide(&place.count(), measure), more];
                (parts.iter().filter(|part| **part > 0))
                    .map(|part| part.saturating_add(cells::PART))
                    .fold(0, usize::saturating_add)
            }
        };
        // The whole path only beside the whole of what follows it.
        let whole = wide(path, measure).saturating_add(rest) <= wide_room;
        let shown = if whole {
            path.clone()
        } else {
            let last = path.trim_end_matches('/').rsplit('/').next();
            let last = last.filter(|last| !last.is_empty()).unwrap_or(path);
            let most = match place.warning() {
                Some(_) => wide_room.saturating_sub(rest),
                None => cells::beside_branch(wide_room, name, more),
            };
            cut(last, most, measure)
        };
        first.to(at);
        folder(first, &shown);
        at = at
            .saturating_add(wide(&shown, measure))
            .saturating_add(cells::PART);
    }
    branch(first, place, (at, end), measure);
}
