//! Supervised thread handles (`TAU-A020`): every spawned thread is either
//! joined directly by its owner or handed to this supervisor so finished
//! handles are reaped via `JoinHandle::join` instead of silently dropped.
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::{Builder, JoinHandle};

struct Slot(Option<JoinHandle<()>>);

impl Slot {
    fn is_finished(&self) -> bool {
        self.0.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn finish(mut self) {
        if let Some(handle) = self.0.take() {
            drop(handle.join());
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            drop(handle.join());
        }
    }
}

static REGISTRY: OnceLock<Mutex<Vec<Slot>>> = OnceLock::new();

fn registry() -> &'static Mutex<Vec<Slot>> {
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

fn reap_locked(handles: &mut Vec<Slot>) {
    let mut index = 0;
    while index < handles.len() {
        if handles.get(index).is_some_and(Slot::is_finished) {
            handles.swap_remove(index).finish();
        } else {
            index += 1;
        }
    }
}

/// Register a deadline-bounded or process-lifetime thread handle with the
/// supervisor. Finished handles are reaped via `JoinHandle::join`.
pub fn supervise(handle: JoinHandle<()>) {
    let mut handles = registry().lock().unwrap_or_else(PoisonError::into_inner);
    reap_locked(&mut handles);
    handles.push(Slot(Some(handle)));
}

/// Spawn a supervised thread whose lifetime is bounded by a deadline,
/// signal, or external I/O rather than a synchronous join by the caller.
pub fn spawn(work: impl FnOnce() + Send + 'static) {
    supervise(std::thread::spawn(work));
}

/// Spawn a named supervised thread. Returns `false` if the OS refused.
pub fn spawn_named(name: &str, work: impl FnOnce() + Send + 'static) -> bool {
    match Builder::new().name(name.to_owned()).spawn(work) {
        Ok(handle) => {
            supervise(handle);
            true
        }
        Err(err) => {
            drop(err);
            false
        }
    }
}

/// Spawn an unnamed supervised thread through `Builder` (returns `false` if
/// the OS refused, without panicking).
pub fn try_spawn(work: impl FnOnce() + Send + 'static) -> bool {
    match Builder::new().spawn(work) {
        Ok(handle) => {
            supervise(handle);
            true
        }
        Err(err) => {
            drop(err);
            false
        }
    }
}

/// Reap any supervised threads that have already finished.
pub fn reap() {
    let mut handles = registry().lock().unwrap_or_else(PoisonError::into_inner);
    reap_locked(&mut handles);
}

/// A thread handle joined automatically on drop (declare after any stop pipe
/// or channel sender so the stop signal is delivered first).
pub struct JoinGuard(Option<JoinHandle<()>>);

impl JoinGuard {
    /// Wrap a thread handle so it is joined when this guard drops.
    pub fn new(handle: JoinHandle<()>) -> Self {
        Self(Some(handle))
    }
}

impl Drop for JoinGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            drop(handle.join());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn join_guard_joins_on_drop() {
        let done = Arc::new(AtomicBool::new(false));
        let mark = Arc::clone(&done);
        let guard = JoinGuard::new(std::thread::spawn(move || {
            mark.store(true, Ordering::SeqCst);
        }));
        drop(guard);
        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn supervise_and_reap_completes_finished_handles() {
        let (tx, rx) = std::sync::mpsc::channel();
        spawn(move || {
            let _ = tx.send(());
        });
        assert!(rx.recv().is_ok());
        reap();
    }
}
