//! `delivery:<candidate>` as a cover reference (#156): a worker's report
//! cited for a checklist item. Grounded exactly when the candidate is found
//! in this run, is not withdrawn (#164), is ready, and passes `invocation.bound` now, re-checked on
//! read ([`writfold_core::ground::of_delivery`]). What the report says is
//! never judged. The reference's path is the invocation record the report
//! names, so binding ([`super::checklist::bound`]) reads which item it was
//! prepared `--for`. Finding and judging the candidate is tested IO. The
//! run's candidates are listed once per grounding pass (#254).
use super::ground::{Context, Resolved};
use crate::deliver::known::Listed;
use crate::deliver::{config::BOUND, recheck, status};
use writfold_core::gate::{Standing, State};
use writfold_core::ground::of_delivery;

pub fn resolve(cx: &Context<'_, '_>, reference: &str, id: &str) -> Resolved {
    let root = &cx.session.ws.root;
    let run = cx.run_dir.rsplit('/').next().unwrap_or_default();
    (cx.known).with_run(root, (cx.run_dir, run), |l| judge(cx, l, (reference, id)))
}

/// The reference judged against the run's candidates as listed.
fn judge(cx: &Context<'_, '_>, l: &Listed, (reference, id): (&str, &str)) -> Resolved {
    let root = &cx.session.ws.root;
    let run = cx.run_dir.rsplit('/').next().unwrap_or_default();
    let c = l.cands.iter().find(|c| c.id == id);
    let live = c.is_some_and(|c| !l.withdrawn.contains(&c.id));
    let (ready, bound, path) = match c {
        None => (false, false, None),
        Some(c) => {
            let filings = status::Filings::read(root, c, run);
            let judged = recheck::judged_in(cx.session, &cx.known, c, &filings).unwrap_or_default();
            let bound = (judged.iter()).any(|j| {
                j.obligation.name == BOUND && j.standing == Standing::Checked(State::Satisfied)
            });
            let invocation = (c.manifest.as_ref().ok())
                .and_then(|m| m.invocation.as_deref())
                .map(|i| crate::agents::invocation::path(cx.run_dir, i));
            (status::ready(&judged), bound, invocation)
        }
    };
    let standing = match (c.is_some(), live, ready, bound) {
        (false, _, _, _) => "no such candidate",
        (true, false, _, _) => "withdrawn",
        (true, true, _, false) => "unbound",
        (true, true, false, true) => "not ready",
        (true, true, true, true) => "ready",
    };
    Resolved {
        reference: reference.to_owned(),
        grounding: of_delivery(c.is_some(), live, ready, bound),
        standing: standing.to_owned(),
        path,
        recorded: false,
    }
}
