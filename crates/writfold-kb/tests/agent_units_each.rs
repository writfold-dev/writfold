//! One unit per member (#375, RFC 2026-12-04-units-per-member):
//! `units = "each"` makes one unit per member of the scope gate's
//! manifest, named by its id, from the proved `writfold_core::listing::each`.
//! A member nobody covered is owed; a unit row is about its definition,
//! the seed and its own member; an empty manifest is covered only where
//! allowed; two ids that make one row file name are refused.
mod agent_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;
mod units_support;

use helpers::put;
use support::{TestResult, World};
use units_support::{UNITS, cover, members, report, scope, status, world};

/// The pair-review checklist of `units_support`, one unit per member.
fn each(w: &World, extra: &str) -> TestResult {
    let def = UNITS.replace("units = \"pairs\"", "units = \"each\"") + extra;
    put(w, ".writfold/gates/pair-review.toml", &def)
}

#[test]
fn every_listed_member_is_owed_its_own_unit() -> TestResult {
    let w = world()?;
    members(&w, &["a", "b", "c"])?;
    each(&w, "")?;
    scope(&w)?;
    let text = status(&w);
    assert!(text.contains("checklist 0/3 units covered"), "{text}");
    for (n, unit) in ["a", "b"].iter().enumerate() {
        let c = report(&w, unit, "Reviewed.\n", 10 + n as i64)?;
        let (out, exit) = cover(&w, unit, &c);
        assert_eq!(exit, 0, "{unit}: {out}");
    }
    let text = status(&w);
    assert!(text.contains("checklist 2/3 units covered"), "{text}");
    assert!(text.contains("c [open]"), "{text}");
    assert!(text.contains("gate pair-review [open]"), "{text}");
    put(&w, ".writfold/gates/members.txt", "a\nb sha256:b2\nc\nd\n")?;
    scope(&w)?;
    let text = status(&w);
    assert!(text.contains("checklist 1/4 units covered"), "{text}");
    assert!(text.contains("b changed since this row"), "{text}");
    assert!(text.contains("a [supported]"), "{text}");
    Ok(())
}

#[test]
fn no_member_is_covered_only_where_empty_is_allowed() -> TestResult {
    let w = world()?;
    put(&w, ".writfold/gates/members.txt", "")?;
    each(&w, "")?;
    scope(&w)?;
    let text = status(&w);
    assert!(
        text.contains("the scope has no members, and empty is not allowed"),
        "{text}"
    );
    each(&w, "empty = \"allowed\"\n")?;
    let text = status(&w);
    assert!(text.contains("checklist 0/0 units covered"), "{text}");
    assert!(!text.contains("gate pair-review [open]"), "{text}");
    members(&w, &["a"])?;
    scope(&w)?;
    assert!(status(&w).contains("checklist 0/1 units covered"));
    Ok(())
}

#[test]
fn ids_that_make_one_row_file_are_one_unit_name() -> TestResult {
    let w = world()?;
    members(&w, &["a/b", "a_b"])?;
    each(&w, "")?;
    scope(&w)?;
    let text = status(&w);
    assert!(text.contains("make one unit name (a/b)"), "{text}");
    Ok(())
}
