//! World-logged conformance check (`tauten::machine::Machine` +
//! `#[derive(tauten::Conform)]`) over the Lean-proved screen-owner step
//! (`writfold_harness_view::owner`, #1795 / #1905).
use tauten::machine::{Conform, ConformanceError, Machine, WorldDriver};
use writfold_harness_view::owner::{self, Event, Key, Out, State};

#[derive(tauten::Conform)]
struct ScreenOwnerMachine;

impl Machine for ScreenOwnerMachine {
    type State = State;
    type Event = Event;
    type Command = Out;

    fn step(state: &Self::State, event: Self::Event) -> (Self::State, Vec<Self::Command>) {
        let (next, out) = owner::step(state.clone(), event);
        (next, vec![out])
    }

    fn invariant(state: &Self::State) -> bool {
        owner::drawn_inv(state)
    }
}

struct RecordedWorldDriver {
    state: State,
    observed: Vec<Out>,
    drop_next_command: bool,
}

impl RecordedWorldDriver {
    fn new(initial: State) -> Self {
        Self {
            state: initial,
            observed: Vec::new(),
            drop_next_command: false,
        }
    }
}

impl WorldDriver<ScreenOwnerMachine> for RecordedWorldDriver {
    fn state(&self) -> State {
        self.state.clone()
    }

    fn handle(&mut self, event: Event) -> Result<(), String> {
        let (next, out) = owner::step(self.state.clone(), event);
        self.state = next;
        if self.drop_next_command {
            self.drop_next_command = false;
        } else {
            self.observed.push(out);
        }
        Ok(())
    }

    fn drain_world_log(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.observed)
    }
}

fn sample_trace() -> Vec<Event> {
    vec![
        Event::Asks { id: 1, now: 100 },
        Event::Made { n: 1, now: 100 },
        Event::Wrote { n: 1, now: 110 },
        Event::Key {
            key: Key::Toggle,
            came: 120,
            read: 120,
        },
        Event::Made { n: 2, now: 120 },
        Event::Wrote { n: 2, now: 125 },
        Event::Key {
            key: Key::Enter,
            came: 130,
            read: 130,
        },
        Event::Gone { now: 135 },
        Event::Key {
            key: Key::Enter,
            came: 200,
            read: 200,
        },
    ]
}

#[test]
fn screen_owner_conforms_to_proved_machine_and_preserves_drawn_inv() {
    let trace = sample_trace();
    let initial = owner::idle();
    assert!(ScreenOwnerMachine::verify_invariants(initial.clone(), &trace).is_ok());

    let mut driver = RecordedWorldDriver::new(initial.clone());
    let final_state = ScreenOwnerMachine::verify_conformance(initial, &mut driver, &trace);
    assert!(final_state.is_ok(), "unexpected mismatch: {final_state:?}");
}

#[test]
fn conformance_harness_catches_omitted_world_command() {
    let trace = sample_trace();
    let initial = owner::idle();
    let mut driver = RecordedWorldDriver::new(initial.clone());
    driver.drop_next_command = true;
    let err = ScreenOwnerMachine::verify_conformance(initial, &mut driver, &trace);
    assert!(
        matches!(
            err,
            Err(ConformanceError::CommandLogMismatch { step: 0, .. })
        ),
        "expected step-0 command log mismatch, got {err:?}"
    );
}
