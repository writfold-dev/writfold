use super::*;

#[test]
fn a_held_site_does_not_lend_the_operator_more_time() {
    let mut engine = started().with_ask_wait(Some(5_000));
    let calls = ["first", "second"].map(|name| outside(want("shell", Kind::Shell, name)));
    let judging = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: calls.into(),
    });
    let sites = waits(&judging);
    let (agent, site, wait, call) = sites[0];
    engine.step(super::super::children::pass(agent, site, wait, call));
    let (_, held, consult, _) = sites[1];
    assert_eq!(engine.expires_beside(&[consult]), Some(5_000));
    let tick = |now_ms| Event::TickBeside {
        now_ms,
        unasked: vec![consult],
    };
    assert!(closed(&engine.step(tick(4_999))).is_empty());
    assert_eq!(
        closed(&engine.step(tick(5_000))),
        [(RequestId(1), Closure::Expired)]
    );
    assert_eq!(engine.expires_at(), Some(5_000 + held.deadline_ms()));
    assert_eq!(engine.now_ms(), 5_000);
}
