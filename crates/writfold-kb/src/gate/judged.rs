//! One gate judged from a run's receipts and statements
//! ([`super::status::Judged`]); the decisions are the kernel's.
use super::about::{self, Binding};
use super::def::Definition;
use super::receipt::{self, Receipt};
use super::statement;
use super::status::{Filings, Judged};
use writfold_core::gate::{Evidence, Recorded, State, standing, subject};

/// The receipts of a run that decide nothing alone: every one that reads.
pub(super) type Receipts<'a> = [(&'a receipt::Filed, &'a Receipt)];

/// The repository judged, and the KB record when the subject is one (#295).
pub(super) type On<'s> = (&'s str, Option<&'s super::record::About>);

/// The clock the time pins read, and the premises as they stand now.
pub(super) type Pins<'s> = (&'s super::pins::Clock, &'s super::premises::Present);

/// Judge one command or attested gate on the repository named `repo` from
/// the valid receipts and the statements, as `gate status` does. `content`
/// is what a current receipt must have been taken on: the scope digest, or
/// the run-record window digest. A gate that declares what a run is about
/// (#1215) is judged subject by subject ([`super::group`]).
pub fn judge_gate<'a>(
    definition: Definition,
    valid: &Receipts<'a>,
    filings: &'a Filings,
    repo: &str,
    content: &str,
    pins: Pins<'_>,
) -> Judged<'a> {
    judge_gate_for(definition, valid, filings, (repo, None), content, pins)
}

/// [`judge_gate`] for a subject that is a KB record (#295) when `record`
/// is `Some`: only that record's receipts, taken on those bytes of it, are
/// bound ([`super::record::bound`]). Statements are about the repository
/// content, never about a record.
pub fn judge_gate_for<'a>(
    definition: Definition,
    valid: &Receipts<'a>,
    filings: &'a Filings,
    on: On<'_>,
    content: &str,
    pins: Pins<'_>,
) -> Judged<'a> {
    let mine: Vec<(&receipt::Filed, &Receipt)> = valid
        .iter()
        .filter(|(_, r)| r.gate == definition.id)
        .copied()
        .collect();
    if definition.declares_about() {
        return super::group::judge(definition, &mine, filings, on, content, pins);
    }
    let binding = Binding::none();
    judge_one(
        definition,
        &mine,
        filings,
        on,
        content,
        pins,
        (&binding, &[]),
    )
}

/// The name of the first file a reader gave whose bytes are not the ones
/// the receipt recorded ([`writfold_core::gate::subject::fresh`]).
fn other_file(r: &Receipt, offered: &[(String, String)]) -> Option<String> {
    let recorded = r.about.as_ref().map(about::files).unwrap_or_default();
    offered.iter().find_map(|(name, digest)| {
        let one = [subject::File {
            name: name.as_bytes().to_vec(),
            digest: digest.as_bytes().to_vec(),
        }];
        (!subject::fresh(&recorded, &one)).then(|| name.clone())
    })
}

/// Judge the gate's receipts `mine` against what `binding` binds: a gate
/// with no `about`, or one subject of a gate that declares it.
pub(super) fn judge_one<'a>(
    definition: Definition,
    mine: &Receipts<'a>,
    filings: &'a Filings,
    (repo, record): On<'_>,
    content: &str,
    (clock, present): Pins<'_>,
    (binding, offered): (&Binding, &[(String, String)]),
) -> Judged<'a> {
    let recorded: Vec<Recorded> = mine
        .iter()
        .map(|(_, r)| Recorded {
            outcome: r.outcome,
            definition: r.definition.as_bytes().to_vec(),
            content: r.scope.as_bytes().to_vec(),
            bound: binding.binds(
                r.repo == repo && super::record::bound(record, r.record.as_ref()),
                r.about.as_ref(),
            ),
        })
        .collect();
    let stamps: Vec<&str> = mine.iter().map(|(_, r)| r.recorded.as_str()).collect();
    let mut premised: Vec<super::premises::Premised> = (mine.iter())
        .map(|(_, r)| super::premises::judge(&definition, (&r.premises, r.base.as_ref()), present))
        .collect();
    let evidence: Vec<Evidence> =
        super::pins::evidence(&recorded, (&stamps, &premised), &definition, content, clock);
    let (mut state, at) = writfold_core::gate::state(&evidence);
    let receipt = at.and_then(|i| mine.get(i).copied());
    let premises = at
        .filter(|i| *i < premised.len())
        .map(|i| premised.swap_remove(i))
        .unwrap_or_default();
    let other_file = receipt.and_then(|(_, r)| other_file(r, offered));
    if other_file.is_some() {
        state = State::Stale;
    }
    let statements = statement::summary(
        &filings.statements,
        &definition.id,
        repo,
        (&definition.digest, content),
        binding,
    );
    Judged {
        same_definition: receipt.is_none_or(|(_, r)| r.definition == definition.digest),
        standing: standing(definition.attested(), state, statements.statements),
        selected: at.and_then(|i| evidence.get(i).copied()),
        definition,
        state,
        receipt,
        statements,
        checklist: None,
        premises,
        other_file,
        subjects: None,
    }
}
