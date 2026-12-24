//! `gate attest <id>` and `gate waive <id>`: record a statement about a
//! gate on the current subject ([`super::statement`]). An attestation is
//! accepted only by an `attested` gate, which runs no command; a waiver,
//! which needs a reason, may set aside any gate. Neither makes a gate
//! `satisfied`: they stand as `attested` and `waived`, and stop standing
//! when the gate's definition or the content in its scope moves.
use super::about::{self, Asked, Values};
use super::statement::{self, Kind, Statement};
use super::status::Filings;
use super::{def, run, status, subject};
use crate::Request;
use crate::emit::{Answer, Output};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::unique;
use crate::{runs, time};
use writfold_core::gate::Standing;

/// One statement to record about a gate: `gate attest`, `gate waive` or
/// `gate withdraw`.
#[derive(Clone, Debug)]
pub struct Say {
    pub kind: Kind,
    pub id: String,
    pub text: String,
    pub by: String,
    pub run: Option<String>,
    pub repo: Option<std::path::PathBuf>,
    /// `--about NAME=VALUE`, as given (#1215).
    pub about: Vec<String>,
}

pub(super) fn record(
    ws: &Workspace,
    tool: &GitTool,
    request: &Request,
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
    let (about, seen) = named(&session, (say, &definition), (&rec, &subject))?;
    // A run-record gate's statement binds the run-record digest it is judged by.
    let window = definition
        .run_record()
        .then(|| run::Window::read(&session, &rec))
        .transpose()?;
    drop(session);
    let git = tool.admit()?;
    let patterns = definition.patterns();
    let wanted = |p: &str| writfold_core::scope::in_scope(&patterns, p);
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
    let bytes = statement::bytes(&Statement {
        kind: say.kind,
        obligation: say.id.clone(),
        run: rec.id.clone(),
        subject: subject.name.clone(),
        commit: Some(snapshot.commit.as_str().to_owned()),
        content: scoped.digest.clone(),
        definition: definition.digest.clone(),
        text,
        by,
        session: ws.seat.session.clone(),
        recorded: time::stamp(now),
        seq: statement::next_seq(
            &statement::filed(&ws.root, &runs::dir(&rec), &rec.id),
            &say.id,
        ),
        about: about.clone(),
        seen,
    });
    let path = format!(
        "{}/{}/{}-{}.json",
        runs::dir(&rec),
        statement::DIR,
        say.id,
        unique(now, &say.id)
    );
    run::publish(ws, request, (&path, bytes), ops)?;
    answer(
        ws,
        tool,
        request,
        (&rec, &subject),
        (say, &definition, about),
        &path,
        now,
    )
}

/// The subject a waiver or a withdrawal is about and, for a withdrawal, the
/// digests of the subject's receipts; or why it is refused (#1215).
fn named(
    session: &Session<'_>,
    (say, definition): (&Say, &def::Definition),
    (rec, subject): (&crate::index::query::Rec, &subject::Subject),
) -> Result<(Option<Values>, Vec<String>)> {
    let verb = match say.kind {
        Kind::Attested => return Ok((None, Vec::new())),
        Kind::Waived => "waive",
        Kind::Withdrawn => "withdraw",
    };
    let Some(values) = about::stated(definition, &say.about, verb)? else {
        return Ok((None, Vec::new()));
    };
    let mut filings = Filings::read(&session.ws.root, &runs::dir(rec), &rec.id);
    filings.asked = Asked::one(&say.id, values.clone());
    let report = status::judge(session, subject, &filings)?;
    let group = (report.gates.iter())
        .find(|j| j.definition.id == say.id)
        .and_then(|j| j.subjects.as_ref())
        .and_then(|s| s.named.and_then(|i| s.groups.get(i)));
    let label = about::label(definition, &values);
    if say.kind == Kind::Waived {
        if group.is_some_and(|g| g.withdrawn.is_some()) {
            return Err(KbError::Refused(format!(
                "gate {} about {label} is withdrawn: run it again, or leave it withdrawn",
                say.id
            )));
        }
        return Ok((Some(values), Vec::new()));
    }
    if group.is_none() {
        return Err(KbError::Refused(format!(
            "run {} holds no receipt or waiver of gate {} about {label}: nothing to withdraw",
            rec.id, say.id
        )));
    }
    let wanted = about::subject_digest(definition, Some(&values));
    let seen = (filings.valid(&subject.name).into_iter())
        .filter(|(_, r)| {
            r.gate == say.id && about::subject_digest(definition, r.about.as_ref()) == wanted
        })
        .map(|(_, r)| r.digest.clone())
        .collect();
    Ok((Some(values), seen))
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
    request: &Request,
    (rec, subject): (&crate::index::query::Rec, &subject::Subject),
    (say, definition, about): (&Say, &def::Definition, Option<Values>),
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
    if let Some(values) = about {
        filings.asked = Asked::one(&say.id, values);
    }
    let report = status::judge(&session, subject, &filings)?;
    let wanted = match say.kind {
        Kind::Attested => Standing::Attested,
        Kind::Waived | Kind::Withdrawn => Standing::Waived,
    };
    // A withdrawal meets nothing, so it has no standing that could move.
    let own = say.kind != Kind::Withdrawn
        && super::own::staled(
            ws,
            subject,
            &report,
            (&say.id, Some(wanted)),
            &[path.into()],
        );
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
