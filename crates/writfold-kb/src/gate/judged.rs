//! One gate judged from the run's receipts: the receipts that are bound to
//! the subject (a repository, or a KB record, #295) go to the gate kernel
//! with the present definition and content, and the statements are counted
//! beside them ([`super::status`] renders the result).
use super::def::Definition;
use super::receipt::Receipt;
use super::statement;
use super::status::{Filed, Filings, Judged};
use writfold_core::gate::{Evidence, Recorded, standing};

/// Judge one gate from the run's receipts (in judging order) against the
/// present `content`: the scope digest of a repository gate, the
/// run-record digest of a run-record gate. Each receipt goes to the kernel
/// with whether it is bound: filed in this run (it parsed), about `repo`,
/// and intact (it parsed); one that is not counts as absent.
pub fn judge_gate<'a>(
    definition: Definition,
    valid: &[(&'a Filed, &'a Receipt)],
    filings: &'a Filings,
    repo: &str,
    content: &str,
    (clock, present): (&super::pins::Clock, &super::premises::Present),
) -> Judged<'a> {
    judge_gate_for(
        definition,
        valid,
        filings,
        (repo, None),
        content,
        (clock, present),
    )
}

/// [`judge_gate`] for a subject that is a KB record (#295) when `record`
/// is given: only receipts about that record in those bytes are bound, and
/// a repository judgment counts a record's receipts as absent.
pub fn judge_gate_for<'a>(
    definition: Definition,
    valid: &[(&'a Filed, &'a Receipt)],
    filings: &'a Filings,
    (repo, record): (&str, Option<&super::record::About>),
    content: &str,
    (clock, present): (&super::pins::Clock, &super::premises::Present),
) -> Judged<'a> {
    let mine: Vec<(&Filed, &Receipt)> = valid
        .iter()
        .filter(|(_, r)| r.gate == definition.id)
        .copied()
        .collect();
    let recorded: Vec<Recorded> = mine
        .iter()
        .map(|(_, r)| Recorded {
            outcome: r.outcome,
            definition: r.definition.as_bytes().to_vec(),
            content: r.scope.as_bytes().to_vec(),
            bound: r.repo == repo && super::record::bound(record, r.record.as_ref()),
        })
        .collect();
    let stamps: Vec<&str> = mine.iter().map(|(_, r)| r.recorded.as_str()).collect();
    let mut premised: Vec<super::premises::Premised> = (mine.iter())
        .map(|(_, r)| super::premises::judge(&definition, (&r.premises, r.base.as_ref()), present))
        .collect();
    let evidence: Vec<Evidence> =
        super::pins::evidence(&recorded, (&stamps, &premised), &definition, content, clock);
    let (state, at) = writfold_core::gate::state(&evidence);
    let receipt = at.and_then(|i| mine.get(i).copied());
    let premises = at
        .filter(|i| *i < premised.len())
        .map(|i| premised.swap_remove(i))
        .unwrap_or_default();
    let statements = statement::summary(
        &filings.statements,
        &definition.id,
        repo,
        &definition.digest,
        content,
    );
    Judged {
        same_definition: receipt.is_none_or(|(_, r)| r.definition == definition.digest),
        standing: standing(definition.attested(), state, statements.statements),
        definition,
        state,
        receipt,
        selected: at.and_then(|i| evidence.get(i).copied()),
        statements,
        checklist: None,
        premises,
    }
}
