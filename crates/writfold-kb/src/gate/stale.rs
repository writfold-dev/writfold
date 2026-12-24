//! What an owed gate says: the command that would meet it, and why its
//! newest receipt is stale.
use super::def::Definition;
use super::receipt::Receipt;
use super::status::{Judged, Report};
use super::subject::Subject;
use crate::error::Result;
use writfold_core::gate::Ending;
use writfold_runtime::git::GitExecutable;

/// The gate and plan views must both address the judged run, not the local pointer.
pub(crate) fn command(d: &Definition, run: &str) -> String {
    command_with(d, None, run)
}

/// [`command`] with the text values of the subject that is owed (#1215).
pub(crate) fn command_with(
    d: &Definition,
    values: Option<&super::about::Values>,
    run: &str,
) -> String {
    let run = crate::emit::run_arg(run);
    match d.attested() {
        true => format!(
            "writfold kb gate attest {} --statement TEXT --by WHO {run}",
            d.id
        ),
        false => format!(
            "writfold kb gate run {}{} {run}",
            d.id,
            super::about::flags(d, values)
        ),
    }
}

/// Why a stale receipt is stale: the definition changed, or which
/// in-scope paths differ.
pub(super) fn stale_why(
    git: &GitExecutable<'_>,
    subject: &Subject,
    report: &Report<'_>,
    judged: &Judged<'_>,
    r: &Receipt,
) -> Result<String> {
    if let Some(name) = &judged.other_file {
        return Ok(format!("the {name} given is not the one judged"));
    }
    if !judged.same_definition {
        return Ok("the definition changed since this receipt".into());
    }
    if judged.definition.run_record() {
        return Ok(
            "the run's records changed since this receipt, or it is about another step".into(),
        );
    }
    if let Some(why) = super::premises::why(&judged.premises) {
        return Ok(why);
    }
    let patterns = judged.definition.patterns();
    let present = report.snapshot.scoped(&patterns).digest;
    if let Some(why) = super::pins::why(&judged.definition, &present, r) {
        return Ok(why);
    }
    Ok(
        match report
            .snapshot
            .changed_since(git, subject, &r.commit, &patterns)?
        {
            None => format!(
                "in-scope paths changed; commit {} is not in this clone",
                short(&r.commit)
            ),
            Some(paths) if paths.is_empty() => "in-scope content differs".into(),
            Some(paths) => {
                let first: Vec<&str> = paths.iter().take(5).map(String::as_str).collect();
                let more = paths.len().saturating_sub(5);
                let tail = if more > 0 {
                    format!(" (+{more} more)")
                } else {
                    String::new()
                };
                format!("changed in scope: {}{tail}", first.join(", "))
            }
        },
    )
}

/// A short form of how it ended: `exit=N`, `signal=N`, `timeout` or
/// `error`; an exit status the definition listed says so (#238).
pub fn ended(r: &Receipt) -> String {
    match r.ending {
        Ending::Exited(code) if r.unknown_exit.contains(&code) => {
            format!("exit={code} (listed in unknown_exit: the check did not run)")
        }
        Ending::Exited(code) => format!("exit={code}"),
        Ending::Signaled => "signal".into(),
        Ending::TimedOut => "timeout".into(),
        Ending::Error => "error".into(),
    }
}

fn short(text: &str) -> &str {
    text.get(..12).unwrap_or(text)
}
