//! The dispatch of the verbs with a runner of their own: who takes what of
//! a request. Below it a module sees a [`crate::place::Place`] and no verb.
use crate::emit::Output;
use crate::error::{KbError, Result};
use crate::workspace::Workspace;
use crate::{
    Request, Verb, agents, at, catalog, check, deliver, delta, gate, govern, guard, handoff, plan,
    proposal, report, stale, write,
};

/// The verbs with a runner of their own; `None` for the reading verbs
/// that the crate's own reader answers.
pub(crate) fn routed(ws: &Workspace, request: &Request, now: i64) -> Option<Result<Output>> {
    let place = &request.place();
    Some(match &request.verb {
        Verb::At { commit, verb } => at::run(ws, request, commit, verb, now),
        Verb::Write(v) => govern::execute(ws, place, request.probe, v, now),
        Verb::Gate(v) => gate::execute(ws, place, request.probe, &request.contain, v, now),
        Verb::Guard(guard::GuardVerb::Status) => guard::status::execute(ws, place, now),
        Verb::Guard(guard::GuardVerb::Ways) => Ok(guard::status::ways(request.json)),
        Verb::Guard(guard::GuardVerb::Log { rule, since }) => {
            guard::log_report(ws, place, (rule.as_deref(), *since), now)
        }
        Verb::Deliver(v) => deliver::execute(ws, place, request.probe, v, now),
        Verb::Plan(v) => plan::execute(ws, place, request.probe, v, now),
        Verb::Proposal(v) => proposal::execute(ws, place, request.probe, v, now),
        Verb::Report(v) => report::execute(ws, place, v, now),
        Verb::Checker(v) => {
            stale::checker::verb::execute(ws, place, &request.contain.checkers, v, now)
        }
        Verb::StaleRecord { scope } => stale::checker::record::execute(
            ws,
            place,
            request.probe,
            &request.contain.checkers,
            scope.as_deref(),
            now,
        ),
        Verb::Delta(v) => delta::execute(ws, place, request.probe, v, now),
        Verb::Agent(v) => agents::execute(ws, place, request.probe, v, now),
        Verb::Lint {
            paths,
            rename: Some(write),
            ..
        } => crate::defs::records_identity::rename_records(
            &ws.root,
            paths,
            &request.cwd,
            *write,
            request.json,
        ),
        Verb::Lint { .. } => lint(ws, request),
        Verb::Migrate { dry_run } => {
            crate::migrate::execute(ws, place, request.probe, *dry_run, now)
        }
        Verb::Sync(opts) => crate::sync::execute(ws, place, opts, now),
        Verb::Catalog(v) => catalog::execute(ws, place, v, now),
        Verb::Check { scope } => check::execute(ws, request, scope.as_deref(), now),
        Verb::VocabFmt {
            stdout: false,
            check,
            toml,
        } => crate::vocab::fmt_cmd::execute(ws, place, *check, *toml, now),
        Verb::HandoffReceive(r) => {
            handoff::receive::execute(ws, place, request.probe, &request.contain, r, now)
        }
        Verb::Snapshots(v) => crate::store::snapshots_check::execute(ws, place, v, now),
        _ => return None,
    })
}

/// `kb lint` from its request ([`Verb::Lint`]).
fn lint(ws: &Workspace, request: &Request) -> Result<Output> {
    let Verb::Lint {
        paths,
        repo,
        deny_warnings,
        records,
        ..
    } = &request.verb
    else {
        return Err(KbError::Usage("not a lint request".into()));
    };
    let given = (paths.as_slice(), repo.as_deref(), *deny_warnings, *records);
    let standing = write::commit::said::standing(ws);
    crate::lint::execute(&ws.root, &request.place(), (given, standing))
}

pub(crate) fn policy_or_vocab(
    session: &crate::session::Session<'_>,
    request: &Request,
) -> Result<(crate::emit::Answer, &'static str, Vec<String>)> {
    Ok(match &request.verb {
        Verb::Policy(crate::PolicyVerb::Show) => (
            crate::views::policy::policy(session, &request.cwd)?,
            "policy",
            Vec::new(),
        ),
        Verb::Policy(crate::PolicyVerb::Use) => (
            crate::lint::wired::answer(session, &request.cwd)?,
            "policy",
            vec!["--use".to_owned()],
        ),
        Verb::Policy(crate::PolicyVerb::Paths { gate }) => {
            crate::views::policy_paths::answer(session, &request.cwd, gate)?
        }
        Verb::Vocab { check: false, .. } => {
            (crate::vocab::listing::answer(session)?, "vocab", Vec::new())
        }
        Verb::Vocab {
            check: true,
            rule: None,
        } => (
            crate::vocab::check::answer(session)?,
            "vocab",
            vec!["check".to_owned()],
        ),
        Verb::Vocab {
            check: true,
            rule: Some(name),
        } => (
            crate::vocab::check::answer_rule(session, Some(name))?,
            "vocab",
            vec!["check".to_owned(), "--rule".to_owned(), name.clone()],
        ),
        verb @ (Verb::VocabFmt { .. } | Verb::VocabSince { .. }) => {
            crate::printed::vocab(session, verb)?
        }
        _ => return Err(KbError::Usage("not a policy or vocab request".into())),
    })
}
