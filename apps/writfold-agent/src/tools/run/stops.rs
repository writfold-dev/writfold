//! The stop flags of running commands (#529). The driver's thread is
//! blocked inside [`super::Run`]'s `run` while a command runs, so a cancel
//! arrives from another thread: it sets the call's flag, and the
//! supervisor, which polls it, kills the sandbox. A cancel that arrives
//! before the command registered is remembered, never lost.
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use writfold_harness::id::{AgentId, CallId};

#[derive(Default)]
pub struct Stops {
    flags: Mutex<HashMap<CallId, Running>>,
    /// The session is ending (#1545): every command stops, also one that
    /// starts from now on.
    ended: AtomicBool,
}

/// One command's flag and, once it started, the agent that owns it.
#[derive(Default)]
struct Running {
    flag: Arc<AtomicBool>,
    owner: Option<AgentId>,
}

impl Stops {
    /// The flag of `call`, made if it is not there yet, and noted as
    /// `agent`'s: the edge can then stop every command of an agent without
    /// waiting for the engine, whose thread is the one blocked in the
    /// command (#529).
    pub fn flag(&self, call: CallId, agent: AgentId) -> Arc<AtomicBool> {
        match self.flags.lock() {
            Ok(mut flags) => {
                let running = flags.entry(call).or_default();
                running.owner = Some(agent);
                if self.ended.load(Ordering::SeqCst) {
                    running.flag.store(true, Ordering::SeqCst);
                }
                Arc::clone(&running.flag)
            }
            Err(_) => Arc::default(),
        }
    }

    /// Stop every command now running for one of `agents`; the sandbox of
    /// each ends with all of its descendants.
    pub fn stop_agents(&self, agents: &[AgentId]) {
        if let Ok(flags) = self.flags.lock() {
            for running in flags.values() {
                if running.owner.is_some_and(|owner| agents.contains(&owner)) {
                    running.flag.store(true, Ordering::SeqCst);
                }
            }
        }
    }

    /// Stop every command, those running and those that start later: the
    /// session is ending.
    pub fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
        if let Ok(flags) = self.flags.lock() {
            for running in flags.values() {
                running.flag.store(true, Ordering::SeqCst);
            }
        }
    }

    /// Ask the supervisor of `call` to stop it.
    pub fn stop(&self, call: CallId) {
        if let Ok(mut flags) = self.flags.lock() {
            flags
                .entry(call)
                .or_default()
                .flag
                .store(true, Ordering::SeqCst);
        }
    }

    /// The command ended: forget its flag.
    pub fn done(&self, call: CallId) {
        if let Ok(mut flags) = self.flags.lock() {
            flags.remove(&call);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ending_session_stops_the_commands_that_run_and_those_that_start_later() {
        let stops = Stops::default();
        let running = stops.flag(CallId(1), AgentId::MAIN);
        assert!(!running.load(Ordering::SeqCst));
        stops.end();
        assert!(running.load(Ordering::SeqCst));
        assert!(stops.flag(CallId(2), AgentId(3)).load(Ordering::SeqCst));
    }
}
