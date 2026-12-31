//! The file list on the owner thread (#1043, #1796): receives `Rows`,
//! `Walked`, and `Looked` from the names thread through the single queue,
//! resolves `@` picks synchronously when rows are ready, and holds arriving
//! raw terminal events in arrival order for up to 200 ms while walking.
use super::{Present, Size, Step};
use crate::edge::{
    Input,
    words::{Answer, Said},
};
use crate::inline::Inline;
use crate::names::Names;
use std::io::{self, Write};
use writfold_harness::event::{Attach, Event, Named};
use writfold_harness::tool::Kind;
use writfold_harness_view::paths::{self, Files};
use writfold_harness_view::scene::Scene;
use writfold_harness_view::status::Size as FoldSize;
use writfold_harness_view::words::Listing;

/// How long an `@` pick waits for rows while the tree walks (#1687, #1796).
const PICK_WAIT_MS: u64 = 200;
/// What a pick says that found no row while the tree is walked.
const STILL: &str = "the files are still being listed; try again in a moment";
/// What an Enter says that was pressed for a box that is gone.
const DOUBLED: &str =
    "that enter was taken for the box that closed; press it again in a moment to send";
/// What a `ctrl+g` says that gave the box nothing.
const LATE: &str = "the box came as you pressed ctrl+g; press it again to answer";

type Brought = (
    Vec<String>,
    Vec<String>,
    Vec<(usize, usize)>,
    Vec<String>,
    Vec<writfold_harness::event::PasteBlock>,
);

/// The list, its names and what the next prompt brings.
#[derive(Default)]
pub struct Listed {
    pub list: Files,
    pub names: Option<Names>,
    taking: Option<u64>,
    brought: Option<Brought>,
    next: Option<Sent>,
    pub skills: Option<Listing>,
}

/// What goes before a prompt that names files, skills, or pasted blocks.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Bringing {
    pub skills: Vec<String>,
    pub attach: Option<Event>,
    pub blocks: Vec<writfold_harness::event::PasteBlock>,
}

struct Sent {
    text: String,
    attach: Option<Attach>,
    skills: Vec<String>,
    blocks: Vec<writfold_harness::event::PasteBlock>,
}

fn call(path: String) -> Named {
    let (tool, subject, args) = match path.strip_suffix('/') {
        Some(folder) => (
            "search",
            format!("--paths {path}"),
            serde_json::json!({"path": folder}).to_string(),
        ),
        None => ("read", path, String::new()),
    };
    Named {
        tool: tool.to_owned(),
        kind: Kind::Read,
        args,
        subject,
    }
}

impl Present {
    /// Take an input of the file list; anything else is given back.
    pub(super) fn files_input(&mut self, input: Input) -> Option<Input> {
        let said = match input {
            Input::File(said) => said,
            Input::Draft { .. } => return Some(input),
            other => {
                self.files.next = None;
                return Some(other);
            }
        };
        match said {
            Said::Word(word) => {
                let opened = word.is_some() && !self.files.list.open();
                let letters = word.as_ref().map(|word| word.letters.clone());
                if let (true, Some(letters), Some(names)) = (
                    self.files.list.now(word) || opened,
                    letters,
                    &self.files.names,
                ) {
                    names.rows(letters, opened);
                }
            }
            Said::Move(key) => self.files.list.key(key),
            Said::Take(word, asked) => {
                if (self.files.list.now(Some(word.clone())))
                    && let Some(names) = &self.files.names
                {
                    names.rows(word.letters, false);
                }
                self.files.taking = Some(asked);
            }
            Said::LookUp(name) => {
                if let Some(names) = &self.files.names {
                    names.look_up(name);
                }
            }
            Said::Rows(found) => {
                self.files.list.found(found);
                if !self.files.list.looking() && self.note.as_deref() == Some(STILL) {
                    self.note = None;
                }
            }
            Said::Walked { files, complete } => self.local.walked(files, complete),
            Said::Looked { name, files } => self.local.looked(name, files),
            Said::Brought {
                paths,
                unlooked,
                places,
                skills,
                blocks,
            } => self.files.brought = Some((paths, unlooked, places, skills, blocks)),
            Said::Acts(places) => self.surface.set_acts(places),
            Said::Skills(list) => self.files.skills = list,
            Said::Marks(places) => self.surface.set_paths(places),
            Said::TooLong(bytes) => self.refused = Some(super::refused::too_large(bytes)),
            Said::NotText => self.refused = Some(super::refused::NOT_TEXT.to_owned()),
            Said::Unseen(count) => self.fields.news.unseen = count,
            Said::Folded((lines, characters)) => {
                self.fields.news.folded = Some(FoldSize { lines, characters });
            }
            Said::Removed(number) => self.fields.news.removed = Some(number),
            Said::Secret { number, line } => self.fields.news.secret = Some((number, line)),
            Said::Over(bytes) => self.refused = Some(super::refused::over(bytes)),
            Said::Off(why) => self.note = Some(why),
            Said::Still => {
                self.files.taking = None;
                self.note = Some(STILL.to_owned());
            }
            Said::Lost => self.note = Some("that file is gone; nothing was taken".to_owned()),
            Said::Doubled => self.note = Some(DOUBLED.to_owned()),
            Said::Late => self.note = Some(LATE.to_owned()),
            Said::Full => {
                self.note = Some(format!("a prompt carries {} files at most", paths::MOST));
            }
        }
        None
    }

    /// Inspect whether a pending `@` pick can be answered now.
    fn pick_answer(&mut self) -> Option<Answer> {
        let ready = self.files.list.ready() || self.files.names.is_none();
        self.files.taking.filter(|_| ready)?;
        let answer = match self.files.list.focused() {
            Some(path) => Answer::Row(path),
            None if self.files.names.is_some() && self.files.list.looking() => Answer::Listing,
            None if self.files.list.lost() => Answer::Lost,
            None => Answer::Nothing,
        };
        if answer != Answer::Listing {
            self.files.taking = None;
        }
        Some(answer)
    }

    /// Resolve a pending `@` pick synchronously if rows are ready, or arm the
    /// 200 ms kept-keys deadline while walking.
    pub(super) fn try_resolve_pick<W: Write>(
        &mut self,
        read_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        match self.pick_answer() {
            None | Some(Answer::Listing) => {
                self.pick_wait_until = Some(read_ms.saturating_add(PICK_WAIT_MS));
                Ok(Step::Continue)
            }
            Some(answer) => self.apply_pick_answer(answer, screen, scene, size),
        }
    }

    /// Re-check a waiting `@` pick after `Said::Rows` arrives from the queue.
    pub(super) fn settle_pick<W: Write>(
        &mut self,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        if self.pick_wait_until.is_none() {
            return Ok(Step::Continue);
        }
        let Some(answer) = self.pick_answer().filter(|a| *a != Answer::Listing) else {
            return Ok(Step::Continue);
        };
        self.pick_wait_until = None;
        let step = self.apply_pick_answer(answer, screen, scene, size)?;
        let drained = self.drain_kept(screen, scene, size)?;
        Ok(if step != Step::Continue {
            step
        } else {
            drained
        })
    }

    /// Expire a waiting `@` pick once its 200 ms deadline passes, then drain
    /// any raw terminal events kept in arrival order.
    pub(super) fn expire_pick<W: Write>(
        &mut self,
        now_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<()> {
        let Some(until) = self.pick_wait_until.filter(|until| now_ms >= *until) else {
            return Ok(());
        };
        let _ = until;
        self.pick_wait_until = None;
        self.reader.unanswered();
        self.files_input(Input::File(Said::Still));
        self.drain_kept(screen, scene, size)?;
        Ok(())
    }

    fn apply_pick_answer<W: Write>(
        &mut self,
        answer: Answer,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<Step> {
        let inputs = match answer {
            Answer::Row(path) => self.reader.answered(Some(path), &self.local),
            Answer::Nothing => self.reader.answered(None, &self.local),
            Answer::Lost => {
                self.reader.unanswered();
                vec![Input::File(Said::Lost)]
            }
            Answer::Listing => return Ok(Step::Continue),
        };
        let mut first = Step::Continue;
        for item in inputs {
            self.record_command(&item);
            let step = self.taken(item, screen, scene, size)?;
            if first == Step::Continue && step != Step::Continue {
                first = step;
            }
        }
        Ok(first)
    }

    /// The prompt `text` was submitted: bind what it brings to this submission.
    pub(super) fn brings(&mut self, text: &str) {
        let brought = self.files.brought.take();
        self.files.next = brought.map(|(paths, unlooked, places, skills, blocks)| {
            let has_attach = !paths.is_empty() || !unlooked.is_empty() || !places.is_empty();
            let attach = has_attach.then(|| Attach {
                text: text.to_owned(),
                named: paths.into_iter().map(call).collect(),
                reads: Vec::new(),
                unlooked,
                places,
            });
            Sent {
                text: text.to_owned(),
                attach,
                skills,
                blocks,
            }
        });
    }

    /// Start the names of the work tree `tree` feeding the single queue.
    pub fn names_of(&mut self, tree: std::path::PathBuf, keys: &crate::edge::Keys) {
        self.files.names = Some(crate::names::start(tree, keys.sender()));
    }

    /// Drop any unconsumed attachment from an earlier keystroke.
    pub(super) fn clear_pending_attach(&mut self) {
        self.files.next = None;
    }

    /// What goes before the prompt `text` that was just submitted.
    pub fn attaching(&mut self, text: &str) -> Bringing {
        let sent = self.files.next.take();
        sent.filter(|one| one.text == text)
            .map_or_else(Bringing::default, |sent| Bringing {
                skills: sent.skills,
                attach: sent.attach.map(|a| Event::Attach(Box::new(a))),
                blocks: sent.blocks,
            })
    }
}

#[cfg(test)]
mod tests;
