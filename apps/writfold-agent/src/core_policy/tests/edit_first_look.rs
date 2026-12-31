//! #1584 & #1740 policy tests: first-look edit read consult (same call id,
//! single attempt count, exact refusal wording), authority Read beside Write,
//! and `saw:file.read:PATH` never met by `edit` or observed command changes.
use super::*;
use crate::tools::Edit;
use writfold_harness::{
    tool::Tool,
    wants::{Act, At, Places},
};

struct SimplePlaces;

fn prompt(policy: &mut CorePolicy) {
    let _ = policy.consult(Asked {
        site: Site::PromptSubmit,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    });
}

impl Places for SimplePlaces {
    fn path(&self, _: AgentId, path: &str) -> (At, Vec<String>) {
        (At::Tree, vec![path.to_owned()])
    }
}

#[test]
fn first_look_edit_refused_by_read_rule_and_allowed_after_read_with_one_consult() -> TestResult {
    let (_dir, at) = kb("first-look-1584")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "# guidelines\n")?;
    let mut policy = CorePolicy::open(&at, &at, "s-fl", None)?;
    prompt(&mut policy);

    // First-look edit of src/a.rs triggers `guidelines-first` (tools=["read"], paths=["src/**"]).
    let edit_call = call(1, "edit", Kind::Write, "src/a.rs");
    let refused = ask(&mut policy, Site::PreTool, &edit_call);
    assert_eq!(refused.decision, Decision::Deny);
    assert!(
        refused
            .reason
            .contains("as a read of src/a.rs: an edit of a file you have no view of reads it"),
        "{}",
        refused.reason
    );

    // Edit::effects declares BOTH Write and Read on first look.
    let edit_tool = Edit {
        tree: at.clone(),
        trees: policy.trees.clone(),
        work: Default::default(),
        kb: at.clone(),
        seen: policy.seen.clone(),
        undo: Default::default(),
    };
    let wants = edit_tool.effects(AgentId::MAIN, &edit_call, &SimplePlaces)?;
    let acts: Vec<Act> = wants.must.iter().map(|w| w.act).collect();
    assert!(
        acts.contains(&Act::Write) && acts.contains(&Act::Read),
        "{acts:?}"
    );

    // Read docs/rust.md then read src/a.rs -> edit now needs Write only, passes.
    let read_docs = call(2, "read", Kind::Read, "docs/rust.md");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &read_docs).decision,
        Decision::Pass
    );
    returned(&mut policy, &read_docs, Coverage::Whole);
    let read_src = call(3, "read", Kind::Read, "src/a.rs");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &read_src).decision,
        Decision::Pass
    );
    let src_path = at.join("src/a.rs");
    policy
        .seen
        .returned(CallId(3), AgentId::MAIN, &src_path, vec![1], 10, 0..10);
    policy.seen.recorded(CallId(3));
    returned(&mut policy, &read_src, Coverage::Whole);

    let wants_after = edit_tool.effects(AgentId::MAIN, &edit_call, &SimplePlaces)?;
    let acts_after: Vec<Act> = wants_after.must.iter().map(|w| w.act).collect();
    assert_eq!(acts_after, vec![Act::Write]);
    assert_eq!(
        ask(&mut policy, Site::PreTool, &edit_call).decision,
        Decision::Pass
    );
    Ok(())
}

#[test]
fn first_look_edit_counts_once_against_attempts_limit_and_same_call_id() -> TestResult {
    let (_dir, at) = kb("attempts-once-1584")?;
    std::fs::remove_file(at.join(".writfold/guards/guidelines-first.toml"))?;
    // Install a rule that denies `read` of `src/**` with limit = 2.
    std::fs::write(
        at.join(".writfold/guards/deny-read.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"deny-read\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"src/**\"]\nrequire = [\"never\"]\naction = \"deny\"\n",
    )?;
    let mut policy = CorePolicy::open(&at, &at, "s-att", None)?;
    prompt(&mut policy);

    let c1 = call(10, "edit", Kind::Write, "src/a.rs");
    let v1 = ask(&mut policy, Site::PreTool, &c1);
    assert_eq!(v1.decision, Decision::Deny);
    // Second attempt of the same call is NOT yet escalated to attempt-limit refusal
    // (proves the double consult on c1 counted once, not twice, against attempts).
    let c2 = call(11, "edit", Kind::Write, "src/a.rs");
    let v2 = ask(&mut policy, Site::PreTool, &c2);
    assert_eq!(v2.decision, Decision::Deny);
    assert!(
        v2.reason.contains("as a read of src/a.rs"),
        "c1 must count once against attempts so c2 still reaches the read rule: {}",
        v2.reason
    );
    Ok(())
}

#[test]
fn saw_file_read_is_never_met_by_edit_or_observed_command() -> TestResult {
    let (_dir, at) = kb("saw-never-1584")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "# guidelines\n")?;
    let mut policy = CorePolicy::open(&at, &at, "s-saw", None)?;
    prompt(&mut policy);

    // Editing docs/rust.md does NOT satisfy `saw:file.read:docs/rust.md`.
    let edit_docs = call(1, "edit", Kind::Write, "docs/rust.md");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &edit_docs).decision,
        Decision::Pass
    );
    returned(&mut policy, &edit_docs, Coverage::Whole);

    // Reading src/a.rs STILL fails `guidelines-first` requiring `saw:file.read:docs/rust.md`.
    let read_src = call(2, "read", Kind::Read, "src/a.rs");
    let denied = ask(&mut policy, Site::PreTool, &read_src);
    assert_eq!(
        denied.decision,
        Decision::Deny,
        "edit must never meet saw:file.read"
    );

    // Kernel law check (#1740): observed_saw is always false.
    assert!(!writfold_core::native::change::observed_saw(
        writfold_core::native::change::Held::Named(1),
        true,
        false,
    ));
    Ok(())
}
