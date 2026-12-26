//! The words and signs of the screen, and text a file wrote made safe.
use crate::line::Tone;
use writfold_domain::plan_view::{Gate, How, Index, PlanView, Shape, State, Step};

use super::About;

/// Text from a KB or a repository: no control characters.
pub(super) fn safe(text: &str) -> String {
    crate::decide::escape(&text.replace('\n', " "))
}

pub(super) fn gate_sign(state: State) -> (&'static str, Tone) {
    match state {
        State::Satisfied | State::Attested | State::Waived => ("✓", Tone::Good),
        State::Stale => ("!", Tone::Warn),
        State::Failed => ("✗", Tone::Bad),
        State::Open => ("○", Tone::Warn),
        State::Unknown | State::Undefined => ("?", Tone::Warn),
        State::Later | State::Judging => ("·", Tone::Faint),
    }
}

pub(super) fn gate_word(state: State) -> (&'static str, Tone) {
    match state {
        State::Open => ("open", Tone::Warn),
        State::Satisfied => ("satisfied", Tone::Plain),
        State::Stale => ("stale", Tone::Warn),
        State::Failed => ("failed", Tone::Bad),
        State::Unknown => ("unknown", Tone::Warn),
        State::Attested => ("attested", Tone::Plain),
        State::Waived => ("waived", Tone::Warn),
        State::Undefined => ("undefined", Tone::Bad),
        State::Later => ("later", Tone::Dim),
        State::Judging => ("judging", Tone::Dim),
    }
}

/// The sign and the word of a step.
pub(super) fn step(step: &Step) -> ((&'static str, Tone), (String, Tone)) {
    if step.rounds.is_some_and(|r| r.spent) {
        return (("✗", Tone::Bad), ("spent".into(), Tone::Bad));
    }
    match &step.how {
        How::Done { closed, .. } => {
            let word = closed.word();
            match step.stale {
                true => (("!", Tone::Warn), (format!("{word}, stale"), Tone::Warn)),
                false => (("✓", Tone::Good), (word.to_owned(), Tone::Dim)),
            }
        }
        How::Skipped { .. } => (("–", Tone::Dim), ("skipped".into(), Tone::Dim)),
        How::Current => (("●", Tone::Amber), ("current".into(), Tone::Amber)),
        How::Later => (("○", Tone::Faint), ("later".into(), Tone::Dim)),
    }
}

/// `13:48`, from a record's `2026-11-11T13:48:00Z` in the operator's zone.
pub(super) fn time(stamp: &str, zone: i64) -> Option<String> {
    let mut parts = stamp.split_once('T')?.1.split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next()?.parse().ok()?;
    let at = (hours.checked_mul(60)?.checked_add(minutes)?)
        .checked_add(zone.checked_div(60)?)?
        .rem_euclid(24 * 60);
    Some(format!(
        "{:02}:{:02}",
        at.checked_div(60)?,
        at.checked_rem(60)?
    ))
}

fn duration(ms: u64) -> Option<String> {
    let seconds = ms.checked_div(1000)?;
    (seconds > 0).then(|| format!("{seconds} s"))
}

/// What a gate with no receipt says.
fn unrun(gate: &Gate) -> String {
    match gate.state {
        State::Open | State::Stale if gate.said => "no statement yet".into(),
        State::Open => "no receipt yet".into(),
        State::Undefined => "it has no usable definition".into(),
        State::Satisfied
        | State::Stale
        | State::Failed
        | State::Unknown
        | State::Attested
        | State::Waived
        | State::Later
        | State::Judging => gate.delivery.as_deref().map(safe).unwrap_or_default(),
    }
}

/// What a gate's row says after its word; `full` with the command.
pub(super) fn evidence(gate: &Gate, about: &About, full: bool) -> String {
    let Some(ran) = &gate.ran else {
        return unrun(gate);
    };
    let took = duration(ran.duration_ms);
    let mut parts = Vec::new();
    if full {
        parts.push(safe(&ran.argv.join(" ")));
    }
    match (ran.ending.as_str(), ran.exit) {
        ("exit", Some(code)) => {
            parts.push(format!("exit {code}"));
            parts.extend(took.filter(|_| full));
        }
        ("timeout", _) => parts.push(match took {
            Some(after) => format!("timeout after {after}"),
            None => "timeout".into(),
        }),
        (other, _) => parts.push(safe(other)),
    }
    parts.extend(time(&ran.recorded, about.zone));
    parts.join(" · ")
}

fn behind(index: Index) -> String {
    match index {
        Index::Current => String::new(),
        Index::Behind(0) => "index behind".into(),
        Index::Behind(1) => "index 1 file behind".into(),
        Index::Behind(files) => format!("index {files} files behind"),
        Index::Unread => "index busy".into(),
        Index::Absent => "no index yet".into(),
    }
}

/// What the last row says of when and over what the gates were judged, the
/// longest form first. An index that is behind is said in every form that
/// has room for it: it is what makes a word old.
pub(super) fn footer(view: &PlanView, about: &About, folded: usize) -> Vec<String> {
    if let Shape::NoPlan {
        templates,
        unreadable,
    } = &view.shape
    {
        // What cannot be read is what the row says: the screen lists the
        // others.
        return match super::other::unread(unreadable) {
            None => vec![format!("{} plans defined", templates.len())],
            Some(broken) => vec![broken, format!("{} unreadable", unreadable.len())],
        };
    }
    let Shape::Plan(plan) = &view.shape else {
        return vec![String::new()];
    };
    let time = about.judged.clone().unwrap_or_default();
    let judged = match (plan.judged, view.index) {
        (true, _) => format!("judged {time}"),
        (false, Index::Unread | Index::Absent) => "not judged".into(),
        (false, _) => "judging".into(),
    };
    let old = behind(view.index);
    let said = match old.is_empty() {
        true => judged.clone(),
        false => format!("{judged} · {old}"),
    };
    let mut forms = Vec::new();
    if about.working {
        forms.push(format!("working · {said}"));
    }
    if folded > 0 {
        forms.push(format!("{folded} folded · {said}"));
    }
    if about.working && old.is_empty() {
        forms.push(format!("working · {time}"));
    }
    forms.push(said);
    if !old.is_empty() {
        forms.push(format!("{time} · {old}"));
        forms.push(old.clone());
        forms.push(old.replacen("index ", "", 1));
    }
    forms.push(match plan.judged {
        true => time,
        false => judged,
    });
    forms
}
