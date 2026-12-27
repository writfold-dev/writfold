//! A stopped turn says what became of its children (#1064).
use super::batch::{released, started, waits, want};
use super::children::pass;
use super::fleet::settle;
use crate::engine::{Engine, cut::UNCHECKED};
use crate::event::{Command, Event, Released};
use crate::id::{AgentId, CallId, Consult};
use crate::site::{Site, Verdict};
use crate::tool::Kind;
use writfold_core::guard::Decision;

mod unjudged;

/// `main` asks for two children in one response; both are working.
pub(super) fn two_at_work(engine: &mut Engine) -> Vec<AgentId> {
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![
            want("spawn", Kind::Spawn, "one"),
            want("spawn", Kind::Spawn, "two"),
        ],
    });
    settle(engine, first).1
}

/// Stop the main turn, count what each child did, and prompt again: the
/// rows of the main agent's next request.
pub(super) fn stop_and_go_on(engine: &mut Engine) -> Vec<Released> {
    let mut all = engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    while let Some(agent) = all.iter().find_map(|command| match command {
        Command::Count { agent } => Some(*agent),
        _ => None,
    }) {
        all.retain(|command| !matches!(command, Command::Count { agent: a } if *a == agent));
        all.extend(engine.step(Event::Counted {
            agent,
            tally: Default::default(),
        }));
    }
    let asked = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go on".into(),
    });
    let (agent, site, wait, call) = waits(&asked)[0];
    let out = engine.step(pass(agent, site, wait, call));
    out.into_iter()
        .find_map(|command| match command {
            Command::Request { released, .. } => Some(released),
            _ => None,
        })
        .unwrap_or_default()
}

/// The same as words, without the notes the spawns themselves left.
fn heard(engine: &mut Engine) -> Vec<String> {
    let rows = stop_and_go_on(engine);
    (rows.iter().map(words))
        .filter(|row| !row.starts_with("[spawn]"))
        .collect()
}

fn words(row: &Released) -> String {
    match row {
        Released::Result { outcome, .. } => outcome.text.clone(),
        Released::Note { source, text } => format!("[{source}] {text}"),
        other => format!("{other:?}"),
    }
}

#[test]
fn each_stopped_spawn_names_its_child_and_one_note_lists_them() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    let rows = heard(&mut engine);
    let notes: Vec<&String> = rows.iter().filter(|r| r.starts_with("[stopped]")).collect();
    assert_eq!(notes.len(), 1, "{rows:?}");
    for (at, (kid, name)) in kids.iter().zip(["one", "two"]).enumerate() {
        let said = &rows[at];
        let read = format!("read agent:{}", kid.0);
        assert!(said.starts_with("stopped: "), "{said}");
        assert!(
            said.contains(&format!("main/{name} (agent {})", kid.0)),
            "{said}"
        );
        assert!(
            said.contains("It had made 0 calls") && said.contains(&read),
            "{said}"
        );
        assert!(notes[0].contains(&read), "{}", notes[0]);
    }
}

#[test]
fn a_report_that_was_made_is_the_spawns_result() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    // The second child ends; its report waits behind the first's in order.
    let first = engine.step(Event::ModelText {
        agent: kids[1],
        text: "found it".into(),
    });
    let done = engine.step(Event::ModelDone { agent: kids[1] });
    let (mut all, _) = settle(&mut engine, first.into_iter().chain(done).collect());
    if all
        .iter()
        .any(|c| matches!(c, Command::Count { agent } if *agent == kids[1]))
    {
        all = engine.step(Event::Counted {
            agent: kids[1],
            tally: Default::default(),
        });
        settle(&mut engine, all);
    }
    let rows = heard(&mut engine);
    assert!(rows[0].starts_with("stopped: "), "{rows:?}");
    assert!(rows[1].contains("found it"), "{rows:?}");
    assert!(
        rows.iter().any(|r| r.starts_with("[stopped]")
            && r.contains(&format!("(agent {}) reported", kids[1].0))),
        "{rows:?}"
    );
}

#[test]
fn a_stopped_step_without_children_only_closes_its_calls() {
    let mut engine = started();
    let asked = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![want("read", Kind::Read, "a.rs")],
    });
    let (agent, site, wait, call) = waits(&asked)[0];
    engine.step(pass(agent, site, wait, call));
    let rows = stop_and_go_on(&mut engine);
    assert!(
        matches!(
            rows.as_slice(),
            [Released::Interrupted { .. }, Released::Prompt { .. }]
        ),
        "{rows:?}"
    );
}

#[test]
fn mail_to_an_ended_child_says_where_to_read_what_it_did() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    stop_and_go_on(&mut engine);
    let why = engine
        .queue(crate::bus::Sender::Operator, "main/one", "hello".into())
        .err()
        .unwrap_or_default();
    assert_eq!(
        why,
        format!(
            "main/one has ended; nothing was queued. What it did: read agent:{}",
            kids[0].0
        )
    );
}

#[test]
fn a_stopped_child_with_a_tree_of_its_own_names_adopt() {
    let mut engine = started().with_own_trees();
    let mut asked = want("spawn", Kind::Spawn, "w");
    asked.args = r#"{"task":"go","tree":"own"}"#.into();
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![asked],
    });
    settle(&mut engine, first);
    let rows = heard(&mut engine);
    assert!(
        rows[0].ends_with("Its tree is kept: adopt main/w, or spawn again."),
        "{rows:?}"
    );
}

/// The first child's report is released as soon as it fails, before the
/// stop: it stays that spawn's result, and the note still lists the child.
///
/// `spec/HarnessFleet.tla` needs nothing for any of this: a stopped spawn's
/// result there is the one word `stopped`, and it still is one result. What
/// the words add (the number, the calls made, where to read) is text of
/// that result, and the model has no next turn to carry a note into.
#[test]
fn a_child_that_failed_before_the_stop_is_listed_as_failed() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    let mut all = engine.step(Event::ModelFailed {
        agent: kids[0],
        reason: "the model is away".into(),
    });
    while let Some(agent) = all.iter().find_map(|command| match command {
        Command::Count { agent } => Some(*agent),
        _ => None,
    }) {
        all.retain(|command| !matches!(command, Command::Count { agent: a } if *a == agent));
        all.extend(engine.step(Event::Counted {
            agent,
            tally: Default::default(),
        }));
    }
    settle(&mut engine, all);
    let rows = heard(&mut engine);
    assert!(rows[0].contains("the model is away"), "{rows:?}");
    assert!(rows[1].starts_with("stopped: "), "{rows:?}");
    let listed = format!(
        "main/one (agent {}) failed, read agent:{}",
        kids[0].0, kids[0].0
    );
    assert!(
        rows.iter()
            .any(|r| r.starts_with("[stopped]") && r.contains(&listed)),
        "{rows:?}"
    );
}

#[test]
fn a_failed_child_is_listed_as_failed_while_its_report_waits() {
    for stage in ["seal", "count", "judge"] {
        let mut engine = started().with_own_trees();
        let spawn = super::fleet::spawn_wanted("one", r#"{"task":"go","tree":"own"}"#);
        let first = engine.step(Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn],
        });
        let kid = settle(&mut engine, first).1[0];
        let failed = engine.step_raw(Event::ModelFailed {
            agent: kid,
            reason: "the model is away".into(),
        });
        assert!(failed.iter().any(|c| matches!(c, Command::Seal { .. })));
        if stage != "seal" {
            let sealed = engine.step_raw(Event::Sealed {
                agent: kid,
                note: String::new(),
            });
            assert!(sealed.iter().any(|c| matches!(c, Command::Count { .. })));
        }
        if stage == "judge" {
            let asked = engine.step_raw(Event::Counted {
                agent: kid,
                tally: Default::default(),
            });
            assert_eq!(waits(&asked)[0].1, Site::SubagentReturn);
        }
        let rows = heard(&mut engine);
        let listed = format!("(agent {}) failed, read agent:{}", kid.0, kid.0);
        assert!(
            rows.iter()
                .any(|r| r.starts_with("[stopped]") && r.contains(&listed)),
            "{stage}: {rows:?}"
        );
    }
}

/// The second child says "found it" and its turn ends: what follows the
/// pass of its stop, with the journal's counts not yet given.
fn ends(engine: &mut Engine, kid: AgentId) -> Vec<Command> {
    engine.step(Event::ModelText {
        agent: kid,
        text: "found it".into(),
    });
    let done = engine.step(Event::ModelDone { agent: kid });
    let (agent, site, wait, call) = waits(&done)[0];
    engine.step_raw(pass(agent, site, wait, call))
}

/// The same, on to the question `subagent-return` is asked.
pub(super) fn judged(engine: &mut Engine, kid: AgentId) -> (Consult, Option<CallId>) {
    let ended = ends(engine, kid);
    assert!(ended.iter().any(|c| matches!(c, Command::Count { .. })));
    let asked = engine.step_raw(Event::Counted {
        agent: kid,
        tally: Default::default(),
    });
    let found = waits(&asked)
        .into_iter()
        .find(|(_, site, ..)| *site == Site::SubagentReturn);
    assert!(found.is_some(), "not asked: {asked:?}");
    let (_, _, wait, call) = found.unwrap_or_else(|| waits(&asked)[0]);
    (wait, call)
}

fn second_of(rows: &[Released]) -> String {
    words(&rows[1])
}

fn unchecked(row: &str) {
    assert!(row.starts_with(UNCHECKED), "{row}");
    assert!(row.contains("found it"), "{row}");
    assert!(!row.contains("made no report"), "{row}");
}

#[test]
fn a_report_waiting_for_its_counts_is_given_and_marked() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    ends(&mut engine, kids[1]);
    let rows = heard(&mut engine);
    assert!(rows[0].starts_with("stopped: "), "{rows:?}");
    unchecked(&rows[1]);
    assert!(
        rows.iter().any(|r| r.starts_with("[stopped]")
            && r.contains(&format!("(agent {}) reported", kids[1].0))),
        "{rows:?}"
    );
    assert_eq!(engine.report_note(kids[1]).as_deref(), Some(UNCHECKED));
    assert_eq!(engine.report_note(kids[0]), None);
}

#[test]
fn a_report_the_site_had_not_answered_for_is_given_and_marked() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    judged(&mut engine, kids[1]);
    let rows = heard(&mut engine);
    unchecked(&rows[1]);
}

#[test]
fn a_late_verdict_for_another_call_leaves_the_report_waiting() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    let (consult, call) = judged(&mut engine, kids[1]);
    let main = AgentId::MAIN;
    engine.step(Event::Interrupt { agent: main });
    engine.step(pass(main, Site::SubagentReturn, consult, Some(CallId(1))));
    assert_eq!(engine.report_note(kids[1]).as_deref(), Some(UNCHECKED));
    engine.step(pass(main, Site::SubagentReturn, consult, call));
    assert_eq!(engine.report_note(kids[1]), None);
}

/// Stop the main turn and have the site answer after it, before the next
/// prompt.
fn answered_late(verdict: Verdict) -> (Engine, AgentId, Vec<Released>) {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    let (consult, call) = judged(&mut engine, kids[1]);
    let stop = engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert!(!stop.is_empty());
    engine.step(Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::SubagentReturn,
        consult,
        call,
        verdict,
    });
    let asked = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go on".into(),
    });
    let (agent, site, wait, call) = waits(&asked)[0];
    let out = engine.step(pass(agent, site, wait, call));
    let rows = released(&out).cloned().unwrap_or_default();
    let rows = (rows.into_iter())
        .filter(|row| !words(row).starts_with("[spawn]"))
        .collect();
    (engine, kids[1], rows)
}

#[test]
fn a_report_passed_after_the_stop_is_the_ordinary_result() {
    let (engine, kid, rows) = answered_late(Verdict::pass());
    let row = second_of(&rows);
    assert!(row.contains("found it"), "{row}");
    assert!(!row.contains(UNCHECKED), "{row}");
    assert_eq!(engine.report_note(kid), None);
}

#[test]
fn a_report_refused_after_the_stop_is_told_as_refused() {
    let mut deny = Verdict::pass();
    deny.decision = Decision::Deny.into();
    deny.reason = "the report cites nothing".into();
    let (engine, kid, rows) = answered_late(deny);
    let row = second_of(&rows);
    assert!(row.contains("the report cites nothing"), "{row}");
    assert!(!row.contains(UNCHECKED), "{row}");
    assert!(!row.contains("found it"), "{row}");
    assert!(
        engine
            .report_note(kid)
            .is_some_and(|note| note.contains("refused")),
    );
}

#[test]
fn a_report_refused_before_the_stop_stays_refused() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    let (consult, call) = judged(&mut engine, kids[1]);
    let mut deny = Verdict::pass();
    deny.decision = Decision::Deny.into();
    deny.reason = "the report cites nothing".into();
    engine.step(Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::SubagentReturn,
        consult,
        call,
        verdict: deny,
    });
    let rows = heard(&mut engine);
    let row = &rows[1];
    assert!(row.contains("the report cites nothing"), "{rows:?}");
    assert!(!row.contains(UNCHECKED), "{row}");
    assert!(
        engine
            .report_note(kids[1])
            .is_some_and(|note| note.contains("refused")),
    );
}

/// A journal that stops while the site is being asked: resume closes the
/// turn, and the report is given as a stop gives it.
#[test]
fn a_resume_gives_the_report_nothing_had_judged() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    judged(&mut engine, kids[1]);
    for event in crate::replay::close(&engine) {
        engine.step(event);
    }
    assert_eq!(engine.report_note(kids[1]).as_deref(), Some(UNCHECKED));
}
