//! The history's writer (#1032): a thread of its own, so Enter never waits
//! for the disk. It writes in the order it is told. Leaving waits a short,
//! bounded time for what it was told; a write that fails is dropped in
//! silence, as recall is best effort.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use writfold_runtime::fs::{Keep, replace};

/// One change to the file.
pub(super) enum Change {
    /// One more line at its end.
    Line(String),
    /// Only these, in a new file moved into place.
    Whole(Vec<String>),
}

/// How many changes are told and not yet made.
#[derive(Clone, Default)]
pub struct Pending(Arc<(Mutex<usize>, Condvar)>);

impl Pending {
    fn count(&self, change: impl FnOnce(&mut usize)) {
        let (count, made) = &*self.0;
        change(&mut count.lock().unwrap_or_else(PoisonError::into_inner));
        made.notify_all();
    }

    /// Wait until what was told is written, at most `limit`: a disk that is
    /// stuck does not hold the program. Whether all of it was.
    pub fn wait(&self, limit: Duration) -> bool {
        let (count, made) = &*self.0;
        let count = count.lock().unwrap_or_else(PoisonError::into_inner);
        let (count, _) = made
            .wait_timeout_while(count, limit, |left| *left > 0)
            .unwrap_or_else(PoisonError::into_inner);
        *count == 0
    }
}

/// The handle that tells the writer.
pub(super) struct Keeper {
    to: UnboundedSender<Change>,
    pub pending: Pending,
}

impl Keeper {
    pub fn start(file: PathBuf) -> Self {
        let (to, mut from) = unbounded_channel::<Change>();
        let pending = Pending::default();
        let made = pending.clone();
        crate::runtime::spawn(async move {
            while let Some(change) = from.recv().await {
                let target = file.clone();
                let _ = crate::runtime::blocking(move || {
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a note that cannot be kept is dropped; recall is best effort"
                    )]
                    let _ = match change {
                        Change::Line(text) => append(&target, &text),
                        Change::Whole(entries) => rewrite(&target, &entries),
                    };
                })
                .await;
                made.count(|left| *left = left.saturating_sub(1));
            }
        });
        Keeper { to, pending }
    }

    pub fn tell(&self, change: Change) {
        self.pending.count(|left| *left = left.saturating_add(1));
        if self.to.send(change).is_err() {
            self.pending.count(|left| *left = left.saturating_sub(1));
        }
    }
}

fn append(file: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(file)?;
    writeln!(out, "{text}")
}

fn rewrite(file: &Path, entries: &[String]) -> std::io::Result<()> {
    let text: String = entries.iter().map(|entry| format!("{entry}\n")).collect();
    replace(file, text.as_bytes(), Keep::Secret)
}
