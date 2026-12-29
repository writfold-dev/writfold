//! Dedicated frame writer thread (#1794, `HarnessWake`):
//!
//! Owns the terminal `Inline<W>` and every byte written during a live session.
//! The owner thread submits frames into a single latest-frame slot and never
//! blocks on terminal I/O:
//! - Untaken frames are replaced by newer frames while diffing against what is
//!   actually painted on the terminal (`Inline` / `full::Page`).
//! - One-shot outputs (inline scrollback `commit` rows, `bell`, clipboard
//!   OSC 52 `copy`, `resized`) are **joined**, never dropped.
//! - Stateful outputs (`title`, `mouse`, `overlay`, `size`) are **replaced**.
//! - After flushing a frame, the writer posts `Input::Wrote { frame_n, now_ms,
//!   top, len }` back through the single `Queue<Input>` so the owner stamps the
//!   real terminal write time without marking `FrameClock` dirty.
//! - Lending the terminal to an external editor uses a synchronous pause/resume
//!   handshake (`pause_with` / `resume_with`) so every escape sequence still
//!   flows through the writer thread.
use crate::{edge::Input, full::Shown, inline::Inline, queue::Queue, theme::Theme};
use std::{
    io::{self, Write},
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread::{Builder, JoinHandle},
    time::Instant,
};
use writfold_harness::intake::Class;
use writfold_harness_view::{line::Line, live::Frame};

/// Initial terminal setup passed to the writer thread at session start.
#[derive(Clone, Copy, Debug)]
pub struct Init {
    pub full: bool,
    pub moves: bool,
    pub width: usize,
    pub height: usize,
    pub cursor_row: Option<usize>,
}

enum PendingFrame {
    Inline {
        live: Vec<Line>,
        fixed: usize,
        cursor: Option<(usize, usize)>,
    },
    Full {
        view: Vec<Shown>,
        page: usize,
        cursor: Option<(usize, usize)>,
    },
    Overlay(String),
}

#[derive(Default)]
struct Batch {
    commit: Vec<Line>,
    bell: bool,
    copy: Vec<String>,
    resized: bool,
    forget_full: bool,
    size: Option<(usize, usize)>,
    title: Option<String>,
    mouse: Option<&'static str>,
    overlay: Option<bool>,
    frame: Option<PendingFrame>,
    frame_n: Option<u64>,
    raw_tail: Vec<String>,
}

impl Batch {
    fn is_empty(&self) -> bool {
        self.commit.is_empty()
            && !self.bell
            && self.copy.is_empty()
            && !self.resized
            && !self.forget_full
            && self.size.is_none()
            && self.title.is_none()
            && self.mouse.is_none()
            && self.overlay.is_none()
            && self.frame.is_none()
            && self.frame_n.is_none()
            && self.raw_tail.is_empty()
    }
}

#[derive(Default)]
struct Slot {
    batch: Batch,
    last_size: Option<(usize, usize)>,
    pause_want: bool,
    paused: bool,
    finish: bool,
}

struct Shared {
    slot: Mutex<Slot>,
    wake: Condvar,
    ack: Condvar,
}

impl Shared {
    fn new() -> Self {
        Shared {
            slot: Mutex::new(Slot::default()),
            wake: Condvar::new(),
            ack: Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct State<W: Write> {
    inline: Inline<W>,
    theme: Theme,
    to: Queue<Input>,
    origin: Instant,
    last_title: Option<String>,
    last_mouse: Option<&'static str>,
    in_overlay: bool,
}

impl<W: Write> State<W> {
    fn ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn flush(&mut self, mut batch: Batch) -> io::Result<()> {
        if let Some((width, height)) = batch.size {
            self.inline.set_width(width);
            self.inline.sized(height);
        }
        if batch.forget_full
            && let Some(full) = self.inline.full.as_mut()
        {
            full.forget();
        }
        if !self.in_overlay && batch.overlay == Some(true) && !batch.commit.is_empty() {
            let commit = std::mem::take(&mut batch.commit);
            self.inline.paint_commit(commit)?;
        }
        if let Some(open) = batch.overlay
            && open != self.in_overlay
        {
            self.inline.overlay(open)?;
            self.in_overlay = open;
        }
        if batch.resized {
            self.inline.resized()?;
        }
        let commit = std::mem::take(&mut batch.commit);
        match batch.frame.take() {
            Some(PendingFrame::Inline {
                live,
                fixed,
                cursor,
            }) => {
                self.inline.paint(Frame {
                    commit,
                    live,
                    fixed,
                    cursor,
                })?;
            }
            Some(PendingFrame::Full { view, page, cursor }) => {
                let moves = self.inline.moves;
                let out = self
                    .inline
                    .full
                    .as_mut()
                    .map(|full| full.paint_view(view, page, cursor, &self.theme, moves))
                    .unwrap_or_default();
                self.inline.last_bytes = out.len();
                if !out.is_empty() {
                    self.inline.raw(&out)?;
                }
            }
            Some(PendingFrame::Overlay(bytes)) => {
                if !commit.is_empty() && !self.in_overlay {
                    self.inline.paint_commit(commit)?;
                }
                if !bytes.is_empty() {
                    self.inline.raw(&bytes)?;
                }
            }
            None => {
                if !commit.is_empty() && !self.in_overlay {
                    self.inline.paint_commit(commit)?;
                }
            }
        }
        self.flush_side_effects(&batch)?;
        if let Some(frame_n) = batch.frame_n {
            let wrote = Input::Wrote {
                frame_n,
                now_ms: self.ms(),
                top: self.inline.top(),
                len: self.inline.region_len(),
            };
            drop(self.to.send(Class::Lossless, wrote));
        }
        for seq in &batch.raw_tail {
            self.inline.raw(seq)?;
        }
        Ok(())
    }

    fn flush_side_effects(&mut self, batch: &Batch) -> io::Result<()> {
        if let Some(title) = &batch.title
            && self.last_title.as_deref() != Some(title.as_str())
        {
            self.inline.raw(&format!("\x1b]2;{title}\x07"))?;
            self.last_title = Some(title.clone());
        }
        if let Some(mouse) = batch.mouse
            && self.last_mouse != Some(mouse)
        {
            self.inline.raw(mouse)?;
            self.last_mouse = Some(mouse);
        }
        for copy in &batch.copy {
            self.inline.raw(copy)?;
        }
        if batch.bell {
            self.inline.raw("\x07")?;
        }
        Ok(())
    }
}

fn run<W: Write>(shared: Arc<Shared>, mut state: State<W>) -> io::Result<()> {
    let mut err: Option<io::Error> = None;
    loop {
        let (batch, pause, finish) = {
            let mut slot = shared.lock();
            while slot.batch.is_empty() && !slot.pause_want && !slot.finish {
                slot = shared
                    .wake
                    .wait(slot)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            (
                std::mem::take(&mut slot.batch),
                slot.pause_want,
                slot.finish,
            )
        };
        if !batch.is_empty()
            && err.is_none()
            && let Err(e) = state.flush(batch)
        {
            err = Some(e);
        }
        if pause && !finish {
            let mut slot = shared.lock();
            slot.paused = true;
            shared.ack.notify_all();
            while slot.pause_want && !slot.finish {
                slot = shared
                    .wake
                    .wait(slot)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            slot.paused = false;
            shared.ack.notify_all();
            continue;
        }
        if finish {
            let finished = state.inline.finish().map(|_| ());
            return match err {
                Some(e) => Err(e),
                None => finished,
            };
        }
    }
}

/// Owner handle to the dedicated terminal writer thread (#1794).
pub struct Writer {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<io::Result<()>>>,
}

impl Writer {
    /// Start the dedicated writer thread owning `sink`.
    pub fn spawn<W: Write + Send + 'static>(
        sink: W,
        theme: Theme,
        init: Init,
        to: Queue<Input>,
        origin: Instant,
    ) -> io::Result<Self> {
        let mut inline = Inline::with_theme(sink, theme.clone());
        inline.moves = init.moves;
        inline.set_width(init.width);
        if init.full {
            inline.go_full(init.height)?;
        } else if let Some(row) = init.cursor_row {
            inline.starts_at(row, init.height);
        }
        let shared = Arc::new(Shared::new());
        shared.lock().last_size = Some((init.width, init.height));
        let worker = Arc::clone(&shared);
        let state = State {
            inline,
            theme,
            to,
            origin,
            last_title: None,
            last_mouse: None,
            in_overlay: false,
        };
        let handle = Builder::new()
            .name("writer".to_owned())
            .spawn(move || run(worker, state))?;
        Ok(Writer {
            shared,
            handle: Some(handle),
        })
    }

    fn update(&self, f: impl FnOnce(&mut Batch)) {
        let mut slot = self.shared.lock();
        f(&mut slot.batch);
        self.shared.wake.notify_one();
    }

    /// Submit an inline frame (joins `commit`, replaces untaken live rows).
    pub fn inline_frame(&self, frame_n: u64, frame: Frame) {
        self.update(|batch| {
            batch.commit.extend(frame.commit);
            batch.frame = Some(PendingFrame::Inline {
                live: frame.live,
                fixed: frame.fixed,
                cursor: frame.cursor,
            });
            batch.frame_n = batch.frame_n.max(Some(frame_n));
        });
    }

    /// Submit a full-screen view (replaces untaken view).
    pub fn full_frame(
        &self,
        frame_n: u64,
        view: Vec<Shown>,
        page: usize,
        cursor: Option<(usize, usize)>,
    ) {
        self.update(|batch| {
            batch.frame = Some(PendingFrame::Full { view, page, cursor });
            batch.frame_n = batch.frame_n.max(Some(frame_n));
        });
    }

    /// Submit an overlay screen's rendered bytes (replaces untaken overlay frame).
    pub fn overlay_frame(&self, bytes: String) {
        self.update(|batch| {
            batch.frame = Some(PendingFrame::Overlay(bytes));
        });
    }

    /// Replace the pending window title (stateful).
    pub fn set_title(&self, title: String) {
        self.update(|batch| batch.title = Some(title));
    }

    /// Join a bell onto the pending batch (one-shot; rings once per batch).
    pub fn ring_bell(&self) {
        self.update(|batch| batch.bell = true);
    }

    /// Join a clipboard OSC 52 sequence onto the pending batch (one-shot).
    pub fn copy(&self, bytes: String) {
        self.update(|batch| batch.copy.push(bytes));
    }

    /// Replace the pending mouse tracking escape sequence (stateful).
    pub fn set_mouse(&self, seq: &'static str) {
        self.update(|batch| batch.mouse = Some(seq));
    }

    /// Enter or leave the alternate-screen overlay (stateful).
    pub fn set_overlay(&self, open: bool) {
        self.update(|batch| {
            batch.overlay = Some(open);
            if !open && matches!(batch.frame, Some(PendingFrame::Overlay(_))) {
                batch.frame = None;
            }
        });
    }

    /// Mark the terminal resized (clears live region / forces full repaint).
    pub fn resized(&self) {
        self.update(|batch| batch.resized = true);
    }

    /// Update terminal width and height on the writer thread when changed.
    pub fn set_size(&self, width: usize, height: usize) {
        let mut slot = self.shared.lock();
        if slot.last_size == Some((width, height)) {
            return;
        }
        slot.last_size = Some((width, height));
        slot.batch.size = Some((width, height));
        self.shared.wake.notify_one();
    }

    /// Forget full-screen painted state between sessions (`/new`, `/resume`).
    pub fn forget_full(&self) {
        self.update(|batch| batch.forget_full = true);
    }

    /// Flush `pre` sequences on the writer thread and wait until the writer has
    /// paused so the terminal can safely be lent to an external editor.
    pub fn pause_with(&self, pre: Vec<String>) {
        let mut slot = self.shared.lock();
        slot.batch.raw_tail.extend(pre);
        slot.batch.mouse = None;
        slot.pause_want = true;
        self.shared.wake.notify_one();
        while !slot.paused {
            slot = self
                .shared
                .ack
                .wait(slot)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Resume the writer thread after a terminal lend, flushing `post`
    /// sequences and marking the surface resized.
    pub fn resume_with(&self, post: Vec<String>) {
        let mut slot = self.shared.lock();
        slot.batch.raw_tail.extend(post);
        slot.batch.resized = true;
        slot.pause_want = false;
        self.shared.wake.notify_one();
        while slot.paused {
            slot = self
                .shared
                .ack
                .wait(slot)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Flush all pending work, finalize the surface, and join the writer thread.
    pub fn finish(mut self) -> io::Result<()> {
        self.stop_and_join()
    }

    fn stop_and_join(&mut self) -> io::Result<()> {
        {
            let mut slot = self.shared.lock();
            slot.finish = true;
            slot.pause_want = false;
            self.shared.wake.notify_one();
        }
        match self.handle.take() {
            Some(handle) => handle
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("writer thread panicked"))),
            None => Ok(()),
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _ = self.stop_and_join();
    }
}

#[cfg(test)]
mod tests;
