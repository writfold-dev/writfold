//! Gate premises (#326, `docs/rfcs/2026-12-02-premise-pins.md`, "Gate
//! premises: implementation amendment"): a gate definition may declare the
//! KB records its check is about (`premises = ["D-0042"]`). `gate run`
//! resolves each and takes its revision before the command starts, reads
//! it again after the command exits (another revision makes the outcome
//! unknown), and records the first reading in the receipt. A receipt then
//! decides only while it recorded the declared set and every premise is at
//! its recorded revision ([`writfold_core::gate::premise`]).
//!
//! The checker is handed nothing: a recorded revision says what was
//! observed before and after the check, not what the checker read.
//! Resolving, hashing, the receipt's entries and their rendering are IO and
//! tested here; the step premises' resolver ([`crate::plan::premise`]) is
//! reused, so a record is resolved and hashed one way.
use super::def::Definition;
use crate::defs::{Check, Field};
use crate::emit::Row;
use crate::error::{KbError, Result};
use crate::plan::premise::{self as step, JudgedPremise, Now, Recorded};
use crate::session::Session;
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::pin::Pin;

/// The classes whose receipts may record premises.
const CLASSES: [&str; 3] = ["mechanical", "observed", super::def::RUN_RECORD];

/// `premises`: a non-empty list of record IDs, no duplicates, on a
/// mechanical, observed or run-record gate of a repository. Keep the
/// written order here; the definition also takes a sorted copy.
pub fn check(c: &mut Check<'_>, class: &str) -> Option<Vec<String>> {
    let candidate = matches!(c.doc.get("subject").map(|e| &e.value),
        Some(crate::defs::Slot::Value(v)) if matches!(&v.value, crate::defs::Value::Str(t) if t.text == "candidate"));
    if candidate || !CLASSES.contains(&class) {
        let why = "`premises` is for mechanical, observed and run-record gates on a repository: a statement or a cover records no premise".to_owned();
        return (!c.not_here(
            "premises",
            why,
            "only a gate whose receipts record evidence takes it",
        ))
        .then(Vec::new);
    }
    let list = match c.list("premises") {
        Field::Absent => return Some(Vec::new()),
        Field::Bad => return None,
        Field::Got(list) => list,
    };
    let mut ok = true;
    if list.value.is_empty() {
        let why = "`premises` needs at least one record ID; remove the line to declare none".into();
        c.error("key.range", Some(list.span), why).label("empty");
        ok = false;
    }
    for (n, id) in list.value.iter().enumerate() {
        if !step::is_id(id.str()) {
            let why = format!(
                "premise {:?} is not a record ID (A-Z a-z 0-9 . _ / : -, no space)",
                id.str()
            );
            c.error("value.form", Some(id.span), why)
                .label("not a record ID");
            ok = false;
        } else if list.value[..n].iter().any(|o| o.str() == id.str()) {
            let why = format!("premises names {:?} twice", id.str());
            c.error("value.form", Some(id.span), why).label("repeated");
            ok = false;
        }
    }
    ok.then(|| list.value.into_iter().map(|t| t.value.text).collect())
}

/// The definition digest's line: only when declared, so a definition
/// without premises keeps the digest it always had.
pub fn canonical(premises: &[String]) -> String {
    match premises.is_empty() {
        true => String::new(),
        false => format!(
            "premises={}\n",
            serde_json::to_string(premises).unwrap_or_default()
        ),
    }
}

/// What each premise some definitions declare resolves to now, by ID. An
/// ID not resolved here reads unreadable, so a reader that did not resolve
/// a gate's premises judges its receipts stale, never satisfied.
#[derive(Clone, Debug, Default)]
pub struct Present(
    BTreeMap<String, Now>,
    super::base::Present,
    Option<crate::vocab::load::Vocabulary>,
);

impl Present {
    /// Resolve every premise the definitions declare, once per ID.
    pub fn read<'d>(
        session: &Session<'_>,
        definitions: impl IntoIterator<Item = &'d Definition>,
        at: &super::base::At<'_>,
    ) -> Present {
        let bases = super::base::Present::read(session.git.as_ref(), at);
        let vocab = session.vocabulary().cloned();
        let ids: BTreeSet<&str> = (definitions.into_iter())
            .flat_map(|d| d.premises.iter().map(String::as_str))
            .collect();
        if ids.is_empty() {
            return Present(BTreeMap::new(), bases, vocab);
        }
        let ids: Vec<&str> = ids.into_iter().collect();
        let now = step::present(session, &ids);
        Present(
            ids.into_iter().map(str::to_owned).zip(now).collect(),
            bases,
            vocab,
        )
    }

    /// As [`Present::read`], with the base names the receipts record
    /// resolved against `commit` of `subject`.
    pub fn read_for<'d>(
        session: &Session<'_>,
        definitions: impl IntoIterator<Item = &'d Definition>,
        (subject, commit): (&super::subject::Subject, &writfold_domain::GitObjectId),
        receipts: impl IntoIterator<Item = &'d super::receipt::Receipt>,
    ) -> Present {
        let names = super::base::names(receipts);
        let at = super::base::At {
            subject,
            commit,
            names,
        };
        Present::read(session, definitions, &at)
    }

    fn now(&self, id: &str) -> Now {
        self.0.get(id).cloned().unwrap_or(Now::Unreadable)
    }
}

/// One receipt's premises judged against the present: whether it recorded
/// the declared set, and one pin per declared premise, in declared order.
#[derive(Clone, Debug, Default)]
pub struct Premised {
    pub same_set: bool,
    pub judged: Vec<JudgedPremise>,
    /// The receipt's change base, judged beside its premises (#507).
    pub base: super::base::Judged,
    /// The vocabulary declarations a query gate rested on (#1667).
    pub declarations: Option<super::declarations::JudgedDecls>,
}

impl Premised {
    pub fn pins(&self) -> impl Iterator<Item = Pin> + '_ {
        self.judged
            .iter()
            .map(|j| j.pin)
            .chain(self.declarations.iter().map(|d| d.pin))
    }
}

/// Judge what a receipt recorded against the definition's declared set and
/// the present ([`writfold_core::gate::premise::same_set`],
/// [`writfold_core::gate::premise::pin`]). A declared premise the receipt
/// did not record has an empty recorded revision, which never holds.
pub fn judge(
    definition: &Definition,
    (recorded, base, declarations): (
        &[Recorded],
        Option<&super::base::Pinned>,
        Option<&super::declarations::RecordedDecls>,
    ),
    present: &Present,
) -> Premised {
    let bytes = |ids: &mut dyn Iterator<Item = &String>| -> Vec<Vec<u8>> {
        ids.map(|id| id.as_bytes().to_vec()).collect()
    };
    let declared = bytes(&mut definition.premises.iter());
    let ids = bytes(&mut recorded.iter().map(|r| &r.record));
    let same_set = writfold_core::gate::premise::same_set(&declared, &ids);
    let judged = (definition.premises.iter())
        .map(|id| {
            let recorded =
                (recorded.iter().find(|r| &r.record == id).cloned()).unwrap_or_else(|| Recorded {
                    record: id.clone(),
                    path: String::new(),
                    blob: String::new(),
                });
            let now = present.now(id);
            let (resolved, blob) = match &now {
                Now::At { blob, .. } => (true, blob.as_bytes()),
                Now::Missing | Now::Ambiguous(_) | Now::Unreadable => (false, &[][..]),
            };
            let pin = writfold_core::gate::premise::pin(recorded.blob.as_bytes(), resolved, blob);
            JudgedPremise {
                recorded,
                now,
                pin,
                adoption: None,
            }
        })
        .collect();
    Premised {
        same_set,
        judged,
        base: super::base::judge(definition, base, &present.1),
        declarations: super::declarations::judge(declarations, present.2.as_ref()),
    }
}

/// The revisions `gate run` records for the definition's premises, read
/// before the command starts, or a refusal naming the first that does not
/// resolve ([`writfold_core::plan::first_owed`]): nothing is run or
/// written. No premises, nothing recorded.
pub fn capture(session: &Session<'_>, definition: &Definition) -> Result<Vec<Recorded>> {
    if definition.premises.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&str> = definition.premises.iter().map(String::as_str).collect();
    let now = step::present(session, &ids);
    let resolved: Vec<bool> = now.iter().map(|n| matches!(n, Now::At { .. })).collect();
    if let Some(i) = writfold_core::plan::first_owed(&resolved) {
        return Err(KbError::Refused(format!(
            "not run: gate {} relies on {}, which does not resolve here ({}); nothing run or written",
            definition.id,
            ids[i],
            step::why(&now[i])
        )));
    }
    let recorded = (ids.iter().zip(now)).filter_map(|(id, n)| match n {
        Now::At { path, blob } => Some(Recorded {
            record: (*id).to_owned(),
            path,
            blob,
        }),
        Now::Missing | Now::Ambiguous(_) | Now::Unreadable => None,
    });
    Ok(recorded.collect())
}

/// The premises captured before the command whose revision is another one
/// after it exits, or that no longer resolve: any makes the outcome unknown.
pub fn moved(session: &Session<'_>, captured: &[Recorded]) -> Vec<String> {
    let ids: Vec<&str> = captured.iter().map(|r| r.record.as_str()).collect();
    let now = step::present(session, &ids);
    (captured.iter().zip(now))
        .filter(|(r, n)| !matches!(n, Now::At { blob, .. } if *blob == r.blob))
        .map(|(r, _)| r.record.clone())
        .collect()
}

/// [`moved`] after the command exits, in a session of its own: nothing to
/// read when no premise is declared.
pub fn moved_after(
    ws: &crate::workspace::Workspace,
    tool: &crate::workspace::GitTool,
    now: i64,
    captured: &[Recorded],
) -> Result<Vec<String>> {
    if captured.is_empty() {
        return Ok(Vec::new());
    }
    let session = Session::open(ws, Some(tool), false, now)?;
    Ok(moved(&session, captured))
}

/// The note `gate run` prints when a premise moved while the command ran.
pub fn moved_note(moved: &[String]) -> Option<String> {
    (!moved.is_empty()).then(|| {
        format!(
            "premise {} changed while the command ran: the outcome is unknown (the receipt records the revision read before it)",
            moved.join(", ")
        )
    })
}

/// `premise D-1 [moved], premise C-2 [unresolved: missing]`: the premises
/// of a receipt that do not hold.
pub fn unheld(judged: &[JudgedPremise]) -> Vec<String> {
    (judged.iter())
        .filter(|j| j.pin != Pin::Held)
        .map(|j| format!("premise {} [{}]", j.recorded.record, step::word(j)))
        .collect()
}

/// Why a receipt under the current definition is stale because of its
/// premises: one that moved, does not resolve, or was not recorded.
pub fn why(premised: &Premised) -> Option<String> {
    let mut unheld = unheld(&premised.judged);
    unheld.extend(premised.base.unheld());
    let decl_why = premised
        .declarations
        .as_ref()
        .and_then(super::declarations::JudgedDecls::why);
    if unheld.is_empty() {
        return decl_why;
    }
    unheld.extend(decl_why);
    Some(format!(
        "no longer holds: {}; run the gate again to check against the record as it is now",
        unheld.join(", ")
    ))
}

/// One `premise:` line per declared premise of the deciding receipt.
pub fn lines(row: &mut Row, judged: &[JudgedPremise]) {
    step::more(row, judged);
}
