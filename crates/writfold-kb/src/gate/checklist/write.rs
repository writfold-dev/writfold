//! `gate cover <gate> <item> supported REF… | unsupported --reason TEXT |
//! not-applicable --reason TEXT`, with `--by WHO`: record one cover row
//! ([`super::cover`]) about one item of a checklist gate on the current
//! subject. Every reference of a `supported` row is grounded now
//! ([`crate::gate::ground`]), against the same gates a later read grounds
//! it against; one that is not is refused, so a row never starts out
//! false. An `unsupported` or `not-applicable` row gives a reason and may
//! also cite observations of this run (`runs/<run>/observed/…`, any
//! status), to record that someone looked; nothing else.
//! The batch form ([`super::batch`]) records several rows through
//! the same plan ([`record_all`]): one snapshot, all rows or none.
use super::cover::{self, Cited};
use crate::emit::Answers as _;
use crate::emit::{Answer, Output};
use crate::error::{KbError, Result};
use crate::gate::ground::{self, Context};
use crate::gate::statement::check_text;
use crate::gate::status::{self, Filings};
use crate::gate::{def, subject};
use crate::index::query::Rec;
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::{Op, unique};
use crate::{runs, time};
use writfold_core::checklist::Outcome;
use writfold_core::grounding::Grounding;

/// One cover row to record.
#[derive(Clone, Debug)]
pub struct Cover {
    pub gate: String,
    pub item: String,
    pub outcome: Outcome,
    /// The references a `supported` row cites; for the other outcomes,
    /// observations of this run only.
    pub references: Vec<String>,
    pub reason: Option<String>,
    pub note: Option<String>,
    pub by: String,
    pub run: Option<String>,
    pub repo: Option<std::path::PathBuf>,
}

/// The arguments each outcome takes: references for `supported`, a
/// reason for the others (whose references, if any, [`observations`]
/// checks).
fn shaped(c: &Cover) -> Result<(Option<String>, Option<String>)> {
    let reason = c
        .reason
        .as_deref()
        .map(|r| check_text("--reason", r))
        .transpose()?;
    let note = c
        .note
        .as_deref()
        .map(|n| check_text("--note", n))
        .transpose()?;
    match (c.outcome, &reason, c.references.is_empty()) {
        (Outcome::Supported, None, false) => Ok((None, note)),
        (Outcome::NoneFound, Some(_), true) => Err(KbError::Usage(
            "gate cover … none-found cites at least one look that found nothing (an observation of this run with status no-data or not-found) and gives --reason".into(),
        )),
        (Outcome::Supported, Some(_), _) => Err(KbError::Usage(
            "gate cover … supported cites references; --reason is for unsupported and not-applicable".into(),
        )),
        (Outcome::Supported, None, true) => Err(KbError::Usage(
            "gate cover … supported needs at least one reference (REF…)".into(),
        )),
        (_, None, _) => Err(KbError::Usage(format!(
            "gate cover … {} needs --reason TEXT",
            c.outcome.name()
        ))),
        (_, Some(_), _) => Ok((reason, note)),
    }
}

/// Ground every reference, refusing the first that is not grounded.
fn grounded(cx: &Context<'_, '_>, references: &[String]) -> Result<Vec<Cited>> {
    let mut out = Vec::new();
    for reference in references {
        let r = ground::resolve(cx, reference)?;
        if r.grounding == Grounding::Ungrounded {
            return Err(KbError::Refused(format!(
                "reference {reference:?} is not grounded ({}): a cover row cites only evidence that stands now (a waiver is never evidence)",
                r.standing
            )));
        }
        out.push(Cited {
            reference: reference.clone(),
            grounding: r.grounding,
            standing: r.standing,
            path: r.path,
        });
    }
    Ok(out)
}

/// The references of an `unsupported` or `not-applicable` row: each must
/// be a readable observation of this run, whatever its status. They are
/// recorded as resolved now and never ground the item.
fn observations(cx: &Context<'_, '_>, c: &Cover) -> Result<Vec<Cited>> {
    let mut out = Vec::new();
    for reference in &c.references {
        let r = ground::resolve(cx, reference)?;
        let observed = r.path.as_deref().is_some_and(|p| {
            p.strip_prefix(&format!("{}/observed/", cx.run_dir))
                .is_some_and(|name| !name.contains('/'))
        });
        if !observed || matches!(r.standing.as_str(), "not-a-valid-observation" | "not-here") {
            return Err(KbError::Refused(format!(
                "gate cover … {} takes a reason, not references other than observations of this run: {reference:?} is not one (runs/<run>/observed/…)",
                c.outcome.name()
            )));
        }
        out.push(Cited {
            reference: reference.clone(),
            grounding: r.grounding,
            standing: r.standing,
            path: r.path,
        });
    }
    Ok(out)
}

/// The checklist definition of `c.gate` on `subject`, refusing any other
/// class.
fn definition(ws: &Workspace, subject: &subject::Subject, c: &Cover) -> Result<def::Definition> {
    let d = def::find_repository(&ws.root, Some(&subject.top), &c.gate)?;
    if d.checklist.is_none() {
        return Err(KbError::Refused(format!(
            "gate {} is a {} gate: gate cover records items of checklist gates",
            c.gate, d.class
        )));
    }
    Ok(d)
}

/// Refuse an item the checklist does not declare.
fn item(d: &def::Definition, c: &Cover) -> Result<()> {
    let Some(spec) = d.checklist.as_ref() else {
        return Err(KbError::Refused(format!(
            "gate {} is not a checklist",
            c.gate
        )));
    };
    if spec.generated.as_ref().is_some_and(|g| g.blocks) {
        return super::blocks::allowed(c);
    }
    if let Some(found) = spec.item(&c.item) {
        return super::looks::allowed(d, found, c.outcome);
    }
    if spec.item(&c.item).is_none() {
        let ids: Vec<&str> = spec.items.iter().map(|i| i.id.as_str()).collect();
        return Err(KbError::Refused(format!(
            "gate {} has no item {}: its items are {}",
            c.gate,
            c.item,
            ids.join(", ")
        )));
    }
    Ok(())
}

/// Turns an error about the row at an index into one that names it.
pub(super) type Blame<'a> = &'a dyn Fn(usize, KbError) -> KbError;

/// Causal heads among existing rows of the same gate, item and repo that are
/// about the same bytes as the row being written (#1818).
fn cover_saw(
    rows: &[(&super::Filed, &cover::Cover)],
    definition: &str,
    content: &str,
    unit: Option<&[String; 3]>,
) -> Vec<String> {
    let series: Vec<(&str, u64, Option<&[String]>, bool)> = rows
        .iter()
        .map(|(f, r)| {
            let same = r.definition == definition
                && r.content == content
                && r.form == crate::gate::subject::FORM
                && r.unit.as_ref() == unit;
            (f.name.as_str(), r.seq, r.saw.as_deref(), same)
        })
        .collect();
    crate::gate::saw::heads_about(&series, false)
}

/// Build one cover row's bytes from `c` on the prepared snapshot.
fn one_row(
    cx: &Context<'_, '_>,
    observed: &[crate::observe::Filed],
    (d, universe): (&def::Definition, Option<&super::generated::Universe>),
    (commit, content, now): (&str, &str, i64),
    c: &Cover,
) -> Result<Vec<u8>> {
    item(d, c)?;
    let (reason, note) = shaped(c)?;
    let by = check_text("--by", &c.by)?;
    let evidence = match c.outcome {
        Outcome::Supported => grounded(cx, &c.references)?,
        Outcome::NoneFound => super::looks::recorded(cx, &c.references)?,
        _ => observations(cx, c)?,
    };
    if matches!(c.outcome, Outcome::Supported | Outcome::NoneFound) {
        let looks = super::bound::Looks {
            observed,
            root: &cx.session.ws.root,
        };
        super::bound::require(&looks, d, (&c.item, c.outcome), &evidence)?;
    }
    let rows = super::rows_of(&cx.filings.covers, &c.gate, &c.item, &cx.subject.name);
    let seq = rows.iter().map(|(_, r)| r.seq).max().unwrap_or(0) + 1;
    let unit = universe.and_then(|u| super::unit::digests(u, &c.item));
    let definition = unit
        .as_ref()
        .map_or_else(|| super::generated::rows_digest(d), |_| d.digest.clone());
    let saw = Some(cover_saw(&rows, &definition, content, unit.as_ref()));
    Ok(cover::bytes(&cover::Cover {
        gate: c.gate.clone(),
        item: c.item.clone(),
        outcome: c.outcome,
        reason,
        note,
        by,
        session: cx.session.ws.seat.session.clone(),
        run: cx.filings.run.clone(),
        repo: cx.subject.name.clone(),
        commit: commit.to_owned(),
        content: content.to_owned(),
        form: crate::gate::subject::FORM,
        definition,
        evidence,
        seq,
        saw,
        recorded: time::stamp(now),
        unit,
        author: Some(crate::author::Stamp::for_workspace(cx.session.ws)),
    }))
}

/// Each row's bytes, in order: every row's evidence grounded against the
/// run's other gates on one subject snapshot, its `seq` one more than the
/// highest of its gate and item. `blame` names the row an error is about.
fn rows(
    session: &Session<'_>,
    (filings, subject): (&Filings, &subject::Subject),
    d: &def::Definition,
    covers: &[Cover],
    (now, blame): (i64, Blame<'_>),
) -> Result<Vec<Vec<u8>>> {
    let (plain, _) = status::judge_plain(session, subject, filings)?;
    // A generated checklist's items and digest come from its scope now.
    let (expanded, universe) = super::generated::expand(&session.ws.root, &plain, d.clone());
    if let Some(why) = universe.as_ref().and_then(|u| u.why.clone()).filter(|_| {
        expanded
            .checklist
            .as_ref()
            .is_some_and(|s| s.items.is_empty())
    }) {
        return Err(KbError::Refused(format!(
            "gate {} has no units: {why}",
            d.id
        )));
    }
    let d = &expanded;
    let cx = Context {
        session,
        subject,
        plain: &plain,
        filings,
        run_dir: &filings.run_dir,
        known: Default::default(),
    };
    let content = plain.snapshot.scoped(&d.patterns()).digest;
    crate::gate::repos::readable(&content, &d.patterns())?;
    let commit = plain.snapshot.commit.as_str();
    let observed = crate::observe::filed(&session.ws.root, &filings.run_dir);
    let mut out = Vec::new();
    for (index, c) in covers.iter().enumerate() {
        let bytes = one_row(
            &cx,
            &observed,
            (d, universe.as_ref()),
            (commit, &content, now),
            c,
        )
        .map_err(|e| blame(index, e))?;
        out.push(bytes);
    }
    Ok(out)
}

pub fn record(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    c: &Cover,
    now: i64,
) -> Result<Output> {
    shaped(c)?;
    check_text("--by", &c.by)?;
    record_all(
        ws,
        tool,
        request,
        probe,
        std::slice::from_ref(c),
        (now, &|_, e| e),
    )
}

/// Record `covers`, all of one gate, run and repository, as one write
/// plan: every row is shaped and grounded on one subject snapshot before
/// any file is written, so one refused row writes nothing.
pub(super) fn record_all(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    covers: &[Cover],
    (now, blame): (i64, Blame<'_>),
) -> Result<Output> {
    let first = covers
        .first()
        .ok_or_else(|| KbError::Refused("no cover rows to record".into()))?;
    let session = Session::open(ws, Some(tool), false, now)?;
    let rec = crate::gate::target(&session, first.run.as_deref())?;
    if runs::state(&session, &rec) == "closed" {
        return Err(KbError::Refused(format!("run {} is closed", rec.id)));
    }
    let subject = crate::gate::locate(&session, &rec, first.repo.as_deref(), &request.cwd)?
        .ok_or_else(|| {
            KbError::Refused("no subject repository: run inside one, or pass --repo DIR".into())
        })?;
    let d = definition(ws, &subject, first)?;
    let filings = Filings::for_run(&session, &rec)?;
    let bytes = rows(&session, (&filings, &subject), &d, covers, (now, blame))?;
    drop(session);
    let mut ops = vec![crate::plan::recheck::epoch_guard(
        &filings.run_dir,
        &rec.id,
        filings.owed.tip.as_deref(),
    )];
    let mut paths = Vec::new();
    for (c, bytes) in covers.iter().zip(bytes) {
        let path = format!(
            "{}/{}/{}.{}-{}.json",
            runs::dir(&rec),
            cover::DIR,
            c.gate,
            cover::file_item(&c.item),
            unique(now, &format!("{}.{}", c.gate, c.item))
        );
        paths.push(path.clone());
        ops.push(Op::Create { path, bytes });
    }
    let state = ws
        .repo
        .as_ref()
        .map(|r| r.git_dir.join("writfold"))
        .ok_or_else(|| KbError::Refused("gates need a KB under Git".into()))?;
    crate::write::apply(ws, &state, "gate cover", &ops, probe)?;
    answer(ws, tool, request, (&rec, &subject), (covers, &paths), now)
}

fn answer(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    (rec, subject): (&Rec, &subject::Subject),
    (covers, paths): (&[Cover], &[String]),
    now: i64,
) -> Result<Output> {
    let session = Session::open(ws, Some(tool), false, now)?;
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| KbError::Refused("gates need Git".into()))?;
    let gate = covers.first().map(|c| c.gate.clone()).unwrap_or_default();
    let mut filings = Filings::for_run(&session, rec)?;
    filings.owed.gates = None;
    let report = status::judge(&session, subject, &filings)?;
    let mut answer = Answer {
        rows: status::rows(git, subject, &report, &filings)?
            .into_iter()
            .filter(|r| r.kind == "gate" && r.id == gate)
            .collect(),
        ..Answer::default()
    };
    answer.notes.extend(report.recorded_note());
    if crate::gate::own::staled(ws, subject, &report, (&gate, None), paths) {
        answer.notes.push(crate::gate::own::NOTE.into());
    }
    for (c, path) in covers.iter().zip(paths) {
        answer.notes.push(format!(
            "recorded {path} ({} {}: a judgement with checked evidence, not a check)",
            c.item,
            c.outcome.name()
        ));
    }
    answer
        .notes
        .push("written to the KB work tree; commit it to share it".into());
    let frame = crate::gate::frame(request, "gate-cover", vec![gate, rec.id.clone()]);
    session.emit(&answer, &frame)
}
