//! The engine's bounded intake: where producers wait and streams merge.
//!
//! Two classes of event arrive. A **lossless** event (a verdict, a call,
//! an outcome, a prompt) is never dropped, merged or reordered; when the
//! queue is full its producer must wait. A **stream** event (model text, a
//! tool's output) may be merged into a waiting event of the same stream, so
//! a flood costs one entry per stream, not one per chunk. Merging never
//! crosses a lossless event, so each stream keeps its order and its place
//! relative to every lossless event; two streams may interleave
//! differently, which no reader depends on. The edge wraps this in a lock;
//! nothing here blocks or wakes.
use std::collections::VecDeque;

/// How an item may be treated while it waits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    Lossless,
    /// Mergeable with a waiting item of the same stream key.
    Stream(u64),
}

/// An item that can absorb a later item of its own stream.
pub trait Merge {
    fn merge(&mut self, later: Self);
}

/// What happened to a pushed item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pushed {
    Queued,
    Merged,
}

/// A bounded queue with stream merging.
#[derive(Debug)]
pub struct Intake<T> {
    items: VecDeque<(Class, T)>,
    limit: usize,
}

impl<T: Merge> Intake<T> {
    pub fn new(limit: usize) -> Self {
        Intake {
            items: VecDeque::new(),
            limit,
        }
    }

    /// Queue an item, or hand it back when the queue is full. A stream
    /// item merges into the newest waiting item of its stream when no
    /// lossless item was queued after that one.
    pub fn push(&mut self, class: Class, item: T) -> Result<Pushed, T> {
        if let Class::Stream(key) = class {
            for (waiting_class, waiting) in self.items.iter_mut().rev() {
                match waiting_class {
                    Class::Stream(other) if *other == key => {
                        waiting.merge(item);
                        return Ok(Pushed::Merged);
                    }
                    Class::Stream(_) => {}
                    Class::Lossless => break,
                }
            }
        }
        if self.items.len() >= self.limit {
            return Err(item);
        }
        self.items.push_back((class, item));
        Ok(Pushed::Queued)
    }

    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front().map(|(_, item)| item)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(any(test, kani))]
mod bounded;

#[cfg(test)]
mod tests {
    use super::*;

    impl Merge for String {
        fn merge(&mut self, later: Self) {
            self.push_str(&later);
        }
    }

    fn drain(intake: &mut Intake<String>) -> Vec<String> {
        std::iter::from_fn(|| intake.pop()).collect()
    }

    #[test]
    fn a_flood_of_one_stream_costs_one_entry() {
        let mut intake = Intake::new(4);
        for chunk in ["a", "b", "c", "d", "e", "f"] {
            assert!(intake.push(Class::Stream(7), chunk.to_owned()).is_ok());
        }
        assert_eq!(intake.len(), 1);
        assert_eq!(drain(&mut intake), ["abcdef"]);
    }

    #[test]
    fn merging_never_crosses_a_lossless_item_and_keeps_each_stream_in_order() {
        let mut intake = Intake::new(8);
        let pushes = [
            (Class::Stream(1), "a"),
            (Class::Lossless, "CALL"),
            (Class::Stream(1), "b"),
            (Class::Stream(2), "x"),
            (Class::Stream(1), "c"),
        ];
        for (class, text) in pushes {
            assert!(intake.push(class, text.to_owned()).is_ok());
        }
        assert_eq!(drain(&mut intake), ["a", "CALL", "bc", "x"]);
    }

    #[test]
    fn a_full_queue_hands_a_lossless_item_back_and_keeps_what_waits() {
        let mut intake = Intake::new(2);
        assert_eq!(
            intake.push(Class::Lossless, "1".to_owned()),
            Ok(Pushed::Queued)
        );
        assert_eq!(
            intake.push(Class::Lossless, "2".to_owned()),
            Ok(Pushed::Queued)
        );
        assert_eq!(
            intake.push(Class::Lossless, "3".to_owned()),
            Err("3".to_owned())
        );
        assert_eq!(drain(&mut intake), ["1", "2"]);
        assert!(intake.is_empty());
    }
}
