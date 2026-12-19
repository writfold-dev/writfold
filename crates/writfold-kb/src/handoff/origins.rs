//! Bind each call site's four inputs to the proved receiver kernel (#376).
use crate::emit::Answer;
use writfold_core::guard::Fact;
use writfold_core::handoff::Verdict;
use writfold_core::receiver::{Origin, Origins, received};

#[derive(Clone, Copy)]
pub(super) enum Call {
    Check,
    Receive,
}

fn of(call: Call, same: bool) -> Origins {
    let (policy, execution) = match call {
        Call::Check => (Origin::Given, Origin::Given),
        Call::Receive => (Origin::Approved, Origin::Own),
    };
    let policy = if same { Origin::Candidate } else { policy };
    Origins {
        required: policy,
        definitions: policy,
        procedure: execution,
        evidence: execution,
    }
}

fn word(origin: Origin) -> &'static str {
    match origin {
        Origin::Approved => "approved",
        Origin::Candidate => "candidate",
        Origin::Given => "given",
        Origin::Own => "own",
    }
}

fn result(fact: Fact) -> &'static str {
    match fact {
        Fact::Met => "yes",
        Fact::Unmet => "no",
        Fact::Unknown => "unknown",
    }
}

/// Before there is a strict verdict, the candidate origin alone suffices.
pub(super) fn shared_policy() -> String {
    candidate_note(received(of(Call::Receive, true), Fact::Unknown))
}

fn candidate_note(fact: Fact) -> String {
    format!(
        "received={}: policy is the candidate; required and definitions are candidate-controlled",
        result(fact)
    )
}

/// The receiver's base and whose word it is: the caller's at `check`, the
/// receiver's own at `receive` (#507).
pub(super) fn base(answer: &mut Answer, call: Call, (given, commit): (&str, &str)) {
    let origin = word(of(call, false).procedure);
    answer.notes.push(format!(
        "base: {given}@{} ({origin}): a gate that declares a base is accepted only from a receipt made at this commit",
        &commit[..commit.len().min(12)]
    ));
    answer.trailer_json.push((
        "base",
        serde_json::json!({"given": given, "commit": commit, "origin": origin}),
    ));
}

pub(super) fn finish(answer: &mut Answer, call: Call, same: bool, verdict: &Verdict) {
    let origins = of(call, same);
    let strict = match verdict {
        Verdict::Accepted => Fact::Met,
        Verdict::Refused(..) => Fact::Unmet,
    };
    let fact = received(origins, strict);
    let inputs = [
        ("required", origins.required),
        ("definitions", origins.definitions),
        ("procedure", origins.procedure),
        ("evidence", origins.evidence),
    ];
    let parts: Vec<_> = inputs
        .iter()
        .map(|(key, origin)| format!("{key}={}", word(*origin)))
        .collect();
    answer.notes.push(format!("origins: {}", parts.join(" ")));
    let json = inputs
        .into_iter()
        .map(|(k, v)| (k.to_owned(), word(v).into()))
        .collect();
    answer
        .trailer_json
        .push(("origins", serde_json::Value::Object(json)));
    answer.words.push(("received", result(fact).into()));
    answer.flagged = match call {
        Call::Check => {
            answer
                .notes
                .push("handoff check judges the supplied policy and run; nothing was run".into());
            if same {
                answer.notes.push(candidate_note(fact));
            }
            matches!(verdict, Verdict::Refused(..))
        }
        Call::Receive => {
            let ran = if answer.rows.is_empty() {
                "no gates were required or run"
            } else {
                "this call ran the required gates"
            };
            answer.notes.push(format!(
                "{ran}; the launcher and private KB are the receiver's responsibility"
            ));
            !matches!(fact, Fact::Met)
        }
    };
}
