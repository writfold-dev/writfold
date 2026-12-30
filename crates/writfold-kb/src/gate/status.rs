//! Obligation state, derived on every read from the definitions, the run's
//! receipts and its statements (never stored): `open`, `satisfied`,
//! `stale`, `failed`, `unknown`, and the two statement standings
//! `attested` and `waived`. The digest comparisons and the decisions are
//! the kernel's ([`writfold_core::gate::heads::state_heads`],
//! [`writfold_core::gate::statements`], [`writfold_core::gate::standing`]);
//! this module gathers the facts and renders rows for `gate status`,
//! `gate lines` and `resume`.
use super::def::{Definition, Origin};
use super::receipt::{self, Receipt};
use super::statement;
use super::subject::{Snapshot, Subject, snapshot_held};
use crate::emit::{More, Row};
use crate::error::{KbError, Result};
use crate::session::Session;
use std::path::Path;
use writfold_core::gate::{Standing, State};
use writfold_runtime::git::GitExecutable;

pub use super::judged::{judge_gate, judge_gate_for};
pub use super::receipt::{Filed, filed};

/// What a run's plan does to its gates: which gates it owes (all defined
/// gates when the run has no plan) and the run-record digest its
/// run-record gates are judged against ([`crate::plan::records`]).
#[derive(Clone, Debug, Default)]
pub struct Owed {
    /// Revision at which the window was read, for rechecking publication.
    pub tip: Option<String>,
    /// `Some` when the run has a plan: only these gates are owed.
    pub gates: Option<Vec<String>>,
    /// The run-record digest of the current step's window (the whole run
    /// without a plan); `None` when the records could not be read.
    pub records: Option<String>,
    /// The deliveries the plan owes, `(deliver:<mode>, step path)`: judged
    /// at their steps, never listed or counted as gates.
    pub deliveries: Vec<(String, String)>,
}

/// A run's receipts, statements and assessed receipts, and what its plan
/// owes.
pub struct Filings {
    pub receipts: Vec<Filed>,
    pub statements: Vec<statement::Filed>,
    pub covers: Vec<super::checklist::Filed>,
    /// Set-aside statements ([`super::set_aside`], #240).
    pub set_asides: Vec<super::set_aside::Filed>,
    /// The KB root the filings were read from, for the set-asides' digests.
    pub root: std::path::PathBuf,
    /// `runs/<run>`.
    pub run_dir: String,
    /// The resolved record ID, not a name inferred from its path.
    pub run: String,
    pub owed: Owed,
}

impl Filings {
    /// The filings alone: every defined gate owed, no run-record digest.
    pub fn read(root: &Path, run_dir: &str, run: &str) -> Self {
        Self {
            receipts: filed(root, run_dir, run),
            statements: statement::filed(root, run_dir, run),
            covers: super::checklist::filed(root, run_dir, run),
            set_asides: super::set_aside::filed(root, run_dir, run),
            root: root.to_path_buf(),
            run_dir: run_dir.to_owned(),
            run: run.to_owned(),
            owed: Owed::default(),
        }
    }

    /// The filings of a run with what its plan owes.
    pub fn for_run(
        session: &crate::session::Session<'_>,
        rec: &crate::index::query::Rec,
    ) -> Result<Self> {
        let owed = crate::plan::owed(session, rec)?;
        let mut filings = Self::read(&session.ws.root, &crate::runs::dir(rec), &rec.id);
        filings.owed = owed;
        Ok(filings)
    }

    /// The valid receipts about `repo`, in judging order ([`receipt::order`]).
    pub fn valid(&self, repo: &str) -> Vec<(&Filed, &Receipt)> {
        let mut valid = self.parsed();
        valid.retain(|(_, r)| r.repo == repo);
        valid
    }

    /// Every receipt of the run that reads (its digest intact, filed in
    /// this run), about any subject, in judging order. The gate kernel
    /// decides which are bound ([`writfold_core::gate::bound`]).
    pub fn parsed(&self) -> Vec<(&Filed, &Receipt)> {
        let mut all: Vec<(&Filed, &Receipt)> = self
            .receipts
            .iter()
            .filter_map(|f| f.parsed.as_ref().ok().map(|r| (f, r)))
            .collect();
        all.sort_by(|a, b| receipt::order((&a.0.name, a.1), (&b.0.name, b.1)));
        all
    }

    /// Each receipt, statement or cover that does not read, as `path:
    /// why`, including a directory listed only in part (#67).
    pub fn unread(&self) -> Vec<String> {
        let row = |path: &str, why: &str| format!("{path}: {why}");
        (self.receipts.iter())
            .filter_map(|f| f.parsed.as_ref().err().map(|e| row(&f.path, e)))
            .chain(
                (self.statements.iter())
                    .filter_map(|f| f.parsed.as_ref().err().map(|e| row(&f.path, e))),
            )
            .chain(
                (self.covers.iter())
                    .filter_map(|f| f.parsed.as_ref().err().map(|e| row(&f.path, e))),
            )
            .collect()
    }

    /// Receipts and statements that do not read as valid.
    pub fn invalid(&self) -> usize {
        self.accounted().0
    }
}

/// One gate's derived state.
pub struct Judged<'a> {
    pub definition: Definition,
    /// The state from receipts alone.
    pub state: State,
    /// What stands once statements are counted.
    pub standing: Standing,
    /// The receipt that decides the state, if any.
    pub receipt: Option<(&'a Filed, &'a Receipt)>,
    /// All current causal heads of this gate (#1818); more than one when
    /// writers did not see each other.
    pub heads: Vec<(&'a Filed, &'a Receipt)>,
    /// At the very same index, after both premise and time pins.
    pub(crate) selected: Option<writfold_core::gate::Evidence>,
    pub same_definition: bool,
    pub statements: statement::Summary<'a>,
    /// A checklist gate's items (its `receipt` is `None`).
    pub checklist: Option<super::checklist::View<'a>>,
    /// The deciding receipt's premises, one per declared premise (#326).
    pub premises: super::premises::Premised,
}

/// The whole picture for one run and subject.
pub struct GateReport<'a> {
    pub gates: Vec<Judged<'a>>,
    pub problems: Vec<super::discover::Unusable>,
    pub snapshot: Snapshot,
    /// Whether every definition root was listed or absent (#56).
    pub complete: bool,
}

impl GateReport<'_> {
    /// Every fault of the definitions that do not parse.
    pub fn diagnostics(&self) -> writfold_sources::diag::Report {
        let mut out = writfold_sources::diag::Report::default();
        for (_, problem) in &self.problems {
            out.extend(problem.report.clone());
        }
        out
    }

    /// The note naming how many cited references stand on a verdict read
    /// from a check receipt, if any.
    pub fn recorded_note(&self) -> Option<String> {
        let views = self.gates.iter().filter_map(|j| j.checklist.as_ref());
        let n: usize = views.flat_map(|v| &v.entries).map(|e| e.recorded).sum();
        super::ground::recorded_note(n)
    }

    /// Whether an unplanned run's gates are clean: the inventory is
    /// complete, some gate is judged, every one is met, and nothing is
    /// invalid (`valid`) ([`writfold_core::inventory::unplanned_clean`]).
    pub fn unplanned_clean(&self, valid: bool) -> bool {
        let met: Vec<bool> = self.gates.iter().map(Judged::met).collect();
        writfold_core::inventory::unplanned_clean(self.complete, &met, valid)
    }
}

/// Judge every defined gate on `subject` from the run's filings. Assessed
/// and checklist gates are judged last, against the others
/// ([`super::assessed::judge`], [`super::checklist::judge`]).
pub fn judge<'a>(
    session: &Session<'_>,
    subject: &Subject,
    filings: &'a Filings,
) -> Result<GateReport<'a>> {
    let (mut report, later) = judge_plain(session, subject, filings)?;
    let lists = super::checklist::judge(session, subject, filings, &report, later)?;
    report.gates.extend(lists);
    // Every gate is judged, so evidence grounds the same with or without
    // a plan; only the gates the plan owes are reported.
    if let Some(owed) = &filings.owed.gates {
        report.gates.retain(|j| owed.contains(&j.definition.id));
    }
    Ok(report)
}

/// Judge the command, attested and run-record gates; return the assessed
/// and checklist definitions, which are judged against this report.
pub fn judge_plain<'a>(
    session: &Session<'_>,
    subject: &Subject,
    filings: &'a Filings,
) -> Result<(GateReport<'a>, Vec<Definition>)> {
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| KbError::Refused("gates need Git".into()))?;
    let found =
        super::discover::inventory(&session.ws.root, Some(&subject.top), super::discover::list);
    let complete = found.complete();
    let (mut definitions, problems) = (found.definitions, found.problems);
    // Candidate gates judge delivery drafts, never a repository: a run
    // owes them only through a delivery mode (`deliver status`).
    definitions.retain(|d| !d.on_candidate());
    let later: Vec<Definition>;
    (later, definitions) = (definitions.into_iter()).partition(Definition::is_checklist);
    let patterns: Vec<Vec<&str>> = (definitions.iter().chain(&later))
        .map(Definition::patterns)
        .collect();
    let wanted = |p: &str| patterns.iter().any(|scope| subject.matches(scope, p));
    let mut snapshot = snapshot_held(&session.ws.look, git, subject, &wanted)?;
    let scopes =
        (definitions.iter().chain(&later)).flat_map(|d| d.scope.iter().map(String::as_str));
    snapshot.attach(git, session.ws, scopes);
    let valid = filings.parsed();
    let records = filings.owed.records.clone().unwrap_or_default();
    let clock = super::pins::Clock::read(session);
    let at = super::base::At {
        subject,
        commit: &snapshot.commit,
        names: super::base::names(valid.iter().map(|(_, r)| *r)),
    };
    let present = super::premises::Present::read(session, &definitions, &at);
    let mut gates = Vec::new();
    for definition in definitions {
        let content = match definition.run_record() {
            true => records.clone(),
            false => snapshot.scoped(&definition.patterns()).digest,
        };
        gates.push(judge_gate(
            definition,
            &valid,
            filings,
            &subject.name,
            &content,
            (&clock, &present),
        ));
    }
    let report = GateReport {
        gates,
        problems,
        snapshot,
        complete,
    };
    Ok((report, later))
}

fn short(text: &str) -> &str {
    let text = text.strip_prefix("sha256:").unwrap_or(text);
    text.get(..12).unwrap_or(text)
}

fn line(label: &'static str, text: String) -> More {
    More {
        label,
        text,
        ..More::default()
    }
}

/// Where a definition is shown: its KB path, or `<repo>:<path>`.
pub fn shown_path(d: &Definition, subject: &Subject) -> String {
    match d.origin {
        Origin::Kb => d.path.clone(),
        Origin::Repo => format!("{}:{}", subject.name, d.path),
    }
}

/// The `read:` line of a gate that names instructions: the file the
/// agent reads (on an attested gate, what is being attested to).
/// A repository definition's path is shown as `<repo>:<path>`.
pub fn read_line(d: &Definition, repo: &str) -> Option<More> {
    let path = d.instructions_path()?;
    Some(More {
        label: "read",
        text: format!("instructions for {}", d.id),
        path: Some(match d.origin {
            Origin::Kb => path,
            Origin::Repo => format!("{repo}:{path}"),
        }),
        line: Some(1),
        ..More::default()
    })
}

pub(super) fn invalid_row(kind: &'static str, name: &str, path: &str, why: &str) -> Row {
    Row {
        kind,
        id: name.trim_end_matches(".json").to_owned(),
        status: Some("invalid".into()),
        text: why.to_owned(),
        path: Some(path.to_owned()),
        flags: vec!["invalid".into()],
        section: Some("gates"),
        ..Row::default()
    }
}

/// The rows: one per gate (with why and the next command when it is not
/// met), one per invalid receipt or statement, one per unusable
/// definition.
pub fn rows(
    git: &GitExecutable<'_>,
    subject: &Subject,
    report: &GateReport<'_>,
    filings: &Filings,
) -> Result<Vec<Row>> {
    let mut out = Vec::new();
    for judged in &report.gates {
        let mut row = match &judged.checklist {
            Some(view) => super::checklist::row(subject, judged, view),
            None => gate_row(git, subject, report, judged, filings)?,
        };
        row.gate_met = judged.met();
        out.push(row);
    }
    let kinds = (filings
        .receipts
        .iter()
        .map(|f| ("receipt", &f.name, &f.path, f.parsed.as_ref().err())))
    .chain(
        filings
            .statements
            .iter()
            .map(|f| ("statement", &f.name, &f.path, f.parsed.as_ref().err())),
    )
    .chain(
        filings
            .covers
            .iter()
            .map(|f| ("cover", &f.name, &f.path, f.parsed.as_ref().err())),
    );
    for (kind, name, path, why) in kinds {
        let Some(why) = why else { continue };
        out.push(super::set_aside_verb::row(
            filings,
            invalid_row(kind, name, path, why),
        ));
    }
    out.extend(super::set_aside_verb::statement_rows(filings));
    out.extend(super::record::rows(filings));
    for (_, problem) in &report.problems {
        let row =
            crate::defs::invalid_row("gate-definition", &problem.path, problem, Some("gates"));
        out.push(row);
    }
    Ok(out)
}

fn gate_row(
    git: &GitExecutable<'_>,
    subject: &Subject,
    report: &GateReport<'_>,
    judged: &Judged<'_>,
    filings: &Filings,
) -> Result<Row> {
    let run = filings.run.as_str();
    let d = &judged.definition;
    let mut row = Row {
        kind: "gate",
        id: d.id.clone(),
        status: Some(judged.standing.name().into()),
        section: Some("gates"),
        ..Row::default()
    };
    super::head::head(&mut row, judged, subject);
    super::premises::lines(&mut row, &judged.premises.judged);
    if let Some(more) = read_line(d, &subject.name) {
        row.more.push(more);
    }
    super::seal::append_row_notes(&mut row, judged, filings, &subject.name);
    super::policy::json_keys(&mut row, judged);
    let shown = match judged.standing {
        Standing::Attested => judged.statements.attested,
        Standing::Waived => judged.statements.waived,
        Standing::Checked(_) => None,
    };
    if let Some((f, s)) = shown {
        row.more.push(statement::more(f, s));
    } else if let Some((f, s)) = judged.statements.untaken {
        row.flags.push("not-counted".into());
        row.more.push(statement::more(f, s));
        row.more.push(line(
            "why",
            statement::untaken_why(s, &shown_path(d, subject)),
        ));
    }
    if judged.standing == Standing::Checked(State::Satisfied) {
        return Ok(row);
    }
    row.flags.push(judged.standing.name().into());
    if judged.met() {
        return Ok(row);
    }
    super::policy::flag(&mut row, judged, &shown_path(d, subject));
    if judged.state == State::Stale
        && let Some((_, r)) = judged.receipt
    {
        let why = stale_why(git, subject, report, judged, r)?;
        row.more.push(line("why", why));
    }
    if let Some(why) = judged.statements.moved_why() {
        row.more.push(line("why", why));
    }
    row.more.push(line("next", command(d, run)));
    Ok(row)
}

/// The gate and plan views must both address the judged run, not the local pointer.
pub(crate) fn command(d: &Definition, run: &str) -> String {
    let run = crate::emit::run_arg(run);
    match d.attested() {
        true => format!(
            "writfold kb gate attest {} --statement TEXT --by WHO {run}",
            d.id
        ),
        false => format!("writfold kb gate run {} {run}", d.id),
    }
}

/// Why a stale receipt is stale: the definition changed, or which
/// in-scope paths differ.
fn stale_why(
    git: &GitExecutable<'_>,
    subject: &Subject,
    report: &GateReport<'_>,
    judged: &Judged<'_>,
    r: &Receipt,
) -> Result<String> {
    if !judged.same_definition {
        return Ok("the definition changed since this receipt".into());
    }
    if judged.definition.run_record() {
        return Ok(
            "the run's records changed since this receipt, or it is about another step".into(),
        );
    }
    if let Some(why) = super::subject::form_why(r.form, "this receipt's", "run the gate again") {
        return Ok(why);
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
