//! Exhaustive check over all 8 boolean inputs to `lend` and `give_back`.
use super::*;

#[test]
fn the_plan_is_lent_never_copied_and_returns_once() {
    for parent_spawn in [false, true] {
        for parent_plan in [false, true] {
            for asks_plan in [false, true] {
                let Some((kept, kid)) = lend(parent_spawn, parent_plan, asks_plan) else {
                    assert!(!parent_spawn);
                    continue;
                };
                assert!(parent_spawn);
                assert!(!(kept && kid), "two holders");
                assert!(!kid || (asks_plan && parent_plan));
                assert!(!kept || parent_plan);
                assert_eq!(give_back(kept, kid), parent_plan);
            }
        }
    }
}
