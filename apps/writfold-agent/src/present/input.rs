//! Single-owner input entry point (#1796): decodes raw stamped terminal
//! events synchronously on the owner thread, holds arriving terminal events
//! in arrival order while an `@` pick waits for rows, and runs every decoded
//! input immediately.
use super::*;

/// Put `text` and its restored folded paste blocks into both the prompt editor
/// and the surface synchronously on the owner thread (#1466).
pub(super) fn load_prompt_with_blocks(
    present: &mut Present,
    text: String,
    blocks: Vec<writfold_harness::event::PasteBlock>,
) {
    crate::edge::put_in_with_blocks(&mut present.reader, &text, &blocks, &present.local);
    let pastes = crate::edge::reader_pastes(&present.reader);
    present.surface.load_with_pastes(&text, pastes);
    if !text.is_empty() {
        let now = present.owner.now();
        present.owner.sync_prompt(true, present.lists(), Some(now));
    }
}

impl Present {
    /// What every input changes, whatever it is.
    pub(super) fn noted(&mut self, input: &Input) {
        self.page_key = true;
        self.armed = false;
        if !matches!(input, Input::Resize) {
            self.presence.key();
        }
    }

    /// Put `text` into both the prompt editor and the surface synchronously on
    /// the owner thread (#1796).
    pub(super) fn load_prompt(&mut self, text: String) {
        self.surface.load(&text);
        self.reader.put_in(&text, &self.local);
        if !text.is_empty() {
            let now = self.owner.now();
            self.owner.sync_prompt(true, self.lists(), Some(now));
        }
    }

    /// Record the current key count before running a command that may open a box.
    pub(super) fn record_command(&mut self, input: &Input) {
        let asks = match input {
            Input::Box(..)
            | Input::Mode
            | Input::Screen(edge::ScreenKey::Take)
            | Input::Menu(_) => true,
            Input::Submit(line) => line
                .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}')
                .starts_with('/'),
            _ => false,
        };
        if asks {
            self.ask.commanded(self.owner.counted());
        }
    }

    /// Close any open list when `ctrl+g` gives the box the keyboard (RFC rule 5).
    pub(super) fn close_lists_for_box<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
    ) -> io::Result<()> {
        let was = self.picker.mode;
        self.picker = Picker::default();
        self.surface.take_mail();
        self.crossed(was, screen)?;
        self.close_rewind();
        Ok(())
    }

    /// Take one item from the single queue (#1796). Raw terminal events are
    /// decoded synchronously on the owner thread (or held in arrival order
    /// while an `@` pick waits for rows).
    pub fn input<W: Write>(
        &mut self,
        input: Input,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        if let Input::Wrote {
            frame_n,
            now_ms,
            top,
            len,
        } = input
        {
            screen.sync_place(top, len);
            self.wrote(frame_n, now_ms, scene);
            return Ok(Step::Continue);
        }
        if let Input::Terminal(raw) = input {
            if self.pick_wait_until.is_some() {
                self.kept_raw.push_back(raw);
                return Ok(Step::Continue);
            }
            return self.take_terminal(raw, screen, scene, size);
        }
        self.record_command(&input);
        let step = self.taken(input, screen, scene, size)?;
        self.tell_lists();
        let drained = self.settle_pick(screen, scene, size)?;
        Ok(if step != Step::Continue {
            step
        } else {
            drained
        })
    }

    /// Decode and run one raw terminal event synchronously on the owner thread.
    pub(crate) fn take_terminal<W: Write>(
        &mut self,
        raw: RawEvent,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        match raw {
            RawEvent::Standstill { now_ms } => {
                self.owner.stood(now_ms, &self.reader_wake);
                self.clock.mark(Cause::Stream);
                Ok(Step::Continue)
            }
            RawEvent::Returned { now_ms } => {
                self.owner.back(now_ms, &self.reader_wake);
                self.clock.mark(Cause::Stream);
                Ok(Step::Continue)
            }
            RawEvent::Event {
                event,
                came_ms,
                read_ms,
            } => {
                self.clear_pending_attach();
                let roster = Self::roster(scene);
                self.local.rows = !roster.is_empty();
                self.settle_lists(&roster, screen)?;
                let at = self.reader_wake.origin() + std::time::Duration::from_millis(read_ms);
                let inputs = self.reader.take(
                    event,
                    (came_ms, read_ms, at),
                    &mut self.local,
                    &mut self.owner,
                );
                let mut first = Step::Continue;
                for item in inputs {
                    self.record_command(&item);
                    let step = self.taken(item, screen, scene, size)?;
                    if first == Step::Continue && step != Step::Continue {
                        first = step;
                    }
                    if self.reader.waits_for_pick() && self.pick_wait_until.is_none() {
                        let resolved = self.try_resolve_pick(read_ms, screen, scene, size)?;
                        if first == Step::Continue && resolved != Step::Continue {
                            first = resolved;
                        }
                    }
                }
                self.tell_lists();
                Ok(first)
            }
        }
    }

    /// Drain raw events held while an `@` pick waited, once it has resolved.
    pub(super) fn drain_kept<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        let mut first = Step::Continue;
        while self.pick_wait_until.is_none() {
            let Some(raw) = self.kept_raw.pop_front() else {
                break;
            };
            let step = self.take_terminal(raw, screen, scene, size)?;
            if first == Step::Continue && step != Step::Continue {
                first = step;
            }
        }
        Ok(first)
    }
}
