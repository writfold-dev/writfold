//! Shared multi-threaded Tokio runtime shell for `writfold-agent` (#1895,
//! RFC `2026-12-30-tokio-agent-shell`).
//!
//! Keeps `writfold-core`, `writfold-harness`, and `writfold-harness-view`
//! strictly synchronous while giving the native terminal I/O shell structured
//! task tracking (`JoinSet`), cooperative cancellation (`watch::Sender<bool>`),
//! native async timers, signals, processes, and rustls sockets.
//!
//! Every task spawned through this module is owned by a [`JoinSet`]; no
//! `JoinHandle` is ever detached or dropped (`TAU-A020`).
use std::future::Future;
use std::sync::{Mutex, OnceLock, PoisonError};
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::watch;
use tokio::task::JoinSet;

static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
static SUPERVISOR: OnceLock<Mutex<JoinSet<()>>> = OnceLock::new();

fn runtime() -> Option<&'static Runtime> {
    let init = RUNTIME.get_or_init(|| {
        let mut builder = Builder::new_multi_thread();
        #[cfg(not(loom))]
        builder.enable_io();
        builder
            .enable_time()
            .thread_name("wf-tokio")
            .build()
            .map_err(|err| err.to_string())
    });
    init.as_ref().ok()
}

fn supervisor() -> &'static Mutex<JoinSet<()>> {
    SUPERVISOR.get_or_init(|| Mutex::new(JoinSet::new()))
}

fn reap_locked(set: &mut JoinSet<()>) {
    while set.try_join_next().is_some() {}
}

/// A handle to the process-wide Tokio runtime.
pub fn handle() -> Option<Handle> {
    runtime().map(|rt| rt.handle().clone())
}

/// Drive `future` to completion on the shared Tokio runtime.
///
/// Must be called from a non-worker thread (either a regular OS thread or a
/// `spawn_blocking` thread, never directly inside an async worker poll).
pub fn block_on<F: Future>(future: F) -> Option<F::Output> {
    Some(handle()?.block_on(future))
}

/// Spawn an async task tracked by the process-wide [`JoinSet`] supervisor.
/// Finished tasks are reaped continuously so no task handle leaks.
pub fn spawn<F>(future: F) -> bool
where
    F: Future<Output = ()> + Send + 'static,
{
    let Some(handle) = handle() else {
        return false;
    };
    let mut set = supervisor().lock().unwrap_or_else(PoisonError::into_inner);
    reap_locked(&mut set);
    let _abort = set.spawn_on(future, &handle);
    true
}

/// Spawn blocking I/O or CPU work onto the Tokio blocking pool, tracked by
/// the process-wide [`JoinSet`] supervisor.
pub fn spawn_blocking<F>(work: F) -> bool
where
    F: FnOnce() + Send + 'static,
{
    let Some(handle) = handle() else {
        return false;
    };
    let mut set = supervisor().lock().unwrap_or_else(PoisonError::into_inner);
    reap_locked(&mut set);
    let _abort = set.spawn_blocking_on(work, &handle);
    true
}

/// Reap finished tasks in the process-wide supervisor.
#[cfg(test)]
pub fn reap() {
    let mut set = supervisor().lock().unwrap_or_else(PoisonError::into_inner);
    reap_locked(&mut set);
}

/// A structured task scope with cooperative cancellation (`watch`) and an
/// owned [`JoinSet`] that aborts and reaps all member tasks on close or drop.
pub struct Scope {
    tasks: Mutex<JoinSet<()>>,
    cancel: watch::Sender<bool>,
}

impl Default for Scope {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scope")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

impl Scope {
    pub fn new() -> Self {
        let (cancel, _) = watch::channel(false);
        Self {
            tasks: Mutex::new(JoinSet::new()),
            cancel,
        }
    }

    /// Subscribe to this scope's cooperative cancellation signal.
    pub fn token(&self) -> watch::Receiver<bool> {
        self.cancel.subscribe()
    }

    /// Whether cancellation has been signalled for this scope.
    pub fn is_cancelled(&self) -> bool {
        *self.cancel.borrow()
    }

    /// Signal cooperative cancellation to every task in this scope.
    pub fn cancel(&self) {
        let _ = self.cancel.send(true);
    }

    /// Spawn an async task inside this scope.
    pub fn spawn<F>(&self, future: F) -> bool
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let Some(handle) = handle() else {
            return false;
        };
        let mut set = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        reap_locked(&mut set);
        let _abort = set.spawn_on(future, &handle);
        true
    }

    /// Spawn blocking work inside this scope on Tokio's blocking pool.
    pub fn spawn_blocking<F>(&self, work: F) -> bool
    where
        F: FnOnce() + Send + 'static,
    {
        let Some(handle) = handle() else {
            return false;
        };
        let mut set = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        reap_locked(&mut set);
        let _abort = set.spawn_blocking_on(work, &handle);
        true
    }

    /// Signal cancellation, abort any remaining async tasks, and wait for
    /// all tasks in this scope to finish.
    pub fn close_and_wait(&self) {
        self.cancel();
        let mut taken = {
            let mut set = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *set)
        };
        taken.abort_all();
        wait_set(taken);
    }

    /// Move out the underlying [`JoinSet`] so an async caller can `.await`
    /// its tasks directly without blocking or holding the mutex across `.await`.
    pub fn take_tasks(&self) -> JoinSet<()> {
        let mut set = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *set)
    }

    /// Wait for all currently spawned tasks in this scope to finish without
    /// signalling cancellation (used when tasks terminate via channel close).
    pub fn join_all(&self) {
        let taken = {
            let mut set = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *set)
        };
        wait_set(taken);
    }
}

fn wait_set(mut taken: JoinSet<()>) {
    if taken.is_empty() {
        return;
    }
    match Handle::try_current() {
        Err(_) => {
            let _ = block_on(async move { while taken.join_next().await.is_some() {} });
        }
        Ok(current) => {
            tokio::task::block_in_place(|| {
                current.block_on(async move { while taken.join_next().await.is_some() {} });
            });
        }
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        self.close_and_wait();
    }
}

/// Outcome of [`race`].
pub enum Either<A, B> {
    First(A),
    Second(B),
}

/// Poll two futures concurrently, biased toward `first` when both are ready.
///
/// Pure-Rust replacement for `tokio::select!`: zero proc-macros, zero `unsafe`
/// expansions, and fully inspectable by `writfold-xtask` and `tauten`.
pub async fn race<A, B>(first: A, second: B) -> Either<A::Output, B::Output>
where
    A: Future,
    B: Future,
{
    let mut first = Box::pin(first);
    let mut second = Box::pin(second);
    std::future::poll_fn(move |cx| {
        if let std::task::Poll::Ready(out) = first.as_mut().poll(cx) {
            return std::task::Poll::Ready(Either::First(out));
        }
        if let std::task::Poll::Ready(out) = second.as_mut().poll(cx) {
            return std::task::Poll::Ready(Either::Second(out));
        }
        std::task::Poll::Pending
    })
    .await
}

/// Run blocking work on Tokio's blocking pool via the supervised [`JoinSet`]
/// and await its result over a `oneshot` channel so no `JoinHandle` is ever
/// dropped across an `.await` (`TAU-A020`).
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    if !spawn_blocking(move || {
        let _ = tx.send(work());
    }) {
        return None;
    }
    rx.await.ok()
}

/// Wait until a cancellation watch receiver flips to `true` (or its sender drops).
pub async fn cancelled(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow_and_update() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow_and_update() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[test]
    fn scope_cancels_and_joins_async_tasks_cleanly() {
        let scope = Scope::new();
        let done = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&done);
        let mut token = scope.token();
        assert!(scope.spawn(async move {
            cancelled(&mut token).await;
            flag.store(true, Ordering::SeqCst);
        }));
        scope.cancel();
        scope.join_all();
        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn scope_drop_aborts_unresponsive_async_tasks() {
        let scope = Scope::new();
        assert!(scope.spawn(async {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }));
        drop(scope);
    }

    #[test]
    fn scope_join_all_waits_inside_spawn_blocking() {
        let done = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&done);
        let waited = block_on(blocking(move || {
            let scope = Scope::new();
            let inner = Arc::clone(&flag);
            assert!(scope.spawn_blocking(move || {
                std::thread::sleep(Duration::from_millis(25));
                inner.store(true, Ordering::SeqCst);
            }));
            scope.join_all();
            flag.load(Ordering::SeqCst)
        }));
        assert_eq!(waited, Some(Some(true)));
        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn supervisor_spawn_and_reap_run_to_completion() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        assert!(spawn(async move {
            let _ = tx.send(42_u8);
        }));
        let value = block_on(async { rx.await.ok() }).flatten();
        assert_eq!(value, Some(42));
        reap();
    }
}
