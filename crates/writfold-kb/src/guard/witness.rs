//! Finding a `saw:` requirement's witness in a session's ledger (#186):
//! the lines a rule reads (since the last cut, or the whole session),
//! whose (the judged actor's, or anyone's), and whether one names what
//! the requirement does. Whether a read is about the file's present bytes,
//! and, for `saw:file.read.whole:`, whether the reads of one file reach its
//! last line in the ledger's order, are the proved kernels
//! [`writfold_core::extent::read_witness`] and
//! [`writfold_core::extent::chain`] (#371); a read of a file changed since
//! is [`Witness::Stale`], which the caller passes to the kernel as not
//! current and names in the refusal. The last command of a shell line the
//! ledger cut is no witness ([`writfold_core::extent::told`], #387). File
//! IO and matching, tested.
use super::event::Kind;
use super::ledger::Line;
use super::rules::{By, Since};
use std::collections::BTreeSet;
use std::path::Path;
use writfold_core::extent::{Coverage, Lines, chain, extend, read_witness, told};
use writfold_core::guard::saw::{ShellExit, shell_counts};
use writfold_core::native::withhold::read_witness_valid;
use writfold_core::scope::in_scope;

/// What one requirement asks of the ledger.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub kind: Kind,
    pub pattern: &'a str,
    pub since: Since,
    pub by: By,
    pub actor: &'a str,
    /// `saw:file.read.whole:`: the reads must reach the file's last line.
    pub whole: bool,
    /// `saw:shell.ok:`: a matching shell command must have exited 0 (#1635).
    pub ok: bool,
}

/// What the ledger holds for one requirement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Witness {
    /// A matching event about the present bytes.
    Current,
    /// Only reads of a file whose bytes have changed since (its path).
    Stale(String),
    /// The whole was asked: reads of the present bytes of this file reach
    /// line `reach` of `total`, not the last.
    Part {
        path: String,
        reach: u64,
        total: u64,
    },
    /// The whole was asked: reads of the present bytes of this file carry
    /// no line counts.
    Untold(String),
    /// A path matching a `saw:file.read:<glob>` was only looked at (non-text
    /// reply recorded as a plain tool call keeping its path, #1591).
    Looked(String),
    /// `saw:shell.ok:`: a matching shell command ran but exited non-zero (#1635).
    FailedShell(i32),
    /// `saw:shell.ok:`: a matching shell command ran without a recorded exit
    /// status (legacy ledger line, #1635).
    UnrecordedExit,
    None,
}

/// Whether a line's subject is what a `saw:` pattern names: a shell
/// command whose simple commands one of them names as a `commands` rule
/// would, a read whose repository path the glob matches, a call of the
/// named tool, or a name equal to the pattern.
pub fn names(kind: Kind, pattern: &str, line: &Line) -> bool {
    match kind {
        Kind::Shell => {
            let words: Vec<String> = pattern.split_whitespace().map(str::to_owned).collect();
            let hits: Vec<bool> = crate::shell::invocations(&line.subject, "/", None)
                .iter()
                .map(|inv| crate::shell::matches(&words, &inv.words))
                .collect();
            told(line.subject_cut, &hits)
        }
        Kind::FileRead | Kind::FileWrite => line
            .path
            .as_deref()
            .is_some_and(|p| in_scope(&[pattern], p)),
        Kind::Tool => line.tool == pattern,
        Kind::Skill | Kind::Spawn => line.subject == pattern,
    }
}

/// The lines the ask reads, by whom it asks.
pub(crate) fn judged<'l>(lines: &'l [Line], ask: &Ask<'_>) -> impl Iterator<Item = &'l Line> {
    let start = match ask.since {
        Since::Cut => lines.iter().rposition(|l| l.cut).map_or(0, |i| i + 1),
        Since::Session => 0,
    };
    let kind = ask.kind;
    let actor = ask.actor.to_owned();
    let by = ask.by;
    lines[start..].iter().filter(move |l| {
        !l.cut
            && !l.withheld
            && !l.tree
            && (by == By::Session || l.actor == actor)
            && (kind == Kind::Tool || l.kind == Some(kind))
    })
}

/// The reads of one file that are about its present bytes, in the
/// ledger's order.
struct Reads {
    subject: String,
    shown: String,
    digest: String,
    counted: Vec<Lines>,
}

/// Shell witness for `ask` (`saw:shell:` / `saw:shell.ok:`, #1635).
fn find_shell(lines: &[Line], ask: &Ask<'_>) -> Witness {
    let mut failed_shell: Option<i32> = None;
    let mut unrecorded_exit = false;
    for line in judged(lines, ask).filter(|l| names(ask.kind, ask.pattern, l)) {
        let exit = match line.exit {
            None => ShellExit::Unrecorded,
            Some(0) => ShellExit::Zero,
            Some(_) => ShellExit::NonZero,
        };
        if shell_counts(ask.ok, exit) {
            return Witness::Current;
        }
        match line.exit {
            Some(code) => failed_shell = Some(code),
            None => unrecorded_exit = true,
        }
    }
    if !ask.ok {
        return Witness::None;
    }
    match failed_shell {
        Some(code) => Witness::FailedShell(code),
        None if unrecorded_exit => Witness::UnrecordedExit,
        None => Witness::None,
    }
}

/// The witness for `ask`; `now` gives a file's present digest.
pub fn find(lines: &[Line], ask: &Ask<'_>, now: &dyn Fn(&Path) -> Option<String>) -> Witness {
    if ask.kind == Kind::Shell {
        return find_shell(lines, ask);
    }
    let withheld_calls: BTreeSet<&str> = lines
        .iter()
        .filter(|l| l.withheld)
        .filter_map(|l| l.call.as_deref())
        .collect();
    let mut stale = None;
    let mut files: Vec<Reads> = Vec::new();
    for line in judged(lines, ask).filter(|l| names(ask.kind, ask.pattern, l)) {
        if ask.kind != Kind::FileRead {
            return Witness::Current;
        }
        let is_withheld = line
            .call
            .as_deref()
            .is_some_and(|c| withheld_calls.contains(c));
        if !read_witness_valid(is_withheld) {
            continue;
        }
        let present = now(Path::new(&line.subject)).unwrap_or_default();
        let recorded = line.digest.as_deref().unwrap_or_default();
        let shown = line.path.clone().unwrap_or_else(|| line.subject.clone());
        if !read_witness(
            recorded.as_bytes(),
            present.as_bytes(),
            Coverage::Untold,
            false,
        ) {
            stale.get_or_insert(shown);
            continue;
        }
        if !ask.whole {
            return Witness::Current;
        }
        let at = match files.iter().position(|f| f.subject == line.subject) {
            Some(at) => at,
            None => {
                files.push(Reads {
                    subject: line.subject.clone(),
                    shown,
                    digest: present,
                    counted: Vec::new(),
                });
                files.len() - 1
            }
        };
        if let (Some(file), Some(counts)) = (files.get_mut(at), line.lines) {
            file.counted.push(counts);
        }
    }
    let whole = |f: &Reads| {
        let digest = f.digest.as_bytes();
        read_witness(digest, digest, chain(&f.counted), true)
    };
    if files.iter().any(whole) {
        return Witness::Current;
    }
    match files.into_iter().next() {
        Some(f) if f.counted.is_empty() => Witness::Untold(f.shown),
        Some(f) => Witness::Part {
            reach: f.counted.iter().fold(0, |r, l| extend(r, *l)),
            total: f.counted.first().map_or(0, |l| l.total),
            path: f.shown,
        },
        None => match stale {
            Some(path) => Witness::Stale(path),
            None if ask.kind == Kind::FileRead && !ask.whole => {
                looked_path(lines, ask).map_or(Witness::None, Witness::Looked)
            }
            None => Witness::None,
        },
    }
}

/// A path matching `ask.pattern` that was only looked at (a plain tool call
/// keeping its path, not a `file.read`, #1591).
fn looked_path(lines: &[Line], ask: &Ask<'_>) -> Option<String> {
    let start = match ask.since {
        Since::Cut => lines.iter().rposition(|l| l.cut).map_or(0, |i| i + 1),
        Since::Session => 0,
    };
    lines[start..].iter().find_map(|l| {
        if l.cut || l.tree || l.kind != Some(Kind::Tool) {
            return None;
        }
        if ask.by == By::Actor && l.actor != ask.actor {
            return None;
        }
        let path = l.path.as_deref()?;
        in_scope(&[ask.pattern], path).then(|| path.to_owned())
    })
}

/// A file's present digest, `None` when it cannot be read.
pub fn digest_now(file: &Path) -> Option<String> {
    crate::gate::places::digest_file(file).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(actor: &str, kind: Kind, subject: &str) -> Line {
        Line {
            cut: false,
            withheld: false,
            actor: actor.into(),
            call: None,
            kind: Some(kind),
            tool: String::new(),
            subject: subject.into(),
            path: None,
            digest: None,
            subject_cut: false,
            tree: false,
            lines: None,
            search_hits: Vec::new(),
            search_cut: false,
            exit: None,
        }
    }

    fn ask<'a>(kind: Kind, pattern: &'a str, actor: &'a str) -> Ask<'a> {
        Ask {
            kind,
            pattern,
            since: Since::Cut,
            by: By::Actor,
            actor,
            whole: false,
            ok: false,
        }
    }

    fn none(_: &Path) -> Option<String> {
        None
    }

    #[test]
    fn a_witness_is_after_the_last_cut_and_by_the_actor() {
        let find_ = ev("main", Kind::Shell, "cd x && writfold kb find thing");
        let q = ask(Kind::Shell, "writfold kb find", "main");
        let one = std::slice::from_ref(&find_);
        assert_eq!(find(one, &q, &none), Witness::Current);
        assert_eq!(
            find(one, &ask(Kind::Shell, "writfold kb find", "w1"), &none),
            Witness::None
        );
        let cut_after = [find_.clone(), Line::cut()];
        assert_eq!(find(&cut_after, &q, &none), Witness::None);
        let whole = Ask {
            since: Since::Session,
            ..q
        };
        assert_eq!(find(&cut_after, &whole, &none), Witness::Current);
        let anyone = Ask {
            by: By::Session,
            ..ask(Kind::Shell, "writfold kb find", "w1")
        };
        assert_eq!(find(one, &anyone, &none), Witness::Current);
        let skill = [ev("main", Kind::Skill, "diagrams")];
        assert_eq!(
            find(&skill, &ask(Kind::Skill, "diagrams", "main"), &none),
            Witness::Current
        );
        assert_eq!(
            find(&skill, &ask(Kind::Skill, "diagram", "main"), &none),
            Witness::None
        );
    }

    #[test]
    fn a_tool_is_any_kind_and_a_spawn_is_its_type() {
        let mut read = ev("main", Kind::FileRead, "/r/a.md");
        read.tool = "Read".into();
        let spawn = ev("main", Kind::Spawn, "reviewer");
        let lines = [read, spawn];
        assert_eq!(
            find(&lines, &ask(Kind::Tool, "Read", "main"), &none),
            Witness::Current
        );
        assert_eq!(
            find(&lines, &ask(Kind::Tool, "Edit", "main"), &none),
            Witness::None
        );
        assert_eq!(
            find(&lines, &ask(Kind::Spawn, "reviewer", "main"), &none),
            Witness::Current
        );
        assert_eq!(
            find(&lines, &ask(Kind::Spawn, "worker", "main"), &none),
            Witness::None
        );
    }

    #[test]
    fn a_read_is_current_only_about_the_present_bytes() {
        let mut read = ev("main", Kind::FileRead, "/r/docs/rust.md");
        read.path = Some("docs/rust.md".into());
        read.digest = Some("sha256:a".into());
        let lines = [read];
        let q = ask(Kind::FileRead, "docs/*.md", "main");
        let same = |_: &Path| Some("sha256:a".to_owned());
        let changed = |_: &Path| Some("sha256:b".to_owned());
        assert_eq!(find(&lines, &q, &same), Witness::Current);
        assert_eq!(
            find(&lines, &q, &changed),
            Witness::Stale("docs/rust.md".into())
        );
        assert_eq!(
            find(&lines, &q, &none),
            Witness::Stale("docs/rust.md".into())
        );
        let other = ask(Kind::FileRead, "src/**", "main");
        assert_eq!(find(&lines, &other, &same), Witness::None);
    }

    fn read(path: &str, lines: Option<(u64, u64, u64)>) -> Line {
        let mut line = ev("main", Kind::FileRead, &format!("/r/{path}"));
        line.path = Some(path.into());
        line.digest = Some("sha256:a".into());
        line.lines = lines.map(|(first, returned, total)| Lines {
            first,
            returned,
            total,
        });
        line
    }

    #[test]
    fn a_whole_read_needs_counts_that_reach_the_last_line_in_order() {
        let same = |_: &Path| Some("sha256:a".to_owned());
        let changed = |_: &Path| Some("sha256:b".to_owned());
        let q = Ask {
            whole: true,
            ..ask(Kind::FileRead, "docs/*.md", "main")
        };
        let whole = [read("docs/rust.md", Some((1, 411, 411)))];
        assert_eq!(find(&whole, &q, &same), Witness::Current);
        assert_eq!(
            find(&whole, &q, &changed),
            Witness::Stale("docs/rust.md".into())
        );
        let part = [read("docs/rust.md", Some((1, 40, 411)))];
        let want = Witness::Part {
            path: "docs/rust.md".into(),
            reach: 40,
            total: 411,
        };
        assert_eq!(find(&part, &q, &same), want);
        let plain = ask(Kind::FileRead, "docs/*.md", "main");
        assert_eq!(find(&part, &plain, &same), Witness::Current);
        let chained = [
            read("docs/rust.md", Some((1, 2000, 2411))),
            read("docs/rust.md", Some((2001, 411, 2411))),
        ];
        assert_eq!(find(&chained, &q, &same), Witness::Current);
        let reversed = [
            read("docs/rust.md", Some((2001, 411, 2411))),
            read("docs/rust.md", Some((1, 2000, 2411))),
        ];
        let want = Witness::Part {
            path: "docs/rust.md".into(),
            reach: 2000,
            total: 2411,
        };
        assert_eq!(find(&reversed, &q, &same), want);
        let untold = [read("docs/rust.md", None)];
        assert_eq!(
            find(&untold, &q, &same),
            Witness::Untold("docs/rust.md".into())
        );
        assert_eq!(find(&untold, &plain, &same), Witness::Current);
    }

    #[test]
    fn a_cut_line_s_last_command_is_no_witness() {
        let mut cut = ev("main", Kind::Shell, "git status; git push");
        let q = ask(Kind::Shell, "git push", "main");
        assert!(names(q.kind, q.pattern, &cut));
        cut.subject_cut = true;
        assert!(!names(q.kind, q.pattern, &cut));
        cut.subject = "git push; git status".into();
        assert!(names(q.kind, q.pattern, &cut));
    }

    #[test]
    fn withheld_read_does_not_witness_saw_file_read_or_whole_until_reread() {
        let same = |_: &Path| Some("sha256:a".to_owned());
        let mut r1 = read("docs/rust.md", Some((1, 20, 20)));
        r1.call = Some("1".into());
        let mut rev = ev("main", Kind::Tool, "");
        rev.withheld = true;
        rev.kind = None;
        rev.call = Some("1".into());

        let q = ask(Kind::FileRead, "docs/*.md", "main");
        let q_whole = Ask { whole: true, ..q };
        assert_eq!(find(&[r1.clone()], &q, &same), Witness::Current);
        assert_eq!(find(&[r1.clone(), rev.clone()], &q, &same), Witness::None);
        assert_eq!(
            find(&[r1.clone(), rev.clone()], &q_whole, &same),
            Witness::None
        );

        let mut r2 = read("docs/rust.md", Some((1, 20, 20)));
        r2.call = Some("2".into());
        assert_eq!(find(&[r1, rev, r2], &q_whole, &same), Witness::Current);
    }
}
