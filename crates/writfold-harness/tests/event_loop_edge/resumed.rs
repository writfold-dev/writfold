//! A real wake and an artificial clock: the timeout detects a missing wake,
//! never tells the driver that work may have finished.
use super::*;

#[test]
fn the_first_question_after_resume_gets_its_whole_wait_without_polling() {
    let from = 900_000;
    let (engine, _) = writfold_harness::replay::replay([Event::Tick { now_ms: from }]);
    let clock = Arc::new(AtomicU64::new(engine.now_ms()));
    let mut engine = engine.with_ask_wait(Some(5_000));
    let question = Question {
        text: "Which one?".into(),
        options: vec![("a".into(), "one".into()), ("b".into(), "two".into())],
        many: false,
        typed: true,
        grant: false,
        claim: false,
    };
    let ask = call("ask", Kind::Ask, &question.text, &question.encode());
    let mut model = Slow {
        clock: clock.clone(),
        answer: Some(vec![ask]),
    };
    let mut policy = MockPolicy::default();
    let tools = MockTools {
        tools: vec![Canned {
            name: "ask",
            kind: Kind::Ask,
            replies: Vec::new(),
        }],
    };
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(prompt("go"));
    let (ring, rung) = channel();
    let mut wakes = 0;
    let mut heard = |_| {
        assert!(
            rung.recv_timeout(Duration::from_secs(5)).is_ok(),
            "missing wake"
        );
        wakes += 1;
        Heard::Woken
    };
    let mut aside = Aside {
        heard: &mut heard,
        show: &mut |_| {},
        wake: Arc::new(move || {
            ring.send(()).ok();
        }),
        now: &mut || clock.load(Ordering::SeqCst),
    };
    for _ in 0..100 {
        if driver
            .pump_beside(&mut engine, &mut ports, Some(&mut aside))
            .is_none()
        {
            break;
        }
    }
    assert_eq!(wakes, 1);
    assert!(driver.idle());
    assert_eq!(engine.expires_at(), Some(from + 65_000));
    engine.step(Event::Tick {
        now_ms: from + 64_999,
    });
    assert_eq!(engine.waiting().len(), 1);
    engine.step(Event::Tick {
        now_ms: from + 65_000,
    });
    assert!(engine.waiting().is_empty());
}
