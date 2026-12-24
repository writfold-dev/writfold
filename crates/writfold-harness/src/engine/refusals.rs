//! What `permit` made of a call, in the operator's words: asked, or refused
//! by whom and with what next step.
use super::Engine;
use crate::site::Verdict;
use crate::standings::Reach;
use crate::tool::Call;
use crate::wants::{Act, Want, Wants};
use writfold_core::guard::Decision;
use writfold_core::native::{approval::Standing, authority::By};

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
            _ if permitted.word == Decision::Pass => (String::new(), ""),
            None => (
                format!(
                    "{} needs the operator's approval",
                    words(&named(&permitted.asks))
                ),
                "",
            ),
            Some(refused) => {
                let want = musts.get(refused.at)?;
                self.refusal(call, want, refused.by, &words(std::slice::from_ref(want)))
            }
        };
        let mut shown = Verdict::deny(&reason, fix);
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

    /// Why `want` is refused, by who refused it, and the next step.
    fn refusal(&self, call: &Call, want: &Want, by: By, words: &str) -> (String, &'static str) {
        let reach = crate::standings::reach_of(want);
        match by {
            By::Reserved => (
                format!(
                    "{} is in a reserved place (.git, .writfold/), which no tool writes",
                    call.subject
                ),
                "name another path",
            ),
            By::NoOperator => (
                format!("{words} needs the operator's approval and there is no operator"),
                "none without an operator",
            ),
            By::Parent => {
                let what = (self.lacks(call.agent).into_iter())
                    .find(|(act, _)| *act == want.act)
                    .map_or(words, |(_, what)| what.trim_start_matches("the "));
                (format!("this agent holds no {what} grant"), "do without it")
            }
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
                        "run it contained, or do without it",
                    );
                }
                // Changing the work tree turned off bars a write beyond it too.
                let change = (want.act == Act::Write).then_some(Reach::Change);
                let off: Vec<Reach> = reach.into_iter().chain(change).collect();
                let words = (off.iter())
                    .find(|reach| self.standings.turned_off_by(**reach).is_some())
                    .map_or(words, |reach| reach.words());
                (
                    format!("{} turns off {words}", self.turned_off_by(&off)),
                    "do without it; only that file can turn it on",
                )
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
