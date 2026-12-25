//! What of the scene is to be coloured (#1457), and where the colours go.
//! The edge asks for the jobs after it has applied a frame's views, works
//! them off the input thread and gives each back. A block that waits is not
//! yet written into the scrollback, where it could not be coloured later;
//! the edge bounds that wait with [`Scene::stop_waiting`].
use super::{AskRow, Block, BlockKind, Scene};
use crate::{
    colour::{self, Cursor, Painted, Want, want::Followed, work},
    line::Line,
};
use std::sync::Arc;
use writfold_harness::id::RequestId;

/// The colouring of one block or box.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Colouring {
    painted: Option<Arc<Painted>>,
    /// For each time colours were given, the byte of the block's text they
    /// begin at: rows from there on are to be marked again.
    given: Vec<usize>,
    /// The revision that was last looked at.
    seen: Option<u32>,
    /// How far a text has been followed for its fences.
    followed: Followed,
    /// Asked for and not yet given.
    pending: usize,
}

impl Colouring {
    /// Whether the block is to stay out of the scrollback for now.
    pub fn pending(&self) -> bool {
        self.pending > 0
    }

    /// How often colours have been given.
    pub(crate) fn version(&self) -> usize {
        self.given.len()
    }

    /// The byte of the text from which the colours differ from those of
    /// version `seen`, if they do.
    pub(crate) fn changed_from(&self, seen: usize) -> Option<usize> {
        self.given.get(seen..)?.iter().copied().min()
    }

    /// Mark `rows` from the row `after` has no place for: the ones before are
    /// marked already, so a text that grows costs its new rows.
    pub(crate) fn apply_new(&self, rows: &mut [Line], after: &mut Vec<Cursor>) {
        let Some(painted) = &self.painted else {
            after.clear();
            return;
        };
        let from = after.last().copied().unwrap_or_default();
        let new = rows.get_mut(after.len()..).unwrap_or_default();
        colour::apply_from(new, painted, from, after);
    }

    /// Mark `rows` in place.
    pub fn apply(&self, rows: &mut [Line]) {
        if let Some(painted) = &self.painted {
            colour::apply(rows, painted);
        }
    }
}

/// What a job's colours are for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Place {
    Block(usize),
    Ask(RequestId),
}

/// One thing to colour.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Job {
    pub place: Place,
    pub want: Want,
}

/// What a call that has ended would have coloured.
fn edited(block: &Block) -> Option<Want> {
    if block.kind != BlockKind::Call || block.open || block.failed {
        return None;
    }
    let path = block.head.strip_prefix("Edit(")?.strip_suffix(')')?;
    let rows = block.body.lines().map(str::to_owned).collect();
    let path = path.to_owned();
    Some(Want::Edit { path, rows })
}

/// What a block has that is new and is to be coloured. An answer grows by a
/// token at a time: only its new lines are read, and only a fence that has
/// just closed is sent, so that a token costs the same however long the
/// answer is.
fn wanted(block: &mut Block) -> Option<Want> {
    if block.kind == BlockKind::Text {
        let (from, to) = block.colour.followed.closed(&block.body, !block.open)?;
        let text = block.body.get(from..to)?.to_owned();
        work::count(text.len());
        return Some(Want::Fences { at: from, text });
    }
    // An edit is coloured once.
    if block.colour.pending > 0 || block.colour.version() > 0 {
        return None;
    }
    edited(block)
}

/// What a box would have coloured.
fn asked(ask: &AskRow) -> Option<Want> {
    let change = &ask.detail.change;
    (!change.is_empty() && ask.detail.commit.is_none()).then(|| Want::Change {
        path: ask.subject.clone(),
        rows: change.clone(),
    })
}

/// Whether the want names a language that is coloured.
fn readable(want: &Want) -> bool {
    want.path()
        .is_none_or(|path| writfold_syntax::Language::of_path(path).is_some())
}

impl Scene {
    /// What has appeared since the last call and is to be coloured.
    pub fn colour_jobs(&mut self) -> Vec<Job> {
        let mut jobs = Vec::new();
        for (at, block) in self.blocks.iter_mut().enumerate() {
            if block.colour.seen == Some(block.rev) {
                continue;
            }
            block.colour.seen = Some(block.rev);
            if let Some(want) = wanted(block).filter(readable) {
                block.colour.pending = block.colour.pending.saturating_add(1);
                jobs.push(Job {
                    place: Place::Block(at),
                    want,
                });
            }
        }
        for ask in &mut self.asks {
            // A box is looked at once.
            if ask.colour.seen.is_some() {
                continue;
            }
            ask.colour.seen = Some(0);
            if let Some(want) = self::asked(ask).filter(readable) {
                let place = Place::Ask(ask.request);
                jobs.push(Job { place, want });
            }
        }
        jobs
    }

    /// The colours of `job`, unless what it was made of is gone.
    pub fn coloured(&mut self, job: &Job, painted: Painted) {
        match job.place {
            Place::Block(at) => {
                let Some(block) = self.blocks.get_mut(at) else {
                    return;
                };
                // Text may have grown since; a rewound place holds other work.
                let from = match &job.want {
                    Want::Fences { at, text } => {
                        work::count(text.len());
                        let end = at.saturating_add(text.len());
                        (block.body.get(*at..end) == Some(text.as_str())).then_some(*at)
                    }
                    want @ (Want::Edit { .. } | Want::Change { .. }) => {
                        (edited(block).as_ref() == Some(want)).then_some(0)
                    }
                };
                // The job is back, whether it still fits or not.
                block.colour.pending = block.colour.pending.saturating_sub(1);
                let Some(from) = from else {
                    return;
                };
                match &mut block.colour.painted {
                    Some(kept) => Arc::make_mut(kept).append(painted),
                    none => *none = Some(Arc::new(painted)),
                }
                block.colour.given.push(from);
                block.rev = block.rev.wrapping_add(1);
                // Lines that arrived meanwhile are read at the next call.
                block.colour.seen = None;
            }
            Place::Ask(request) => {
                if let Some(ask) = self.asks.iter_mut().find(|ask| ask.request == request) {
                    ask.colour.painted = Some(Arc::new(painted));
                }
            }
        }
    }

    /// Nothing waits for colours any more: rows are written as they are.
    pub fn stop_waiting(&mut self) {
        for block in &mut self.blocks {
            block.colour.pending = 0;
        }
    }
}
