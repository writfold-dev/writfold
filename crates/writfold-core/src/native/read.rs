//! One direct pinned read (#146, #452). The host resolves complete identities
//! and preserves refusal details. None of these functions dispatches a call.
use crate::guard::{self, Decision, Fact};
use crate::site::{self, Basis, Posture};

/// Evidence for one observed request/reply pair. No caller-selected list:
/// an unknown fact cannot disappear by leaving a field out.
#[derive(Clone, Copy, Debug)]
pub struct Contract {
    pub invocation: Fact,
    pub closure: Fact,
    pub package: Fact,
    pub profile: Fact,
    pub attempt: Fact,
    pub subject: Fact,
    pub request: Fact,
    pub reply: Fact,
    pub input_shape: Fact,
    pub output_shape: Fact,
}

/// A known mismatch wins, then a gap. This says nothing about source truth.
pub fn contract(c: &Contract) -> Fact {
    crate::query::matched(&[
        c.invocation,
        c.closure,
        c.package,
        c.profile,
        c.attempt,
        c.subject,
        c.request,
        c.reply,
        c.input_shape,
        c.output_shape,
    ])
}

/// Why the line scanner stopped, not an assertion of completeness.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    Eof,
    Lines,
    Bytes,
}

/// Half-open byte interval and stopping reason.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub begin: usize,
    pub end: usize,
    pub stop: Stop,
}

/// The returned bytes must be exactly the independently selected slice.
/// Absence of a text reply is distinct from a successful empty read.
pub fn extent(
    source: &[u8],
    wanted: Range,
    reported: Option<Range>,
    size: usize,
    text: &[u8],
) -> bool {
    let Some(actual) = reported else {
        return false;
    };
    if size != source.len()
        || wanted.begin > wanted.end
        || wanted.end > size
        || actual.begin != wanted.begin
        || actual.end != wanted.end
    {
        return false;
    }
    match (wanted.stop, actual.stop) {
        (Stop::Eof, Stop::Eof) | (Stop::Lines, Stop::Lines) | (Stop::Bytes, Stop::Bytes) => {
            crate::bytes::same(&source[wanted.begin..wanted.end], text)
        }
        _ => false,
    }
}

/// Direct calls only. Resolve authority before collecting both guard bases.
#[derive(Clone, Copy, Debug)]
pub struct Authority {
    pub live: Fact,
    pub decoded: Fact,
    pub granted: Fact,
    pub covered: Fact,
    pub contained: Fact,
    pub active: Fact,
    pub delivery: Basis,
    pub rules: Basis,
}

/// An approval discharges only an Ask for this exact operation. The host
/// must resolve the call and consume the answer once under the writer.
pub fn admit(a: &Authority, call: Option<usize>, approval: Option<usize>) -> Decision {
    let Some(key) = call else {
        return Decision::Deny;
    };
    if !guard::all_met(&[
        a.live,
        a.decoded,
        a.granted,
        a.covered,
        a.contained,
        a.active,
    ]) {
        return Decision::Deny;
    }
    let delivery = site::decide(a.delivery, Posture::Deny);
    let rules = site::decide(a.rules, Posture::Deny);
    let decision = guard::combine(delivery, rules);
    if let Decision::Ask = decision
        && let Some(answer) = approval
        && answer == key
    {
        return Decision::Pass;
    }
    decision
}

#[cfg(test)]
mod tests;
