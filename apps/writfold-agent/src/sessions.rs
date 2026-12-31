//! The earlier sessions of a work tree (#849): the journal folder, read when
//! it is asked for. There is no index. One KB keeps the journals of every
//! work tree that uses it in one folder, so a journal's first line says
//! whose it is ([`crate::journal::Stood`]).
use crate::journal::{self, Refused, Stood};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use writfold_core::native::absent::{self, Sat};
use writfold_harness::{event::Event, id::AgentId};
use writfold_harness_view::sessions::Session;

/// The most sessions listed; the rest are counted.
pub const MOST: usize = 50;

/// The top of the work tree `cwd` is in, or `cwd` itself outside one.
pub fn tree_of(cwd: &Path) -> String {
    let tree = crate::start::top_level(cwd).unwrap_or_else(|| cwd.to_path_buf());
    let tree = std::fs::canonicalize(&tree).unwrap_or(tree);
    tree.display().to_string()
}

/// Where the sessions of one work tree are kept.
#[derive(Clone, Debug)]
pub struct Folder {
    git_dir: PathBuf,
    tree: String,
}

/// One journal of this work tree, not read yet.
struct Entry {
    id: String,
    path: PathBuf,
    written: SystemTime,
}

impl Folder {
    /// The folder of the KB at `kb`, for the work tree `cwd` is in.
    pub fn of(kb: &Path, cwd: &Path) -> Result<Self, String> {
        let kb = std::fs::canonicalize(kb).map_err(|e| format!("{}: {e}", kb.display()))?;
        let repo = writfold_kb::workspace::find_repo(&kb).map_err(|e| e.to_string())?;
        let repo = repo.ok_or("the KB is in no Git repository, so no session is kept")?;
        Ok(Folder {
            git_dir: repo.git_dir,
            tree: tree_of(cwd),
        })
    }

    pub fn path(&self, id: &str) -> PathBuf {
        journal::path(&self.git_dir, id)
    }

    /// Every journal of this work tree, the last written first.
    pub fn journals(&self) -> Vec<PathBuf> {
        self.entries().into_iter().map(|entry| entry.path).collect()
    }

    /// Whether `id` is a session of this work tree that may be read; a
    /// session that runs may.
    pub fn check_read(&self, id: &str) -> Result<(), String> {
        let known = writfold_kb::seat::session_id(Some(id)).is_some_and(|clean| clean == id);
        let ours =
            known && stood_first(&self.path(id)).is_some_and(|stood| stood.tree == self.tree);
        match ours {
            true => Ok(()),
            false => Err(format!("no session {id} in this work tree")),
        }
    }

    /// The journals of this work tree, the last written first.
    fn entries(&self) -> Vec<Entry> {
        let Some(folder) = self.path("x").parent().map(Path::to_path_buf) else {
            return Vec::new();
        };
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut found: Vec<Entry> = files
            .filter_map(|file| {
                let name = file.file_name().into_string().ok()?;
                let id = name.strip_prefix("session-")?.strip_suffix(".jsonl")?;
                let path = file.path();
                let tree = stood_first(&path)?.tree;
                (tree == self.tree).then_some(Entry {
                    id: id.to_owned(),
                    written: file.metadata().and_then(|meta| meta.modified()).ok()?,
                    path,
                })
            })
            .collect();
        found.sort_by(|a, b| (b.written, &a.id).cmp(&(a.written, &b.id)));
        found
    }

    /// The newest [`MOST`] sessions but `own`, and how many older ones there
    /// are. A session no prompt was sent in is left out.
    pub fn list(&self, own: &str) -> (Vec<Session>, usize) {
        let mut entries = self.entries();
        entries.retain(|entry| entry.id != own);
        let older = entries.len().saturating_sub(MOST);
        entries.truncate(MOST);
        let dates = dates(
            &entries
                .iter()
                .map(|entry| entry.written)
                .collect::<Vec<_>>(),
        );
        let rows = entries.iter().zip(dates);
        let found = rows.filter_map(|(entry, when)| describe(entry, when));
        (found.collect(), older)
    }

    /// Whether session `id` may be opened here, and the run it is on; or why
    /// not, for the operator.
    pub fn check(&self, id: &str) -> Result<String, String> {
        let known = writfold_kb::seat::session_id(Some(id)).is_some_and(|clean| clean == id);
        let path = self.path(id);
        if !known || !path.is_file() {
            return Err(format!("no session {id} in this work tree"));
        }
        let cannot = |why: &dyn std::fmt::Display| format!("session {id} cannot open: {why}");
        let read = journal::peek(&path).map_err(|why| cannot(&why))?;
        match read.stood() {
            Some(stood) if stood.tree == self.tree => Ok(stood.run.clone()),
            Some(stood) => Err(cannot(&format!("it is of the work tree {}", stood.tree))),
            None => Err(cannot(&"it does not say which work tree it is of")),
        }
    }

    /// The last written session that can be opened, and its run: a person's
    /// for an operator, else a program's (#1072).
    pub fn latest(&self, operator: bool) -> Option<(String, String)> {
        self.entries().into_iter().find_map(|entry| {
            let row = describe(&entry, String::new())?;
            let sat = match row.program {
                true => Sat::Program,
                false => Sat::Person,
            };
            if !absent::picks(operator, sat) {
                return None;
            }
            let run = self.check(&row.id).ok()?;
            Some((row.id, run))
        })
    }
}

/// What the first line of the journal at `path` says.
fn stood_first(path: &Path) -> Option<Stood> {
    let mut line = String::new();
    let file = std::fs::File::open(path).ok()?;
    std::io::BufReader::new(file).read_line(&mut line).ok()?;
    Stood::first(line.trim_end())
}

/// A session's row from its journal; none when no prompt was sent in it.
fn describe(entry: &Entry, when: String) -> Option<Session> {
    let bare = Session {
        id: entry.id.clone(),
        when,
        ..Session::default()
    };
    let read = match journal::peek(&entry.path) {
        Ok(read) => read,
        Err(why) => {
            let off = match why {
                Refused::Unreadable(why) => format!("cannot be read: {why}"),
                Refused::Held | Refused::Damaged(..) | Refused::RequiresContract { .. } => {
                    why.to_string()
                }
            };
            return Some(Session {
                off: Some(off),
                ..bare
            });
        }
    };
    let (mut prompts, mut first, mut ended) = (0_usize, None, None);
    let mut out_of_requests = false;
    let mut goal_open: Option<(u64, u64)> = None;
    for row in &read.rows {
        let event = match row {
            journal::Line::Applied(event) => event,
            journal::Line::OutOfRequests(_) => {
                out_of_requests = true;
                continue;
            }
            journal::Line::Goal(happened) => {
                track_goal(&mut goal_open, happened);
                continue;
            }
            _ => continue,
        };
        match event {
            Event::Prompt { agent, text, .. } if *agent == AgentId::MAIN => {
                prompts = prompts.saturating_add(1);
                first.get_or_insert(text);
                ended = None;
                out_of_requests = false;
            }
            Event::SessionEnd { how: Some(how) } => ended = Some(*how),
            _ => {}
        }
    }
    let first = first?;
    let end = match read.uncertain().len() {
        0 if let Some((left, stops)) = goal_open => {
            goal_held_end(left, stops, out_of_requests, ended)
        }
        0 if out_of_requests => "out of requests".to_owned(),
        0 if ended.is_none() => "interrupted".to_owned(),
        0 => writfold_harness::engine::ended_word(ended).to_owned(),
        1 => "1 uncertain call".to_owned(),
        many => format!("{many} uncertain calls"),
    };
    Some(Session {
        prompts,
        program: crate::absent::sat(&read.rows) == Sat::Program,
        version: (read.builds.last().and_then(Option::as_ref)).map_or_else(
            || journal::stamp::NOT_RECORDED.to_owned(),
            |build| build.version.clone(),
        ),
        first: Some(if crate::recall::secret_like(first) {
            "(hidden: looks like a secret)".to_owned()
        } else {
            first.clone()
        }),
        end,
        ..bare
    })
}

fn track_goal(goal_open: &mut Option<(u64, u64)>, happened: &crate::goal::Happened) {
    match happened {
        crate::goal::Happened::Set { stated, .. } => {
            *goal_open = Some((stated.granted(), stated.stops));
        }
        crate::goal::Happened::More(n) => {
            if let Some((left, _)) = goal_open {
                *left = left.saturating_add(*n);
            }
        }
        crate::goal::Happened::Left(n) => {
            if let Some((left, _)) = goal_open {
                *left = *n;
            }
        }
        crate::goal::Happened::Ended(_) => *goal_open = None,
    }
}

/// Format an open goal's held state in `/resume` using Core's proved
/// `native::goal::reason` (#1604).
fn goal_held_end(
    left: u64,
    stops: u64,
    out_of_requests: bool,
    ended: Option<writfold_harness::turn::Ended>,
) -> String {
    use writfold_core::native::goal::{self, Ended as GoalEnded, Goal};
    use writfold_harness::turn::Ended;
    let last = if out_of_requests {
        GoalEnded::Spent
    } else {
        match ended {
            Some(Ended::Settled) => GoalEnded::Settled,
            Some(Ended::Unsettled) => GoalEnded::Unsettled,
            Some(Ended::Declined) => GoalEnded::Declined,
            Some(Ended::Held) => GoalEnded::Withheld,
            Some(Ended::Interrupted) => GoalEnded::Interrupted,
            None => GoalEnded::None,
        }
    };
    let g = Goal {
        check: None,
        granted: left.max(1),
        left: if out_of_requests { 0 } else { left },
        stops,
        claims: stops,
        asking: false,
    };
    let why = goal::reason(&g, last);
    format!(
        "held · {}",
        writfold_harness::engine::goal_reason_words(why, stops)
    )
}

/// Each time as `21 Dec 14:02` in the operator's time zone, asked of `date`
/// once for all; in UTC, saying so, where that cannot be had.
fn dates(times: &[SystemTime]) -> Vec<String> {
    let seconds: Vec<i64> = (times.iter())
        .map(|time| {
            time.duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        })
        .map(|seconds| i64::try_from(seconds).unwrap_or(i64::MAX))
        .collect();
    let local = local(&seconds).filter(|lines| lines.len() == seconds.len());
    local.unwrap_or_else(|| {
        (seconds.iter())
            .map(|at| format!("{} UTC", writfold_kb::time::stamp(*at)))
            .collect()
    })
}

fn local(seconds: &[i64]) -> Option<Vec<String>> {
    use std::time::Duration;
    use writfold_runtime::process::{self, TailLimits, TailedEnd};
    let asked: String = seconds.iter().map(|at| format!("@{at}\n")).collect();
    let mut cmd = std::process::Command::new("date");
    cmd.args(["-f", "-", "+%d %b %H:%M"]).env("LC_ALL", "C");
    let limits = TailLimits {
        tail: 256 * 1024,
        timeout: Duration::from_secs(5),
        grace: Duration::from_secs(1),
    };
    let ran = process::run_bounded(&mut cmd, asked.as_bytes(), limits, &|| false).ok()?;
    let text = (ran.end == TailedEnd::Exited(0))
        .then(|| String::from_utf8(ran.stdout.bytes).ok())
        .flatten()?;
    Some(text.lines().map(str::to_owned).collect())
}

#[cfg(test)]
mod tests;
