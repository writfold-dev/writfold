//! What `permit` made of a call, in the operator's words: asked, or refused
//! by whom and with what next step.
use super::Engine;
use crate::id::AgentId;
use crate::profile::act_label;
use crate::site::Verdict;
use crate::standings::Reach;
use crate::tool::Call;
use crate::wants::{Act, Want, Wants};
use writfold_core::guard::Decision;
use writfold_core::native::{
    approval::{Mode, Standing},
    authority::{By, Permitted},
};

/// The right a spawn's `askable` names for `act`.
fn askable_name(act: Act) -> Option<&'static str> {
    match act {
        Act::Send => None,
        other => Some(act_label(other).0),
    }
}

/// A child that was not given `what` and may not ask for it.
fn unasked(what: &str) -> (String, String) {
    (
        format!("this agent holds no {what} grant and may not ask the operator for one"),
        "do without it, or say so in your report: your parent can do this itself or name it in the spawn's `askable`".into(),
    )
}

/// The verb of a `kb` line, by its two leading words; where an option or a
/// quote stands there, which words are the verb is the program's parser's to
/// say, so the line is shown.
fn asked_line(line: &str) -> String {
    let lead: Vec<&str> = line.split_whitespace().take(2).collect();
    let plain = |word: &&str| !word.starts_with('-') && !word.contains(['"', '\'']);
    if lead.iter().all(plain) {
        return lead.join(" ");
    }
    let row: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut short: String = row.chars().take(60).collect();
    if short.len() < row.len() {
        short.push('…');
    }
    short
}

/// What `of` reaches for, in words. A `kb` line that reaches for nothing is
/// asked about by a rule on its verb, and is named: a waiver is recorded,
/// not read.
fn asked_words(call: &Call, of: &[Want]) -> String {
    let reaches = crate::standings::reaches_in(of);
    if call.kind == crate::tool::Kind::Kb && reaches == [Reach::Observe] {
        return format!("`kb {}`", asked_line(&call.subject));
    }
    if call.kind == crate::tool::Kind::Spawn && reaches == [Reach::Observe] {
        return format!("starting `{}` under a bound", call.subject);
    }
    let named: Vec<&str> = reaches.iter().map(|reach| reach.words()).collect();
    named.join(" and ")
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
        let check_musts = self.musts(call, wants);
        if let Some(reason) = super::bound::outside_reason(self, call, &check_musts) {
            let mut denied = Verdict::deny(
                &reason,
                "stay within the approved bound, or report what else is needed",
            );
            denied.injected = verdict.injected.clone();
            return Some(denied);
        }
        let (musts, permitted) = self.permitted(call, wants);
        if permitted.word == verdict.decision.word() {
            return None;
        }
        // In open a rule's `ask` is held: the verdict it came with passes.
        let named = |places: &[usize]| -> Vec<Want> {
            (places.iter())
                .filter_map(|at| musts.get(*at).cloned())
                .collect()
        };
        let words = |of: &[Want]| asked_words(call, of);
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
        shown.decision = permitted.word.into();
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

    /// Whether the agent of `call` may raise a box for it: for a call that
    /// lacks rights, its `askable` names every one of them; for any other,
    /// it names the call's kind.
    pub(super) fn may_ask_for(&self, call: &Call) -> bool {
        let lacked = self.lacked_by(call);
        if lacked.is_empty() {
            return self.may_ask(call.agent, self.effect(call));
        }
        lacked.iter().all(|act| self.named(call.agent, *act))
    }

    /// The acts `call` cannot do without that its agent was not given: what
    /// a box would ask of the parent's `no`. With no operator nothing is
    /// asked, so it is read from the call and not from the box.
    fn lacked_by(&self, call: &Call) -> Vec<Act> {
        let Ok(wants) = self.wants(call) else {
            return Vec::new();
        };
        let lacks = self.lacks(call.agent);
        (self.musts(call, &wants).iter())
            .map(|want| want.act)
            .filter(|act| lacks.iter().any(|(lacked, _)| lacked == act))
            .collect()
    }

    /// Whether the `askable` of `agent` names the right `act` needs.
    pub(super) fn named(&self, agent: AgentId, act: Act) -> bool {
        askable_name(act).is_some() && self.may_ask(agent, act)
    }

    /// In open a rule's `ask` is held: a quiet line says it was let through.
    pub(super) fn say_let_through(
        &self,
        agent: AgentId,
        rule: Option<String>,
        out: &mut Vec<crate::event::Command>,
    ) {
        if let Some(why) =
            rule.filter(|_| self.mode() == writfold_core::native::approval::Mode::Open)
        {
            let text = format!("a rule asked about this call ({why}); open let it through");
            out.push(crate::event::Command::Show(crate::event::View::Notice {
                agent,
                text,
            }));
        }
    }

    /// Why an agent that may not ask is refused a call it would be asked
    /// about: the first right it lacks and does not name.
    pub(super) fn may_not_ask(&self, call: &Call) -> (String, String) {
        let unnamed = (self.lacked_by(call).into_iter())
            .find(|act| !self.named(call.agent, *act))
            .and_then(askable_name);
        match unnamed {
            Some(name) => unasked(name),
            // Nothing is lacked: the question is about something the child
            // holds, and goes by the call's kind.
            None => {
                let kind = act_label(self.effect(call)).0;
                (
                    "this agent may not ask the operator for that effect".into(),
                    format!(
                        "do without it, or say so in your report: your parent can name `{kind}` in the spawn's `askable`"
                    ),
                )
            }
        }
    }

    /// What no operator means for a right the agent was not given: whether
    /// it could have asked, had there been one.
    fn nobody_lends(&self, call: &Call, want: &Want) -> Option<(String, String)> {
        let lacks = self.lacks(call.agent);
        lacks.iter().find(|(act, _)| *act == want.act)?;
        if !self.may_ask_for(call) {
            return Some(self.may_not_ask(call));
        }
        let name = askable_name(want.act)?;
        Some((
            format!("this agent holds no {name} grant and there is no operator to ask"),
            "do without it, or say so in your report".into(),
        ))
    }

    /// The line for a child that was started without the right.
    fn not_given(&self, call: &Call, want: &Want, words: &str) -> (String, String) {
        let lacks = self.lacks(call.agent);
        let lacked = lacks.iter().find(|(act, _)| *act == want.act);
        // The free run is no right of its own: a child lacking any has none.
        if want.act == Act::Run
            && lacked.is_none()
            && let Some((_, first)) = lacks.first()
        {
            return (
                format!(
                    "this agent was not given {first}, so it has no command outside the sandbox"
                ),
                "run it contained, or do without it".into(),
            );
        }
        // A parent lent out shared write or plan while a child lives.
        if self
            .agents
            .get(&call.agent)
            .is_some_and(|state| state.parent.is_none())
        {
            let what = lacked.map_or(words, |(_, what)| what.trim_start_matches("the "));
            return (
                format!("this agent lent {what} to a live child"),
                "wait for the child to end".into(),
            );
        }
        let what = lacked.map_or(words, |(_, what)| what.trim_start_matches("the "));
        // In open nothing is asked, which is why no question came; elsewhere
        // none comes for a right that `askable` does not name.
        let open = self.mode() == Mode::Open;
        if !open && let Some(name) = lacked.and_then(|(act, _)| askable_name(*act)) {
            return unasked(name);
        }
        let who = if open {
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

    /// `mine` is a step of whoever has the operator's files and keys; a
    /// child has its report.
    fn next_step(&self, agent: AgentId, mine: &str) -> String {
        let child = (self.agents.get(&agent)).is_some_and(|state| state.parent.is_some());
        match child {
            true => "do without it, or say so in your report".to_owned(),
            false => mine.to_owned(),
        }
    }

    /// Why `want` is refused, by who refused it, and the next step.
    fn refusal(&self, call: &Call, want: &Want, by: By, words: &str) -> (String, String) {
        let reach = crate::standings::reach_of(want);
        match by {
            By::Reserved => (
                format!(
                    "{} is in a reserved place (.git, .writfold/ or ~/.config/writfold), which no tool writes",
                    call.subject
                ),
                "name another path".into(),
            ),
            By::NoOperator => self.nobody_lends(call, want).unwrap_or_else(|| {
                let why = format!("{words} needs the operator's approval and there is no operator");
                let fix = match crate::web::origin_of(&call.subject) {
                    Some(origin) if call.kind == crate::tool::Kind::Web => {
                        self.web_unasked(call, &origin)
                    }
                    _ => self.next_step(call.agent, "none without an operator"),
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
                    let out = format!("take `\"web\"` out of `[never]` in {by}");
                    self.next_step(call.agent, &out)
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
