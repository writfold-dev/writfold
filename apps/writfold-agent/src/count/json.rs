//! The same counts under stable names; `null` where nothing was recorded.
use super::{
    rows::{cached, middle, sum},
    tally::{Request, Tally},
};
use serde_json::{Value, json};

fn requests(list: &[&Request]) -> Value {
    let mut sizes: Vec<u64> = list.iter().filter_map(|one| one.input).collect();
    sizes.sort_unstable();
    json!({
        "requests": list.len(),
        "summaries": list.iter().filter(|one| one.summary).count(),
        "tokens_in": sum(list, |one| one.input),
        "cached_per_mille": cached(list),
        "tokens_out": sum(list, |one| one.output),
        "median_tokens_in": middle(&sizes, 50),
        "largest_tokens_in": sizes.last(),
    })
}

pub fn of(tally: &Tally) -> Value {
    let all: Vec<&Request> = tally.agents.values().flatten().collect();
    let agents: Vec<Value> = (tally.agents.iter())
        .map(|(number, list)| {
            let mut one = requests(&list.iter().collect::<Vec<_>>());
            one["agent"] = json!(number);
            one
        })
        .collect();
    let tools: serde_json::Map<String, Value> = (tally.tools.iter())
        .map(|(name, tool)| {
            let mut sizes: Vec<u64> = (tool.sizes.iter())
                .map(|size| u64::try_from(*size).unwrap_or(u64::MAX))
                .collect();
            sizes.sort_unstable();
            let row = json!({
                "calls": tool.calls, "failed": tool.failures(), "failures": tool.failed,
                "ended_non_zero": tool.non_zero, "stopped": tool.stopped,
                "no_outcome": tool.open, "results": sizes.len(),
                "median_bytes": middle(&sizes, 50), "p95_bytes": middle(&sizes, 95),
                "largest_bytes": sizes.last(), "partial": tool.partial,
            });
            ((*name).to_owned(), row)
        })
        .collect();
    let rights: serde_json::Map<String, Value> = (tally.rights.iter())
        .map(|(name, right)| {
            let row = json!({
                "asked": right.asked, "once": right.once, "session": right.session,
                "refused": right.refused, "open": right.open,
                "held_unasked": tally.held_recorded.then_some(right.held),
            });
            ((*name).to_owned(), row)
        })
        .collect();
    let cuts: Vec<Value> = (tally.cuts.iter())
        .map(|(dropped, kept, size)| json!({"dropped": dropped, "kept": kept, "tokens_in": size}))
        .collect();
    let mut first = tally.first.clone();
    first.sort_unstable();
    json!({
        "versions": tally.versions,
        "sessions": tally.sessions, "turns": tally.turns,
        "seconds_between_requests": tally.seconds,
        "total": requests(&all), "agents": agents,
        "first_request_tokens_in": middle(&first, 50),
        "wasted": {"requests_with_calls": tally.with_calls, "every_call_failed": tally.all_failed,
                   "repeated_after_failure": tally.repeated, "read_again": tally.reread},
        "tools": tools, "questions": rights, "sandbox_refusals": tally.sandbox_refusals,
        "turn_ends": {"answered": tally.answered, "out_of_requests": tally.out_of_requests,
                      "answered_at_allowance": tally.at_allowance, "interrupted": tally.interrupted,
                      "failed": tally.failed, "not_recorded": tally.unrecorded,
                      "held_back_by_a_stop_rule": tally.held_back},
        "cuts": cuts,
        "not_counted": {"journals": tally.not_counted.refused.len(),
                        "calls_without_an_end": tally.not_counted.unmatched_calls,
                        "released_without_a_call": tally.not_counted.strays},
    })
}
