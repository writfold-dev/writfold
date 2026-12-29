//! Operator confirmation box for Law W acts through the `kb` tool (#1847,
//! RFC `docs/rfcs/2026-12-26-who-said-it.md`).
//!
//! When a model sends a waiver, skip, repin, set-aside, cover not-applicable,
//! acceptance, or operator-only attestation through the `kb` tool and the
//! project's policy does not take a model's word for it, the harness raises
//! one confirmation box showing the verb, target, and reason text, and saying
//! what a yes means (*this becomes your ...*).
//!
//! The verdict sets `parts.owes`, so the engine never satisfies it from a
//! session approval, a parent's lend, or a kept "for the session" grant. In
//! `open` nothing is asked: the call runs with `claims.answered == false` and
//! files as `model/harness`, which does not count.
use super::CorePolicy;
use std::path::Path;
use writfold_core::author::{Act, Policy, Witness, counts};
use writfold_core::checklist::Outcome;
use writfold_core::guard::Decision;
use writfold_harness::{
    site::{Parts, Verdict},
    tool::{Call, Kind},
};
use writfold_kb::author::{default_policy, policy::kb_policy};
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::gate::statement::Kind as StmtKind;
use writfold_kb::gate::{GateVerb, Say};
use writfold_kb::plan::PlanVerb;
use writfold_kb::proposal::ProposalVerb;
use writfold_kb::write::Write;
use writfold_kb::{Verb, gate};

impl CorePolicy {
    /// Ask the operator before a model files a statement/decision that a model
    /// cannot count under Law W; otherwise pass.
    pub(super) fn kb_author_verdict(&self, agent: u32, call: &Call) -> Verdict {
        self.kb_author_ask(agent, call)
            .unwrap_or_else(Verdict::pass)
    }

    fn kb_author_ask(&self, agent: u32, call: &Call) -> Option<Verdict> {
        if call.kind != Kind::Kb {
            return None;
        }
        let cwd = self.cwd_of(agent);
        let words = crate::tools::kb::words(&call.subject).ok()?;
        let Ok(crate::tools::kb::line::Line::Core { request: req, .. }) =
            crate::tools::kb::line::judged(&words, cwd.clone())
        else {
            return None;
        };
        let (act, policy, summary, becomes) = classify(&self.ws.root, &cwd, &req.verb)?;
        let own_drop = matches!(&req.verb, Verb::Proposal(ProposalVerb::Drop { id }) if {
            writfold_kb::proposal::Stores::of(&self.ws)
                .and_then(|s| s.find(id).ok().flatten())
                .is_some_and(|p| {
                    writfold_kb::proposal::records::is_own_claim(
                        &p.act_records(),
                        Some(&self.session),
                    )
                })
        });
        if own_drop {
            return None;
        }
        let self_accept = matches!(&req.verb, Verb::Proposal(ProposalVerb::Accept { id }) if {
            writfold_kb::proposal::Stores::of(&self.ws)
                .and_then(|s| s.find(id).ok().flatten())
                .is_some_and(|p| p.of_session(Some(&self.session)))
        });
        if !self_accept && counts(&policy, act, Witness::Harness) {
            return None;
        }
        let reason = format!("{summary}\nthis becomes your {becomes}");
        Some(Verdict {
            decision: Decision::Ask.into(),
            reason,
            fix: Some("ask the operator to confirm or run /kb directly".into()),
            injected: Vec::new(),
            record: None,
            parts: Some(Box::new(Parts {
                rule: Some("author-needs-operator".into()),
                owes: Some(format!(
                    "operator confirmation: this becomes your {becomes}"
                )),
                ..Parts::default()
            })),
        })
    }
}

fn classify_gate(
    kb: &Path,
    cwd: &Path,
    verb: &GateVerb,
) -> Option<(Act, Policy, String, &'static str)> {
    match verb {
        GateVerb::Say(Say {
            kind: StmtKind::Waived,
            id,
            text,
            ..
        }) => Some((
            Act::Waive,
            gate::author_policy(kb, Some(cwd), id),
            format!("gate waive {id}: {text:?}"),
            "waiver",
        )),
        GateVerb::Say(Say {
            kind: StmtKind::Attested,
            id,
            text,
            ..
        }) => Some((
            Act::Attest,
            gate::author_policy(kb, Some(cwd), id),
            format!("gate attest {id}: {text:?}"),
            "attestation",
        )),
        GateVerb::Cover(c) => {
            let act = match c.outcome {
                Outcome::Supported => Act::CoverSupported,
                Outcome::NoneFound => Act::CoverNoneFound,
                Outcome::NotApplicable => Act::CoverNotApplicable,
                Outcome::Unsupported => Act::CoverUnsupported,
            };
            Some((
                act,
                gate::author_policy(kb, Some(cwd), &c.gate),
                format!(
                    "gate cover {} {} {}: {:?}",
                    c.gate,
                    c.item,
                    c.outcome.name(),
                    c.reason
                ),
                "cover row",
            ))
        }
        GateVerb::SetAside(args) => Some((
            Act::SetAside,
            default_policy(),
            format!(
                "gate set-aside {}: {:?}",
                args.files.join(", "),
                args.reason
            ),
            "set-aside",
        )),
        _ => None,
    }
}

fn classify(kb: &Path, cwd: &Path, verb: &Verb) -> Option<(Act, Policy, String, &'static str)> {
    match verb {
        Verb::Gate(g) => classify_gate(kb, cwd, g),
        Verb::Deliver(DeliverVerb::Say {
            kind: StmtKind::Waived,
            check,
            text,
            ..
        }) => Some((
            Act::Waive,
            default_policy(),
            format!("deliver waive {check}: {text:?}"),
            "waiver",
        )),
        Verb::Deliver(DeliverVerb::Say {
            kind: StmtKind::Attested,
            check,
            text,
            ..
        }) => Some((
            Act::Attest,
            default_policy(),
            format!("deliver attest {check}: {text:?}"),
            "attestation",
        )),
        Verb::Deliver(DeliverVerb::Withdraw { reason, .. }) => Some((
            Act::Withdraw,
            default_policy(),
            format!("deliver withdraw: {reason:?}"),
            "withdrawal",
        )),
        Verb::Plan(PlanVerb::Skip { reason, .. }) => {
            let p = writfold_kb::plan::required::find(kb, None)
                .map(|r| r.author_policy())
                .unwrap_or_else(|_| default_policy());
            Some((Act::Skip, p, format!("plan skip: {reason:?}"), "skip"))
        }
        Verb::Plan(PlanVerb::Repin { reason, .. }) => Some((
            Act::Repin,
            default_policy(),
            format!("plan repin: {reason:?}"),
            "repin",
        )),
        Verb::Write(Write::SetStatus(s)) if s.state == "accepted" => Some((
            Act::Accept,
            kb_policy(kb),
            format!("status {} --set accepted", s.target),
            "acceptance",
        )),
        Verb::Proposal(ProposalVerb::Accept { id }) => Some((
            Act::Settle,
            kb_policy(kb),
            format!("proposals accept {id}"),
            "settlement",
        )),
        Verb::Proposal(ProposalVerb::Drop { id }) => Some((
            Act::Settle,
            kb_policy(kb),
            format!("proposals drop {id}"),
            "settlement",
        )),
        Verb::Sync(opts) if opts.allow_push => Some((
            Act::AllowPush,
            default_policy(),
            "sync --allow-push: everything on that branch, your own commits included, goes out within seconds of any write".into(),
            "push consent",
        )),
        _ => None,
    }
}
