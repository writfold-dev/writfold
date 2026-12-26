//! Every small conversation checked against the laws in the module
//! documentation. The theorems in `proofs/Calculus/Compact.lean` hold for
//! every conversation; these keep the Rust tests honest on their own.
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

/// How many calls of `items` lack a result, or `None` when a result came
/// with none lacking one.
fn lacking(items: &[Item]) -> Option<usize> {
    items.iter().try_fold(0, |open: usize, item| match item {
        Item::Call => Some(open + 1),
        Item::Output => open.checked_sub(1),
        Item::Prompt | Item::Said => Some(open),
    })
}

#[test]
fn the_cut_is_the_latest_whole_place_that_keeps_the_newest() {
    for items in conversations()
        .iter()
        .filter(|items| lacking(items).is_some())
    {
        for keep in 0..8 {
            let want = items.len() - keep.min(items.len());
            let at = (0..=want)
                .rev()
                .find(|at| lacking(&items[..*at]) == Some(0));
            assert_eq!(Some(cut_at(items, keep)), at, "{items:?} {keep}");
            assert_eq!(
                lacking(&items[cut_at(items, keep)..]),
                lacking(items),
                "{items:?} {keep}"
            );
        }
    }
}

#[test]
fn a_cut_is_within_every_conversation_and_keeps_the_newest() {
    for items in conversations() {
        for keep in 0..8 {
            let cut = cut_at(&items, keep);
            assert!(
                cut <= items.len() - keep.min(items.len()),
                "{items:?} {keep}"
            );
        }
    }
}

#[test]
fn a_parted_or_open_conversation_or_a_tiny_budget_is_never_cut_for() {
    for items in conversations() {
        let plan = plan(&items, 1, 1, 9);
        match lacking(&items) {
            None => assert_eq!(plan, Plan::Parted, "{items:?}"),
            Some(0) => assert_eq!(plan, Plan::Cut(cut_at(&items, 1)), "{items:?}"),
            Some(_) => assert_eq!(plan, Plan::Open, "{items:?}"),
        }
    }
    // A result without its call, and rows that do not fit.
    assert_eq!(plan(&[Item::Prompt, Item::Output], 1, 0, 9), Plan::Parted);
    let items = [Item::Prompt, Item::Call, Item::Output, Item::Said];
    assert_eq!(plan(&items, 2, 10, 9), Plan::Tiny);
    assert_eq!(plan(&items, 2, 9, 9), Plan::Cut(1));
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

#[test]
fn before_a_request_a_cut_is_tried_as_the_marks_and_the_gap_say() {
    let numbers = [0u64, 1, 5, 9, u64::MAX];
    let counts = [0usize, 1, 2, 3];
    for reported in numbers {
        for added in numbers {
            for limit in numbers {
                for hard in numbers {
                    for since in counts {
                        for gap in counts {
                            for left in counts {
                                let size = u128::from(reported) + u128::from(added);
                                let at = |mark: u64| mark > 0 && size >= u128::from(mark);
                                let want = if left == 0 {
                                    Before::Go
                                } else if at(hard) {
                                    Before::Cut {
                                        summary: gap <= since && left >= 2,
                                    }
                                } else if at(limit) && gap <= since {
                                    Before::Cut { summary: left >= 2 }
                                } else {
                                    Before::Go
                                };
                                let got = before(reported, added, limit, hard, since, gap, left);
                                assert_eq!(got, want, "{size} {limit} {hard} {since} {gap} {left}");
                            }
                        }
                    }
                }
            }
        }
    }
}
