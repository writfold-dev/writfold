//! Recheck one direct adapter exchange (#146). The host is trusted to
//! capture each side independently, not to pass through a peer's report.
//! No permission, source verification, delivery claim or persisted verdict.
mod live;

use super::invocation::sha;
use crate::workspace::{GitTool, Workspace};
use std::path::{Path, PathBuf};
use writfold_core::guard::Fact;
use writfold_core::native::read::{Contract, contract};
use writfold_domain::GitObjectId;
use writfold_sources::read_contract;

pub use live::bind_read;

/// Explicit trusted worktree roots. Never resolve a default run or step.
pub struct Target<'a> {
    pub workspace: &'a Workspace,
    pub git: &'a GitTool,
    pub repo: &'a Path,
    pub package: &'a Path,
    pub run: &'a str,
    pub step: &'a str,
    pub invocation: &'a str,
}

/// Resolved from Core, not accepted as a JSON report. The canonical record
/// binds the invocation, agent, run and step. The closure includes the
/// plan parent, which pins the entire event and policy cut.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Binding {
    invocation: (PathBuf, String),
    closure: (String, String),
    package: String,
    definition: String,
    subject: Source,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Source {
    repo: PathBuf,
    git_dir: PathBuf,
    commit: GitObjectId,
}

impl Binding {
    /// Full subject HEAD observed when this binding was resolved.
    pub fn commit(&self) -> &GitObjectId {
        &self.subject.commit
    }
}

/// Host attempt, SHA-256 of the complete journal identity (including the
/// session and generations), and SHA-256 of the trusted adapter binary.
/// These are compared, not authenticated here. Never use a provider call ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub attempt: [u8; 16],
    pub identity: [u8; 32],
    pub build: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Pin(usize, String);

fn pin(bytes: &[u8]) -> Pin {
    Pin(bytes.len(), sha(bytes))
}

/// Intent-side capture. Not evidence that the adapter ran.
pub struct Pending {
    binding: Binding,
    identity: Identity,
    request: Pin,
}

impl Pending {
    /// Pin the exact request bytes the host intends to send.
    pub fn capture(binding: &Binding, identity: Identity, request: &[u8]) -> Self {
        Self {
            binding: binding.clone(),
            identity,
            request: pin(request),
        }
    }
}

/// Adapter-side capture. Take the request from adapter entry, not by
/// copying the pending pin, and the complete reply from the same operation.
pub struct Observed {
    entry: Pending,
    reply: Pin,
}

impl Observed {
    /// Pin a complete exchange as seen on the adapter side.
    pub fn capture(binding: &Binding, identity: Identity, request: &[u8], reply: &[u8]) -> Self {
        Self {
            entry: Pending::capture(binding, identity, request),
            reply: pin(reply),
        }
    }
}

/// The affected field only. Do not include private payloads in diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    Missing(&'static str),
    Moved(&'static str),
    Unsupported(&'static str),
    Malformed(&'static str),
    Mismatch(&'static str),
}

/// Private contract report. `first` names the first fact determining the verdict.
#[derive(Debug)]
pub struct Check {
    pub facts: Contract,
    pub verdict: Fact,
    pub first: Option<Fault>,
}

type Evidence = Result<(), Fault>;

fn fact(test: &Evidence) -> Fact {
    match test {
        Ok(()) => Fact::Met,
        Err(Fault::Missing(_)) => Fact::Unknown,
        Err(Fault::Mismatch(_) | Fault::Moved(_) | Fault::Malformed(_) | Fault::Unsupported(_)) => {
            Fact::Unmet
        }
    }
}

fn same<T: PartialEq>(name: &'static str, want: &T, got: Option<&T>) -> Evidence {
    match got {
        None => Err(Fault::Missing(name)),
        Some(value) if value == want => Ok(()),
        Some(_) => Err(Fault::Mismatch(name)),
    }
}

// Do not let a missing side mask a known substitution on the other side.
fn both(a: Evidence, b: Evidence) -> Evidence {
    let result = writfold_core::query::matched(&[fact(&a), fact(&b)]);
    if fact(&a) == result { a } else { b }
}

fn compare<T: PartialEq>(
    name: &'static str,
    (expected, entry): (&Binding, Option<&Binding>),
    field: fn(&Binding) -> &T,
    now: Result<T, Fault>,
) -> Evidence {
    let want = field(expected);
    let current = now.and_then(|actual| (actual == *want).then_some(()).ok_or(Fault::Moved(name)));
    both(current, same(name, want, entry.map(field)))
}

fn bindings(expected: &Binding, now: live::Measurements, entry: Option<&Binding>) -> [Evidence; 5] {
    let pair = (expected, entry);
    [
        compare("invocation", pair, |b| &b.invocation, now.invocation),
        compare("closure", pair, |b| &b.closure, now.closure),
        compare("package", pair, |b| &b.package, now.package),
        compare("profile", pair, |b| &b.definition, now.definition),
        compare("subject", pair, |b| &b.subject, now.subject),
    ]
}

fn shape<T>(
    field: &'static str,
    frame: Option<&[u8]>,
    parse: fn(&[u8]) -> Result<T, writfold_sources::CodecError>,
) -> Evidence {
    match parse(frame.ok_or(Fault::Missing(field))?) {
        Ok(_) => Ok(()),
        Err(_) => Err(Fault::Malformed(field)),
    }
}

/// Re-resolve Core and reparse the two retained frames on every check.
/// Missing capture is not a tool error. Even `Met` can describe a tool error
/// or a well-formed wrong answer: source fidelity is a separate judgment.
pub fn check_read(
    target: &Target<'_>,
    pending: &Pending,
    observed: Option<&Observed>,
    request: Option<&[u8]>,
    reply: Option<&[u8]>,
) -> Check {
    let entry = observed.map(|o| &o.entry);
    let [invocation, closure, package, profile, subject] = bindings(
        &pending.binding,
        live::measure(target),
        entry.map(|e| &e.binding),
    );
    let attempt = same("attempt", &pending.identity, entry.map(|e| &e.identity));
    let input = both(
        same(
            "adapter request",
            &pending.request,
            entry.map(|e| &e.request),
        ),
        same("request", &pending.request, request.map(pin).as_ref()),
    );
    let output = observed
        .ok_or(Fault::Missing("reply"))
        .and_then(|o| same("reply", &o.reply, reply.map(pin).as_ref()));
    let input_shape = shape("request", request, read_contract::request);
    let output_shape = shape("reply", reply, read_contract::response);
    let facts = Contract {
        invocation: fact(&invocation),
        closure: fact(&closure),
        package: fact(&package),
        profile: fact(&profile),
        attempt: fact(&attempt),
        subject: fact(&subject),
        request: fact(&input),
        reply: fact(&output),
        input_shape: fact(&input_shape),
        output_shape: fact(&output_shape),
    };
    let verdict = contract(&facts);
    let first = [
        invocation,
        closure,
        package,
        profile,
        attempt,
        subject,
        input,
        output,
        input_shape,
        output_shape,
    ]
    .into_iter()
    .find(|test| fact(test) == verdict)
    .and_then(Result::err);
    Check {
        facts,
        verdict,
        first,
    }
}
