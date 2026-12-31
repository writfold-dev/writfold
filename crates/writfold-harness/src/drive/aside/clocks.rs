use super::*;

#[test]
fn a_tick_crossing_into_another_command_keeps_both_sets_of_sites() {
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let first = engine.step(Event::SessionStart);
    for command in first {
        driver.given(command);
    }
    let tick = driver.beside_tick(Event::Tick { now_ms: 50_000 });
    driver.held.clear();
    for command in engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    }) {
        driver.given(command);
    }
    let both = driver.beside_tick(tick);
    assert_eq!(driver.beside_tick(both.clone()), both);
    assert!(engine.step(both).is_empty());
    assert_eq!(
        engine.expires_at(),
        Some(50_000 + crate::site::Site::PromptSubmit.deadline_ms())
    );
}

#[test]
fn a_held_session_site_does_not_hide_another_deadline_from_the_edge() -> Result<(), &'static str> {
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let prompt = Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    };
    let start = Event::SessionStart;
    for command in engine.step(start.clone()) {
        driver.given(command);
    }
    engine.step(prompt.clone());
    let at = crate::site::Site::PromptSubmit.deadline_ms();
    assert_eq!(driver.due(&engine), Some(at));
    let mut aside = Aside {
        now: &mut || at,
        wake: std::sync::Arc::new(|| {}),
        show: &mut |_| {},
        heard: &mut |_| Heard::Due,
    };
    driver.heard(Heard::Due, &mut aside);
    let tick = driver.queue.pop_front().ok_or("no time was given")?;
    assert!(!engine.step(tick.clone()).is_empty());
    assert_eq!(driver.due(&engine), None);
    assert_eq!(
        engine.expires_at(),
        Some(at + crate::site::Site::SessionStart.deadline_ms())
    );
    let (again, _) = crate::replay::replay([start, prompt, tick]);
    assert_eq!(again.expires_at(), engine.expires_at());
    assert_eq!(again.now_ms(), at);
    Ok(())
}
