//! One fold supplies both the run-record window and its publication guard.
use super::{Done, Target, answer, name, publish, seen};
use crate::emit::Output;
use crate::error::Result;
use crate::gate::receipt::{self, Facts};
use crate::gate::{exec, subject};
use crate::index::query::Rec;
use crate::plan::event::Baseline;
use crate::plan::{self, recheck, records};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::Op;
use crate::{place::Place, runs, time};
use writfold_core::gate::outcome;

pub(in crate::gate) struct Window {
    records: records::Records,
    begin: Option<Baseline>,
    end: Baseline,
    saw: Option<records::SawWindow>,
    pub(in crate::gate) guard: Op,
}

impl Window {
    pub(in crate::gate) fn read(session: &Session<'_>, rec: &Rec) -> Result<Self> {
        let dir = runs::dir(rec);
        let graph = plan::fold::read(&session.ws.root, &dir, &rec.id);
        graph.resolved()?;
        let guard = recheck::epoch_guard(&dir, &rec.id, graph.tip.as_deref());
        let records = records::observe(session, rec)?;
        let (begin, end) = plan::window(&graph, &records);
        let saw = plan::saw_window(&graph);
        Ok(Self {
            records,
            begin,
            end,
            saw,
            guard,
        })
    }

    pub(in crate::gate) fn digest(&self) -> String {
        records::digest_for(
            self.begin.as_ref(),
            &self.end,
            self.saw.as_ref(),
            &self.records,
        )
    }
}

/// A run-record gate: evaluate its requirements over the window and record
/// the verdict as a receipt bound to the window's run-record digest. No
/// command runs; a pass is exit 0, a miss exit 1 with its findings.
pub(super) fn record(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    t: &Target<'_>,
    window: Window,
    now: i64,
) -> Result<Output> {
    let verdict = records::evaluate_for(
        &t.definition.require,
        window.begin.as_ref(),
        &window.end,
        window.saw.as_ref(),
        &window.records,
    );
    let git = tool.admit()?;
    let head = subject::snapshot(&git, t.subject, &|_| false)?;
    let code = if verdict.pass { 0 } else { 1 };
    let empty = || writfold_runtime::process::Tail {
        bytes: Vec::new(),
        total: 0,
    };
    let evaluation = exec::Evaluation {
        ending: writfold_core::gate::Ending::Exited(code),
        exit_code: Some(code),
        signal: None,
        timed_out: false,
        error: None,
        contained: None,
        duration_ms: 0,
        stdout: empty(),
        stderr: empty(),
    };
    let scoped = subject::Scoped {
        digest: window.digest(),
        paths: verdict.evidence,
        dirty: 0,
        dirty_digest: None,
    };
    let stem = name(&t.definition.id, now);
    let path = format!("{}/{}/{stem}.json", runs::dir(t.rec), receipt::DIR);
    let bytes = receipt::bytes(&Facts {
        definition: t.definition,
        run: &t.rec.id,
        repo: &t.subject.name,
        repository_key: None,
        commit: head.commit.as_str(),
        scoped: &scoped,
        evaluation: &evaluation,
        subject_moved: false,
        recorded: &time::stamp(now),
        seq: t.seq,
        kept: None,
        record: None,
        premises: t.premises,
        base: None,
        declarations: None,
        saw: &seen(&ws.root, t, &scoped.digest),
    });
    publish(ws, probe, (&path, bytes), vec![window.guard])?;
    let mut notes: Vec<String> = verdict.findings.clone();
    notes.push(format!(
        "judged over the run's own records ({} counted); the receipt goes stale when they change",
        verdict.evidence
    ));
    let done = Done {
        id: &t.definition.id,
        path: &path,
        local: None,
        outcome: outcome(evaluation.ending, false, true),
        moved: None,
        evaluation: &evaluation,
        now,
        record: None,
    };
    answer(ws, tool, request, t, done, notes)
}
