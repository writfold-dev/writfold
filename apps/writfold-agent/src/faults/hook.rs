//! The panic hook that drafts (#891), alone in a file so that the terminal
//! probe can be built with it (`examples/panic_restore.rs`). A panic must end
//! the process whatever drafting does: it runs on a thread of its own, is
//! waited for only so long, and is not begun while one is under way.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

/// The longest a panic is held up by its draft.
const WAIT: Duration = Duration::from_millis(500);

/// Calls `draft` with the source file and line of every panic, after the
/// hooks already there: the terminal is given back and the message printed
/// first.
pub fn install(draft: impl Fn(&str, u32) + Send + Sync + 'static) {
    let draft = Arc::new(draft);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        if let Some(at) = info.location() {
            apart(draft.clone(), (at.file().to_owned(), at.line()));
        }
    }));
}

/// Drafts on a thread of its own: a lock someone holds, or a panic in the
/// drafting itself, ends nothing later.
fn apart<F>(draft: Arc<F>, (file, line): (String, u32))
where
    F: Fn(&str, u32) + Send + Sync + 'static,
{
    static BUSY: AtomicBool = AtomicBool::new(false);
    // A panic while a panic is drafted is not drafted.
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let (done, drafting) = mpsc::channel();
    let spawned = std::thread::Builder::new().spawn(move || {
        draft(&file, line);
        // Nobody waits any more: nothing to tell.
        done.send(()).ok();
    });
    if spawned.is_ok() {
        // An error is a draft given up, and the process goes on to end.
        drafting.recv_timeout(WAIT).ok();
    }
    BUSY.store(false, Ordering::SeqCst);
}
