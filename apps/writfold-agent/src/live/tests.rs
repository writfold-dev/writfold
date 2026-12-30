use super::*;
use std::time::Duration;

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
        no_kept: false,
        mode: None,
        settings: None,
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

/// Break the standings after `open` has read them but before `report::facts`
/// reads them again. Only the test project's own file is changed.
struct ChangedStandings(std::path::PathBuf, Sender<std::io::Result<()>>);

impl Model for ChangedStandings {
    fn allowance(&mut self, _: u64) {
        let invalid = "schema = \"writfold-harness/1\"\n[effects]\nread = \"ask\"\n";
        drop(self.1.send(std::fs::write(&self.0, invalid)));
    }

    fn next(
        &mut self,
        _: AgentId,
        _: &[writfold_harness::event::Released],
    ) -> Vec<writfold_harness::port::ModelStep> {
        Vec::new()
    }
}

/// Keep the worker's own wake sender alive, with a quit already queued so
/// even a worker that wrongly enters the loop can return from this test.
fn startup(at: Where, make: Make, ready: Sender<Started>) -> rows::TestResult {
    let (to, from) = mpsc::channel();
    let (seen, views) = crate::wake::channel(&Default::default());
    to.send(Msg::Quit)?;
    let task_tx = to.clone();
    let wake: Wake = Arc::new(move || drop(to.send(Msg::Wake)));
    let up = Arc::new(AtomicBool::new(false));
    work(
        at,
        make,
        0,
        (from, seen, wake, task_tx),
        (ready, up.clone()),
    )?;
    views.try_recv()?; // the journal opened
    if up.load(Ordering::SeqCst) {
        return Err("entered the session loop".into());
    }
    Ok(())
}

#[test]
fn a_facts_error_is_reported_without_entering_the_session_loop() -> rows::TestResult {
    let world = rows::world("facts-error")?;
    let (written, result) = mpsc::channel();
    let model = ChangedStandings(world.at.join(".writfold/harness.toml"), written);
    let make: Make = Box::new(move |_| Ok((Box::new(model), Arc::default())));
    let (ready, started) = mpsc::channel();
    startup(rows::session(&world), make, ready)?;
    result.try_recv()??;
    let why = started.try_recv()?.err().ok_or("the session started")?;
    assert!(why.contains("[effects]"), "{why}");
    Ok(())
}

#[test]
fn a_lost_startup_receiver_leaves_no_worker_running() -> rows::TestResult {
    let world = rows::world("lost-startup")?;
    let model = writfold_harness::mock::ScriptedModel::default();
    let make: Make = Box::new(move |_| Ok((Box::new(model), Arc::default())));
    let (ready, started) = mpsc::channel();
    drop(started);
    startup(rows::session(&world), make, ready)
}

mod clock;
mod named;
mod rows;
