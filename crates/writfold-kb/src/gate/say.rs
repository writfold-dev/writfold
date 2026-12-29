//! `gate attest <id>` and `gate waive <id>`: record a statement about a
//! gate on the current subject ([`super::statement`]). An attestation is
//! accepted only by an `attested` gate, which runs no command; a waiver,
//! which needs a reason, may set aside any gate. Neither makes a gate
//! `satisfied`: they stand as `attested` and `waived`, and stop standing
//! when the gate's definition or the content in its scope moves.
use super::statement::{self, Kind, Statement};
use super::status::Filings;
use super::{def, run, status, subject};
use crate::emit::Answers as _;
use crate::emit::{Answer, Output};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::unique;
use crate::{runs, time};
use writfold_core::gate::Standing;

/// One statement to record about a gate.
#[derive(Clone, Debug)]
pub struct Say {
    pub kind: Kind,
    pub id: String,
    pub text: String,
    pub by: String,
    pub run: Option<String>,
    pub repo: Option<std::path::PathBuf>,
}

pub(super) fn record(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    say: &Say,
    now: i64,
) -> Result<Output> {
    let flag = match say.kind {
        Kind::Attested => "--statement",
        Kind::Waived | Kind::Withdrawn => "--reason",
    };
    let text = statement::check_text(flag, &say.text)?;
    let by = statement::check_text("--by", &say.by)?;
    let session = Session::open(ws, Some(tool), false, now)?;
    let rec = super::target(&session, say.run.as_deref())?;
    if runs::state(&session, &rec) == "closed" {
        return Err(KbError::Refused(format!("run {} is closed", rec.id)));
    }
    let subject =
        super::locate(&session, &rec, say.repo.as_deref(), &request.cwd)?.ok_or_else(|| {
            KbError::Refused("no subject repository: run inside one, or pass --repo DIR".into())
        })?;
    let definition = def::find_repository(&ws.root, Some(&subject.top), &say.id)?;
    refuse(say, &definition, &subject, &rec.id)?;
    // A run-record gate's statement binds the run-record digest it is judged by.
    let window = definition
        .run_record()
        .then(|| run::Window::read(&session, &rec))
        .transpose()?;
    drop(session);
    let git = tool.admit()?;
    let patterns = definition.patterns();
    let wanted = |p: &str| subject.matches(&patterns, p);
    let mut snapshot = subject::snapshot(&git, &subject, &wanted)?;
    snapshot.attach(&git, ws, patterns.iter().copied());
    let mut scoped = snapshot.scoped(&patterns);
    let mut ops = Vec::new();
    if let Some(window) = window {
        scoped.digest = window.digest();
        ops.push(window.guard);
    } else {
        super::repos::readable(&scoped.digest, &patterns)?;
    }
    let filed = statement::filed(&ws.root, &runs::dir(&rec), &rec.id);
    let said = Statement {
        kind: say.kind,
        obligation: say.id.clone(),
        run: rec.id.clone(),
        subject: subject.name.clone(),
        commit: Some(snapshot.commit.as_str().to_owned()),
        content: scoped.digest.clone(),
        form: Some(subject::FORM),
        definition: definition.digest.clone(),
        text,
        by,
        session: ws.seat.session.clone(),
        recorded: time::stamp(now),
        seq: statement::next_seq(&filed, &say.id),
        saw: None,
        author: Some(crate::author::Stamp::for_workspace(ws)),
    };
    let bytes = statement::bytes(&super::saw::stamped(&filed, said));
    let path = format!(
        "{}/{}/{}-{}.json",
        runs::dir(&rec),
        statement::DIR,
        say.id,
        unique(now, &say.id)
    );
    run::publish(ws, probe, (&path, bytes), ops)?;
    answer(
        ws,
        tool,
        request,
        (&rec, &subject),
        (say, &definition),
        &path,
        now,
    )
}

/// The statements a gate's class or policy refuses.
fn refuse(
    say: &Say,
    definition: &def::Definition,
    subject: &subject::Subject,
    run: &str,
) -> Result<()> {
    let refused = if say.kind == Kind::Attested && definition.is_checklist() {
        format!(
            "gate {} is a checklist: record each item with gate cover {} <item> supported REF…|not-applicable --reason TEXT --by WHO {} (gate waive sets the whole gate aside)",
            say.id,
            say.id,
            crate::emit::run_arg(run)
        )
    } else if say.kind == Kind::Waived && !definition.policy().waived {
        super::policy::no_waiver(definition, subject, run)
    } else if say.kind == Kind::Attested && !definition.attested() {
        format!(
            "gate {} is a {} check: only a passing gate run satisfies it (gate waive sets it aside, with a reason)",
            say.id, definition.class
        )
    } else {
        return Ok(());
    };
    Err(KbError::Refused(refused))
}

fn answer(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    (rec, subject): (&crate::index::query::Rec, &subject::Subject),
    (say, definition): (&Say, &def::Definition),
    path: &str,
    now: i64,
) -> Result<Output> {
    let session = Session::open(ws, Some(tool), false, now)?;
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| KbError::Refused("gates need Git".into()))?;
    let mut filings = Filings::read(&ws.root, &runs::dir(rec), &rec.id);
    let mut notes = Vec::new();
    if definition.run_record() || definition.is_checklist() {
        match crate::plan::owed(&session, rec) {
            Ok(owed) => filings.owed.records = owed.records,
            // A checklist waiver binds repository content, but its items can
            // cite run-record evidence. Never substitute the whole run.
            Err(e) if definition.is_checklist() => {
                notes.push(format!("run-record evidence unavailable: {e}"))
            }
            Err(e) => return Err(e),
        }
    }
    let report = status::judge(&session, subject, &filings)?;
    let wanted = match say.kind {
        Kind::Attested => Some(Standing::Attested),
        Kind::Waived => Some(Standing::Waived),
        Kind::Withdrawn => None,
    };
    let own = super::own::staled(ws, subject, &report, (&say.id, wanted), &[path.into()]);
    let mut answer = Answer {
        notes,
        rows: status::rows(git, subject, &report, &filings)?
            .into_iter()
            .filter(|r| r.kind == "gate" && r.id == say.id)
            .collect(),
        ..Answer::default()
    };
    answer.notes.push(format!(
        "recorded {path} ({}: a statement, not a check)",
        say.kind.name()
    ));
    if own {
        answer.notes.push(super::own::NOTE.into());
    }
    answer
        .notes
        .push("written to the KB work tree; commit it to share it".into());
    let verb = match say.kind {
        Kind::Attested => "gate-attest",
        Kind::Waived => "gate-waive",
        Kind::Withdrawn => "gate-withdraw",
    };
    let frame = super::frame(request, verb, vec![say.id.clone(), rec.id.clone()]);
    session.emit(&answer, &frame)
}
