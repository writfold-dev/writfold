//! One agent's turn: the proved kernel `writfold_core::native::turn` (#464).
//! Its laws are theorems in `proofs/Calculus/Turn.lean`; the engine may
//! only do what [`step`] answers.
pub use writfold_core::native::turn::{Ended, Input, Output, Phase, Turn, carried, step};

/// A turn with nothing in progress.
pub const IDLE: Turn = Turn {
    phase: Phase::Idle,
    blocked: 0,
};
