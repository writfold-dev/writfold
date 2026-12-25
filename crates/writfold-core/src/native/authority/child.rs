//! A child's missing rights: what it is refused, and what it may be lent.
use super::free::implied_act;
use super::{Act, By, Far, Said, Word, across, number};
use crate::native::approval::Mode;
use alloc::vec::Vec;

/// Whether `act` is one of `acts`.
fn among(acts: &[Act], act: Act) -> bool {
    let mut found = false;
    let mut index = 0;
    while index < acts.len() {
        if number(acts[index]) == number(act) {
            found = true;
        }
        index += 1;
    }
    found
}

/// Whether a list of `count` can be said twice over.
fn fits_twice(count: usize) -> bool {
    count <= usize::MAX / 2
}

/// A child's missing rights. Outside open a right in `askable` is a question
/// for the one call, which only an answer passes, and where a free run
/// implies that act the run is refused: a question keeps nothing in the
/// sandbox. Every other missing right is a `no`, which `bars` also reads.
/// `mode` is the one `mode()` was given. A list too long to be said twice over
/// lends nothing, so this never fails.
pub fn attenuate(lacks: &[Act], askable: &[Act], mode: Mode) -> Vec<Said> {
    let lends = match mode {
        Mode::Open => false,
        Mode::Confirm | Mode::Auto | Mode::Flow => fits_twice(lacks.len()),
    };
    let mut said = Vec::new();
    let mut index = 0;
    while index < lacks.len() {
        let act = lacks[index];
        if lends && among(askable, act) {
            said.push(Said {
                word: Word::Ask,
                by: By::Parent,
                scope: across(Some(act), Far::Within, Far::Reserved),
            });
            if implied_act(act) {
                said.push(Said {
                    word: Word::No,
                    by: By::Parent,
                    scope: across(Some(Act::Run), Far::Guarded, Far::Guarded),
                });
            }
        } else {
            said.push(Said {
                word: Word::No,
                by: By::Parent,
                scope: across(Some(act), Far::Within, Far::Reserved),
            });
        }
        index += 1;
    }
    said
}
