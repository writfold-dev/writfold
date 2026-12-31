//! One journal line per event the engine applied, and one per intent
//! (#470). Plain JSON, so a person can read a session after a crash; the
//! encoding is parsing and printing only, tested by round trip.
use serde_json::{Value, json};

use writfold_harness::event::Count;
use writfold_harness::{
    event::Event,
    site::{Origin, Ruling, Verdict},
    tool::{Allowed, Call, Kind, Outcome, Status},
};

const KINDS: [(Kind, &str); 16] = [
    (Kind::Read, "read"),
    (Kind::Write, "write"),
    (Kind::Shell, "shell"),
    (Kind::Kb, "kb"),
    (Kind::Skill, "skill"),
    (Kind::Spawn, "spawn"),
    (Kind::Report, "report"),
    (Kind::Mail, "mail"),
    (Kind::Deliver, "deliver"),
    (Kind::Publish, "publish"),
    (Kind::Commit, "commit"),
    (Kind::Worktree, "worktree"),
    (Kind::Push, "push"),
    (Kind::Forward, "forward"),
    (Kind::Ask, "ask"),
    (Kind::Web, "web"),
];

pub(super) fn kind_name(kind: Kind) -> &'static str {
    KINDS
        .iter()
        .find(|(known, _)| *known == kind)
        .map_or("unknown", |(_, name)| name)
}

/// What is asked of the answers the session holds.
fn about_answers(event: &Event) -> Value {
    match event {
        Event::OperatorAnswer {
            request,
            answer,
            words,
            said,
            folders,
            digest,
        } => json!({"operator_answer": {"request": request.0, "answer": answer_name(*answer),
                    "words": words, "said": said, "folders": folders, "digest": digest}}),
        Event::Revoke { approval } => json!({"revoke": approval}),
        Event::Starting { agent, call } => {
            json!({"starting": {"agent": agent.0, "call": call.0}})
        }
        Event::OwedRenewed { agent, met } => {
            json!({"owed_renewed": {"agent": agent.0, "met": met}})
        }
        Event::ListApprovals => json!({"list_approvals": true}),
        _ => json!({"show_modes": true}),
    }
}

fn ruling_name(ruling: Ruling) -> &'static str {
    match ruling {
        Ruling::Pass => "pass",
        Ruling::Deny => "deny",
        Ruling::Ask(Origin::Written) => "ask",
        // A resume judges the call as it was judged: open refuses this one.
        Ruling::Ask(Origin::Owed) => "ask_owed",
    }
}

fn calls_json(calls: &[writfold_harness::event::Wanted]) -> Vec<Value> {
    (calls.iter())
        .map(|want| {
            let mut one = json!({"tool": want.tool, "kind": kind_name(want.kind),
                   "subject": want.subject, "args": want.args});
            // Only when set, so a call that does not need it reads as before.
            if let (true, Value::Object(map)) = (want.net, &mut one) {
                map.insert("net".into(), Value::Bool(true));
            }
            super::shows::encode(&want.shows, &mut one);
            super::planned::encode(want.commit.as_deref(), &mut one);
            super::wants::encode(want.wants.as_ref(), &mut one);
            if let (true, Value::Object(map)) = (want.unread, &mut one) {
                map.insert("unread".into(), Value::Bool(true));
            }
            one
        })
        .collect()
}

fn answer_name(answer: writfold_harness::event::Answer) -> &'static str {
    use writfold_harness::event::Answer;
    match answer {
        Answer::Once => "once",
        Answer::Session => "session",
        Answer::Refuse => "refuse",
    }
}

pub(super) fn status_name(status: Status) -> &'static str {
    match status {
        Status::Ok => "ok",
        Status::Error => "error",
        Status::Lost => "lost",
    }
}

fn verdict(verdict: &Verdict) -> Value {
    let injected: Vec<Value> = (verdict.injected.iter())
        .map(|row| json!({"source": row.source, "text": row.text, "required": row.required}))
        .collect();
    let parts = (verdict.parts.as_ref()).map(|parts| {
        json!({"rule": parts.rule, "owes": parts.owes, "file": parts.file,
               "deny": parts.deny, "times": parts.times, "carried": parts.carried,
 "brought": parts.brought})
    });
    json!({"decision": ruling_name(verdict.decision), "reason": verdict.reason,
           "fix": verdict.fix, "injected": injected, "record": verdict.record,
           "parts": parts})
}

fn outcome(out: &Outcome) -> Value {
    super::outcome::encode_outcome(out, None)
}

fn operator_mail_json(
    from: writfold_harness::bus::Sender,
    id: Option<&str>,
    to: writfold_harness::id::AgentId,
    text: &str,
) -> Value {
    let mut obj = json!({"to": to.0, "text": text});
    if from == writfold_harness::bus::Sender::Program
        && let Value::Object(map) = &mut obj
    {
        map.insert("from".into(), json!("program"));
    }
    if let (Some(id), Value::Object(map)) = (id, &mut obj) {
        map.insert("id".into(), json!(id));
    }
    json!({"operator_mail": obj})
}

fn prompt_json(
    agent: writfold_harness::id::AgentId,
    text: &str,
    blocks: &[writfold_harness::event::PasteBlock],
) -> Value {
    if blocks.is_empty() {
        return json!({"prompt": {"agent": agent.0, "text": text}});
    }
    let encoded: Vec<Value> = blocks
        .iter()
        .map(|b| json!({"from": b.from, "to": b.to, "number": b.number, "edited": b.edited}))
        .collect();
    json!({"prompt": {"agent": agent.0, "text": text, "blocks": encoded}})
}

/// The line for an applied event.
pub fn applied(event: &Event) -> Value {
    let body = match event {
        Event::Tick { now_ms } => json!({"tick": now_ms}),
        Event::TickBeside { now_ms, unasked } => json!({"tick_beside": {
            "now_ms": now_ms, "unasked": unasked.iter().map(|wait| wait.0).collect::<Vec<_>>()
        }}),
        Event::Prompt {
            agent,
            text,
            blocks,
        } => prompt_json(*agent, text, blocks),
        Event::Attach(attach) => json!({"attach": {"text": attach.text,
            "reads": calls_json(&attach.reads), "unlooked": attach.unlooked, "places": attach.places}}),
        Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: said,
        } => json!({"verdict": {"agent": agent.0, "site": site.name(), "consult": consult.0,
                    "call": call.map(|id| id.0), "verdict": verdict(said)}}),
        Event::ModelText { agent, text } => json!({"text": {"agent": agent.0, "text": text}}),
        Event::ModelUsage { .. } | Event::ModelItems { .. } | Event::ItemsDropped { .. } => {
            super::released::response(event)
        }
        Event::ModelCall {
            agent,
            tool,
            kind,
            subject,
            args,
        } => json!({"call": {"agent": agent.0, "tool": tool, "kind": kind_name(*kind),
                    "subject": subject, "args": args}}),
        Event::ModelCalls { agent, calls } => {
            json!({"calls": {"agent": agent.0, "calls": calls_json(calls)}})
        }
        Event::ModelFailed { agent, reason } => {
            json!({"failed": {"agent": agent.0, "reason": reason}})
        }
        Event::ModelDone { agent } => json!({"done": agent.0}),
        Event::ToolOutput { call, chunk } => json!({"output": {"call": call.0, "chunk": chunk}}),
        Event::ToolReturned { call, outcome: out } => {
            json!({"returned": {"call": call.0, "outcome": outcome(out)}})
        }
        Event::Counted { agent, tally } => {
            json!({"counted": {"agent": agent.0, "tally": super::released::tally(tally)}})
        }
        Event::Interrupt { agent } => json!({"interrupt": agent.0}),
        Event::TakeBack => json!({"take_back": true}),
        Event::OperatorMail { from, id, to, text } => {
            operator_mail_json(*from, id.as_deref(), *to, text)
        }
        Event::Rewind { .. } | Event::Rewound { .. } => rewind_json(event),
        Event::Sealed { agent, note } => json!({"sealed": {"agent": agent.0, "note": note}}),
        _ => applied_tail(event),
    };
    let mut line = json!({"applied": body});
    if matches!(event, Event::SessionStart | Event::Resumed)
        && let Value::Object(map) = &mut line
    {
        map.insert(
            "contract".to_owned(),
            json!(super::contract::WRITE_CONTRACT),
        );
    }
    line
}

fn applied_tail(event: &Event) -> Value {
    match event {
        Event::OperatorAnswer { .. }
        | Event::Revoke { .. }
        | Event::Starting { .. }
        | Event::OwedRenewed { .. }
        | Event::ListApprovals
        | Event::ShowModes => about_answers(event),
        Event::Compact { .. }
        | Event::Weighed { .. }
        | Event::Digested { .. }
        | Event::Cut { .. } => super::compaction::encode(event).unwrap_or_default(),
        Event::WayOut { .. }
        | Event::Settled { .. }
        | Event::Loaded { .. }
        | Event::Instructions(_)
        | Event::Model(_)
        | Event::OperatorChose { .. }
        | Event::Work(_)
        | Event::Uncertain(_)
        | Event::SessionEnd { .. } => hosted(event),
        Event::Mode(_) | Event::AllowOpen { .. } => moded(event),
        Event::AuthChanged { mode } => json!({"auth_changed": auth_name(*mode)}),
        Event::Goal { who, event } => json!({"goal_step": goal_step(*who, *event)}),
        Event::Task(ev) => json!({"task_step": super::tasks::encode(ev)}),
        Event::Resumed => json!({"resumed": super::stamp::mine()}),
        Event::SessionStart => json!({"session_start": super::stamp::mine()}),
        Event::Profiles(_) | Event::Children(_) | Event::Configure(_) => set_up(event),
        _ => Value::Null,
    }
}

/// What a sitting is set up with.
fn set_up(event: &Event) -> Value {
    match event {
        Event::Profiles(list) => json!({"profiles": list.iter().map(profile).collect::<Vec<_>>()}),
        Event::Children(told) => json!({"children": super::children::encode(told)}),
        Event::Configure(setup) => json!({"configure": super::setup::encode(setup)}),
        _ => Value::Null,
    }
}

fn uncertain(count: &Count) -> Value {
    match count {
        Count::Carried => json!(false),
        Count::Dismissed => json!(true),
        Count::Filed {
            call,
            what,
            receipt,
        } => json!({"call": call.0, "what": what, "receipt": receipt}),
    }
}

/// The events a host raises about a way out (#456), and what the session is
/// set up with.
fn hosted(event: &Event) -> Value {
    match event {
        Event::WayOut { question } => {
            json!({"way_out": {"text": question.text, "args": question.encode()}})
        }
        Event::Settled { text } => json!({"settled": text}),
        Event::Uncertain(count) => json!({"uncertain": uncertain(count)}),
        Event::Loaded { skill, text } => json!({"loaded": {"skill": skill, "text": text}}),
        Event::OperatorChose { request, choice } => {
            json!({"operator_chose": {"request": request.0, "choice": choice_json(choice)}})
        }
        Event::SessionEnd { how } => {
            json!({"session_end": writfold_harness::engine::ended_word(*how)})
        }
        Event::Model(choice) => json!({"model": {"id": choice.id, "effort": choice.effort}}),
        Event::Instructions(told) => json!({"instructions": super::told::encode(told)}),
        Event::Work(ask) => json!({"work": super::work::encode(ask)}),
        _ => Value::Null,
    }
}

/// One declared profile, as the journal keeps it (#531).
fn profile(p: &writfold_harness::profile::Profile) -> Value {
    json!({"id": p.id, "asks": writfold_harness::profile::effect_names(&p.asks),
           "fuel": p.fuel, "own": p.own, "rows": &p.rows[..],
           "askable": p.askable.as_deref().map(writfold_harness::profile::effect_names),
           "model": p.model, "effort": p.effort})
}

/// What a cut came to, as the journal says it (#457).
fn rewind_json(event: &Event) -> Value {
    match event {
        Event::Rewind { agent, keep } => json!({"rewind": {"agent": agent.0, "keep": keep}}),
        Event::Rewound { agent, keep, done } => {
            json!({"rewound": {"agent": agent.0, "keep": keep, "done": done}})
        }
        _ => Value::Null,
    }
}

/// The line for a call's intent, written before it runs.
pub fn intent(call: &Call, held: &Allowed) -> Value {
    let mut line = json!({"call": call.id.0, "agent": call.agent.0, "tool": call.tool,
                          "kind": kind_name(call.kind), "subject": call.subject,
                          "args": call.args});
    // What the mode held without asking (#1297): the mode and the rights.
    // A line without them held nothing so, or was written before.
    if let Some((mode, _)) = held.unasked.first() {
        let rights: Vec<&str> = held.unasked.iter().map(|(_, right)| *right).collect();
        line["held_by"] = json!(mode_name(*mode));
        line["held"] = json!(rights);
    }
    json!({"intent": line})
}

/// An answer to a question (#549).
fn choice_json(choice: &writfold_harness::question::Choice) -> Value {
    use writfold_harness::question::Choice;
    match choice {
        Choice::Picks(picks) => json!({"picks": picks}),
        Choice::Typed(text) => json!({"typed": text}),
        Choice::Dismissed => json!({"dismissed": true}),
    }
}

/// The line of the two events of the mode.
fn moded(event: &Event) -> Value {
    match event {
        Event::Mode(mode) => json!({"mode": mode_name(*mode)}),
        Event::AllowOpen { keep } => json!({"allow_open": keep}),
        _ => Value::Null,
    }
}

pub(crate) fn mode_name(mode: writfold_harness::event::Mode) -> &'static str {
    match mode {
        writfold_harness::event::Mode::Auto => "auto",
        writfold_harness::event::Mode::Confirm => "confirm",
        writfold_harness::event::Mode::Flow => "flow",
        writfold_harness::event::Mode::Open => "open",
    }
}

/// The mode a word of the journal or a file names.
pub(super) fn mode_of(word: &str) -> Option<writfold_harness::event::Mode> {
    use writfold_harness::event::Mode;
    [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open]
        .into_iter()
        .find(|mode| mode_name(*mode) == word)
}

fn auth_name(mode: writfold_harness::event::AuthMode) -> &'static str {
    use writfold_harness::event::AuthMode;
    match mode {
        AuthMode::ApiKey => "api_key",
        AuthMode::Chatgpt => "chatgpt",
        AuthMode::SignedOut => "none",
    }
}

fn goal_step(
    who: writfold_core::native::goal::Who,
    event: writfold_core::native::goal::Event,
) -> Value {
    use writfold_core::guard::Fact;
    use writfold_core::native::goal::{Event as G, Who};
    let who = match who {
        Who::Operator => "operator",
        Who::Model => "model",
        Who::Child => "child",
        Who::Host => "host",
        Who::File => "file",
    };
    let ev = match event {
        G::Set {
            check,
            requests,
            stops,
        } => json!({"kind": "set", "check": check, "requests": requests, "stops": stops}),
        G::More(n) => json!({"kind": "more", "n": n}),
        G::Finish { reached } => json!({"kind": "finish", "reached": reached}),
        G::Prompt => json!({"kind": "prompt"}),
        G::Answer { yes } => json!({"kind": "answer", "yes": yes}),
        G::Settle(n) => json!({"kind": "settle", "n": n}),
        G::Witness(e) => {
            let fact = match e.fact {
                Fact::Met => "met",
                Fact::Unmet => "unmet",
                Fact::Unknown => "unknown",
            };
            json!({"kind": "witness", "fact": fact, "fresh": e.fresh})
        }
        G::Claim => json!({"kind": "claim"}),
        G::Resume => json!({"kind": "resume"}),
    };
    json!({"who": who, "event": ev})
}
