//! `kb vocab next ID` (#313, law T said of a user's table): the changes a
//! record may take now. One `step` row for each target state of the
//! record's lifecycle (the nearest its kind's `is_a` chain names), listed
//! exactly when [`writfold_core::life::takes`] holds of the edge's
//! [`way_of`]: the way `status --set` decides it, so every step printed
//! is one `status --set` then takes and no other is. A record in a final
//! state has no step. Each step shows the gates the edge needs, each
//! judged for this record as `status --set` judges it
//! ([`crate::write::gated`]), and the commands that would take it. A
//! record whose kind names no lifecycle, or whose lifecycle did not read,
//! is `unknown`, never an empty list. Tested IO: the decisions are the
//! kernels'.
use super::gated;
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec, Resolved};
use crate::session::Session;
use crate::vocab::Lifecycle;
use crate::vocab::places::{Hit, Owner, owner};
use crate::write::lifecycle::named;
use crate::write::status::SetStatus;
use serde_json::json;
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::life::{Way, takes, way_of};

/// What a verb needs to judge the gates of an edge for one record.
type Ctx<'a> = (&'a Session<'a>, &'a Rec, &'a SetStatus, &'a Path);

fn unknown(reason: &'static str, note: String) -> Answer {
    Answer {
        unknown: Some(reason),
        notes: vec![note],
        ..Answer::default()
    }
}

fn line_of(text: &str, at: u32) -> u32 {
    let before = text.get(..at as usize).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

/// The line of the edge in the lifecycle file: where `edges` lists it,
/// else where `past` does.
fn line(hit: &Hit<'_, Lifecycle>, (from, to): (&str, &str)) -> u32 {
    let l = hit.decl;
    let of = |list: &[(String, String)], at: &[writfold_sources::diag::Span]| {
        let i = list.iter().position(|(a, b)| a == from && b == to)?;
        Some(line_of(hit.text, at.get(i)?.start))
    };
    of(&l.edges, &l.edges_at)
        .or_else(|| of(&l.past, &l.past_at))
        .unwrap_or(l.at.line)
}

fn way_name(way: Way) -> &'static str {
    match way {
        Way::Clean => "clean",
        Way::Past => "on-record",
        Way::Either => "either",
        Way::None => "none",
    }
}

fn more(label: &'static str, text: String, extra: Vec<(&'static str, serde_json::Value)>) -> More {
    More {
        label,
        text,
        extra,
        ..More::default()
    }
}

/// What the gates the edge needs stand at for the record, and the
/// commands that would meet the ones that are not.
fn needs(ctx: Ctx<'_>, l: &Lifecycle, (from, to): (&str, &str)) -> (Vec<More>, Vec<String>) {
    let (session, rec, s, cwd) = ctx;
    let (mut out, mut commands) = (Vec::new(), Vec::new());
    let Some(need) = gated::of(l, from, to) else {
        return (out, commands);
    };
    let owed = gated::judge(session, (rec, None), s, cwd, need);
    for (gate, fact) in need.gates.iter().zip(&owed.facts) {
        let id = gate.strip_prefix("gate:").unwrap_or(gate);
        let (state, why) = match fact {
            Fact::Met => ("met", None),
            Fact::Unmet => ("open", None),
            Fact::Unknown => ("unknown", owed.unmet.iter().find(|u| u.contains(id))),
        };
        let mut text = format!("{gate} [{state}] for {}", rec.id);
        if let Some(why) = why {
            text.push_str(&format!(": {why}"));
        }
        let extra = vec![("gate", json!(gate)), ("standing", json!(state))];
        out.push(more("needs", text, extra));
        if *fact != Fact::Met {
            let run = s
                .run
                .as_ref()
                .map_or(String::new(), |r| format!(" --run {r}"));
            commands.push(format!(
                "writfold kb gate run {id} --record {}{run}",
                rec.id
            ));
        }
    }
    (out, commands)
}

/// One step: the edge, what it needs and the commands that take it.
fn step(ctx: Ctx<'_>, hit: &Hit<'_, Lifecycle>, (from, to): (&str, &str), way: Way) -> Row {
    let rec = ctx.1;
    let (mut rows, commands) = needs(ctx, hit.decl, (from, to));
    match way {
        Way::Past => rows.push(more(
            "needs",
            "a note: --note TEXT [--by WHO], taken on the record".into(),
            vec![("note", json!("required"))],
        )),
        Way::Either => rows.push(more(
            "needs",
            "a note is optional: --note TEXT takes it on the record".into(),
            vec![("note", json!("optional"))],
        )),
        _ => {}
    }
    let note = if way == Way::Past { " --note TEXT" } else { "" };
    for command in commands {
        rows.push(more("next", command, Vec::new()));
    }
    let take = format!("writfold kb status {} --set {to}{note}", rec.id);
    rows.push(more("next", take, Vec::new()));
    Row {
        kind: "step",
        id: rec.id.clone(),
        status: Some(way_name(way).to_owned()),
        text: format!("{from} -> {to}"),
        path: Some(hit.decl.at.path.clone()),
        line: Some(line(hit, (from, to))),
        more: rows,
        extra: vec![
            ("from", json!(from)),
            ("to", json!(to)),
            ("way", json!(way_name(way))),
            ("note_required", json!(way == Way::Past)),
        ],
        ..Row::default()
    }
}

/// The answer of `vocab next`.
pub fn answer(
    session: &Session<'_>,
    id: &str,
    (run, repo): (Option<&str>, Option<&Path>),
    cwd: &Path,
) -> Result<Answer> {
    let Some(v) = session.vocabulary() else {
        return Ok(crate::vocab::check::none());
    };
    let rec = match query::resolve(&session.conn, id)? {
        Resolved::One(rec) => *rec,
        Resolved::Many(found) => return Ok(crate::vocab::row::ambiguous(session, id, &found)),
        Resolved::None => return crate::vocab::row::unknown(session, "unresolved-id", id, &[]),
    };
    let Some((_, life, ns)) = named(v, &rec) else {
        let note = format!(
            "{} has no lifecycle: its kind or relation names none, or did not read, so what it may become cannot be told",
            rec.id
        );
        return Ok(unknown("no-lifecycle", note));
    };
    let Owner::Read(hit) = owner(&v.lifecycles, &ns, &life) else {
        let note = format!(
            "lifecycle {life} is not declared or did not read, so the steps of {} cannot be told",
            rec.id
        );
        return Ok(unknown("lifecycle-unread", note));
    };
    let l = hit.decl;
    let from = rec.status.clone().unwrap_or_default();
    if !l.states.contains(&from) {
        let note = format!(
            "{} is {from:?}, which is not a state of lifecycle {} ({}): the steps from it cannot be told",
            rec.id,
            l.name,
            l.states.join(", ")
        );
        return Ok(unknown("state-off-table", note));
    }
    let s = SetStatus {
        target: rec.id.clone(),
        run: run.map(str::to_owned),
        repo: repo.map(Path::to_path_buf),
        ..SetStatus::default()
    };
    let mut answer = Answer::default();
    let pair =
        |list: &[(String, String)], to: &str| list.iter().any(|(a, b)| *a == from && b == to);
    for to in &l.states {
        let way = way_of(
            l.finals.contains(&from),
            *to == from,
            pair(&l.edges, to),
            pair(&l.past, to),
        );
        if takes(way) {
            answer
                .rows
                .push(step((session, &rec, &s, cwd), &hit, (&from, to), way));
            let spelled = gated::of(l, &from, to).and_then(gated::spelling);
            answer.notes.extend(spelled);
        }
    }
    answer.counts.push(("steps", answer.rows.len()));
    let at = format!(
        "{} is {from} in lifecycle {} ({})",
        rec.id, l.name, l.at.path
    );
    answer.notes.insert(0, at);
    if answer.rows.is_empty() {
        answer.notes.push(match l.finals.contains(&from) {
            true => format!("{from} is final: nothing leaves it"),
            false => format!("lifecycle {} lists no change from {from}", l.name),
        });
    }
    Ok(answer)
}
