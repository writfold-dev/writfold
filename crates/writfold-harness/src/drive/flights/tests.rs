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
}

impl Model for Gates {
    fn next(&mut self, _: AgentId, _: &[Released]) -> Vec<ModelStep> {
        vec![ModelStep::Done]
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
