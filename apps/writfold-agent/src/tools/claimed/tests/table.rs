//! The rows, and that every tool of the registry has one or only reads.
use super::world::*;
use super::{acts::*, outside::*, records::*};

/// What sets one row up and checks it.
pub(super) type Scene = fn() -> TestResult;

/// One row for each tool that acts, and a second where it acts two ways.
pub(super) const ROWS: [(&str, Scene); 21] = [
    ("skill", a_childs_skill),
    ("worktree", a_worktree_added),
    ("run", a_command_run),
    ("web", a_page_fetched_through_a_redirect),
    ("web", a_page_filed_in_a_store),
    ("web", a_childs_page_not_filed),
    ("web", a_page_whose_record_was_not_allowed),
    ("kb", a_gate_run),
    ("read", a_file_read),
    ("edit", created_in_the_tree),
    ("edit", written_beyond_the_trees),
    ("commit", committed),
    ("push", pushed),
    ("forward", forwarded),
    ("merge", merged),
    ("run", a_long_result_kept),
    ("report", a_report_drafted),
    ("adopt", a_child_adopted),
    ("kb", a_plan_recorded),
    ("deliver", a_candidate_checked),
    ("publish", a_candidate_published),
];

/// The tools of the registry with no row: they change nothing and reach
/// nothing. `search` and `compose` are in the authority table, which fails on
/// a claim that was not held.
pub(super) const ONLY_READ: [&str; 3] = ["compose", "search", "task"];

#[test]
pub(super) fn what_each_tool_does_is_what_it_claimed() -> TestResult {
    let registry = include_str!("../../../tools.rs");
    let tools: Vec<&str> = (registry.lines())
        .filter_map(|line| {
            let (name, rest) = line.trim().strip_prefix('"')?.split_once('"')?;
            rest.starts_with(" => Some(&self.").then_some(name)
        })
        .collect();
    assert!(tools.len() >= 12, "the registry was not read: {tools:?}");
    for tool in tools {
        let has = ROWS.iter().any(|(name, _)| *name == tool);
        assert!(
            has || ONLY_READ.contains(&tool),
            "the tool `{tool}` has no row"
        );
    }
    for (tool, row) in ROWS {
        row().map_err(|why| format!("{tool}: {why}"))?;
    }
    Ok(())
}
