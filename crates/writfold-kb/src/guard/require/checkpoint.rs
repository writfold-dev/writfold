//! `checkpoint.fresh` (#474): the session's ledger since the last cut,
//! each line classified, and the proved
//! [`writfold_core::guard::checkpoint::checkpoint_fresh`] over them. A
//! file write is a `Write`, a shell command a `Shell` (a commit, a push
//! and a post are shell commands), and a line whose every simple command
//! is `writfold kb checkpoint` is a `Checkpoint`; a command cut at 200
//! characters is an effect, since what follows the cut is not known. Any
//! actor's lines count: a checkpoint covers the session. Which line is
//! which is tested here; whether the ledger was read whole, and what
//! follows, is the kernel's.
use super::Owed;
use super::saw::Seen;
use crate::guard::event::Kind;
use crate::guard::ledger::{Line as Logged, State};
use writfold_core::guard::Fact;
use writfold_core::guard::checkpoint::{Line, checkpoint_fresh};
use writfold_core::guard::require::Ledger;

/// What to run to cover the effects.
const NEXT: &str = "writfold kb checkpoint";

fn is_checkpoint(line: &Logged) -> bool {
    if line.subject_cut {
        return false;
    }
    let words: Vec<String> = NEXT.split_whitespace().map(str::to_owned).collect();
    let found = crate::shell::invocations(&line.subject, "/", None);
    !found.is_empty()
        && found
            .iter()
            .all(|inv| crate::shell::matches(&words, &inv.words))
}

/// One logged line as freshness classifies it.
pub fn classify(line: &Logged) -> Line {
    match line.kind {
        Some(Kind::FileWrite) => Line::Write,
        Some(Kind::Shell) if is_checkpoint(line) => Line::Checkpoint,
        Some(Kind::Shell) => Line::Shell,
        _ => Line::Quiet,
    }
}

/// `checkpoint.fresh`'s fact and, when it is not met, what is owed.
pub(super) fn owed(seen: Option<&Seen>) -> Owed {
    let Some(seen) = seen else {
        return Owed::of(Fact::Unknown, "the session ledger was not read".into());
    };
    let reported = seen.reports(&[Kind::FileWrite, Kind::Shell]);
    let Some(read) = seen.ledger().filter(|_| reported) else {
        let why = match (reported, seen.ledger()) {
            (false, _) => "the harness does not report both file writes and shell commands",
            _ => "no session is known",
        };
        return Owed::of(
            Fact::Unknown,
            format!("cannot tell whether a checkpoint covers this session: {why}; next: {NEXT}"),
        );
    };
    let (ledger, why) = match &read.state {
        State::Whole => (Ledger::Whole, String::new()),
        State::Partial(why) => (
            Ledger::Partial,
            format!("the session ledger is partial ({why})"),
        ),
        State::Unreadable(why) => (
            Ledger::Unreadable,
            format!("cannot read the session ledger ({why})"),
        ),
    };
    let start = read.lines.iter().rposition(|l| l.cut).map_or(0, |i| i + 1);
    let since: Vec<Line> = read.lines[start..]
        .iter()
        .filter(|l| !l.cut)
        .map(classify)
        .collect();
    let fact = checkpoint_fresh(ledger, &since);
    let after = since
        .iter()
        .rposition(|l| *l == Line::Checkpoint)
        .map_or(0, |i| i + 1);
    let owed = since[after..]
        .iter()
        .filter(|l| matches!(l, Line::Write | Line::Shell | Line::Publish))
        .count();
    let text = match fact {
        Fact::Unmet => format!(
            "{owed} write or shell call(s) since the last checkpoint, or since the context was last cut, are not covered; next: {NEXT}"
        ),
        _ => format!("cannot tell whether a checkpoint covers this session: {why}; next: {NEXT}"),
    };
    Owed::of(fact, text)
}

#[cfg(test)]
mod tests {
    use super::classify;
    use crate::guard::event::Kind;
    use crate::guard::ledger::Line as Logged;
    use writfold_core::guard::checkpoint::Line;

    fn logged(kind: Kind, subject: &str, cut: bool) -> Logged {
        Logged {
            subject: subject.into(),
            kind: Some(kind),
            subject_cut: cut,
            tree: false,
            ..Logged::cut()
        }
    }

    #[test]
    fn lines_are_classified_by_what_they_changed() {
        let c = |k, s| classify(&logged(k, s, false));
        assert_eq!(c(Kind::FileWrite, "src/a.rs"), Line::Write);
        assert_eq!(c(Kind::Shell, "git commit -m x"), Line::Shell);
        assert_eq!(
            c(Kind::Shell, "writfold kb checkpoint --task t"),
            Line::Checkpoint
        );
        assert_eq!(
            c(Kind::Shell, "git commit -m x && writfold kb checkpoint"),
            Line::Shell
        );
        assert_eq!(c(Kind::FileRead, "src/a.rs"), Line::Quiet);
        assert_eq!(c(Kind::Skill, "writfold:evaluate"), Line::Quiet);
        assert_eq!(
            classify(&logged(Kind::Shell, "writfold kb checkpoint", true)),
            Line::Shell
        );
    }
}
