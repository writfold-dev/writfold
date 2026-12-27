//! Children with a tree of their own (#526): two children edit in parallel,
//! each in a Git worktree under the repository's private directory, the
//! operator's checkout is untouched until the parent adopts each commit, and
//! an adoption is refused after the parent changed one of the paths.
use super::*;

fn clean_world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    Ok((dir, kb, run))
}

const TREES_SCRIPT: &str = r#"{"prompt": "Two children, each in a tree of its own, then adopt both.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "alpha", "args": "{\"task\": \"set the default to 6\", \"tree\": \"own\"}"}},
   {"call": {"tool": "spawn", "kind": "spawn", "subject": "beta", "args": "{\"task\": \"tighten the guideline\", \"tree\": \"own\"}"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}},
   {"call": {"tool": "adopt", "kind": "write", "subject": "main/alpha"}},
   {"call": {"tool": "adopt", "kind": "write", "subject": "main/beta"}}],
  [{"call": {"tool": "adopt", "kind": "write", "subject": "main/alpha"}}],
  [{"text": "Adopted both."}, "done"]
 ],
 "children": {
  "1": [
   [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
   [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 6\"}"}}],
   [{"text": "Set it to 6."}, "done"]],
  "2": [
   [{"call": {"tool": "read", "kind": "read", "subject": "docs/rust.md"}}],
   [{"call": {"tool": "edit", "kind": "write", "subject": "docs/rust.md", "args": "{\"before\": \"Keep defaults small.\", \"after\": \"Keep defaults tiny.\"}"}}],
   [{"text": "Tightened it."}, "done"]]
 }}"#;

#[test]
fn two_children_edit_in_their_own_trees_and_the_parent_adopts_each_commit() -> TestResult {
    let (_dir, kb, run) = clean_world("trees")?;
    put(&script_of(&kb), TREES_SCRIPT)?;
    let (said, _) = agent(&kb, &run, "s-trees")?;
    in_order(
        &said,
        &[
            "Spawn(alpha)",
            "Spawn(beta)",
            "Adopt(main/alpha)",
            "Adopt(main/beta)",
        ],
    );
    let journal = std::fs::read_to_string(journal_of(&kb, "s-trees"))?;
    for wanted in [
        "# tree=own base=",
        "changed=1: src/config.rs",
        "changed=1: docs/rust.md",
        "adopted main/alpha: 1 path(s) changed in your tree: src/config.rs",
        "adopted main/beta: 1 path(s) changed in your tree: docs/rust.md",
        "it was adopted already",
    ] {
        assert!(journal.contains(wanted), "{wanted} is not in the journal");
    }
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(config.contains("DEFAULT_MS: u64 = 6"), "{config}");
    let guide = std::fs::read_to_string(kb.join("docs/rust.md"))?;
    assert!(guide.contains("Keep defaults tiny."), "{guide}");
    // Nothing of a child's tree is left in the operator's checkout or behind.
    let left: Vec<_> = std::fs::read_dir(kb.join(".git/writfold/child-trees"))
        .map(|dir| dir.flatten().collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    Ok(())
}

/// The parent edits `config.rs` without committing, then a child in its own
/// tree starts from that state: it reads the edit and changes another line.
const UNCOMMITTED_SCRIPT: &str = r#"{"prompt": "Change a file, leave it uncommitted, then have a child build on it.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 9\"}"}}],
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "alpha", "args": "{\"task\": \"raise the maximum\", \"tree\": \"own\"}"}}],
  [{"call": {"tool": "adopt", "kind": "write", "subject": "main/alpha"}}],
  ["done"]
 ],
 "children": {
  "1": [
   [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
   [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"MAX_MS: u64 = 50\", \"after\": \"MAX_MS: u64 = 60\"}"}}],
   ["done"]]
 }}"#;

#[test]
fn a_child_sees_the_parents_uncommitted_edit_and_adoption_applies_onto_it() -> TestResult {
    let (_dir, kb, run) = clean_world("trees-uncommitted")?;
    put(&script_of(&kb), UNCOMMITTED_SCRIPT)?;
    agent(&kb, &run, "s-trees-uncommitted")?;
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(
        config.contains("DEFAULT_MS: u64 = 9"),
        "the parent's edit is kept: {config}"
    );
    assert!(
        config.contains("MAX_MS: u64 = 60"),
        "the child's edit came back: {config}"
    );
    let journal = std::fs::read_to_string(journal_of(&kb, "s-trees-uncommitted"))?;
    assert!(journal.contains("adopted main/alpha"), "not adopted");
    assert!(journal.contains("changed=1: src/config.rs"), "{journal}");
    Ok(())
}

/// The parent changes the file after the child began.
const MOVED_SCRIPT: &str = r#"{"prompt": "Spawn a child on a file, change the file, then adopt.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "alpha", "args": "{\"task\": \"set the default to 6\", \"tree\": \"own\"}"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 9\"}"}}],
  [{"call": {"tool": "adopt", "kind": "write", "subject": "main/alpha"}}],
  ["done"]
 ],
 "children": {
  "1": [
   [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
   [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 6\"}"}}],
   ["done"]]
 }}"#;

#[test]
fn a_path_the_parent_changed_since_the_childs_base_is_refused_and_nothing_is_merged() -> TestResult
{
    let (_dir, kb, run) = clean_world("trees-moved")?;
    put(&script_of(&kb), MOVED_SCRIPT)?;
    agent(&kb, &run, "s-trees-moved")?;
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(config.contains("DEFAULT_MS: u64 = 9"), "{config}");
    let journal = std::fs::read_to_string(journal_of(&kb, "s-trees-moved"))?;
    assert!(
        journal.contains("the harness never merges"),
        "no refusal in the journal"
    );
    assert!(!journal.contains("adopted main/alpha"), "it was adopted");
    Ok(())
}

const CWD_SCRIPT: &str = r#"{"prompt": "One child in its own tree reads, asks the KB and loads a skill.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "alpha", "args": "{\"task\": \"look\", \"tree\": \"own\"}"}}],
  ["done"]
 ],
 "children": {
  "1": [
   [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
   [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
   [{"call": {"tool": "skill", "kind": "skill", "subject": "notes"}}],
   ["done"]]
 }}"#;

#[test]
fn a_child_in_its_own_tree_is_judged_recorded_and_served_from_that_tree() -> TestResult {
    let (_dir, kb, run) = clean_world("trees-cwd")?;
    put(&kb.join(".writfold/skills/notes.toml"), NOTES)?;
    put(&script_of(&kb), CWD_SCRIPT)?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "skills"])?;
    let (said, _) = agent(&kb, &run, "s-trees-cwd")?;
    let journal = std::fs::read_to_string(journal_of(&kb, "s-trees-cwd"))?;
    assert!(
        journal.contains("# skill=notes"),
        "the child's skill did not load: {said}"
    );
    assert!(
        journal.contains("find config") || journal.contains("coverage="),
        "{said}"
    );
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-trees-cwd.jsonl"))?;
    let reads: Vec<String> = ledger
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|line| line["kind"] == "file.read")
        .filter_map(|line| line["subject"].as_str().map(str::to_owned))
        .collect();
    let at = |read: &String| read.contains("/writfold/child-trees/");
    assert_eq!(reads.len(), 2, "{reads:?}");
    assert!(
        !at(&reads[0]),
        "the parent's read is of the session's tree: {reads:?}"
    );
    assert!(
        at(&reads[1]),
        "the child's read is of its own tree: {reads:?}"
    );
    Ok(())
}
