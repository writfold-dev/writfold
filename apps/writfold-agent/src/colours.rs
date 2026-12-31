//! The worker that colours code (#1457, #1895). The view says what is to be
//! coloured; a scoped Tokio task reads the file a want names, has the view
//! work the spans out, and hands them back to the scene. The input thread
//! only sends and receives.
use crate::{runtime::Scope, wake::Bell};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
use tokio::sync::mpsc as tokio_mpsc;
use writfold_harness_view::{
    clock::{Cause, FrameClock},
    colour::{MAX_BYTES, Painted},
    scene::{Scene, colour::Job},
};

/// How long a finished block is kept from the scrollback for its colours.
const HOLD: Duration = Duration::from_millis(150);

pub(crate) struct Colours {
    to: tokio_mpsc::UnboundedSender<Job>,
    from: Receiver<(Job, Painted)>,
    out: usize,
    since: Option<Instant>,
    _scope: Scope,
}

/// The text of the file `path` names under `cwd`: a plain file of UTF-8 no
/// longer than is coloured.
fn text(cwd: &Path, path: &str) -> Option<String> {
    let file = cwd.join(path);
    // Looked at first: opening a pipe would wait for its writer.
    if !std::fs::metadata(&file).ok()?.is_file() {
        return None;
    }
    let most = u64::try_from(MAX_BYTES).ok()?;
    let mut text = String::new();
    let read = std::fs::File::open(&file)
        .ok()?
        .take(most.saturating_add(1));
    { read }.read_to_string(&mut text).ok()?;
    (text.len() <= MAX_BYTES).then_some(text)
}

impl Colours {
    /// A scoped Tokio worker that reads files under `cwd`. It ends with this handle.
    pub(crate) fn new(cwd: PathBuf, wake: &Bell) -> Self {
        let (to, mut jobs) = tokio_mpsc::unbounded_channel::<Job>();
        let (done, from) = crate::wake::channel(wake);
        let scope = Scope::new();
        scope.spawn(async move {
            while let Some(job) = jobs.recv().await {
                let cwd_copy = cwd.clone();
                let Some(pair) = crate::runtime::blocking(move || {
                    let file = job.want.path().and_then(|path| text(&cwd_copy, path));
                    let painted = job.want.paint(file.as_deref());
                    (job, painted)
                })
                .await
                else {
                    break;
                };
                if done.send(pair).is_err() {
                    break;
                }
            }
        });
        Colours {
            to,
            from,
            out: 0,
            since: None,
            _scope: scope,
        }
    }

    /// Send what is new, take what is ready. Whether anything arrived.
    pub(crate) fn poll(&mut self, scene: &mut Scene) -> bool {
        for job in scene.colour_jobs() {
            // A worker that is gone colours nothing, and nothing waits.
            if self.to.send(job).is_ok() {
                self.out = self.out.saturating_add(1);
                self.since.get_or_insert_with(Instant::now);
            } else {
                scene.stop_waiting();
            }
        }
        let mut arrived = false;
        while let Ok((job, painted)) = self.from.try_recv() {
            scene.coloured(&job, painted);
            self.out = self.out.saturating_sub(1);
            arrived = true;
        }
        if self.out == 0 {
            self.since = None;
        } else if self.since.is_some_and(|since| since.elapsed() >= HOLD) {
            scene.stop_waiting();
            arrived = true;
        }
        arrived
    }

    /// [`Self::poll`], and a new frame when something arrived.
    pub(crate) fn show(&mut self, clock: &mut FrameClock, scene: &mut Scene) {
        if self.poll(scene) {
            clock.mark(Cause::Stream);
        }
    }

    /// How long until a block is held no longer.
    pub(crate) fn due(&self) -> Option<Duration> {
        self.since.map(|since| HOLD.saturating_sub(since.elapsed()))
    }
}

#[cfg(test)]
mod tests;
