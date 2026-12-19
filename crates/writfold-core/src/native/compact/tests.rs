//! Every small conversation checked against the laws in the module
//! documentation. The theorems in `proofs/Calculus/Compact.lean` hold for
//! every conversation; these keep the Rust tests honest on their own.
use super::*;
use alloc::{vec, vec::Vec};

const ALL: [Item; 4] = [Item::Prompt, Item::Said, Item::Call, Item::Output];

/// Every conversation of up to five items.
fn conversations() -> Vec<Vec<Item>> {
    let mut all = vec![Vec::new()];
    let mut layer = vec![Vec::new()];
    for _ in 0..5 {
        let mut next = Vec::new();
        for base in &layer {
            for item in ALL {
                let mut longer = base.clone();
                longer.push(item);
                next.push(longer);
            }
        }
        all.extend(next.clone());
        layer = next;
    }
    all
}

/// Every result directly follows a call, and none comes first.
fn paired(items: &[Item]) -> bool {
    items
        .iter()
        .enumerate()
        .all(|(at, item)| *item != Item::Output || (at > 0 && items[at - 1] == Item::Call))
}

#[test]
fn the_cut_is_within_the_conversation_and_keeps_the_newest() {
    for items in conversations() {
        for keep in 0..7 {
            let cut = cut_at(&items, keep);
            assert!(cut <= items.len());
            assert!(
                items.len() - cut >= keep.min(items.len()),
                "{items:?} {keep}"
            );
        }
    }
}

#[test]
fn a_kept_part_never_starts_with_a_result() {
    for items in conversations().into_iter().filter(|c| paired(c)) {
        for keep in 0..7 {
            let cut = cut_at(&items, keep);
            assert!(items.get(cut) != Some(&Item::Output), "{items:?} {keep}");
        }
    }
}

#[test]
fn an_open_call_or_a_tiny_budget_is_never_cut_for() {
    let items = [Item::Prompt, Item::Call, Item::Output, Item::Said];
    assert_eq!(plan(&items, 2, 0, 9, true), Plan::Open);
    assert_eq!(plan(&items, 2, 10, 9, false), Plan::Tiny);
    assert_eq!(plan(&items, 2, 9, 9, false), Plan::Cut(1));
    assert_eq!(plan(&items, 1, 0, 0, false), Plan::Cut(3));
}

#[test]
fn a_compaction_is_due_at_the_limit_and_never_with_none() {
    for limit in [0u64, 1, 5, u64::MAX] {
        for context in [0u64, 1, 4, 5, 6, u64::MAX] {
            assert_eq!(due(context, limit), limit > 0 && context >= limit);
        }
    }
    assert!(!due(u64::MAX, 0));
}
