//! At most [`OUT`] requests are out, in the order asked (#1837).
use super::*;
use crate::{
    event::Released,
    mock::{MockPolicy, MockTools},
};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Every request waits until the test lets it go.
#[derive(Default)]
struct Gates {
    sent: Vec<u32>,
    open: Vec<(u32, Sender<()>)>,
    withdrawn: Vec<u32>,
    assembled: Vec<u32>,
    recalled: Vec<u32>,
}

impl Model for Gates {
    fn next(&mut self, _: AgentId, _: &[Released]) -> Vec<ModelStep> {
        vec![ModelStep::Done]
    }

    fn assemble(&mut self, agent: AgentId, _: &[Released]) -> Option<String> {
        self.assembled.push(agent.0);
        None
    }

    fn recall(&mut self, agent: AgentId, past: crate::port::Past<'_>) {
        if let crate::port::Past::Released(_) = past {
            self.recalled.push(agent.0);
        }
    }

    fn start(&mut self, agent: AgentId, _: &[Released]) -> Flight {
        let (open, told): (Sender<()>, Receiver<()>) = channel();
        self.sent.push(agent.0);
        self.open.push((agent.0, open));
        let told = Mutex::new(told);
        Flight::Away(Box::new(move || {
            if let Ok(told) = told.lock() {
                told.recv_timeout(Duration::from_secs(20)).ok();
            }
            Landed::Steps(vec![ModelStep::Done])
        }))
    }

    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }

    fn withdraw(&mut self, agent: AgentId) {
        self.withdrawn.push(agent.0);
    }
}

fn launch(driver: &mut Driver, model: &mut Gates) {
    let mut policy = MockPolicy::default();
    let tools = MockTools { tools: vec![] };
    let mut ports = Ports {
        model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    driver.launch(&mut ports, (false, None));
}

fn asked(of: std::ops::RangeInclusive<u32>) -> Driver {
    let mut driver = Driver::default();
    for agent in of {
        driver.flights.ask(AgentId(agent), Vec::new());
    }
    driver
}

#[test]
fn eight_requests_are_out_and_the_next_leaves_in_order_when_one_ends() {
    let (mut driver, mut model) = (asked(1..=12), Gates::default());
    launch(&mut driver, &mut model);
    assert_eq!(model.sent, [1, 2, 3, 4, 5, 6, 7, 8]);
    for (agent, open) in &model.open {
        if *agent == 3 {
            open.send(()).ok();
        }
    }
    driver.flights.wait();
    driver.flights.drain(&mut Vec::new());
    let landed = driver.flights.arrival().map(|(agent, _)| agent);
    assert_eq!(landed, Some(AgentId(3)));
    launch(&mut driver, &mut model);
    assert_eq!(model.sent, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// The queue moved from the adapter to the driver (#532, #1837). Keep the
/// 64-child case here, releasing one slot at a time without a clock.
#[test]
fn sixty_four_children_ready_together_are_at_most_eight_in_flight_and_start_in_order() {
    let (mut driver, mut model) = (asked(1..=64), Gates::default());
    for child in 1..=64 {
        launch(&mut driver, &mut model);
        let last = (child + 7).min(64);
        assert_eq!(model.sent, (1..=last).collect::<Vec<_>>());
        assert!(driver.flights.out.len() <= 8);
        let open = model.open.iter().find(|(agent, _)| *agent == child);
        assert!(open.is_some_and(|(_, sender)| sender.send(()).is_ok()));
        driver.flights.wait();
        driver.flights.drain(&mut Vec::new());
        let answer = driver.flights.arrival();
        assert!(matches!(answer, Some((AgentId(id), Landed::Steps(steps)))
            if id == child && matches!(steps.as_slice(), [ModelStep::Done])));
    }
    assert!(driver.idle());
}

#[test]
fn a_ninth_request_already_queued_at_stop_never_uses_a_freed_place() {
    let (mut driver, mut model) = (asked(1..=9), Gates::default());
    launch(&mut driver, &mut model);
    assert_eq!(model.sent, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(driver.flights.waiting.len(), 1);
    let (engine, _) = Engine::new();
    driver.flights.withdraw(&engine, &mut model);
    assert_eq!(model.withdrawn.len(), 8);
    assert_eq!(model.recalled, [9]);
    assert_eq!(model.assembled, model.sent);
    for (_, open) in &model.open {
        assert!(open.send(()).is_ok());
    }
    while driver.flights.busy() {
        driver.flights.wait();
        driver.flights.drain(&mut Vec::new());
        assert!(driver.flights.arrival().is_none());
        launch(&mut driver, &mut model);
        assert_eq!(model.sent.len(), 8);
    }
    assert!(driver.idle());
}

#[test]
fn eight_places_held_by_stopped_requests_are_said_once() {
    let (mut driver, mut model) = (asked(1..=8), Gates::default());
    launch(&mut driver, &mut model);
    // An engine that knows none of them: every turn is over.
    let (engine, _) = Engine::new();
    driver.flights.withdraw(&engine, &mut model);
    assert_eq!(model.withdrawn.len(), 8);
    assert!(driver.flights.full().is_none(), "nothing waits");
    driver.flights.ask(AgentId(9), Vec::new());
    launch(&mut driver, &mut model);
    assert_eq!(model.sent.len(), 8);
    let said = driver.flights.full();
    assert!(
        matches!(&said, Some(View::Notice { text, .. }) if text.starts_with("8 stopped")),
        "{said:?}"
    );
    assert!(driver.flights.full().is_none(), "said once");
    for (_, open) in &model.open {
        open.send(()).ok();
    }
    while driver.flights.busy() {
        driver.flights.wait();
        driver.flights.drain(&mut Vec::new());
        assert!(
            driver.flights.arrival().is_none(),
            "a stopped answer landed"
        );
    }
}

#[test]
fn deferred_answers_land_in_arrival_order_before_new_arrivals() {
    use crate::{event::Event, tool::Kind};
    let (mut driver, mut model) = (Driver::default(), Gates::default());
    let mut policy = MockPolicy::default();
    let tools = MockTools { tools: vec![] };
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let ask = || {
        Flight::Here(vec![ModelStep::Call {
            tool: "ask".into(),
            kind: Kind::Ask,
            subject: "Which?".into(),
            args: String::new(),
        }])
    };
    for agent in [AgentId(2), AgentId(1)] {
        driver.flights.send((agent, ask()), ports.model, None);
        assert!(driver.land(&mut ports, (true, None)));
    }
    assert!(driver.queue.is_empty() && !driver.idle());
    driver.flights.send((AgentId(3), ask()), ports.model, None);
    for n in 1..=3 {
        assert!(driver.land(&mut ports, (false, None)));
        assert_eq!(driver.queue.len(), n);
    }
    let order: Vec<_> = driver
        .queue
        .iter()
        .filter_map(|event| match event {
            Event::ModelCalls { agent, .. } => Some(agent.0),
            _ => None,
        })
        .collect();
    assert_eq!(order, [2, 1, 3]);
    assert!(!driver.flights.busy());
}

#[test]
fn withdrawing_an_in_flight_turn_stales_its_stamp_and_drops_arrival() {
    let mut cell = StateCell::new(FlightState {
        revision: Rev::INITIAL,
        withdrawn: false,
    });
    let stamp = cell.stamp(|_| AgentId(7));
    cell.mutate(|s| s.withdrawn = true);
    assert!(cell.commit(stamp, |_, agent| agent).is_err());
}
