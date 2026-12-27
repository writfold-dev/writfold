//! External checkers: a kind declared `freshness = "checked"` is checked by
//! the executable `writfold-check-<checker>` on `PATH`, over the
//! `writfold-checker/1` protocol ([`proto`]). Only `writfold kb stale`
//! (without `--offline`) runs checkers ([`ask`]): one process per kind per
//! run ([`spawn`]), side by side and within a bound for the whole
//! ([`side`]). Every other reader (gate grounding, `why`, the hooks,
//! `proposals accept`) reads the verdict `kb stale` cached, and a token it
//! has not checked is `unverifiable: not-checked`.
//!
//! No failure is ever fresh: an absent helper, a timeout, a non-zero exit,
//! a malformed, missing or duplicate reply, an unknown status, a refused
//! handshake and an unreadable token version each leave the token
//! unverifiable with the reason (decided by the kernel,
//! [`writfold_core::verdict::exchange`]).
pub(crate) mod cache;
mod held;
pub mod proto;
pub mod receipt;
pub mod record;
mod side;
pub(super) use spawn::at_once;
pub mod spawn;
pub mod verb;

use super::kinds::{self, Kinds};
use super::{Checked, Cite, Verdict, unverifiable};
use crate::error::Result;
use crate::session::Session;
pub use held::{Checkers, Stored, Unkept, installed};
use proto::{Description, Reply};
pub use receipt::Receipts;
use serde_json::Value;
pub use side::{Asked, Ended};
use std::collections::BTreeMap;
use std::path::Path;
use writfold_core::verdict::{self as kernel, Checker, Handshake, Observed, Said};

/// Verdicts of this run, by citation (path, ordinal).
pub type Answers = BTreeMap<(String, u32), Answered>;

/// What this run's checker said about one token, before any authored mark:
/// the verdict, the kernel's reading of the exchange (which decides whether
/// it may be recorded), and the reply's `at` and the checker's version.
#[derive(Clone, Debug)]
pub struct Answered {
    pub checked: Checked,
    pub checker: Checker,
    pub at: Option<String>,
    pub version: Option<String>,
}

/// One exchange with a checker about one kind.
#[derive(Clone, Debug)]
pub struct Exchange {
    pub description: Option<Description>,
    pub handshake: Handshake,
    /// Why the run or its output is unusable as a whole.
    pub failed: Option<String>,
    pub replies: BTreeMap<String, Vec<Reply>>,
    /// `failed` is that the deadline passed.
    pub timed_out: bool,
}

impl Exchange {
    /// Why nothing in the exchange counts, if anything says so.
    pub fn refused(&self, kind: &str, op: &str) -> Option<String> {
        self.failed.clone().or_else(|| match self.handshake {
            Handshake::Agreed => None,
            Handshake::Protocol => Some(format!("describe did not answer {}", proto::NAME)),
            Handshake::Kind => Some(format!("describe does not list kind {kind}")),
            Handshake::Op => Some(format!("describe does not list op {op}")),
        })
    }
}

/// Send `describe` and one `op` request per (id, fields) to the checker
/// `name`, run in `root`, as the caller's call holds it: in the sandbox, or
/// not at all, with why. `Ok(None)` when the checker is not on `PATH`.
fn held_exchange(
    how: &Checkers,
    (root, kinds): (&Path, &kinds::Kinds),
    (name, kind, op): (&str, &str, &str),
    requests: &[(String, Value)],
) -> std::result::Result<Option<Exchange>, &'static str> {
    let boxed = match held::start(how, (root, &held::probe()), kinds, kind) {
        held::Start::Free => None,
        held::Start::Sandbox(boxed) => Some(boxed),
        held::Start::Stored(why) => return Err(why),
    };
    let Some(program) = spawn::find(name) else {
        return Ok(None);
    };
    let deadline = spawn::Deadline::own();
    let at = (root, boxed.as_ref());
    Ok(Some(speak(&program, at, kind, op, requests, &deadline)))
}

/// One exchange with a checker already found, within `deadline`.
fn speak(
    program: &Path,
    (root, boxed): (&Path, Option<&held::Boxed>),
    kind: &str,
    op: &str,
    requests: &[(String, Value)],
    deadline: &spawn::Deadline,
) -> Exchange {
    let mut input = format!("{}\n", proto::describe());
    for (id, fields) in requests {
        input.push_str(&proto::request(op, id, kind, fields));
        input.push('\n');
    }
    let ran = spawn::run(program, (root, boxed), &input, deadline);
    let mut lines = ran.lines.iter();
    let description = lines.next().and_then(|l| proto::description(l));
    let handshake = kernel::handshake(description.as_ref().map(|d| d.described(kind, op)));
    let mut failed = ran.failed;
    let mut replies: BTreeMap<String, Vec<Reply>> = BTreeMap::new();
    for (n, line) in lines.enumerate() {
        match proto::reply(line) {
            Ok(r) if requests.iter().any(|(id, _)| *id == r.id) => {
                replies.entry(r.id.clone()).or_default().push(r);
            }
            Ok(r) => {
                failed.get_or_insert(format!("a reply for an unknown id {:?}", r.id));
            }
            Err(why) => {
                failed.get_or_insert(format!("line {}: {why}", n + 2));
            }
        }
    }
    Exchange {
        description,
        handshake,
        failed,
        replies,
        timed_out: ran.timed_out,
    }
}

/// The verdict of one token from its exchange.
fn judged(name: &str, kind: &str, x: &Exchange, id: &str, cite: &Cite) -> Answered {
    let fields = cite.sent_fields();
    let version = proto::token_version(&fields);
    let reads = x.description.as_ref().map(|d| d.token_versions.as_slice());
    let readable = version.is_some_and(|v| reads.unwrap_or_default().contains(&v));
    let replies = x.replies.get(id).map(Vec::as_slice).unwrap_or_default();
    let said: Vec<Option<Said>> = replies.iter().map(|r| r.said.clone().ok()).collect();
    let checker = kernel::exchange(x.handshake, x.failed.is_none(), readable, &said);
    let reply = replies.first();
    let mut head = format!("checker:{name}");
    if let Some(d) = &x.description {
        head = format!("{head}@{}", d.version);
        if let Some(at) = reply.and_then(|r| r.at.as_deref()) {
            head = format!("{head}:{at}");
        }
    }
    let detail = reply.and_then(|r| r.detail.clone());
    let verdict = match kernel::observed(Observed::Checked(checker)) {
        kernel::Verdict::Fresh => Verdict::Fresh,
        kernel::Verdict::Moved => match reply.and_then(|r| r.moved.clone()) {
            Some(m) => Verdict::Moved {
                path: m.path.filter(|p| cite.field("path").as_ref() != Some(p)),
                first: m.first,
                last: m.last,
            },
            None => Verdict::Unverifiable("moved without a range".into()),
        },
        kernel::Verdict::Changed => Verdict::Changed { detail },
        kernel::Verdict::Gone => Verdict::Gone { detail },
        _ => Verdict::Unverifiable(match checker {
            Checker::Absent => absent(kind),
            Checker::Version => format!(
                "token-version (v={}; {} reads {:?})",
                fields.get("v").and_then(Value::as_str).unwrap_or("1"),
                spawn::program(name),
                reads.unwrap_or_default()
            ),
            Checker::Said(_) => format!("checker: {}", detail.as_deref().unwrap_or("unverifiable")),
            Checker::Expired => cache::EXPIRED.into(),
            Checker::Failed => {
                let why = x.refused(kind, "check").unwrap_or_else(|| match replies {
                    [] => "no reply".into(),
                    [one] => one.said.clone().err().unwrap_or_default(),
                    _ => "more than one reply".into(),
                });
                format!("checker-failed ({kind}): {why}")
            }
        }),
    };
    Answered {
        checked: Checked {
            verdict,
            head,
            recorded: None,
        },
        checker,
        at: reply.and_then(|r| r.at.clone()),
        version: x.description.as_ref().map(|d| d.version.clone()),
    }
}

fn absent(kind: &str) -> String {
    format!("checker-absent ({kind})")
}

/// Nothing said in the sandbox is stored: what `job`, run there, leaves.
fn sandboxed(job: &side::Job<'_>, ended: Ended) -> Stored {
    Stored {
        kind: job.kind.to_owned(),
        checker: job.name.to_owned(),
        why: match ended {
            Ended::Answered => Unkept::Shown,
            Ended::Failed | Ended::Timeout => Unkept::Failed,
            Ended::Absent => Unkept::Absent,
        },
    }
}

/// Ask each declared checker about its kind's tokens among `cites`: one
/// process per kind, side by side ([`side`]). Malformed tokens and tokens
/// missing a required field are not sent (they are judged without the
/// checker). The answers do not depend on the order in which the checkers
/// finish: each token's verdict comes from its own kind's exchange. A
/// checker that `how` does not let start is left out, and named.
pub fn ask(
    root: &Path,
    kinds: &Kinds,
    cites: &[Cite],
    how: &Checkers,
) -> (Answers, Vec<Asked>, Vec<Stored>) {
    let mut by_kind: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, cite) in cites.iter().enumerate() {
        let Some(kind) = cite.kind.as_deref().filter(|_| cite.malformed.is_none()) else {
            continue;
        };
        if kinds.checker(kind).is_some() && kinds::missing(kinds, cite, kind).is_none() {
            by_kind.entry(kind).or_default().push(index);
        }
    }
    let mut stored = Vec::new();
    let available = held::probe();
    let jobs: Vec<side::Job<'_>> = by_kind
        .into_iter()
        .filter_map(|(kind, indexes)| {
            let requests = indexes
                .iter()
                .map(|i| (i.to_string(), cites[*i].sent_fields()))
                .collect();
            let name = kinds.checker(kind)?;
            let boxed = match held::start(how, (root, &available), kinds, kind) {
                held::Start::Free => None,
                held::Start::Sandbox(boxed) => Some(boxed),
                held::Start::Stored(why) => {
                    stored.push(Stored {
                        kind: kind.to_owned(),
                        checker: name.to_owned(),
                        why: Unkept::Held(why),
                    });
                    return None;
                }
            };
            Some(side::Job {
                kind,
                name,
                requests,
                boxed,
            })
        })
        .collect();
    let done = side::all(root, &jobs, side::Bounds::from_env());
    let mut answers = Answers::new();
    let mut asked = Vec::new();
    for (job, done) in jobs.iter().zip(done) {
        for (id, _) in &job.requests {
            let Some(cite) = id.parse::<usize>().ok().and_then(|i| cites.get(i)) else {
                continue;
            };
            let checked = match &done.exchange {
                Some(x) => judged(job.name, job.kind, x, id, cite),
                None => Answered {
                    checked: Checked {
                        verdict: Verdict::Unverifiable(absent(job.kind)),
                        head: format!("checker:{}", job.name),
                        recorded: None,
                    },
                    checker: Checker::Absent,
                    at: None,
                    version: None,
                },
            };
            answers.insert((cite.path.clone(), cite.ord), checked);
        }
        let run = done.asked(job);
        stored.extend(job.boxed.as_ref().map(|_| sandboxed(job, run.ended)));
        asked.push(run);
    }
    (answers, asked, stored)
}

/// The verdict of a token of the checked `kind`: this run's answer when
/// `kb stale` asked (a recorded verdict replaces only `checker-absent`),
/// else the newest of the cached row and the check receipts (aged against
/// the kind's `max_age`), else `not-checked`.
pub fn verdict(
    session: &Session<'_>,
    kinds: &Kinds,
    kind: &str,
    cite: &Cite,
    answers: &Answers,
    receipts: &Receipts,
) -> Result<Checked> {
    let lookup = cache::Lookup::default();
    verdict_with(&lookup, session, kinds, kind, cite, answers, receipts)
}

pub(super) fn verdict_with(
    lookup: &cache::Lookup,
    session: &Session<'_>,
    kinds: &Kinds,
    kind: &str,
    cite: &Cite,
    answers: &Answers,
    receipts: &Receipts,
) -> Result<Checked> {
    if let Some(missing) = kinds::missing(kinds, cite, kind) {
        return Ok(missing);
    }
    if let Some(answer) = answers.get(&(cite.path.clone(), cite.ord)) {
        let absent = answer.checker == Checker::Absent;
        if absent && let Some(recorded) = cache::recorded(session.now, kinds, kind, cite, receipts)
        {
            return Ok(recorded);
        }
        return Ok(answer.checked.clone());
    }
    let at = (&session.conn, session.now);
    let found = cache::pick(lookup, at, kinds, kind, cite, receipts)?;
    Ok(found.unwrap_or_else(|| unverifiable("not-checked".into())))
}

/// Offline: the verdict a cache reader would give a token of the checked
/// `kind` when it is `check-expired`, else `None` (offline reports nothing
/// else about checked kinds).
pub fn expired(
    session: &Session<'_>,
    kinds: &Kinds,
    kind: &str,
    cite: &Cite,
    receipts: &Receipts,
) -> Result<Option<Checked>> {
    let lookup = cache::Lookup::default();
    expired_with(&lookup, session, kinds, kind, cite, receipts)
}

pub(super) fn expired_with(
    lookup: &cache::Lookup,
    session: &Session<'_>,
    kinds: &Kinds,
    kind: &str,
    cite: &Cite,
    receipts: &Receipts,
) -> Result<Option<Checked>> {
    if kinds.max_age(kind).is_none() {
        return Ok(None);
    }
    let at = (&session.conn, session.now);
    let found = cache::pick(lookup, at, kinds, kind, cite, receipts)?;
    Ok(found.filter(
        |c| matches!(&c.verdict, Verdict::Unverifiable(why) if why.starts_with(cache::EXPIRED)),
    ))
}

/// Each declared checker that is not found: its name, and its kinds.
fn not_found(kinds: &Kinds) -> BTreeMap<&str, Vec<&str>> {
    let mut all: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for kind in kinds.iter() {
        if let Some(name) = kinds.checker(&kind.name)
            && spawn::find(name).is_none()
        {
            all.entry(name).or_default().push(&kind.name);
        }
    }
    all
}

fn left_out_line(name: &str) -> Option<String> {
    spawn::left_out(name)?;
    let why = spawn::missing(name);
    Some(format!("{why}; {} asks it", held::OWN_RUN))
}

/// The notes of an answer in which a token is `checker-absent`.
pub(crate) fn absent_notes(root: &Path) -> Vec<String> {
    const ABSENT: &str =
        "a checked kind's checker is not on PATH; `writfold kb checker list` names it";
    let Ok(kinds) = kinds::read(root) else {
        return vec![ABSENT.into()];
    };
    let missing = not_found(&kinds);
    let mut notes: Vec<String> = missing.keys().filter_map(|n| left_out_line(n)).collect();
    if notes.is_empty() || notes.len() < missing.len() {
        notes.push(ABSENT.into());
    }
    notes
}

/// The session-start lines naming each declared checker that is not found
/// (a `PATH` stat only; nothing is run). `None` when every one is found.
pub fn absent_line(root: &Path) -> Option<String> {
    let kinds = kinds::read(root).ok()?;
    let (mut absent, mut lines) = (Vec::new(), String::new());
    for (name, of) in not_found(&kinds) {
        match left_out_line(name) {
            Some(line) => lines.push_str(&format!("\n{line}\n")),
            None => absent.extend(
                of.iter()
                    .map(|kind| format!("{} (kind {kind})", spawn::program(name))),
            ),
        }
    }
    if !absent.is_empty() {
        lines.push_str(&format!(
            "\nCheckers not on PATH: {}; their citations stay unverifiable (`writfold kb checker list`)\n",
            absent.join(", ")
        ));
    }
    (!lines.is_empty()).then_some(lines)
}
