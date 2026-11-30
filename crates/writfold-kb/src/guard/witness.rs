//! Finding a `saw:` requirement's witness in a session's ledger (#186):
//! the lines a rule reads (since the last cut, or the whole session),
//! whose (the judged actor's, or anyone's), and whether one names what
//! the requirement does. A read is current only while the file's bytes
//! are the ones it was recorded with; a read of a file changed since is
//! [`Witness::Stale`], which the caller passes to the kernel as not
//! current and names in the refusal. File IO and matching, tested.
use super::event::Kind;
use super::ledger::Line;
use super::rules::{By, Since};
use std::path::Path;
use writfold_core::scope::in_scope;

/// What one requirement asks of the ledger.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub kind: Kind,
    pub pattern: &'a str,
    pub since: Since,
    pub by: By,
    pub actor: &'a str,
}

/// What the ledger holds for one requirement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Witness {
    /// A matching event about the present bytes.
    Current,
    /// Only reads of a file whose bytes have changed since (its path).
    Stale(String),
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
            crate::shell::invocations(&line.subject, "/", None)
                .iter()
                .any(|inv| crate::shell::matches(&words, &inv.words))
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
fn judged<'l>(lines: &'l [Line], ask: &Ask<'_>) -> impl Iterator<Item = &'l Line> {
    let start = match ask.since {
        Since::Cut => lines.iter().rposition(|l| l.cut).map_or(0, |i| i + 1),
        Since::Session => 0,
    };
    let kind = ask.kind;
    let actor = ask.actor.to_owned();
    let by = ask.by;
    lines[start..].iter().filter(move |l| {
        !l.cut
            && (by == By::Session || l.actor == actor)
            && (kind == Kind::Tool || l.kind == Some(kind))
    })
}

/// The witness for `ask`; `now` gives a file's present digest.
pub fn find(lines: &[Line], ask: &Ask<'_>, now: &dyn Fn(&Path) -> Option<String>) -> Witness {
    let mut stale = None;
    for line in judged(lines, ask).filter(|l| names(ask.kind, ask.pattern, l)) {
        if ask.kind != Kind::FileRead {
            return Witness::Current;
        }
        let present = now(Path::new(&line.subject));
        if present.is_some() && present == line.digest {
            return Witness::Current;
        }
        stale.get_or_insert_with(|| line.path.clone().unwrap_or_else(|| line.subject.clone()));
    }
    stale.map_or(Witness::None, Witness::Stale)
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
            actor: actor.into(),
            kind: Some(kind),
            tool: String::new(),
            subject: subject.into(),
            path: None,
            digest: None,
        }
    }

    fn ask<'a>(kind: Kind, pattern: &'a str, actor: &'a str) -> Ask<'a> {
        Ask {
            kind,
            pattern,
            since: Since::Cut,
            by: By::Actor,
            actor,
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
}
