//! `kb handoff check` (#57) and the judgment of `receive` (#376): did every gate the operator requires pass,
//! mechanically, on this candidate? The required set and the approved
//! definitions are read at the pinned policy revision ([`policy`]); the evidence is the
//! run's receipts, judged against each approved definition and the
//! candidate commit's scoped content; the decision is
//! [`writfold_core::handoff::checked`]. Only `receive` runs commands.
mod origins;
pub mod policy;
pub mod receive;
mod rows;

use crate::emit::Answer;
use crate::error::{KbError, Result};
use crate::gate::about::Asked;
use crate::gate::status::{Filings, judge_gate};
use crate::gate::subject::Snapshot;
use crate::index::query::Rec;
use crate::session::Session;
use origins::Call;
use std::path::Path;
use writfold_core::handoff::{Item, checked};
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GitExecutable, kb_commit};

/// The base a receiver measures from (#507): the revision it named and the
/// merge base of that revision and the candidate.
#[derive(Clone, Debug)]
pub struct ReceiverBase {
    pub given: String,
    pub commit: String,
}

/// Resolve the receiver's `--base` against the candidate, or refuse in the
/// words `gate run --base` refuses with. Nothing is judged before it.
pub(crate) fn receiver_base(
    git: &GitExecutable<'_>,
    subject: &crate::gate::subject::Subject,
    asked: Option<&str>,
    candidate: &GitObjectId,
) -> Result<Option<ReceiverBase>> {
    let Some(given) = asked else { return Ok(None) };
    if !crate::gate::base::is_revision(given) {
        return Err(KbError::Refused(format!(
            "--base {given:?} is not a revision name (one word, not starting with `-`)"
        )));
    }
    match crate::gate::base::resolve(git, subject, given, candidate) {
        crate::gate::base::Resolved::One(commit) => Ok(Some(ReceiverBase {
            given: given.to_owned(),
            commit,
        })),
        crate::gate::base::Resolved::Not(why) => Err(KbError::Refused(format!(
            "not judged: the receiver names base {given}, and it does not resolve to one commit here ({why}); nothing was run or written"
        ))),
    }
}

/// What one required gate came to, for the rows.
pub struct Judged {
    pub id: String,
    pub item: Item,
    /// The approved definition's path (or why there is none).
    pub definition: std::result::Result<String, String>,
    /// The receipt the standing rests on, and the commit it was taken at.
    pub receipt: Option<(String, String)>,
    /// A checklist gate (#169): it stands on statements at best.
    pub checklist: bool,
}

fn commit(
    git: &GitExecutable<'_>,
    subject: &crate::gate::subject::Subject,
    spec: &str,
    flag: &str,
) -> Result<GitObjectId> {
    let found = kb_commit(
        git,
        subject.reads(),
        spec,
        crate::workspace::budgets()?,
        &crate::workspace::CANCELLED,
    )?;
    found.ok_or_else(|| {
        KbError::Usage(format!(
            "{flag} {spec}: no such commit in {}",
            subject.top.display()
        ))
    })
}

/// The handoff answer for `rec`'s receipts, the candidate and the policy.
pub fn check(
    session: &Session<'_>,
    rec: &Rec,
    (policy_rev, candidate_rev): (&str, &str),
    (repo, base, about): (Option<&Path>, Option<&str>, &[String]),
    cwd: &Path,
) -> Result<Answer> {
    let git = (session.git.as_ref()).ok_or_else(|| KbError::Refused("handoff needs Git".into()))?;
    let subject = crate::gate::locate(session, rec, repo, cwd)?.ok_or_else(|| {
        KbError::Refused("no subject repository: run inside one, or pass --repo DIR".into())
    })?;
    let policy_commit = commit(git, &subject, policy_rev, "--policy")?;
    let candidate = commit(git, &subject, candidate_rev, "--candidate")?;
    let required = policy::read(git, &subject, &policy_commit)?;
    let receiver = receiver_base(git, &subject, base, &candidate)?;
    let snapshot = crate::gate::subject::at_commit(git, &subject, candidate)?;
    let gates = required.definitions.iter().flatten();
    let asked = Asked::read(about, gates, "no required gate", (cwd, &subject.top))?;
    Ok(judge(
        session,
        rec,
        &subject,
        snapshot,
        (&policy_commit, policy_rev),
        required,
        (Call::Check, receiver.as_ref(), asked),
    ))
}

fn undefined(id: &str, why: String) -> Judged {
    Judged {
        id: id.to_owned(),
        item: Item {
            defined: false,
            approved: false,
            based: true,
            standing: writfold_core::gate::Standing::Checked(writfold_core::gate::State::Open),
        },
        definition: Err(why),
        receipt: None,
        checklist: false,
    }
}

/// Judge against the pinned candidate tree and the already bound policy.
fn judge(
    session: &Session<'_>,
    rec: &Rec,
    subject: &crate::gate::subject::Subject,
    mut snapshot: Snapshot,
    policy: (&GitObjectId, &str),
    required: policy::Required,
    (call, receiver, asked): (Call, Option<&ReceiverBase>, Asked),
) -> Answer {
    let repo = subject.name.as_str();
    let scopes: Vec<String> = (required.definitions.iter().flatten())
        .flat_map(|d| d.scope.clone())
        .collect();
    if let Some(git) = &session.git {
        snapshot.attach(git, session.ws, scopes.iter().map(String::as_str));
    }
    let mut filings = Filings::read(&session.ws.root, &crate::runs::dir(rec), &rec.id);
    filings.asked = asked;
    let valid = filings.parsed();
    let clock = crate::gate::pins::Clock::read(session);
    let mut judged = Vec::new();
    for (id, definition) in required.ids.iter().zip(required.definitions) {
        judged.push(match definition {
            Err(why) => undefined(id, why),
            Ok(d) => {
                let content = snapshot.scoped(&d.patterns()).digest;
                let mine = filings.valid(repo);
                let approved =
                    (mine.iter()).any(|(_, r)| r.gate == d.id && r.definition == d.digest);
                let path = format!("{}/{}.toml", crate::gate::def::DIR, d.id);
                let checklist = d.is_checklist();
                let declared = d.base.is_some();
                let at = crate::gate::base::At {
                    subject,
                    commit: &snapshot.commit,
                    names: crate::gate::base::names(valid.iter().map(|(_, r)| *r)),
                };
                let present = crate::gate::premises::Present::read(session, [&d], &at);
                let one = judge_gate(d, &valid, &filings, repo, &content, (&clock, &present));
                // A checklist stands `attested` at best and is never
                // `satisfied` (`checklist.standing`), so a receiver refuses
                // it by its class, as a statement, whatever its rows say
                // (#169); its rows are not read here.
                let standing = match checklist {
                    true => writfold_core::gate::Standing::Attested,
                    false => one.standing,
                };
                let based = based(declared, receiver, &one);
                Judged {
                    id: one.label(),
                    item: Item {
                        defined: true,
                        approved,
                        based,
                        standing,
                    },
                    definition: Ok(path),
                    receipt: one.receipt.map(|(f, r)| (f.path.clone(), r.commit.clone())),
                    checklist,
                }
            }
        });
    }
    let items: Vec<Item> = judged.iter().map(|j| copy(&j.item)).collect();
    // Evidence read in full (#67): every receipt, statement and cover of
    // the run reads, and each directory was listed in full.
    let unread = filings.unread();
    let verdict = checked(unread.is_empty(), required.complete, &items);
    let mut answer = rows::answer(&judged, &verdict, rec, policy, &snapshot.commit, &unread);
    origins::finish(&mut answer, call, policy.0 == &snapshot.commit, &verdict);
    if let Some(base) = receiver {
        origins::base(&mut answer, call, (&base.given, &base.commit));
    }
    answer
}

/// Whether the base of every receipt the gate stands on is the receiver's:
/// the deciding one, and for a gate about several subjects each subject's
/// that is asked about (#1215).
fn based(
    declared: bool,
    receiver: Option<&ReceiverBase>,
    one: &crate::gate::status::Judged<'_>,
) -> bool {
    let groups = one.subjects.iter().flat_map(|s| {
        (s.groups.iter().enumerate())
            .filter(|(i, g)| s.named.is_none_or(|n| n == *i) && g.withdrawn.is_none())
    });
    binds(declared, receiver, one.receipt.map(|(_, r)| r))
        && groups
            .filter_map(|(_, g)| g.judged.receipt)
            .all(|(_, r)| binds(declared, receiver, Some(r)))
}

/// Whether the receipt's base is the receiver's
/// ([`writfold_core::gate::base::receiver_binds`]).
fn binds(
    declared: bool,
    receiver: Option<&ReceiverBase>,
    receipt: Option<&crate::gate::receipt::Receipt>,
) -> bool {
    let recorded = receipt
        .and_then(|r| r.base.as_ref())
        .map_or("", |b| &b.commit);
    let mine = receiver.map_or("", |b| &b.commit);
    writfold_core::gate::base::receiver_binds(
        declared,
        receiver.is_some(),
        recorded.as_bytes(),
        mine.as_bytes(),
    )
}

fn copy(item: &Item) -> Item {
    Item {
        defined: item.defined,
        approved: item.approved,
        based: item.based,
        standing: item.standing,
    }
}

/// The `handoff check` verb: its answer, name and arguments.
pub fn verb(
    session: &Session<'_>,
    verb: &crate::Verb,
    cwd: &Path,
) -> Result<(Answer, &'static str, Vec<String>)> {
    let crate::Verb::Handoff {
        policy,
        candidate,
        run,
        repo,
        base,
        about,
    } = verb
    else {
        return Err(KbError::Usage("not a handoff check".into()));
    };
    let flags = (
        run.as_deref(),
        repo.as_deref(),
        base.as_deref(),
        about.as_slice(),
    );
    answer(session, (policy, candidate), flags, cwd)
}

/// `handoff check` for the run named (else the current one): the answer,
/// the verb's name and its arguments.
pub fn answer(
    session: &Session<'_>,
    (policy, candidate): (&str, &str),
    (run, repo, base, about): (Option<&str>, Option<&Path>, Option<&str>, &[String]),
    cwd: &Path,
) -> Result<(Answer, &'static str, Vec<String>)> {
    let rec = crate::gate::target(session, run)?;
    let answer = check(session, &rec, (policy, candidate), (repo, base, about), cwd)?;
    let mut args = vec![policy.to_owned(), candidate.to_owned(), rec.id];
    args.extend(base.map(|b| format!("--base={b}")));
    Ok((answer, "handoff", args))
}
