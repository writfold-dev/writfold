//! What a spawn is given and allowed (#532).
use super::{Engine, ROOT_FUEL};
use crate::event::Command;
use crate::profile::all_acts;
use writfold_core::native::budget;

/// What each spawn is given and allowed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub root_fuel: u64,
    /// The one the session was made with: what a setup that names none
    /// goes back to.
    pub given_fuel: u64,
    pub child_fuel: u64,
    pub live: u8,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            root_fuel: ROOT_FUEL,
            given_fuel: ROOT_FUEL,
            child_fuel: budget::DEFAULT_FUEL,
            live: budget::DEFAULT_LIVE,
        }
    }
}

impl Engine {
    /// A session with its main agent.
    pub fn new() -> (Self, Vec<Command>) {
        Self::with_limits(ROOT_FUEL, budget::DEFAULT_FUEL, budget::DEFAULT_LIVE)
    }

    /// A session with other limits than the defaults: a load test's fleet
    /// of 64 children needs more than a root of 100 requests had.
    pub fn with_limits(root_fuel: u64, child_fuel: u64, live: u8) -> (Self, Vec<Command>) {
        let mut engine = Engine {
            limits: Limits {
                root_fuel,
                given_fuel: root_fuel,
                child_fuel,
                live,
            },
            ..Engine::default()
        };
        let root = budget::root(root_fuel, budget::DEFAULT_DEPTH);
        let (main, commands) = engine.add_agent("main", None, root, all_acts());
        engine.writer = Some(main);
        (engine, commands)
    }
}
