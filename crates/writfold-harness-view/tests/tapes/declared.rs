//! The effects of a tape's calls, as the host's tools declare them.
use writfold_harness::wants::{Act, At, Want};

/// What the run tool declares of `call`, as far as its box reads it.
pub fn wants_of(call: &writfold_harness::tool::Call) -> Vec<Want> {
    let asks = |key: &str| call.args.contains(&format!("\"{key}\":"));
    let beyond = |act| Want::new(act, At::Beyond, Vec::new());
    let mut all = Vec::new();
    if call.kind == writfold_harness::tool::Kind::Commit {
        all.push(Want::tree(Act::Commit));
    }
    if writfold_harness::standings::posts(&call.subject) {
        all.push(Want::tree(Act::Publish));
    }
    if asks("outside") {
        all.push(Want::new(Act::Run, At::Guarded, Vec::new()));
    }
    if asks("network") {
        all.push(beyond(Act::Reach));
    }
    if asks("read") {
        all.push(beyond(Act::Read));
    }
    if asks("write") {
        all.extend([beyond(Act::Write), Want::tree(Act::Write)]);
    }
    all
}
