//! Output routing for [`Present`] (#1794): when a dedicated [`crate::writer::Writer`]
//! thread is active (live sessions), every frame, overlay, title, bell, mouse
//! mode, clipboard copy, and resize goes through the writer without blocking
//! the owner thread; in unit/benchmark harnesses (`writer: None`), writes go
//! directly to `Inline<W>`.
use super::{Present, Size};
use crate::inline::Inline;
use std::io::{self, Write};
use writfold_harness_view::{line::Line, live::Frame, status::Fields};

impl Present {
    /// The presenter of the session that follows this one in the same
    /// terminal: keeps the reader wake, writer thread, recall history, and
    /// screen settings.
    pub fn next<W: Write>(&mut self, fields: Fields, screen: &mut Inline<W>) -> io::Result<Self> {
        self.mouse(false, screen)?;
        if let Some(full) = screen.full.as_mut() {
            full.forget();
        }
        if let Some(writer) = &self.writer {
            writer.forget_full();
        }
        let (recall, pending) = self.reader.take_recall();
        let reader_wake = self.reader_wake.clone();
        reader_wake.sync_box(false, None);
        reader_wake.set_editable(false);
        let mut next = Present {
            reader_wake,
            writer: self.writer.take(),
            how: self.how,
            wake: self.wake.clone(),
            forgotten: self.forgotten,
            slow: false,
            draw: self.draw,
            kept: self.kept.clone(),
            reported: self.reported.clone(),
            ..Present::new(fields, self.measure)
        };
        next.providers.quotas = self.providers.quotas.clone();
        next.reader.restore_recall(recall, pending);
        next.local.full = self.local.full;
        Ok(next)
    }

    /// Whether frames are painted asynchronously on the dedicated writer thread.
    pub(super) fn has_writer(&self) -> bool {
        self.writer.is_some()
    }

    /// Flush and join the dedicated writer thread if one is attached.
    pub fn finish_writer(&mut self) -> io::Result<()> {
        match self.writer.take() {
            Some(writer) => writer.finish(),
            None => Ok(()),
        }
    }

    pub(super) fn out_overlay<W: Write>(
        &self,
        screen: &mut Inline<W>,
        open: bool,
    ) -> io::Result<()> {
        if let Some(writer) = &self.writer {
            if screen.full.is_none() {
                crate::terminal::overlay(open);
            }
            writer.set_overlay(open);
            return Ok(());
        }
        screen.overlay(open)
    }

    pub(super) fn out_overlay_frame<W: Write>(
        &self,
        screen: &mut Inline<W>,
        bytes: String,
    ) -> io::Result<usize> {
        let len = bytes.len();
        if let Some(writer) = &self.writer {
            writer.overlay_frame(bytes);
            return Ok(len);
        }
        screen.raw(&bytes)?;
        Ok(len)
    }

    pub(super) fn out_resized<W: Write>(&self, screen: &mut Inline<W>) -> io::Result<()> {
        if let Some(writer) = &self.writer {
            if let Some(full) = screen.full.as_mut() {
                full.repaint();
            }
            writer.resized();
            return Ok(());
        }
        screen.resized()
    }

    pub(super) fn out_size<W: Write>(&self, screen: &mut Inline<W>, size: Size) {
        screen.set_width(size.width);
        if let Some(writer) = &self.writer {
            writer.set_size(size.width, size.height);
        }
    }

    pub(super) fn out_sized<W: Write>(&self, screen: &mut Inline<W>, height: usize) {
        screen.sized(height);
        if let Some(writer) = &self.writer {
            writer.set_size(self.laid.0.max(1), height);
        }
    }

    pub(super) fn out_title<W: Write>(
        &self,
        screen: &mut Inline<W>,
        title: String,
    ) -> io::Result<()> {
        if let Some(writer) = &self.writer {
            writer.set_title(title);
            return Ok(());
        }
        screen.raw(&format!("\x1b]2;{title}\x07"))
    }

    pub(super) fn out_bell<W: Write>(&self, screen: &mut Inline<W>) -> io::Result<()> {
        if let Some(writer) = &self.writer {
            writer.ring_bell();
            return Ok(());
        }
        screen.raw("\x07")
    }

    pub(super) fn out_copy<W: Write>(
        &self,
        screen: &mut Inline<W>,
        bytes: String,
    ) -> io::Result<()> {
        if let Some(writer) = &self.writer {
            writer.copy(bytes);
            return Ok(());
        }
        screen.raw(&bytes)
    }

    pub(super) fn out_mouse<W: Write>(
        &self,
        screen: &mut Inline<W>,
        seq: &'static str,
    ) -> io::Result<()> {
        if let Some(writer) = &self.writer {
            writer.set_mouse(seq);
            return Ok(());
        }
        screen.raw(seq)
    }

    pub(super) fn out_inline_frame<W: Write>(
        &self,
        screen: &mut Inline<W>,
        frame_n: u64,
        frame: Frame,
    ) -> io::Result<usize> {
        if let Some(writer) = &self.writer {
            writer.inline_frame(frame_n, frame);
            return Ok(0);
        }
        screen.paint(frame)?;
        Ok(screen.last_bytes)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "pipes full-screen frame, commit metadata, and zero-clone open row/meta lookups"
    )]
    pub(super) fn out_full_frame<'a, W: Write>(
        &self,
        screen: &mut Inline<W>,
        frame_n: u64,
        frame: Frame,
        commit_meta: Vec<writfold_harness_view::place::RowMeta>,
        open_len: usize,
        open_at: &'a dyn Fn(usize) -> Option<&'a Line>,
        open_meta: &'a dyn Fn(usize) -> Option<&'a writfold_harness_view::place::RowMeta>,
    ) -> io::Result<(usize, bool)> {
        if let Some(writer) = &self.writer {
            let mut dropped = false;
            if let Some(full) = screen.full.as_mut() {
                let ((view, region, cursor), was_dropped) =
                    full.view_for_with_meta(frame, commit_meta, open_len, open_at, open_meta);
                dropped = was_dropped;
                writer.full_frame(frame_n, view, region, cursor);
            }
            return Ok((0, dropped));
        }
        let dropped =
            screen.paint_full_with_meta(frame, commit_meta, open_len, open_at, open_meta)?;
        Ok((screen.last_bytes, dropped))
    }
}
