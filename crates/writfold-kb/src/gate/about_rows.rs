//! The rows and notes of a gate that declares what a run is about (#1215):
//! one per subject, newest first. A subject that is not met is always
//! shown; met ones past five are counted.
use super::about::{self, Value, Values};
use super::group::{Group, Subjects};
use super::status::{self, Judged, Report};
use super::subject::Subject;
use crate::emit::{More, Row};
use crate::error::Result;
use writfold_core::gate::subject::Answer;
use writfold_runtime::git::GitExecutable;

/// The most met subjects listed.
const MET: usize = 5;

/// The subjects a reader is shown, newest first, and how many met ones are
/// left out. A reader that named one is shown that one.
pub(super) fn listed<'s, 'a>(subjects: &'s Subjects<'a>) -> (Vec<&'s Group<'a>>, usize) {
    if let Some(named) = subjects.named {
        return (subjects.groups.get(named).into_iter().collect(), 0);
    }
    let mut met = 0_usize;
    let mut hidden = 0_usize;
    let shown = (subjects.groups.iter().rev())
        .filter(|g| {
            if g.withdrawn.is_some() || !g.judged.met() {
                return true;
            }
            met = met.saturating_add(1);
            let keep = met <= MET;
            if !keep {
                hidden = hidden.saturating_add(1);
            }
            keep
        })
        .collect();
    (shown, hidden)
}

/// `and 7 more subjects met`.
pub(super) fn more_met(hidden: usize) -> String {
    let s = if hidden == 1 { "" } else { "s" };
    format!("and {hidden} more subject{s} met")
}

fn line(label: &'static str, text: String) -> More {
    More {
        label,
        text,
        ..More::default()
    }
}

/// `about pr=org/repo#12 brief=sha256:3f2a9c41d0b2` in the row's text, after
/// the commit it was judged at.
fn say(row: &mut Row, d: &super::def::Definition, values: &Values) {
    let shown = about::shown(d, values);
    if shown.is_empty() {
        return;
    }
    let word = format!(" about {shown}");
    match row.text.find(" scope=") {
        Some(at) => row.text.insert_str(at, &word),
        None => row.text.push_str(&word),
    }
}

/// The two ways on for a subject that is owed.
fn next(row: &mut Row, judged: &Judged<'_>, values: Option<&Values>, run: &str) {
    let d = &judged.definition;
    row.more.retain(|m| m.label != "next");
    row.more
        .push(line("next", status::command_with(d, values, run)));
    let Some(values) = values.filter(|_| !d.about.is_empty()) else {
        return;
    };
    row.more.push(line(
        "or, when this run does not answer for it",
        format!(
            "writfold kb gate withdraw {}{} --reason TEXT --by WHO {}",
            d.id,
            about::text_flags(d, values),
            crate::emit::run_arg(run)
        ),
    ));
}

fn withdrawal(row: &mut Row, group: &Group<'_>) {
    let said =
        |f: &super::statement::Filed, s: &super::statement::Statement, flags: &[&str]| More {
            label: "withdrawn",
            text: format!("{} (by {}, {})", s.text, s.by, s.recorded),
            path: Some(f.path.clone()),
            line: Some(1),
            flags: flags.iter().map(|f| (*f).to_owned()).collect(),
            ..More::default()
        };
    if let Some((f, s)) = group.withdrawn {
        row.flags.push("withdrawn".into());
        row.more
            .retain(|m| !matches!(m.label, "next" | "or, when this run does not answer for it"));
        row.more.push(said(f, s, &[]));
    } else if let Some((f, s)) = group.spent {
        row.more.push(said(f, s, &["spent"]));
    }
}

/// The files the receipt before the deciding one recorded otherwise:
/// `brief=sha256:77aa01c2e9d4`, with that receipt's outcome and path.
fn earlier(group: &Group<'_>) -> Vec<(String, String, &'static str, String)> {
    let Some((f, r)) = group.earlier else {
        return Vec::new();
    };
    let now = (group.judged.receipt).and_then(|(_, r)| r.about.as_ref());
    (r.about.iter().flatten())
        .filter_map(|(name, value)| {
            let Value::File { digest, .. } = value else {
                return None;
            };
            (now.and_then(|v| v.get(name)) != Some(value)).then(|| {
                let was = format!("sha256:{}", about::short(digest));
                (name.clone(), was, r.outcome.name(), f.path.clone())
            })
        })
        .collect()
}

/// One subject's row.
fn row(
    git: &GitExecutable<'_>,
    subject: &Subject,
    report: &Report<'_>,
    (judged, group): (&Judged<'_>, &Group<'_>),
    run: &str,
) -> Result<Row> {
    let d = &judged.definition;
    let mut row = status::gate_row(git, subject, report, &group.judged, run)?;
    say(&mut row, d, &group.values);
    let asked = judged.subjects.as_ref().is_some_and(|s| s.named.is_some());
    let gate_met = judged.met() && !asked;
    row.gate_met = group.judged.met() || (group.withdrawn.is_some() && gate_met);
    if !group.judged.met() {
        next(&mut row, judged, Some(&group.values), run);
    }
    for (name, was, outcome, path) in earlier(group) {
        row.more.push(More {
            path: Some(path),
            line: Some(1),
            ..line("earlier", format!("{name}={was} {outcome}"))
        });
    }
    withdrawal(&mut row, group);
    Ok(row)
}

/// The rows of one gate that declares `about` or `about_files`.
pub(super) fn rows(
    git: &GitExecutable<'_>,
    subject: &Subject,
    report: &Report<'_>,
    (judged, subjects): (&Judged<'_>, &Subjects<'_>),
    run: &str,
) -> Result<Vec<Row>> {
    let (shown, hidden) = listed(subjects);
    if shown.is_empty() {
        let mut only = status::gate_row(git, subject, report, judged, run)?;
        if let Some(values) = &subjects.asked {
            say(&mut only, &judged.definition, values);
        }
        only.gate_met = judged.met();
        if !judged.met() {
            next(&mut only, judged, subjects.asked.as_ref(), run);
            // Nothing is held about it, so there is nothing to withdraw.
            only.more
                .retain(|m| m.label != "or, when this run does not answer for it");
        }
        return Ok(vec![only]);
    }
    let mut out = Vec::new();
    for group in shown {
        out.push(row(git, subject, report, (judged, group), run)?);
    }
    if subjects.answer == Answer::AllWithdrawn
        && let Some(newest) = out.first_mut()
    {
        newest.more.push(line(
            "why",
            "every subject is withdrawn: the gate is owed until a run answers for one".into(),
        ));
        next(newest, judged, None, run);
    }
    if hidden > 0
        && let Some(last) = out.last_mut()
    {
        last.more.push(line("also", more_met(hidden)));
    }
    Ok(out)
}

/// The notes of `gate run`: each file that is not the one last judged about
/// the subject it was given for.
pub(super) fn moved_notes(judged: &Judged<'_>) -> Vec<String> {
    let Some(subjects) = &judged.subjects else {
        return Vec::new();
    };
    let Some(group) = subjects.named.and_then(|i| subjects.groups.get(i)) else {
        return Vec::new();
    };
    let label = about::label(&judged.definition, &group.values);
    let about = match label.is_empty() {
        true => String::new(),
        false => format!(" about {label}"),
    };
    earlier(group)
        .into_iter()
        .map(|(name, was, outcome, path)| {
            format!("{name} is not the file last judged{about} (was {was}, {outcome} @{path})")
        })
        .collect()
}
