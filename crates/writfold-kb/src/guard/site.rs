//! One event at the guard site (#183, #184): the delivery guard, then the
//! rules, each judged where the command it matched acts
//! ([`super::matched`]), then the posture. `kb hook pre-tool-use` renders
//! the result as Claude Code expects; `kb guard check` prints it, logs
//! `via: check` and exits by it.
//!
//! An event the site cannot fully decide is undecided: the site file does
//! not parse, a rule file or directory cannot be read, or a required rule
//! did not load ([`causes`]). Its decision is the judged one joined with
//! the posture's ([`writfold_core::guard::combine`]): under `open` the
//! posture adds a pass, so the decision is today's; under `ask` or `deny`
//! it never passes, and the reason names the cause and the way out.
use super::posture::{self, FILE};
use super::timely::{self, Had, Timely};
use super::{delivery, matched, pre, problems_note};
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::Path;
use writfold_core::guard::{Decision, combine};
use writfold_core::site::{self as core, Basis, Posture};

/// What the site decided for one event.
pub struct Sited {
    pub decision: Decision,
    pub basis: Basis,
    pub posture: Posture,
    pub reasons: Vec<String>,
    pub stderr: String,
    /// The delivery guard denied it (its reason is the only one).
    pub delivery: bool,
    /// One row per judged rule.
    pub rules: Vec<Value>,
    /// The call's members with their own decisions, and how many were
    /// refused only because they share the call (#392).
    pub members: Vec<Value>,
    pub carried: usize,
    /// Why the event is undecided, when it is.
    pub causes: Vec<String>,
}

impl Sited {
    pub fn passed(basis: Basis, posture: Posture, stderr: String) -> Self {
        Sited {
            decision: Decision::Pass,
            basis,
            posture,
            reasons: Vec::new(),
            stderr,
            delivery: false,
            rules: Vec::new(),
            members: Vec::new(),
            carried: 0,
            causes: Vec::new(),
        }
    }

    /// An event the site could not decide at all (no KB, input that is not
    /// an event): the posture's decision.
    pub fn undecided(posture: Posture, cause: String, stderr: String) -> Self {
        let mut out = Sited::passed(Basis::Undecided, posture, stderr);
        out.causes.push(cause);
        out.settle();
        out
    }

    /// The decision with no fact read ([`weighed`]) as the answer of a
    /// hook whose time is over, for `why`: the rules' actions, joined
    /// with the posture's decision for an event that was not decided
    /// ([`timely::decision`]). `note` goes to stderr.
    pub fn late(mut self, why: String, note: &str) -> Self {
        let facts = match self.basis {
            Basis::Judged(_) => Timely::NotInTime(self.decision),
            Basis::NoRules | Basis::NoMatch | Basis::Undecided => Timely::NotMatched,
        };
        self.stderr.push_str(note);
        self.causes.push(why);
        self.decision = timely::decision(facts, self.posture);
        if core::decide(Basis::Undecided, self.posture) != Decision::Pass {
            self.basis = Basis::Undecided;
            self.reasons.push(reason(self.posture, &self.causes));
        }
        self
    }

    /// Join the posture's decision for the causes into the judged one.
    fn settle(&mut self) {
        if self.causes.is_empty() {
            self.decision = core::decide(self.basis, self.posture);
            return;
        }
        let undecided = core::decide(Basis::Undecided, self.posture);
        self.decision = combine(self.decision, undecided);
        if undecided != Decision::Pass {
            self.basis = Basis::Undecided;
            self.reasons.push(reason(self.posture, &self.causes));
        }
    }
}

/// A member nobody read where rules name commands (#715): its cause ends
/// so, and the way out is to write the command out.
const LEFT_END: &str = "and rules here name commands";

/// The causes that are a left member, written for [`reason`].
fn left_cause(member: &str) -> String {
    format!("{member} runs its arguments, {LEFT_END}")
}

/// The reason an undecided event did not pass.
pub fn reason(posture: Posture, causes: &[String]) -> String {
    if causes.iter().all(|c| c.ends_with(LEFT_END)) {
        return format!(
            "writfold guard (posture {}; a guard, not enforcement): not decided: {}; \
             next: write the command out, or ask the operator",
            posture.name(),
            causes.join("; ")
        );
    }
    format!(
        "writfold guard (posture {}; a guard, not enforcement): could not decide: {}; \
         fix it (writfold kb lint), or a person sets posture = \"open\" in {FILE}",
        posture.name(),
        causes.join("; ")
    )
}

/// Why the loaded rules leave the event undecided: a file or directory
/// that did not read or parse (an ID defined twice is not one), and a
/// required rule that did not load.
fn causes(loaded: Option<&matched::Loaded>, required: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for problem in loaded.into_iter().flat_map(|l| &l.problems) {
        if problem
            .report
            .diagnostics
            .iter()
            .all(|d| d.code != "file.twice")
        {
            out.push(problem.why());
        }
    }
    for id in required {
        if !loaded.is_some_and(|l| l.has(id)) {
            out.push(format!("required rule {id} did not load"));
        }
    }
    out
}

/// The effective posture and the site file's required rules; an
/// unparsable file is a cause.
fn site_file(ws: &Workspace, registration: Posture) -> (Posture, Vec<String>, Option<String>) {
    match posture::read(&ws.root) {
        Ok(Some(site)) => (
            core::stricter(registration, site.posture),
            site.required,
            None,
        ),
        Ok(None) => (registration, Vec::new(), None),
        Err(why) => (registration, Vec::new(), Some(why)),
    }
}

/// Keep the unclassified commands a `log` policy passed (#187); a log
/// that cannot be written changes no decision.
fn log_unclassified(
    ws: &Workspace,
    input: &Map<String, Value>,
    commands: &[String],
    now: i64,
) -> String {
    let text = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let entries = super::outbound::entries(text("session_id"), text("tool_name"), commands, now);
    match (super::log::path(ws), entries.is_empty()) {
        (Some(path), false) => match super::log::append(&path, &entries) {
            Ok(()) => String::new(),
            Err(why) => format!("writfold kb hook: {why}; the decision is unchanged\n"),
        },
        _ => String::new(),
    }
}

/// Decide one event, given as the canonical map ([`super::event`]), under
/// the registration's posture.
pub fn decide(
    ws: &Workspace,
    input: &Map<String, Value>,
    places: (&Path, Option<&Path>),
    now: i64,
    registration: Posture,
) -> Sited {
    decide_staged(ws, input, places, now, registration, None)
}

/// [`decide`], which tells a hook what it has as it goes (#1272): the
/// posture once the site file is read, and, once the rules are matched
/// and before any fact is read, the decision with no fact read
/// ([`weighed`]). A hook whose time is over answers from the last of
/// these ([`timely::answer`]).
pub fn decide_staged(
    ws: &Workspace,
    input: &Map<String, Value>,
    (cwd, home): (&Path, Option<&Path>),
    now: i64,
    registration: Posture,
    tell: Option<&dyn Fn(Had)>,
) -> Sited {
    // In a hook: one wait for the index and one time for work for the
    // whole decision (#1270, #1272), also on the thread it is made on.
    let work = ws.hook.then(crate::hook::site::work);
    let _whole = crate::index::wait::Whole::begin(work);
    let (posture, required, broken) = site_file(ws, registration);
    let site = SiteRead {
        posture,
        required: &required,
        broken: broken.as_deref(),
        cwd,
    };
    let call = matched::Call::read(input, cwd, home);
    if let Some(tell) = tell {
        tell(Had::Began(posture));
    }
    let loaded = matched::Loaded::find(&ws.root, &call.places(), now);
    let at = (loaded.as_ref(), &call);
    if let Some(tell) = tell {
        let unread = weighed(ws, input, at, now, &site, Some(timely::UNREAD));
        tell(Had::Matched(Box::new(unread)));
    }
    let mut out = weighed(ws, input, at, now, &site, None);
    if out.delivery {
        return out;
    }
    super::flow_site::enforce(ws, input, site.cwd, &mut out);
    if let Err(why) = admitted(ws, input, at, now, out.decision) {
        out.stderr.push_str(&format!("writfold kb hook: {why}\n"));
        out.causes.insert(usize::from(site.broken.is_some()), why);
    }
    out.settle();
    out
}

/// The site of one decision: the posture in force, the site file's
/// required rules and why it did not parse, and the event's directory.
struct SiteRead<'a> {
    posture: Posture,
    required: &'a [String],
    broken: Option<&'a str>,
    cwd: &'a Path,
}

/// The decision of the delivery guard and of the rules for the call,
/// with its causes, before the call's `admit` line and the posture.
///
/// With `unread` nothing is read from the KB and nothing is written:
/// every covered member and every matched rule is decided as one that
/// could not read the KB, for that reason.
fn weighed(
    ws: &Workspace,
    input: &Map<String, Value>,
    (loaded, call): (Option<&matched::Loaded>, &matched::Call<'_>),
    now: i64,
    site: &SiteRead<'_>,
    unread: Option<&str>,
) -> Sited {
    let posture = site.posture;
    let mut stderr = String::new();
    let mut asked = Vec::new();
    let delivered = match unread {
        Some(why) => delivery::unread(ws, input, site.cwd, why),
        None => delivery::judge(ws, input, site.cwd, now),
    };
    match delivered {
        Ok(Some(v)) if v.decision == Decision::Deny => {
            let mut out = Sited::passed(Basis::Judged(Decision::Deny), posture, stderr);
            out.decision = Decision::Deny;
            out.reasons = v.reasons;
            out.delivery = true;
            return out;
        }
        Ok(Some(v)) => {
            if unread.is_none() {
                stderr.push_str(&log_unclassified(ws, input, &v.logged, now));
            }
            if v.decision == Decision::Ask {
                asked = v.reasons;
            }
        }
        Ok(None) => {}
        Err(why) => stderr = format!("writfold kb hook: {why}\n"),
    }
    let mut out = match loaded {
        None => Sited::passed(Basis::NoRules, posture, stderr),
        Some(loaded) => judged(ws, input, (loaded, call), now, ((posture, stderr), unread)),
    };
    if !asked.is_empty() {
        out.decision = combine(out.decision, Decision::Ask);
        out.basis = Basis::Judged(out.decision);
        asked.append(&mut out.reasons);
        out.reasons = asked;
    }
    out.causes = (site.broken.map(str::to_owned).into_iter())
        .chain(causes(loaded, site.required))
        .chain(left_members(call, loaded, out.basis))
        .collect();
    out
}

/// The call's `admit` line (#754), written before the answer unless the
/// answer is a denial; a line that cannot be written leaves the call
/// undecided.
fn admitted(
    ws: &Workspace,
    input: &Map<String, Value>,
    (loaded, call): (Option<&matched::Loaded>, &matched::Call<'_>),
    now: i64,
    decision: Decision,
) -> Result<(), String> {
    match (loaded, decision) {
        (Some(loaded), Decision::Pass | Decision::Ask) => {
            super::stop_scope::admit(ws, input, (loaded, call), now)
        }
        _ => Ok(()),
    }
}

/// The members nobody read, as causes, when the call is left undecided by
/// them: where some rule names commands, and no rule has refused the call
/// (`guard::call::with_left`, proved: a refusal is kept whatever was left).
fn left_members(
    call: &matched::Call<'_>,
    loaded: Option<&matched::Loaded>,
    basis: Basis,
) -> Vec<String> {
    let left: Vec<String> = (call.invocations.iter())
        .filter(|i| super::outbound::opaque_read(i))
        .map(|i| i.words.join(" "))
        .collect();
    let names = loaded.is_some_and(matched::Loaded::names_commands);
    match writfold_core::guard::call::with_left(basis, !left.is_empty(), names) {
        Basis::Undecided if basis != Basis::Undecided => {
            left.iter().map(|m| left_cause(m)).collect()
        }
        _ => Vec::new(),
    }
}

/// The call's members, each with why nobody judged it (A8 of #392): a
/// program that runs its arguments, or a command whose directory was told
/// but is past what one call judges ([`matched::MOST`]).
fn members(call: &matched::Call<'_>, groups: &[matched::Group<'_>]) -> Vec<pre::Command> {
    use super::refusal::{PAST_MOST, RUNS_ARGUMENTS};
    use crate::shell::Dir;
    (call.invocations.iter())
        .filter(|i| !i.words.is_empty())
        .map(|i| {
            let joined = i.words.join(" ");
            let past = matches!(i.dir, Dir::At(_))
                && groups.iter().any(|g| {
                    matches!(g.place, super::require::Place::Unknown(_))
                        && g.commands.contains(&joined)
                });
            let left = if super::outbound::opaque_read(i) {
                Some(RUNS_ARGUMENTS)
            } else if past {
                Some(PAST_MOST)
            } else {
                None
            };
            (joined, left)
        })
        .collect()
}

fn judged(
    ws: &Workspace,
    input: &Map<String, Value>,
    (loaded, call): (&matched::Loaded, &matched::Call<'_>),
    now: i64,
    ((posture, mut stderr), unread): ((Posture, String), Option<&str>),
) -> Sited {
    stderr.push_str(&problems_note(&loaded.problems));
    let groups = matched::groups(loaded, call);
    if groups.is_empty() {
        return Sited::passed(Basis::NoMatch, posture, stderr);
    }
    let commands = members(call, &groups);
    let decided = match unread {
        Some(why) => pre::unread(ws, input, (&groups, &commands), now, why),
        None => pre::judge(ws, input, (&groups, &commands), now),
    };
    stderr.push_str(&decided.stderr);
    let mut out = Sited::passed(Basis::Judged(decided.decision), posture, stderr);
    out.decision = decided.decision;
    out.reasons = decided.reasons;
    out.rules = decided.rules;
    out.members = decided.members;
    out.carried = decided.carried;
    out
}
