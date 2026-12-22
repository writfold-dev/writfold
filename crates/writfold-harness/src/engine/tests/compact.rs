//! Compaction (#457): between turns only, `pre-compact` may refuse, the
//! rows `post-compact` names go out only after a cut that was made, and a
//! refused or unsupported cut changes nothing.
use crate::{
    engine::{Engine, compact::KEEP_ITEMS},
    event::{Command, Cut, Event, Released, View},
    id::{AgentId, Consult},
    site::{Injection, Site, Verdict},
};

fn consult_of(commands: &[Command], want: Site) -> Option<Consult> {
    commands.iter().find_map(|command| match command {
        Command::Consult { site, consult, .. } if *site == want => Some(*consult),
        _ => None,
    })
}

fn answer(consult: Consult, site: Site, verdict: Verdict) -> Event {
    Event::Verdict {
        agent: AgentId::MAIN,
        site,
        consult,
        call: None,
        verdict,
    }
}

fn row(text: &str) -> Injection {
    Injection {
        source: "required".into(),
        text: text.into(),
        required: true,
    }
}

/// An engine that was asked to compact and passed `pre-compact`, with the
/// commands the answer to `post-compact` produced.
fn cutting(rows: &[&str]) -> (Engine, Vec<Command>) {
    let (mut engine, _) = Engine::new();
    let asked = engine.step(Event::Compact);
    let pre = consult_of(&asked, Site::PreCompact);
    assert!(pre.is_some(), "pre-compact was not asked");
    let post = engine.step(answer(
        pre.unwrap_or(Consult(0)),
        Site::PreCompact,
        Verdict::pass(),
    ));
    let after = consult_of(&post, Site::PostCompact);
    assert!(after.is_some(), "post-compact was not asked");
    let mut verdict = Verdict::pass();
    verdict.injected = rows.iter().map(|text| row(text)).collect();
    let cut = engine.step(answer(
        after.unwrap_or(Consult(0)),
        Site::PostCompact,
        verdict,
    ));
    (engine, cut)
}

/// What the next request after a prompt carries.
fn next_request(engine: &mut Engine) -> Vec<Released> {
    let opened = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    });
    let prompt = consult_of(&opened, Site::PromptSubmit);
    assert!(prompt.is_some(), "the prompt was not judged");
    let sent = engine.step(answer(
        prompt.unwrap_or(Consult(0)),
        Site::PromptSubmit,
        Verdict::pass(),
    ));
    sent.iter()
        .find_map(|command| match command {
            Command::Request { released, .. } => Some(released.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn noted(released: &[Released]) -> Vec<&str> {
    released
        .iter()
        .filter_map(|row| match row {
            Released::Note { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_cut_asks_pre_then_post_then_the_model_and_puts_every_row_back_once() {
    let (mut engine, cut) = cutting(&["the packet", "skill rows"]);
    let asked = cut.iter().find_map(|c| match c {
        Command::Cut { keep, owed, .. } => Some((*keep, *owed)),
        _ => None,
    });
    assert_eq!(
        asked,
        Some((KEEP_ITEMS, "the packet".len() + "skill rows".len()))
    );
    assert!(
        !cut.iter()
            .any(|c| matches!(c, Command::Show(View::Injected { .. }))),
        "nothing is put back before the cut was made"
    );
    let done = engine.step(Event::Cut {
        agent: AgentId::MAIN,
        cut: Cut::Done {
            dropped: 5,
            kept: 8,
        },
    });
    assert!(done.iter().any(|c| matches!(
        c,
        Command::Show(View::Compacted {
            dropped: 5,
            kept: 8,
            rows: 2,
            ..
        })
    )));
    let released = next_request(&mut engine);
    assert_eq!(noted(&released), ["the packet", "skill rows"]);
    // A second request does not carry them again.
    let again = engine.step(Event::Cut {
        agent: AgentId::MAIN,
        cut: Cut::Open,
    });
    assert!(again.is_empty(), "a cut nobody asked for changes nothing");
}

#[test]
fn a_refused_pre_compact_cuts_nothing() {
    let (mut engine, _) = Engine::new();
    let asked = engine.step(Event::Compact);
    let pre = consult_of(&asked, Site::PreCompact).unwrap_or(Consult(0));
    let refused = engine.step(answer(
        pre,
        Site::PreCompact,
        Verdict::deny("the draft was not written", "git init"),
    ));
    assert!(refused.iter().any(|c| matches!(
        c,
        Command::Show(View::Refused {
            site: Site::PreCompact,
            ..
        })
    )));
    assert!(!refused.iter().any(|c| matches!(c, Command::Cut { .. })));
    assert!(consult_of(&refused, Site::PostCompact).is_none());
}

#[test]
fn a_context_is_not_cut_in_the_middle_of_a_turn() {
    let (mut engine, _) = Engine::new();
    let opened = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    });
    assert!(consult_of(&opened, Site::PromptSubmit).is_some());
    let out = engine.step(Event::Compact);
    assert!(out.iter().any(|c| matches!(
        c,
        Command::Show(View::Notice { text, .. }) if text.contains("between turns")
    )));
    assert!(consult_of(&out, Site::PreCompact).is_none());
}

#[test]
fn a_cut_that_does_not_fit_or_is_unsupported_puts_nothing_back() {
    for cut in [Cut::Tiny, Cut::Open, Cut::Unsupported] {
        let (mut engine, _) = cutting(&["the packet"]);
        let out = engine.step(Event::Cut {
            agent: AgentId::MAIN,
            cut,
        });
        assert!(out.iter().any(|c| matches!(
            c,
            Command::Show(View::Notice { text, .. }) if text.contains("compaction stopped")
        )));
        let released = next_request(&mut engine);
        assert!(noted(&released).is_empty(), "{cut:?}: {released:?}");
    }
}

#[test]
fn an_unanswered_compaction_site_is_undecided_and_cuts_nothing() {
    let (mut engine, _) = Engine::new();
    engine.step(Event::Compact);
    let late = engine.step(Event::Tick { now_ms: 1_000_000 });
    assert!(late.iter().any(|c| matches!(
        c,
        Command::Show(View::Refused { site: Site::PreCompact, reason, .. })
            if reason.contains("undecided")
    )));
    // It can be asked again.
    let again = engine.step(Event::Compact);
    assert!(consult_of(&again, Site::PreCompact).is_some());
}

#[test]
fn the_context_is_what_the_last_response_reported_and_a_cut_empties_it() {
    let (mut engine, _) = Engine::new();
    assert_eq!(engine.context(AgentId::MAIN), 0);
    engine.step(Event::ModelUsage {
        agent: AgentId::MAIN,
        used: crate::event::Used::of(900),
    });
    engine.step(Event::ModelUsage {
        agent: AgentId::MAIN,
        used: crate::event::Used::of(1_300),
    });
    assert_eq!(
        engine.context(AgentId::MAIN),
        1_300,
        "the last, not the sum"
    );
    engine.step(Event::Cut {
        agent: AgentId::MAIN,
        cut: Cut::Done {
            dropped: 5,
            kept: 8,
        },
    });
    // A cut nobody asked for changes nothing.
    assert_eq!(engine.context(AgentId::MAIN), 1_300);
    let (mut asked, _) = cutting(&[]);
    asked.step(Event::ModelUsage {
        agent: AgentId::MAIN,
        used: crate::event::Used::of(700),
    });
    asked.step(Event::Cut {
        agent: AgentId::MAIN,
        cut: Cut::Done {
            dropped: 5,
            kept: 8,
        },
    });
    assert_eq!(asked.context(AgentId::MAIN), 0, "the next response says");
}
