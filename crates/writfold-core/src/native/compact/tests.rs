//! Exhaustive small-conversation checks against the laws of
//! `proofs/Calculus/Compact.lean` (#457, #1597).
use super::*;
use alloc::{vec, vec::Vec};

const ALL: [Item; 4] = [Item::Prompt, Item::Said, Item::Call, Item::Output];

/// Every conversation of up to six items.
fn conversations() -> Vec<Vec<Item>> {
    let mut all = vec![Vec::new()];
    let mut layer = vec![Vec::new()];
    for _ in 0..6 {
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

fn depth(items: &[Item]) -> usize {
    let mut d = 0usize;
    for item in items {
        match item {
            Item::Call => d += 1,
            Item::Output => d = d.saturating_sub(1),
            Item::Prompt | Item::Said => {}
        }
    }
    d
}

fn grouped(items: &[Item]) -> bool {
    let mut d = 0usize;
    for item in items {
        match item {
            Item::Call => d += 1,
            Item::Output => {
                if d == 0 {
                    return false;
                }
                d -= 1;
            }
            Item::Prompt | Item::Said => {}
        }
    }
    true
}

#[test]
fn cut_is_bounded_keeps_newest_and_lands_at_latest_whole_place() {
    for items in conversations() {
        for keep in 0..8 {
            let cut = cut_at(&items, keep);
            let want = items.len().saturating_sub(keep);
            assert!(cut <= items.len());
            assert!(
                items.len() - cut >= keep.min(items.len()),
                "{items:?} {keep}"
            );
            assert_eq!(depth(&items[..cut]), 0, "not whole: {items:?} {keep}");
            for n in (cut + 1)..=want {
                assert_ne!(depth(&items[..n]), 0, "not latest: {items:?} {keep} {n}");
            }
            if grouped(&items) {
                assert!(grouped(&items[cut..]), "parted: {items:?} {keep}");
                assert!(items.get(cut) != Some(&Item::Output), "{items:?} {keep}");
            }
        }
    }
}

#[test]
fn plan_refuses_parted_open_and_tiny_and_cuts_grouped_whole() {
    let three = [
        Item::Prompt,
        Item::Said,
        Item::Call,
        Item::Call,
        Item::Call,
        Item::Output,
        Item::Output,
        Item::Output,
        Item::Said,
    ];
    // Wanted between two outputs: cut moves back before all three calls.
    assert_eq!(cut_at(&three, 3), 2);
    assert_eq!(plan(&three, 3, 0, 0), Plan::Cut(2));
    assert_eq!(plan(&three, 3, 5, 4), Plan::Tiny);
    assert_eq!(plan(&[Item::Prompt, Item::Call], 1, 0, 0), Plan::Open);
    assert_eq!(
        plan(
            &[Item::Prompt, Item::Call, Item::Call, Item::Output],
            1,
            0,
            0
        ),
        Plan::Open
    );
    assert_eq!(
        plan(&[Item::Prompt, Item::Output, Item::Said], 1, 0, 0),
        Plan::Parted
    );
    assert_eq!(
        plan(&[Item::Call, Item::Output, Item::Output], 1, 0, 0),
        Plan::Parted
    );
}

#[test]
fn due_and_before_obey_limits_gaps_and_last_request() {
    for limit in [0u64, 1, 5, u64::MAX] {
        for context in [0u64, 1, 4, 5, 6, u64::MAX] {
            assert_eq!(due(context, limit), limit > 0 && context >= limit);
        }
    }
    assert!(!due(u64::MAX, 0));
    assert_eq!(
        before(250, 0, 250, 270, 8, 8, 20),
        Before::Cut { summary: true }
    );
    assert_eq!(before(249, 0, 250, 270, 8, 8, 20), Before::Go);
    assert_eq!(
        before(240, 12, 250, 270, 8, 8, 20),
        Before::Cut { summary: true }
    );
    assert_eq!(before(300, 0, 250, 400, 7, 8, 20), Before::Go);
    assert_eq!(
        before(260, 0, 250, 270, 8, 8, 1),
        Before::Cut { summary: false }
    );
    assert_eq!(before(260, 0, 250, 270, 8, 8, 0), Before::Go);
    assert_eq!(before(300, 0, 0, 0, 8, 8, 20), Before::Go);
    assert_eq!(
        before(270, 0, 250, 270, 0, 8, 20),
        Before::Cut { summary: false }
    );
    assert_eq!(
        before(u64::MAX, 10, 250, 270, 8, 8, 2),
        Before::Cut { summary: true }
    );
}
