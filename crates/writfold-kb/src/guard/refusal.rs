//! What a refusal says of its call (#392, RFC
//! `2026-12-04-refusal-accounts-for-its-call`): the command whose own
//! decision is the call's ([`witness`]), how many commands are refused only
//! because they share the call ([`carried`]), and the run that was read
//! with the pointer that chose it. Both decisions are the proved kernels;
//! which commands a line has, the run's lookup and these words are tested.
use crate::workspace::seat::Found;
use writfold_core::guard::Decision;
use writfold_core::guard::call::{carried, witness};

/// One member of a call: the simple command as the reader split it, shown
/// by its first three words, and its own decision.
pub struct Member {
    pub command: String,
    pub own: Decision,
    /// Why nobody judged it (`Calculus.Part.left`: a program that runs its
    /// arguments, a directory past what one call judges, a command no list
    /// names); `None` for a judged member.
    pub left: Option<&'static str>,
}

impl Member {
    pub fn new(words: &[String], own: Decision) -> Self {
        Member {
            command: words.iter().take(3).cloned().collect::<Vec<_>>().join(" "),
            own,
            left: None,
        }
    }
}

/// Why a member a program runs is not judged.
pub const RUNS_ARGUMENTS: &str = "runs its arguments";
/// Why a member past the fourth directory of a call is not judged.
pub const PAST_MOST: &str = "more directories than one call judges";

/// A command as a refusal shows it: its first three words.
pub fn shown(command: &str) -> String {
    command.split(' ').take(3).collect::<Vec<_>>().join(" ")
}

/// The run a guard read and whether another run is open.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub found: Option<Found>,
    pub others_open: bool,
}

/// The pointer that chose the run, in words.
pub fn pointer(level: &str) -> &'static str {
    match level {
        "session" => "this session's pointer",
        "tree" => "the work tree's pointer",
        _ => {
            "the clone's shared pointer: the run last made current here, perhaps by another session"
        }
    }
}

/// `run <id> (<pointer>)`, or that no pointer names a run.
pub fn run_clause(found: Option<&Found>) -> String {
    match found {
        Some(f) => format!("run {} ({})", f.id, pointer(f.level)),
        None => "no current run".to_owned(),
    }
}

/// How to attach this session to another run: said when the run was not
/// chosen by the session's own pointer and another run is open.
pub fn next(read: &Read) -> Option<String> {
    let f = read.found.as_ref()?;
    (f.level != "session" && read.others_open).then(|| {
        "next: if this session works in another run: writfold kb resume RUN --here (writfold kb runs --open lists them)".to_owned()
    })
}

/// Whether `member` is named as a cause of the call's decision `call`.
pub fn names(member: &Member, call: Decision) -> bool {
    witness(member.own, call)
}

/// The line that accounts for a refused call's members: those refused only
/// because they share the call, and those nobody judged (`not judged:`,
/// law U at a call, A8); `None` when the call passes or neither is there.
pub fn carried_line(members: &[Member], call: Decision) -> Option<String> {
    let said = [carried_part(members, call), left_part(members, call)];
    let said: Vec<String> = said.into_iter().flatten().collect();
    (!said.is_empty()).then(|| {
        format!(
            "writfold guard: the refusal is for the whole call. {}",
            said.join(" ")
        )
    })
}

/// The members nobody judged, counted by the proved
/// [`writfold_core::account::remainder`] over the call's account
/// (`Calculus.Call.account`): the first three, then how many more.
fn left_part(members: &[Member], call: Decision) -> Option<String> {
    use writfold_core::account::{Member as Account, left, remainder};
    if call == Decision::Pass {
        return None;
    }
    let account: Vec<Account> = (members.iter())
        .map(|m| match m.left {
            Some(_) => Account::Remainder,
            None => Account::Judged,
        })
        .collect();
    let count = remainder(&account);
    if count == 0 {
        return None;
    }
    let shown: Vec<String> = (members.iter().zip(&account))
        .filter(|(_, a)| left(**a))
        .take(3)
        .map(|(m, _)| format!("`{}` ({})", m.command, m.left.unwrap_or_default()))
        .collect();
    let more = match count.saturating_sub(shown.len()) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    Some(format!("not judged: {}{more}.", shown.join(", ")))
}

fn carried_part(members: &[Member], call: Decision) -> Option<String> {
    let owns: Vec<Decision> = members.iter().map(|m| m.own).collect();
    let count = carried(&owns, call);
    if count == 0 {
        return None;
    }
    let shown: Vec<String> = (members.iter())
        .filter(|m| m.own == Decision::Pass)
        .take(3)
        .map(|m| format!("`{}`", m.command))
        .collect();
    let more = match count.saturating_sub(shown.len()) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let said = match count {
        1 => "1 other command of it ({}) was not refused on its own; a harness that honours this refusal did not run it. Re-issue it on its own.".to_owned(),
        n => format!("{n} other commands of it ({{}}{more}) were not refused on their own; a harness that honours this refusal ran none of them. Re-issue them on their own."),
    };
    Some(said.replacen("{}", &shown.join(", "), 1))
}

#[cfg(test)]
mod tests {
    use super::{Member, Read, carried_line, names, next, run_clause};
    use crate::workspace::seat::Found;
    use writfold_core::guard::Decision;

    fn member(command: &str, own: Decision) -> Member {
        let words: Vec<String> = command.split(' ').map(str::to_owned).collect();
        Member::new(&words, own)
    }

    #[test]
    fn the_carried_line_counts_and_names_what_would_have_passed() {
        let call = [
            member("cargo fmt", Decision::Pass),
            member("git add -A", Decision::Pass),
            member("git commit -m x", Decision::Deny),
        ];
        let line = carried_line(&call, Decision::Deny).unwrap_or_default();
        assert!(
            line.contains("2 other commands of it (`cargo fmt`, `git add -A`)"),
            "{line}"
        );
        assert!(line.contains("Re-issue them on their own"), "{line}");
        assert!(names(&call[2], Decision::Deny) && !names(&call[0], Decision::Deny));
        assert_eq!(carried_line(&call, Decision::Pass), None);
        assert_eq!(carried_line(&call[2..], Decision::Deny), None);
        let five: Vec<Member> = (0..5)
            .map(|i| member(&format!("ls {i}"), Decision::Pass))
            .chain([member("gh pr comment", Decision::Ask)])
            .collect();
        let line = carried_line(&five, Decision::Ask).unwrap_or_default();
        assert!(line.contains("`ls 2` and 2 more)"), "{line}");
    }

    /// A8: a refused call names the members nobody judged; a passed call,
    /// or one with every member judged, says nothing of them.
    #[test]
    fn a_refused_call_names_what_nobody_judged() {
        let mut opaque = member("bash -c echo", Decision::Pass);
        opaque.left = Some(super::RUNS_ARGUMENTS);
        let call = [opaque, member("git commit -m x", Decision::Deny)];
        let line = carried_line(&call, Decision::Deny).unwrap_or_default();
        assert!(
            line.ends_with("not judged: `bash -c echo` (runs its arguments)."),
            "{line}"
        );
        assert_eq!(carried_line(&call, Decision::Pass), None);
        let mut alone = member("eval x", Decision::Deny);
        alone.left = Some(super::RUNS_ARGUMENTS);
        let line = carried_line(&[alone], Decision::Deny).unwrap_or_default();
        assert_eq!(
            line,
            "writfold guard: the refusal is for the whole call. not judged: `eval x` (runs its arguments)."
        );
    }

    #[test]
    fn the_run_names_its_pointer_and_the_way_to_another() {
        let shared = Found {
            id: "run-a".into(),
            level: "shared",
        };
        assert!(run_clause(Some(&shared)).starts_with("run run-a (the clone's shared pointer"));
        assert_eq!(run_clause(None), "no current run");
        let read = |level: &'static str, others_open: bool| Read {
            found: Some(Found {
                id: "run-a".into(),
                level,
            }),
            others_open,
        };
        assert!(next(&read("shared", true)).is_some_and(|n| n.contains("kb resume RUN --here")));
        assert!(next(&read("tree", true)).is_some());
        assert_eq!(next(&read("session", true)), None);
        assert_eq!(next(&read("shared", false)), None);
    }
}
