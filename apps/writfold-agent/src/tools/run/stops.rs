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
use writfold_harness::id::CallId;

#[derive(Default)]
pub struct Stops {
    flags: Mutex<HashMap<CallId, Arc<AtomicBool>>>,
}

impl Stops {
    /// The flag of `call`, made if it is not there yet.
    pub fn flag(&self, call: CallId) -> Arc<AtomicBool> {
        match self.flags.lock() {
            Ok(mut flags) => Arc::clone(flags.entry(call).or_default()),
            Err(_) => Arc::default(),
        }
    }

    /// Ask the supervisor of `call` to stop it.
    pub fn stop(&self, call: CallId) {
        self.flag(call).store(true, Ordering::SeqCst);
    }

    /// The command ended: forget its flag.
    pub fn done(&self, call: CallId) {
        if let Ok(mut flags) = self.flags.lock() {
            flags.remove(&call);
        }
    }
}
