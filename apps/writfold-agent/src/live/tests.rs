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
        work: Vec::new(),
        kb: std::env::temp_dir().join("writfold-live-none"),
        run: "run-0".into(),
        cwd: std::env::temp_dir(),
        session: "s".into(),
        clock: None,
        instructions: false,
        mode: None,
    };
    let make: Make = Box::new(|_| Err("OPENAI_API_KEY is not set".into()));
    let started = Live::spawn(at, make, 0, &Default::default());
    let why = started.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(
        why.contains("cannot start the model: OPENAI_API_KEY"),
        "{why}"
    );
}

#[test]
fn a_stop_reaches_the_agent_and_everything_below_it_and_nothing_else() {
    use play::subtree;
    use writfold_harness_view::scene::Scene;
    let mut scene = Scene::default();
    for (agent, parent) in [(1, None), (2, Some(1)), (3, Some(2)), (4, None)] {
        scene.apply(&View::AgentAdded {
            agent: AgentId(agent),
            parent: parent.map(AgentId),
            name: format!("a{agent}"),
        });
    }
    let below = subtree(&scene, AgentId(1));
    for want in [1, 2, 3] {
        assert!(below.contains(&AgentId(want)), "{below:?}");
    }
    assert!(!below.contains(&AgentId(4)), "{below:?}");
    assert_eq!(subtree(&scene, AgentId(3)), [AgentId(3)]);
}

mod named;
mod rows;
