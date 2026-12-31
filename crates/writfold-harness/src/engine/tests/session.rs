//! The session's own sites (#466, #467): `session-start` before the first
//! prompt, `session-end` after the last turn, neither inside a turn.
use crate::{
    engine::Engine,
    event::{Command, Event, Released, View},
    id::{AgentId, Consult},
    site::{Injection, Site, Verdict},
    turn::{Ended, Phase},
};

/// The value, or a failed test saying why.
fn must<T>(value: Option<(Consult, T)>, why: &str) -> (Consult, Option<T>) {
    assert!(value.is_some(), "{why}");
    match value {
        Some((consult, rest)) => (consult, Some(rest)),
        None => (Consult(0), None),
    }
}

fn consult_of(commands: &[Command], want: Site) -> Option<(Consult, Option<String>)> {
    commands.iter().find_map(|command| match command {
        Command::Consult {
            site,
            consult,
            said,
            ..
        } if *site == want => Some((*consult, said.clone())),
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

#[test]
fn the_session_start_site_is_asked_before_any_prompt_and_injects_before_the_request() {
    let (mut engine, first) = Engine::new();
    assert!(
        !first.iter().any(|c| matches!(c, Command::Consult { .. })),
        "nothing is asked until the edge opens the session"
    );
    let asked = engine.step(Event::SessionStart);
    let (consult, _) = must(
        consult_of(&asked, Site::SessionStart),
        "no session-start consult",
    );
    assert_eq!(
        engine.phase(AgentId::MAIN),
        Some(Phase::Idle),
        "no turn began"
    );
    let mut verdict = Verdict::pass();
    verdict.injected.push(Injection {
        source: "session-start".into(),
        text: "the packet".into(),
        required: true,
    });
    let shown = engine.step(answer(consult, Site::SessionStart, verdict));
    assert!(shown.iter().any(|c| matches!(
        c,
        Command::Show(View::Injected { source, .. }) if source == "session-start"
    )));
    // The packet goes before the model with the prompt that follows.
    let opened = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let (prompt, _) = must(
        consult_of(&opened, Site::PromptSubmit),
        "the prompt was not judged",
    );
    let sent = engine.step(answer(prompt, Site::PromptSubmit, Verdict::pass()));
    let released = sent.iter().find_map(|command| match command {
        Command::Request { released, .. } => Some(released.clone()),
        _ => None,
    });
    assert!(released.is_some(), "no request");
    let released = released.unwrap_or_default();
    let packet = released
        .iter()
        .position(|row| matches!(row, Released::Note { source, .. } if source == "session-start"));
    let asked = released
        .iter()
        .position(|row| matches!(row, Released::Prompt { .. }));
    assert!(
        packet.is_some() && asked.is_some() && packet < asked,
        "{released:?}"
    );
}

#[test]
fn a_refused_session_start_is_shown_and_an_unanswered_one_is_undecided() {
    let (mut engine, _) = Engine::new();
    let asked = engine.step(Event::SessionStart);
    let (consult, _) = must(consult_of(&asked, Site::SessionStart), "no consult");
    let refused = engine.step(answer(
        consult,
        Site::SessionStart,
        Verdict::deny("the session cannot start", "git init"),
    ));
    assert!(refused.iter().any(|c| matches!(
        c,
        Command::Show(View::Refused { site: Site::SessionStart, reason, .. })
            if reason == "the session cannot start"
    )));
    // An answer is taken once: a repeat changes nothing.
    assert!(
        engine
            .step(answer(consult, Site::SessionStart, Verdict::pass()))
            .is_empty()
    );
    // A second start that nothing answers is undecided at its deadline.
    engine.step(Event::SessionStart);
    let late = engine.step(Event::Tick { now_ms: 1_000_000 });
    assert!(late.iter().any(|c| matches!(
        c,
        Command::Show(View::Refused { site: Site::SessionStart, reason, .. })
            if reason.contains("undecided")
    )));
}

#[test]
fn the_session_end_site_is_told_how_the_main_turn_ended_and_cannot_block() {
    for (how, word) in [
        (Some(Ended::Settled), "settled"),
        (Some(Ended::Unsettled), "unsettled"),
        (Some(Ended::Interrupted), "interrupted"),
        (None, "other"),
    ] {
        let (mut engine, _) = Engine::new();
        let asked = engine.step(Event::SessionEnd { how });
        let (consult, said) = must(
            consult_of(&asked, Site::SessionEnd),
            "no session-end consult",
        );
        assert_eq!(said.flatten().as_deref(), Some(word));
        // A draft that could not be written is shown; the turn is untouched.
        let shown = engine.step(answer(
            consult,
            Site::SessionEnd,
            Verdict::deny("the draft was not written", "git init"),
        ));
        assert!(shown.iter().any(|c| matches!(
            c,
            Command::Show(View::Refused {
                site: Site::SessionEnd,
                ..
            })
        )));
        assert_eq!(engine.phase(AgentId::MAIN), Some(Phase::Idle));
    }
}
