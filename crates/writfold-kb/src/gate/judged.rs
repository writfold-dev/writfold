//! One gate judged from the run's receipts: the receipts that are bound to
//! the subject (a repository, or a KB record, #295) go to the gate kernel
//! with the present definition and content through causal heads (#1818),
//! and the statements are counted beside them ([`super::status`] renders
//! the result).
use super::def::Definition;
use super::receipt::Receipt;
use super::statement;
use super::status::{Filed, Filings, Judged};
use writfold_core::gate::{Evidence, Recorded, standing};

/// Whether any non-set-aside unreadable receipt file belongs to `gate`.
fn any_unread(filings: &Filings, gate: &str) -> bool {
    let prefix = format!("{gate}-");
    filings.receipts.iter().any(|f| {
        f.parsed.is_err()
            && (f.name.is_empty() || f.name.starts_with(&prefix))
            && (filings.set_asides.is_empty()
                || super::set_aside::standing(&filings.root, &filings.set_asides, &f.path)
                    .is_none())
    })
}

fn judge_premises(
    definition: &Definition,
    r: &Receipt,
    present: &super::premises::Present,
) -> super::premises::Premised {
    super::premises::judge(
        definition,
        (&r.premises, r.base.as_ref(), r.declarations.as_ref()),
        present,
    )
}

/// Judge one gate from the run's receipts (in judging order) against the
/// present `content`: the scope digest of a repository gate, the
/// run-record digest of a run-record gate.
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
        .filter(|(_, r)| {
            r.gate == definition.id
                && r.repo == repo
                && super::record::bound(record, r.record.as_ref())
        })
        .copied()
        .collect();
    let (seal_verdict, _) =
        super::seal::verify_at_root(&filings.root, &filings.run, &definition.id);
    let recorded: Vec<Recorded> = mine
        .iter()
        .map(|(_, r)| Recorded {
            outcome: super::seal::judge_outcome(r.outcome, seal_verdict),
            definition: r.definition.as_bytes().to_vec(),
            content: r.scope.as_bytes().to_vec(),
            bound: true,
        })
        .collect();
    let stamps: Vec<&str> = mine.iter().map(|(_, r)| r.recorded.as_str()).collect();
    let mut premised: Vec<super::premises::Premised> = (mine.iter())
        .map(|(_, r)| judge_premises(&definition, r, present))
        .collect();
    let evidence: Vec<Evidence> =
        super::pins::evidence(&recorded, (&stamps, &premised), &definition, content, clock);
    let unread = any_unread(filings, &definition.id);
    let series: Vec<(&str, u64, Option<&[String]>)> = mine
        .iter()
        .map(|(f, r)| (f.name.as_str(), r.seq, r.saw.as_deref()))
        .collect();
    let head_flags = super::saw::causal_heads(&series, unread);
    let same_bytes: Vec<bool> = recorded
        .iter()
        .map(|r| {
            r.bound
                && writfold_core::gate::about(
                    &r.definition,
                    &r.content,
                    definition.digest.as_bytes(),
                    content.as_bytes(),
                )
        })
        .collect();
    let (state, at) = writfold_core::gate::state_heads(&evidence, &head_flags, &same_bytes, unread);
    let heads = mine
        .iter()
        .enumerate()
        .filter(|(i, _)| head_flags[*i] && writfold_core::gate::current(&evidence[*i]))
        .map(|(_, pair)| *pair)
        .collect();
    let receipt = at.and_then(|i| mine.get(i).copied());
    let premises = at
        .filter(|i| *i < premised.len())
        .map(|i| premised.swap_remove(i))
        .unwrap_or_default();
    let author_policy = definition.author_policy();
    let statements = statement::summary(
        &filings.statements,
        &definition.id,
        repo,
        &definition.digest,
        content,
        &author_policy,
    );
    Judged {
        same_definition: receipt.is_none_or(|(_, r)| r.definition == definition.digest),
        standing: standing(definition.attested(), state, statements.statements),
        definition,
        state,
        receipt,
        heads,
        selected: at.and_then(|i| evidence.get(i).copied()),
        statements,
        checklist: None,
        premises,
    }
}
