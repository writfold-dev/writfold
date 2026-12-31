//! The file list on the loop's side: its state and how it is drawn (#1043,
//! #1044). A path with no room loses its front, at a `/`, so the file's
//! name is whole; in ASCII what stands for the lost part is `...`, since `…`
//! is written there as `~`.
use super::Word;
use crate::cells::{Room, cells, fit_line};
use crate::{
    line::{Fill, Line, Tone},
    list::{self, List, Row},
    words::{self, Enter, Rows, WordKey, rank},
};

/// At this width and under there is no right cell.
const NARROW: usize = 60;

/// The rows for one word, as the names thread found them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    pub letters: String,
    /// The folder the rows are the contents of; empty for the whole tree.
    pub folder: String,
    /// Paths; a folder's ends with `/`.
    pub paths: Vec<String>,
    /// How many files match; more than the rows kept of a large tree.
    pub all: usize,
    /// The walk has not ended, and there is no row yet.
    pub listing: bool,
}

/// The list: the word, its revision, the last rows for it, the frame focus
/// and the moved focus — decided by [`words::focus`] and [`words::enter`]
/// (#1687).
#[derive(Debug, Default)]
pub struct Files {
    word: Option<Word>,
    rev: u64,
    found: Found,
    list: List,
    /// The row a key moved to for the current word `(at, letters, rev, id)`.
    moved: Option<(usize, String, u64, String)>,
    /// The last frame drawn for a word `(at, letters, rev, shown_id)`.
    painted: Option<(usize, String, u64, Option<String>)>,
}

impl Files {
    /// The word as it now stands. True when rows have to be asked for.
    pub fn now(&mut self, word: Option<Word>) -> bool {
        let letters = |word: &Option<Word>| word.as_ref().map(|word| word.letters.clone());
        let ask = word.is_some() && letters(&word) != letters(&self.word);
        if word != self.word {
            // Another word: its focus starts at the first row.
            self.rev = self.rev.saturating_add(1);
            self.list = List::default();
            self.moved = None;
        }
        if word.as_ref().map(|word| word.at) != self.word.as_ref().map(|word| word.at) {
            self.found = Found::default();
        }
        self.word = word;
        ask
    }

    /// Rows arrived. Those for letters that have changed since are dropped.
    pub fn found(&mut self, found: Found) {
        if (self.word.as_ref()).is_some_and(|word| word.letters == found.letters) {
            self.found = found;
        }
    }

    pub fn open(&self) -> bool {
        self.word.is_some()
    }

    /// The rows are those of the word as it stands.
    pub fn ready(&self) -> bool {
        (self.word.as_ref()).is_some_and(|word| word.letters == self.found.letters)
    }

    /// No row yet, and the walk may still bring one: that is not "no row".
    pub fn looking(&self) -> bool {
        !self.ready() || (self.found.listing && self.found.paths.is_empty())
    }

    /// The row that was in focus is gone, and no key gave it to another.
    pub fn lost(&self) -> bool {
        self.ready() && !self.found.paths.is_empty() && self.focused().is_none()
    }

    /// A frame with the list was drawn. Rows of other letters hold nothing.
    pub fn drawn(&mut self) {
        if let Some(word) = self.word.clone()
            && self.ready()
        {
            let same_word = self.painted.as_ref().is_some_and(|(at, letters, rev, _)| {
                *at == word.at && *letters == word.letters && *rev == self.rev
            });
            if let Some(shown) = self.focused() {
                self.painted = Some((word.at, word.letters, self.rev, Some(shown)));
            } else if !same_word {
                self.painted = Some((word.at, word.letters, self.rev, None));
            }
            let rows = self.rows();
            self.list.drawn(&rows);
        }
    }

    fn rows(&self) -> Vec<Row> {
        (self.found.paths.iter())
            .map(|path| Row {
                id: path.clone(),
                label: path.clone(),
                right: match path.ends_with('/') {
                    true => "folder".to_owned(),
                    false => String::new(),
                },
                ..Row::default()
            })
            .collect()
    }

    /// The path of the row in focus, decided by [`words::focus`].
    pub fn focused(&self) -> Option<String> {
        let word = self.word.as_ref()?;
        let wk = WordKey {
            at: word.at,
            letters: &word.letters,
            rev: self.rev,
        };
        let ids: Vec<&str> = self.found.paths.iter().map(String::as_str).collect();
        let rows = Rows {
            word: WordKey {
                at: word.at,
                letters: &self.found.letters,
                rev: self.rev,
            },
            ids: &ids,
            finished: !self.found.listing,
        };
        let moved = self.moved.as_ref().map(|(at, letters, rev, id)| {
            (
                WordKey {
                    at: *at,
                    letters: letters.as_str(),
                    rev: *rev,
                },
                id.as_str(),
            )
        });
        let last = self.painted.as_ref().and_then(|(at, letters, rev, shown)| {
            let id = shown.as_deref()?;
            Some((
                WordKey {
                    at: *at,
                    letters: letters.as_str(),
                    rev: *rev,
                },
                id,
            ))
        });
        words::focus(wk, moved, last, rows).map(str::to_owned)
    }

    /// What Enter does for the current word, decided by [`words::enter`].
    pub fn decide_enter<'a>(&'a self, named: Option<&str>) -> Option<Enter<'a>> {
        let word = self.word.as_ref()?;
        let wk = WordKey {
            at: word.at,
            letters: &word.letters,
            rev: self.rev,
        };
        let ids: Vec<&str> = self.found.paths.iter().map(String::as_str).collect();
        let rows = Rows {
            word: WordKey {
                at: word.at,
                letters: &self.found.letters,
                rev: self.rev,
            },
            ids: &ids,
            finished: !self.found.listing,
        };
        let moved = self.moved.as_ref().map(|(at, letters, rev, id)| {
            (
                WordKey {
                    at: *at,
                    letters: letters.as_str(),
                    rev: *rev,
                },
                id.as_str(),
            )
        });
        let painted = self.painted.as_ref().map(|(at, letters, rev, shown)| {
            (
                WordKey {
                    at: *at,
                    letters: letters.as_str(),
                    rev: *rev,
                },
                shown.as_deref(),
            )
        });
        let decided = match words::enter(wk, named, moved, painted, rows) {
            Enter::Take(id) => self
                .found
                .paths
                .iter()
                .find(|p| p.as_str() == id)
                .map_or(Enter::Nothing, |p| Enter::Take(p.as_str())),
            Enter::Send => Enter::Send,
            Enter::Wait => Enter::Wait,
            Enter::Nothing => Enter::Nothing,
        };
        Some(decided)
    }

    /// Move the focus.
    pub fn key(&mut self, key: list::Key) {
        let rows = self.rows();
        self.list.key(key, &rows);
        if let (Some(word), Some(id)) = (&self.word, self.list.focused()) {
            self.moved = Some((word.at, word.letters.clone(), self.rev, id.to_owned()));
        }
    }

    pub fn lines(&self, room: Room) -> Vec<Line> {
        let Some(word) = &self.word else {
            return Vec::new();
        };
        let of = match self.found.folder.as_str() {
            "" => "files",
            folder => folder,
        };
        let lost = self.lost();
        let does = if lost {
            "that file is gone · ↑↓ to another"
        } else {
            "enter picks"
        };
        let mut header = format!("  {of} · {does} · esc closes");
        if self.found.listing {
            header.push_str(" · listing…");
        }
        let mut out = vec![fit_line(Line::new(Tone::Dim, header), room)];
        let rows = self.rows();
        let more = self.found.all.saturating_sub(list::SHOWN);
        let at = self.list.at(&rows);
        match at {
            _ if at.is_some() || lost => {
                // Inside a folder the letters after it are what matched.
                let letters = self.found.letters.strip_prefix(&self.found.folder);
                let letters = letters.unwrap_or(&self.found.letters);
                out.extend(draw(&rows, at, letters, more, room));
            }
            _ if self.ready() && !self.found.listing => {
                let none = format!("  no file holds `{}` · enter sends", word.letters);
                out.push(fit_line(Line::new(Tone::Dim, none), room));
            }
            _ => {}
        }
        out
    }
}

/// The rows around the focus, if a row has it, each path marked where it matched, its right
/// cell after it, and how many files are not shown.
fn draw(rows: &[Row], at: Option<usize>, letters: &str, more: usize, room: Room) -> Vec<Line> {
    let right = (rows.iter().map(|row| cells(&row.right, room.measure)).max()).unwrap_or(0);
    let right_shown = right > 0 && room.width > NARROW;
    // The lane, and the gap before a right cell.
    // A right cell is a few cells wide: nothing saturates.
    let taken = if right_shown {
        right.saturating_add(4)
    } else {
        2
    };
    let budget = room.width.saturating_sub(taken);
    // The right cells stand in one column, after the paths of up to half
    // the width; a longer path pushes only its own.
    let column = (rows.iter().map(|row| cells(&row.label, room.measure)))
        .filter(|&wide| wide.saturating_mul(2) <= room.width)
        .max()
        .unwrap_or(0);
    let first = at.map_or(0, |at| at.saturating_add(1).saturating_sub(list::SHOWN));
    let mut out: Vec<Line> = (rows.iter().enumerate().skip(first).take(list::SHOWN))
        .map(|(index, row)| {
            let marks = rank::marks(&row.label, letters);
            let (path, marks) = cut(&row.label, &marks, budget, room);
            let mut line = Line::new(Tone::Accent, if Some(index) == at { "▸ " } else { "  " });
            marked(&mut line, &path, &marks);
            if right_shown && !row.right.is_empty() {
                let wide = cells(&path, room.measure);
                let pad = column.saturating_sub(wide).saturating_add(2);
                line.push(Tone::Plain, &" ".repeat(pad));
                line.push(Tone::Dim, &row.right);
            }
            if Some(index) == at {
                line = line.filled(Fill::Focus);
            }
            fit_line(line, room)
        })
        .collect();
    if more > 0 {
        let dots = if list::ascii(room) { "..." } else { "…" };
        let text = format!("  {dots} {more} more · type to filter");
        out.push(fit_line(Line::new(Tone::Dim, text), room));
    }
    out
}

fn marked(line: &mut Line, path: &str, marks: &[(usize, usize)]) {
    let mut done = 0;
    for &(from, to) in marks {
        line.push(Tone::Plain, path.get(done..from).unwrap_or_default());
        line.push(Tone::Accent, path.get(from..to).unwrap_or_default());
        done = to;
    }
    line.push(Tone::Plain, path.get(done..).unwrap_or_default());
}

/// `path` with its front cut to fit `width`: at a `/`, or inside the name
/// when the name alone is too long. The marks move with what is kept.
fn cut(
    path: &str,
    marks: &[(usize, usize)],
    width: usize,
    room: Room,
) -> (String, Vec<(usize, usize)>) {
    if cells(path, room.measure) <= width {
        return (path.to_owned(), marks.to_vec());
    }
    let dots = if list::ascii(room) { "..." } else { "…" };
    let fits = |from: &usize| {
        let rest = path.get(*from..).unwrap_or_default();
        cells(dots, room.measure).saturating_add(cells(rest, room.measure)) <= width
    };
    let from = (path.match_indices('/').map(|(at, _)| at).find(&fits))
        .or_else(|| path.char_indices().map(|(at, _)| at).find(&fits))
        .unwrap_or(path.len());
    let moved = |byte: usize| byte.saturating_sub(from).saturating_add(dots.len());
    let kept = (marks.iter())
        .filter(|(_, to)| *to > from)
        .map(|&(a, b)| (moved(a.max(from)), moved(b)))
        .collect();
    let rest = path.get(from..).unwrap_or_default();
    (format!("{dots}{rest}"), kept)
}

#[cfg(test)]
mod tests;
