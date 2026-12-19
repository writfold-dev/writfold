use super::*;

#[test]
fn only_the_main_agents_turn_end_is_the_sessions() {
    let child = View::TurnEnded {
        agent: AgentId(1),
        how: Ended::Interrupted,
    };
    let main = View::TurnEnded {
        agent: AgentId::MAIN,
        how: Ended::Settled,
    };
    assert_eq!(main_ended(std::slice::from_ref(&child)), None);
    assert_eq!(main_ended(&[child, main]), Some(Ended::Settled));
    assert_eq!(main_ended(&[]), None);
}

#[test]
fn a_model_that_cannot_be_made_stops_the_session_before_it_starts() {
    let at = Where {
        kb: std::env::temp_dir().join("writfold-live-none"),
        run: "run-0".into(),
        cwd: std::env::temp_dir(),
        session: "s".into(),
        clock: None,
    };
    let make: Make = Box::new(|| Err("OPENAI_API_KEY is not set".into()));
    let started = Live::spawn(at, make, 0);
    let why = started.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(
        why.contains("cannot start the model: OPENAI_API_KEY"),
        "{why}"
    );
}
