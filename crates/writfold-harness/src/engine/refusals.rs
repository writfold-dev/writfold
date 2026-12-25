//! What `permit` made of a call, in the operator's words: asked, or refused
//! by whom and with what next step.
use super::Engine;
use crate::site::Verdict;
use crate::standings::Reach;
use crate::tool::Call;
use crate::wants::{Act, Want, Wants};
use writfold_core::guard::Decision;
use writfold_core::native::{
    approval::{Mode, Standing},
    authority::{By, Permitted},
};

/// A child that was not given `what` and may not ask for it.
fn unasked(what: &str) -> (String, String) {
    (
        format!("this agent holds no {what} grant and may not ask the operator for one"),
        "do without it, or say so in your report: your parent can do this itself or name it in the spawn's `askable`".into(),
    )
}

impl Engine {
    /// The files that turn off the first of `reaches` that is off.
    fn turned_off_by(&self, reaches: &[Reach]) -> String {
        (reaches.iter())
            .find_map(|reach| self.standings.turned_off_by(*reach))
            .unwrap_or_else(|| "a harness file".to_owned())
    }

    /// What `permit` makes of the call: held, asked or refused, in the
    /// operator's words. `None` when the site's verdict stands.
    pub(super) fn judged(&self, call: &Call, wants: &Wants, verdict: &Verdict) -> Option<Verdict> {
        // A rule's refusal keeps its own words.
        if verdict.decision == Decision::Deny {
            return None;
        }
        let (musts, permitted) = self.permitted(call, wants);
        if permitted.word == verdict.decision {
            return None;
        }
        // In open a rule's `ask` is held: the verdict it came with passes.
        let named = |places: &[usize]| -> Vec<Want> {
            (places.iter())
                .filter_map(|at| musts.get(*at).cloned())
                .collect()
        };
        let words = |of: &[Want]| {
            let reaches = crate::standings::reaches_in(of);
            let named: Vec<&str> = reaches.iter().map(|reach| reach.words()).collect();
            named.join(" and ")
        };
        let (reason, fix) = match permitted.refused {
            _ if permitted.word == Decision::Pass => (String::new(), String::new()),
            None => (
                format!(
                    "{} needs the operator's approval",
                    words(&named(&permitted.asks))
                ),
                String::new(),
            ),
            Some(refused) => {
                let want = musts.get(refused.at)?;
                self.refusal(call, want, refused.by, &words(std::slice::from_ref(want)))
            }
        };
        let mut shown = Verdict::deny(&reason, &fix);
        shown.decision = permitted.word;
        shown.injected = verdict.injected.clone();
        if fix.is_empty() {
            shown.fix = None;
        }
        if permitted.word == Decision::Pass {
            shown.reason = String::new();
        }
        Some(shown)
    }

    /// Why a call that passed is refused as it starts, and by whom.
    pub(super) fn start_refusal(
        &self,
        call: &Call,
        musts: &[Want],
        permitted: &Permitted,
    ) -> String {
        let said = (permitted.refused.as_ref()).and_then(|refused| {
            let want = musts.get(refused.at)?;
            let words: Vec<&str> = (crate::standings::reaches_in(std::slice::from_ref(want)))
                .iter()
                .map(|reach| reach.words())
                .collect();
            Some(self.refusal(call, want, refused.by, &words.join(" and ")))
        });
        match said {
            Some((reason, fix)) => format!("not run: {reason}; next: {fix}"),
            None => "not run: it was refused when it started".to_owned(),
        }
    }

    /// The line for a child that was started without the right.
    /// Why an agent that may not ask is refused a call it would be asked
    /// about.
    pub(super) fn may_not_ask(&self, call: &Call) -> (String, String) {
        let asks = self.asks_of(call);
        let lacked = (self.lacks(call.agent).into_iter())
            .find(|(act, _)| asks.iter().any(|effect| effect.act == *act));
        match lacked {
            Some((_, what)) => unasked(what.trim_start_matches("the ")),
            None => (
                "this agent may not ask the operator for that effect".into(),
                "name it in the spawn's askable".into(),
            ),
        }
    }

    /// What no operator means for a right the agent was not given: whether
    /// it could have asked, had there been one.
    fn nobody_lends(&self, call: &Call, want: &Want) -> Option<(String, String)> {
        let lacks = self.lacks(call.agent);
        let (_, what) = lacks.into_iter().find(|(act, _)| *act == want.act)?;
        let what = what.trim_start_matches("the ");
        if !self.may_ask(call.agent, super::effect::of(call)) {
            return Some(unasked(what));
        }
        Some((
            format!("this agent holds no {what} grant and there is no operator to ask"),
            "do without it, or say so in your report".into(),
        ))
    }

    fn not_given(&self, call: &Call, want: &Want, words: &str) -> (String, String) {
        let what = (self.lacks(call.agent).into_iter())
            .find(|(act, _)| *act == want.act)
            .map_or(words, |(_, what)| what.trim_start_matches("the "));
        // In open nothing is asked, which is why no question came.
        let who = if self.mode() == Mode::Open {
            "it was started without it, and in open nothing is asked"
        } else {
            "only the agent that started it can give it"
        };
        (
            format!("this agent holds no {what} grant: {who}"),
            format!(
                "do without it, or say so in your report: your parent can run this itself or start a child with `{what}`"
            ),
        )
    }

    /// Why `want` is refused, by who refused it, and the next step.
    fn refusal(&self, call: &Call, want: &Want, by: By, words: &str) -> (String, String) {
        let reach = crate::standings::reach_of(want);
        match by {
            By::Reserved => (
                format!(
                    "{} is in a reserved place (.git, .writfold/), which no tool writes",
                    call.subject
                ),
                "name another path".into(),
            ),
            By::NoOperator => self.nobody_lends(call, want).unwrap_or_else(|| {
                let why = format!("{words} needs the operator's approval and there is no operator");
                let fix = match crate::web::origin_of(&call.subject) {
                    Some(origin) if call.kind == crate::tool::Kind::Web => self.lists(&origin),
                    _ => "none without an operator".into(),
                };
                (why, fix)
            }),
            By::Parent => self.not_given(call, want, words),
            By::Rule(_) | By::OwnFile | By::Project | By::Mode(_) | By::Answer(_) | By::Nobody => {
                // A command outside the sandbox is also refused by a `no` on
                // what it could do there: say which, since nobody turned
                // `outside` off.
                let barred = (reach == Some(Reach::Outside)
                    && self.standings.declared(Reach::Outside) != Standing::Off)
                    .then(|| self.off_elsewhere())
                    .flatten();
                if let Some(other) = barred {
                    return (
                        format!(
                            "running outside the sandbox is refused: {} turns off {}",
                            self.turned_off_by(&[other]),
                            other.words()
                        ),
                        "run it contained, or do without it".into(),
                    );
                }
                // Changing the work tree turned off bars a write beyond it too.
                let change = (want.act == Act::Write).then_some(Reach::Change);
                let off: Vec<Reach> = reach.into_iter().chain(change).collect();
                let words = (off.iter())
                    .find(|reach| self.standings.turned_off_by(**reach).is_some())
                    .map_or(words, |reach| reach.words());
                let by = self.turned_off_by(&off);
                let fix = if call.kind == crate::tool::Kind::Web {
                    format!("take `web = \"off\"` out of `[effects]` in {by}")
                } else {
                    "do without it; only that file can turn it on".into()
                };
                (format!("{by} turns off {words}"), fix)
            }
        }
    }
}

/// The site's verdict, refused with `reason`.
pub(super) fn refused(of: &Verdict, reason: &str, fix: &str) -> Verdict {
    let mut verdict = Verdict::deny(reason, fix);
    verdict.injected = of.injected.clone();
    verdict
}
