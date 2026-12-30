//! The ordinary and detailed plan status projections.
use super::{Loaded, detail, disorder, judge, moved, show, template};
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::runs;
use crate::session::Session;

/// The `plan status` answer.
pub(super) fn status(session: &Session<'_>, loaded: &Loaded, gates: bool) -> Result<Answer> {
    let graph = &loaded.graph;
    let judged = match &loaded.subject {
        Some(subject) if gates => Some(judge::steps_detailed(
            session,
            &runs::dir(&loaded.rec),
            &loaded.rec.id,
            graph,
            subject,
            &loaded.records,
        )?),
        _ => loaded.judged(session)?,
    };
    Ok(shaped(session, loaded, judged.as_deref(), gates))
}

/// The answer over gates that were judged, or `None`: also what a screen
/// takes its rows' standings and flags from ([`super::view`]).
pub(super) fn shaped(
    session: &Session<'_>,
    loaded: &Loaded,
    judged: Option<&[Vec<judge::Gate>]>,
    gates: bool,
) -> Answer {
    let mut answer = Answer::default();
    let graph = &loaded.graph;
    if !graph.planned() {
        answer.unknown = Some("no-plan");
        answer.notes.push(format!(
            "run {} has no plan: writfold kb plan set <template> {} (templates in {}/)",
            loaded.rec.id,
            crate::emit::run_arg(&loaded.rec.id),
            template::DIR
        ));
    }
    if graph.part.is_part() {
        answer.partial = true;
        answer.flagged = true;
        answer.words.push(("reason", "plan-part".into()));
        answer.notes.push(graph.part.refusal(&loaded.rec.id));
    } else if graph.tip.is_some() && !graph.pinned {
        answer.notes.push("an interrupted splice is pending; retry the same plan use or plan again before closing this step".into());
    }
    if judged.is_none() && graph.planned() {
        answer
            .notes
            .push("no subject repository here: gates are not judged; pass --repo DIR".into());
    }
    answer.rows = show::rows(graph, judged, &loaded.moved, &loaded.rec.id);
    let disorder = disorder::find(graph);
    disorder.mark(&mut answer.rows);
    let count = |status: &str| {
        answer
            .rows
            .iter()
            .filter(|r| r.status.as_deref() == Some(status))
            .count()
    };
    let stale = answer
        .rows
        .iter()
        .filter(|r| r.flags.iter().any(|f| f == "stale"))
        .count();
    let flagged = |flag: &str| {
        answer
            .rows
            .iter()
            .filter(|r| r.flags.iter().any(|f| f == flag))
            .count()
    };
    let moved = flagged("template-moved");
    let failed = answer
        .rows
        .iter()
        .filter(|r| r.flags.iter().any(|f| f.starts_with("failed:")))
        .count();
    answer.counts = vec![
        ("steps", graph.steps.len()),
        ("done", graph.done_count()),
        ("skipped", count("skipped")),
        ("stale", stale),
        ("moved", moved),
        ("invalid", graph.invalid.len()),
    ];
    if failed > 0 {
        answer.counts.push(("failed", failed));
    }
    if graph.planned() {
        history(&mut answer, graph);
    }
    policy(&mut answer, session, loaded, judged);
    if gates {
        detail::add(&mut answer, graph, judged);
    }
    if disorder.count() > 0 {
        answer.counts.push(("disorder", disorder.count()));
    }
    super::show_loop::counts(&mut answer, graph);
    notes(&mut answer, loaded);
    answer.notes.extend(disorder.notes);
    answer
}

/// A revision describes the open paths at its own cut, not today's suffix.
pub(super) fn revised(path: &str, revision: &super::revision::Revision, before: &[String]) -> Row {
    use serde_json::json;
    let detail = |label, text| More {
        label,
        text,
        ..More::default()
    };
    Row {
        kind: "revision",
        id: revision.digest.clone(),
        status: Some("revised".into()),
        text: format!(
            "{} (by {}) {}",
            revision.recorded, revision.by, revision.reason
        ),
        path: Some(path.into()),
        line: Some(1),
        section: Some("plan"),
        more: vec![
            detail("parent", revision.parent.clone()),
            detail("before", before.join(", ")),
            detail("after", revision.steps.join(", ")),
        ],
        extra: vec![
            ("recorded", json!(revision.recorded)),
            ("by", json!(revision.by)),
            ("reason", json!(revision.reason)),
            ("parent", json!(revision.parent)),
            ("before", json!(before)),
            ("after", json!(revision.steps)),
        ],
        ..Row::default()
    }
}

fn history(answer: &mut Answer, graph: &super::fold::Graph) {
    if let Some(parent) = &graph.parent {
        answer.words.push(("parent", parent.clone()));
    }
    for (path, revision, before) in &graph.revisions {
        answer.rows.push(revised(path, revision, before));
    }
}

fn notes(answer: &mut Answer, loaded: &Loaded) {
    let graph = &loaded.graph;
    let spliced: Vec<String> = graph
        .splices
        .iter()
        .map(|(_, s, t)| {
            let under = match s.parent.as_str() {
                "" => String::new(),
                parent => format!(" under {parent}"),
            };
            let short = moved::short(&s.digest);
            format!("{} @{short}{under} from {}", t.name, s.source)
        })
        .collect();
    if !spliced.is_empty() {
        answer.notes.push(format!(
            "plan {}; steps are derived from runs/{}/plan/ on every read, never stored",
            spliced.join(", "),
            loaded.rec.id
        ));
    }
    answer
        .notes
        .extend(loaded.moved.iter().map(moved::Moved::note));
}

/// Flag the steps whose pinned gate moved (`!policy-moved`, with why) and
/// the open steps the pin locks (`!locked`).
fn policy_rows(answer: &mut Answer, loaded: &Loaded, drift: &super::drift::Drift) {
    for (i, why) in &drift.steps {
        if let Some(row) = answer.rows.get_mut(*i) {
            if !row.flags.iter().any(|f| f == "policy-moved") {
                row.flags.push("policy-moved".into());
            }
            row.more.push(crate::emit::More {
                label: "why",
                text: why.clone(),
                ..crate::emit::More::default()
            });
        }
    }
    for (i, step) in loaded.graph.steps.iter().enumerate() {
        if let (true, false, Some(row)) = (step.locked, step.closed(), answer.rows.get_mut(i)) {
            row.flags.push("locked".into());
            row.extra.push(("locked", serde_json::json!(true)));
        }
    }
}

/// The plan's summary, from its steps, the run's state and its drift.
pub(crate) fn ended(
    session: &Session<'_>,
    loaded: &Loaded,
    judged: Option<&[Vec<judge::Gate>]>,
    drift: &super::drift::Drift,
) -> super::summary::Ended {
    decided(session, loaded, judged, drift).0
}

/// [`ended`], with the kernel's word and how each step closed.
pub(crate) fn decided(
    session: &Session<'_>,
    loaded: &Loaded,
    judged: Option<&[Vec<judge::Gate>]>,
    drift: &super::drift::Drift,
) -> (
    super::summary::Ended,
    writfold_core::policy::Summary,
    Vec<writfold_core::policy::Close>,
) {
    let (e, summary, closes, _) = decided_facts(session, loaded, judged, drift);
    (e, summary, closes)
}

/// [`decided`], also returning the kernel [`writfold_core::policy::Facts`]
/// for [`super::goal_check`] (#1652).
pub(crate) fn decided_facts(
    session: &Session<'_>,
    loaded: &Loaded,
    judged: Option<&[Vec<judge::Gate>]>,
    drift: &super::drift::Drift,
) -> (
    super::summary::Ended,
    writfold_core::policy::Summary,
    Vec<writfold_core::policy::Close>,
    writfold_core::policy::Facts,
) {
    let repo = (loaded.subject.as_ref()).map(|s| (s.top.as_path(), s.name.as_str()));
    let mut names: Vec<String> = Vec::new();
    if let Ok(r) = super::required::find(&session.ws.root, repo) {
        names.extend(r.start.into_iter().chain(r.end));
    }
    let pinned = super::pin::required_in_force(&drift.pins);
    for name in pinned.iter().flat_map(|(_, r)| &r.unskippable) {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let present = super::summary::required_present(&loaded.graph, &names);
    let closed = runs::state(session, &loaded.rec) == "closed";
    super::summary::decide_facts(&loaded.graph, judged, (drift, closed), &present)
}

/// The final `plan:` row of `plan status`.
fn summary_row(
    loaded: &Loaded,
    ended: &super::summary::Ended,
    (drift, closed): (&super::drift::Drift, Option<String>),
) -> crate::emit::Row {
    let text = match ended.word {
        "incomplete" | "closed-incomplete" => {
            let at = loaded.graph.current().map_or(0, |i| i + 1);
            let closed = match (ended.word, closed) {
                ("closed-incomplete", Some(c)) => format!("; closed {c}"),
                _ => String::new(),
            };
            format!("step {at}/{} open; {}{closed}", ended.steps, ended.counts())
        }
        _ => format!("{}; policy={}", ended.counts(), drift.word),
    };
    crate::emit::Row {
        kind: "plan",
        id: ended.shown(),
        text,
        path: Some(format!("{}/plan/", runs::dir(&loaded.rec))),
        section: Some("plan"),
        extra: ended.keys(),
        more: super::repin::lines(&drift.pins),
        ..crate::emit::Row::default()
    }
}

/// The policy parts of `plan status`: drift and lock flags, the summary
/// row, and the trailer's `policy=`, `summary=` and `repinned=`.
fn policy(
    answer: &mut Answer,
    session: &Session<'_>,
    loaded: &Loaded,
    judged: Option<&[Vec<judge::Gate>]>,
) {
    let drift = super::drift::judge(&session.ws.root, loaded);
    policy_rows(answer, loaded, &drift);
    if !loaded.graph.planned() {
        return;
    }
    let ended = ended(session, loaded, judged, &drift);
    let closed = super::closed_note(session, &loaded.rec);
    answer
        .rows
        .push(summary_row(loaded, &ended, (&drift, closed)));
    answer.words.push(("policy", drift.word.into()));
    answer.words.push(("summary", ended.word.into()));
    answer.trailer_json.extend(ended.keys());
    let repins = drift.pins.iter().filter(|p| p.kind == "repin").count();
    answer.counts.push(("repinned", repins));
    answer.flagged |= drift.moved() || ended.flagged();
    answer.notes.extend(drift.note());
}

#[cfg(test)]
mod tests {
    use super::{Answer, history};
    use crate::emit::render_row;
    use crate::plan::{fold::Graph, revision::Revision, timeline};

    #[test]
    fn current_parent_is_not_the_revision_or_its_historical_parent() -> Result<(), String> {
        let old = format!("sha256:{}", "a".repeat(64));
        let current = format!("sha256:{}", "c".repeat(64));
        let path = format!("runs/r/plan/revise-{}.json", "b".repeat(64));
        let revision = Revision {
            digest: format!("sha256:{}", "b".repeat(64)),
            previous: None,
            parent: old.clone(),
            policy: 1,
            steps: vec!["work#1/test".into(), "work#1/fix".into()],
            recorded: "2026-12-15T00:00:00Z".into(),
            reason: "Reproduce the failure".into(),
            by: "reviewer".into(),
            author: None,
        };
        let before = vec!["work#1/fix".into(), "work#1/test".into()];
        let mut graph = Graph {
            parent: Some(current.clone()),
            revisions: vec![(path.clone(), revision, before)],
            ..Graph::default()
        };
        let mut answer = Answer::default();
        history(&mut answer, &graph);
        assert_eq!(answer.words, [("parent", current)]);
        let text = render_row(answer.rows.first().ok_or("no revision")?);
        assert!(
            text.contains("[revised] 2026-12-15T00:00:00Z (by reviewer) Reproduce the failure")
        );
        assert!(text.contains(&format!("@{path}:1")));
        assert!(text.contains(&format!("parent: {old}")));
        assert!(text.contains("before: work#1/fix, work#1/test"));
        assert!(text.contains("after: work#1/test, work#1/fix"));
        let events = timeline::rows(&graph);
        let (stamp, source, row) = events.first().ok_or("no timeline event")?;
        assert_eq!(stamp, "2026-12-15T00:00:00Z");
        assert_eq!(source, &path);
        assert_eq!(render_row(row), text);
        graph.obstruction = Some("fork".into());
        assert!(timeline::rows(&graph).is_empty());
        Ok(())
    }
}
