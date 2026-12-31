//! The names of the work tree's files for the `@` list (#1043, #1688, #1796),
//! on a thread of their own: every result (`Rows`, `Walked`, `Looked`) flows
//! back to the owner through the single queue, with zero shared mutexes.
//!
//! Candidates are stored once on walk completion in a contiguous [`Store`];
//! matching runs incrementally in slices of [`SLICE_SIZE`] (8,192) checking
//! for newer letters between slices (K1–K5), and rows are published at most
//! once per [`FRAME_INTERVAL`] (16 ms) frame (K6).
use crate::edge::{Input, words::Said};
use crate::queue::Queue;
use crate::runtime::Scope;
use crate::tools::search::walk::{self, Bounds};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use writfold_harness::intake::Class;
use writfold_harness_view::paths::{self, Found};
use writfold_harness_view::rank::{Matcher, SLICE_SIZE, Store};

mod folder;

/// How old the names may be when a list opens before they are walked again.
const OLD: Duration = Duration::from_secs(30);

/// K6: rows are published at most once per frame (16 ms = 60 Hz).
pub const FRAME_INTERVAL: Duration = Duration::from_millis(16);

enum Ask {
    /// Rows for these letters; `opened` when the list just opened.
    Rows {
        letters: String,
        opened: bool,
    },
    LookUp(String),
    /// A call was released: files may have come and gone.
    Changed,
    Walked(walk::Walked),
}

/// The owner's end of the names worker.
pub struct Names {
    ask: mpsc::UnboundedSender<Ask>,
    _scope: Scope,
}

impl Names {
    pub fn rows(&self, letters: String, opened: bool) {
        drop(self.ask.send(Ask::Rows { letters, opened }));
    }

    pub fn look_up(&self, name: String) {
        drop(self.ask.send(Ask::LookUp(name)));
    }

    pub fn changed(&self) {
        drop(self.ask.send(Ask::Changed));
    }
}

struct Held {
    tree: PathBuf,
    to: Queue<Input>,
    back: mpsc::UnboundedSender<Ask>,
    files: Arc<BTreeSet<String>>,
    store: Store,
    matcher: Matcher,
    walking: bool,
    fresh: Option<Instant>,
    letters: String,
    matching: bool,
    pending_publish: Option<Found>,
    frame_gap: Duration,
    last_published: Option<Instant>,
    published: usize,
}

impl Held {
    fn new(
        tree: PathBuf,
        to: Queue<Input>,
        back: mpsc::UnboundedSender<Ask>,
        frame_gap: Duration,
    ) -> Self {
        Self {
            tree,
            to,
            back,
            files: Arc::default(),
            store: Store::default(),
            matcher: Matcher::new(),
            walking: false,
            fresh: None,
            letters: String::new(),
            matching: false,
            pending_publish: None,
            frame_gap,
            last_published: None,
            published: 0,
        }
    }

    fn walk(&mut self) {
        if self.walking {
            return;
        }
        self.walking = true;
        let (tree, back) = (self.tree.clone(), self.back.clone());
        crate::runtime::spawn_blocking(move || {
            let stop = AtomicBool::new(false);
            let walked = walk::files(&tree, &tree, None, &Bounds::standard(&stop));
            drop(back.send(Ask::Walked(walked)));
        });
    }

    fn start_match(&mut self, now: Instant) {
        let inside = (self.letters.rsplit_once('/'))
            .filter(|(folder, _)| paths::inside(folder))
            .and_then(|(folder, rest)| {
                let (rows, all) = folder::rows(&self.tree, folder, rest)?;
                (all > 0 || rest.is_empty()).then(|| (format!("{folder}/"), rows, all))
            });
        if let Some((folder, rows, all)) = inside {
            self.matching = false;
            let found = Found {
                letters: self.letters.clone(),
                folder,
                paths: rows,
                all,
                listing: self.walking && (self.files.is_empty() || all == 0),
            };
            self.queue_publish(found, now);
            return;
        }
        self.matcher.start(&self.store, &self.letters, false, true);
        self.matching = true;
        if !self.matcher.in_progress() {
            self.finish_match(now);
        }
    }

    fn step_slice(&mut self, slice_len: usize, now: Instant) -> bool {
        if !self.matching {
            return true;
        }
        if self.matcher.step_slice(&self.store, slice_len) {
            self.finish_match(now);
            return true;
        }
        false
    }

    fn finish_match(&mut self, now: Instant) {
        self.matching = false;
        let all = self.matcher.stats().matched;
        let rows: Vec<String> = self.matcher.rows(&self.store).map(str::to_owned).collect();
        let found = Found {
            letters: self.letters.clone(),
            folder: String::new(),
            paths: rows,
            all,
            listing: self.walking && (self.files.is_empty() || all == 0),
        };
        self.queue_publish(found, now);
    }

    fn publish_due(&self, now: Instant) -> bool {
        self.last_published
            .is_none_or(|at| now.saturating_duration_since(at) >= self.frame_gap)
    }

    fn queue_publish(&mut self, found: Found, now: Instant) {
        if self.publish_due(now) {
            self.send_rows(found, now);
        } else {
            self.pending_publish = Some(found);
        }
    }

    fn flush_due(&mut self, now: Instant) {
        if self.publish_due(now)
            && let Some(found) = self.pending_publish.take()
        {
            self.send_rows(found, now);
        }
    }

    fn send_rows(&mut self, found: Found, now: Instant) {
        self.pending_publish = None;
        self.last_published = Some(now);
        self.published = self.published.saturating_add(1);
        drop(
            self.to
                .send(Class::Lossless, Input::File(Said::Rows(found))),
        );
    }

    fn time_until_publish(&self, now: Instant) -> Option<Duration> {
        self.pending_publish.as_ref()?;
        let Some(last) = self.last_published else {
            return Some(Duration::ZERO);
        };
        Some(
            self.frame_gap
                .saturating_sub(now.saturating_duration_since(last)),
        )
    }

    fn take(&mut self, ask: Ask, now: Instant) {
        match ask {
            Ask::Rows { letters, opened } => {
                if self.letters != letters {
                    self.pending_publish = None;
                }
                self.letters = letters;
                if opened && self.fresh.is_none_or(|at| at.elapsed() > OLD) {
                    self.walk();
                }
                self.start_match(now);
            }
            Ask::LookUp(name) => {
                let files: Vec<String> = folder::named(&self.tree, &name).into_iter().collect();
                drop(
                    self.to
                        .send(Class::Lossless, Input::File(Said::Looked { name, files })),
                );
            }
            Ask::Changed => self.fresh = None,
            Ask::Walked(walked) => {
                self.walking = false;
                self.fresh = Some(now);
                let complete = walked.cut.is_none();
                self.files = Arc::new(folder::with_folders(walked.files));
                self.store = Store::for_files(&self.files);
                self.matcher.prepare(&self.store);
                drop(self.to.send(
                    Class::Lossless,
                    Input::File(Said::Walked {
                        files: self.files.clone(),
                        complete,
                    }),
                ));
                self.start_match(now);
            }
        }
    }
}

/// Event loop of the names task: matches in slices of `slice_len` checking
/// `asked` for newer letters between slices (K5), and flushes deferred rows
/// when the frame interval elapses (K6).
async fn drive(held: &mut Held, asked: &mut mpsc::UnboundedReceiver<Ask>, slice_len: usize) {
    loop {
        if held.matching {
            if !drain_queued(held, asked) {
                break;
            }
            if held.matching {
                held.step_slice(slice_len, Instant::now());
            }
            continue;
        }
        if let Some(wait) = held.time_until_publish(Instant::now()) {
            if wait.is_zero() {
                held.flush_due(Instant::now());
                continue;
            }
            match tokio::time::timeout(wait, asked.recv()).await {
                Ok(Some(ask)) => held.take(ask, Instant::now()),
                Err(_) => held.flush_due(Instant::now()),
                Ok(None) => break,
            }
        } else {
            match asked.recv().await {
                Some(ask) => held.take(ask, Instant::now()),
                None => break,
            }
        }
    }
}

fn drain_queued(held: &mut Held, asked: &mut mpsc::UnboundedReceiver<Ask>) -> bool {
    loop {
        match asked.try_recv() {
            Ok(ask) => held.take(ask, Instant::now()),
            Err(mpsc::error::TryRecvError::Empty) => return true,
            Err(mpsc::error::TryRecvError::Disconnected) => return false,
        }
    }
}

/// Start the scoped names task. Nothing is walked until a list opens.
pub fn start(tree: PathBuf, to: Queue<Input>) -> Names {
    let (ask, mut asked) = mpsc::unbounded_channel();
    let mut held = Held::new(tree, to, ask.clone(), FRAME_INTERVAL);
    let scope = Scope::new();
    scope.spawn(async move { drive(&mut held, &mut asked, SLICE_SIZE).await });
    Names { ask, _scope: scope }
}

#[cfg(test)]
mod speed_tests;
#[cfg(test)]
mod tests;
