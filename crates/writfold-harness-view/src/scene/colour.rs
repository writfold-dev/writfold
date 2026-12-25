//! What of the scene is to be coloured (#1457), and where the colours go.
//! The edge asks for the jobs after it has applied a frame's views, works
//! them off the input thread and gives each back. A block that waits is not
//! yet written into the scrollback, where it could not be coloured later;
//! the edge bounds that wait with [`Scene::stop_waiting`].
use super::{AskRow, Block, BlockKind, Scene};
use crate::{
    colour::{self, Painted, Want, want::closed_fences},
    line::Line,
};
use std::sync::Arc;
use writfold_harness::id::RequestId;

/// The colouring of one block or box.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Colouring {
    painted: Option<Arc<Painted>>,
    /// How many pieces of code have been asked for.
    asked: usize,
    /// The revision that was last looked at.
    seen: Option<u32>,
    /// How much of a text has been looked through for a fence.
    scanned: usize,
    /// Asked for and not yet given.
    pending: bool,
}

impl Colouring {
    /// Whether the block is to stay out of the scrollback for now.
    pub fn pending(&self) -> bool {
        self.pending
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

/// What a block would have coloured, and how many pieces of code that is.
fn wanted(block: &Block) -> Option<(usize, Want)> {
    match block.kind {
        BlockKind::Text => {
            let pieces = closed_fences(&block.body);
            let text = || block.body.clone();
            (pieces > 0).then(|| (pieces, Want::Fences { text: text() }))
        }
        BlockKind::Call if !block.open && !block.failed => {
            let path = block.head.strip_prefix("Edit(")?.strip_suffix(')')?;
            let rows = block.body.lines().map(str::to_owned).collect();
            let path = path.to_owned();
            Some((1, Want::Edit { path, rows }))
        }
        BlockKind::Call
        | BlockKind::Prompt
        | BlockKind::Refusal
        | BlockKind::Notice
        | BlockKind::Chosen
        | BlockKind::Host
        | BlockKind::Report => None,
    }
}

/// Whether a text may have gained a closed fence since it was last looked
/// at: only if a mark of one ends in what is new. An answer grows by a token
/// at a time, and reading all of it for each frame would cost the input
/// thread its square.
fn may_close(block: &mut Block) -> bool {
    if block.kind != BlockKind::Text {
        return true;
    }
    let body = block.body.as_bytes();
    let scanned = std::mem::replace(&mut block.colour.scanned, body.len());
    // A text that got shorter is another text.
    let from = if scanned <= body.len() {
        scanned.saturating_sub(2)
    } else {
        0
    };
    let new = body.get(from..).unwrap_or_default();
    new.windows(3).any(|mark| mark == b"```" || mark == b"~~~")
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
            if !may_close(block) {
                continue;
            }
            let found = wanted(block).filter(|(n, want)| *n > block.colour.asked && readable(want));
            if let Some((pieces, want)) = found {
                (block.colour.asked, block.colour.pending) = (pieces, true);
                jobs.push(Job {
                    place: Place::Block(at),
                    want,
                });
            }
        }
        for ask in &mut self.asks {
            if ask.colour.asked > 0 {
                continue;
            }
            ask.colour.asked = 1;
            if let Some(want) = self::asked(ask).filter(readable) {
                let place = Place::Ask(ask.request);
                jobs.push(Job { place, want });
            }
        }
        jobs
    }

    /// The colours of `job`, unless what it was made of is gone.
    pub fn coloured(&mut self, job: &Job, painted: Painted) {
        let painted = Some(Arc::new(painted));
        match job.place {
            Place::Block(at) => {
                let Some(block) = self.blocks.get_mut(at) else {
                    return;
                };
                // Text may have grown since; a rewound place holds other work.
                let same = match (&job.want, wanted(block)) {
                    (Want::Fences { text }, Some(_)) => block.body.starts_with(text.as_str()),
                    (want, Some((_, now))) => *want == now,
                    (_, None) => false,
                };
                if same {
                    block.colour.painted = painted;
                    block.colour.pending = false;
                    block.rev = block.rev.wrapping_add(1);
                    block.colour.seen = Some(block.rev);
                }
            }
            Place::Ask(request) => {
                if let Some(ask) = self.asks.iter_mut().find(|ask| ask.request == request) {
                    ask.colour.painted = painted;
                }
            }
        }
    }

    /// Nothing waits for colours any more: rows are written as they are.
    pub fn stop_waiting(&mut self) {
        for block in &mut self.blocks {
            block.colour.pending = false;
        }
    }
}
