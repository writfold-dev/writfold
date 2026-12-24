//! The census of sites (#716, RFC 2026-12-19-site-census): the marks a
//! session left ([`super::seen`]) imply others, and an implied mark nobody
//! left is a hole. Which marks are holes is the proved
//! [`writfold_core::census::holes`]; this module reads the marks file,
//! numbers the tools and words the reports. File IO and wording, tested.
use crate::workspace::Workspace;
use std::io::Read as _;
use writfold_core::census::{self, Kind, Mark};

/// The sites a mark may name, by the kernel's `SITE_*` number.
const SITES: [&str; 6] = [
    "session-start",
    "pre-compact",
    "post-compact",
    "subagent-start",
    "subagent-stop",
    "stop",
];

/// How long a session's marks are kept in the reports.
const RETAINED: u64 = 14 * 24 * 3600;

/// The most of a marks file that is read.
const CAP: u64 = 4 * 1024 * 1024;

/// One session's marks.
#[derive(Debug, Eq, PartialEq)]
pub struct SessionCensus {
    pub id: String,
    /// The implied marks nobody left, as `site stop` or `pre Bash`.
    pub holes: Vec<String>,
    /// Passed `pre` marks, a stop and no `post` mark at all: every call may
    /// have failed. Not a hole.
    pub doubt: bool,
}

/// The holes and the doubt of a marks file's text.
pub fn read(id: &str, text: &str) -> SessionCensus {
    let mut tools: Vec<String> = Vec::new();
    let mut marks: Vec<Mark> = Vec::new();
    let (mut passed, mut posts, mut stopped, mut failed) = (false, false, false, false);
    let mut unwhole = false;
    for line in text.lines() {
        let mut words = line.split(' ');
        let (head, name) = (words.next(), words.next());
        let (Some(head), Some(name)) = (head, name) else {
            continue;
        };
        // A `pre` is `pre <tool> <decision> [call]`; `post` and `fail` are
        // `<phase> <tool> [call]`. With a call the mark names that call's
        // `pre`; without one the reader counts by tool, as the census RFC says.
        let call = match head {
            "pre" => words.clone().nth(1),
            _ => words.clone().next(),
        };
        let key = match call {
            Some(call) => format!("{name} call {call}"),
            None => name.to_owned(),
        };
        let mut tool = |name: &str| {
            let at = tools.iter().position(|t| t == name).unwrap_or(tools.len());
            if at == tools.len() {
                tools.push(name.to_owned());
            }
            u32::try_from(at).unwrap_or(u32::MAX)
        };
        match head {
            "site" if name == "selftest" => {
                // The result of the start's self-test: the last one counts.
                unwhole = words.next() == Some("unwhole");
            }
            "site" => {
                let Some(at) = SITES.iter().position(|s| *s == name) else {
                    continue;
                };
                stopped |= name == "stop";
                let id = u32::try_from(at).unwrap_or(u32::MAX);
                marks.push(Mark {
                    kind: Kind::Site,
                    id,
                });
            }
            "pre" => {
                passed |= words.next() == Some("pass");
                marks.push(Mark {
                    kind: Kind::Pre,
                    id: tool(&key),
                });
            }
            "post" => {
                posts = true;
                marks.push(Mark {
                    kind: Kind::Post,
                    id: tool(&key),
                });
            }
            // A failed call implies its `pre` as a completed one does; it is
            // no `post`, so it does not end a doubt.
            "fail" => {
                failed = true;
                marks.push(Mark {
                    kind: Kind::Post,
                    id: tool(&key),
                });
            }
            _ => {}
        }
    }
    let mut holes = named_holes(&marks, &tools);
    if unwhole {
        holes.push("site selftest (not whole)".to_owned());
    }
    SessionCensus {
        id: id.to_owned(),
        holes,
        doubt: passed && stopped && !posts && !failed,
    }
}

/// The holes of `marks`, as `site stop` or `pre Bash`.
fn named_holes(marks: &[Mark], tools: &[String]) -> Vec<String> {
    let tool = |id: u32| tools.get(id as usize).map_or("?", String::as_str);
    census::holes(marks)
        .into_iter()
        .map(|m| match m.kind {
            Kind::Site => format!("site {}", SITES.get(m.id as usize).unwrap_or(&"?")),
            Kind::Pre => format!("pre {}", tool(m.id)),
            Kind::Post => format!("post {}", tool(m.id)),
        })
        .collect()
}

/// Every session that left marks on this clone within the retained window,
/// by name; each with its modified time.
pub fn sessions(ws: &Workspace, now: i64) -> Vec<(SessionCensus, i64)> {
    let Some(repo) = ws.repo.as_ref() else {
        return Vec::new();
    };
    let dir = repo.git_dir.join("writfold").join(super::seen::DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_suffix(".seen") else {
            continue;
        };
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        if now.saturating_sub(modified) > i64::try_from(RETAINED).unwrap_or(i64::MAX) {
            continue;
        }
        let mut text = String::new();
        let read_ok = std::fs::File::open(entry.path())
            .and_then(|f| f.take(CAP).read_to_string(&mut text))
            .is_ok();
        if read_ok {
            out.push((read(id, &text), modified));
        }
    }
    out.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    out
}

/// Whether the marks file shows the session-start site ran.
pub fn started(text: &str) -> bool {
    text.lines().any(|l| l == "site session-start")
}

/// Whether the marks file is not whole text: it ends in the middle of a
/// line, or a line is no mark (`site`, `pre`, `post` or `fail` and a name).
pub fn torn(text: &str) -> bool {
    let mark = |l: &str| {
        let mut words = l.split(' ');
        matches!(words.next(), Some("site" | "pre" | "post" | "fail")) && words.next().is_some()
    };
    (!text.is_empty() && !text.ends_with('\n')) || text.lines().any(|l| !l.is_empty() && !mark(l))
}

/// The most of a marks file that is read.
pub const LIMIT: u64 = CAP;

/// A session's holes as one line.
pub fn line(session: &SessionCensus) -> String {
    format!(
        "session {} left holes: {} (a site that some mark implies left none)",
        session.id,
        session.holes.join(", ")
    )
}

/// The line the session-start packet carries when the previous session on
/// this clone (the latest other than `current`) left a hole.
pub fn previous(ws: &Workspace, current: Option<&str>, now: i64) -> Option<String> {
    let mut all = sessions(ws, now);
    all.retain(|(s, _)| Some(s.id.as_str()) != current);
    let (last, _) = all.into_iter().max_by_key(|(_, at)| *at)?;
    (!last.holes.is_empty()).then(|| {
        format!(
            "\nThe previous session ({}) left holes in the hook census: {}. A guard may not have run; `writfold kb check` says more.\n",
            last.id,
            last.holes.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn each_hole_is_an_implied_mark_nobody_left() {
        let whole = "site session-start\npre Bash pass\npost Bash\nsite stop\n";
        assert!(read("s", whole).holes.is_empty());
        let none = read("s", "pre Bash pass\npost Bash\n");
        assert_eq!(none.holes, ["site session-start"]);
        let unjudged = read("s", "site session-start\npost Edit\n");
        assert_eq!(unjudged.holes, ["pre Edit"]);
        let compact = read("s", "site session-start\nsite post-compact\n");
        assert_eq!(compact.holes, ["site pre-compact"]);
        assert!(read("s", "").holes.is_empty());
    }

    #[test]
    fn passed_pre_marks_a_stop_and_no_post_is_a_doubt_not_a_hole() {
        let s = read("s", "site session-start\npre Bash pass\nsite stop\n");
        assert!(s.holes.is_empty() && s.doubt);
        let refused = read("s", "site session-start\npre Bash deny\nsite stop\n");
        assert!(!refused.doubt);
    }
}

#[cfg(test)]
mod call_tests {
    use super::read;

    #[test]
    fn a_post_with_a_call_names_that_calls_pre_and_no_other() {
        // The pre of a refused call (c1) does not stand in for the pre of c2.
        let marks = "site session-start\npre Bash deny c1\npost Bash c2\n";
        let s = read("s", marks);
        assert_eq!(s.holes, ["pre Bash call c2"]);
        let whole = "site session-start\npre Bash pass c1\npost Bash c1\n";
        assert!(read("s", whole).holes.is_empty());
        // Without ids the reader goes by tool, as before.
        let plain = "site session-start\npre Bash deny\npost Bash\n";
        assert!(read("s", plain).holes.is_empty());
    }

    #[test]
    fn a_failed_call_implies_its_pre_and_is_no_post() {
        let failed = "site session-start\npre Bash pass c1\nfail Bash c1\nsite stop\n";
        let s = read("s", failed);
        assert!(s.holes.is_empty() && !s.doubt);
        let unjudged = read("s", "site session-start\nfail Bash c9\n");
        assert_eq!(unjudged.holes, ["pre Bash call c9"]);
    }
}
