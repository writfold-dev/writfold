//! End-to-end policy + edit-view test for withheld reads (#1598):
//! a `read` whose text is withheld after a provider refusal must NOT count for
//! `saw:file.read:` AND must NOT license an edit (including whole-file `write`)
//! until the file is read again.
use super::*;
use crate::seen::{AgentView, LostWhy, digest};
use writfold_harness::site::Ruling;

fn read_call(id: u64, subject: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(id),
        agent: AgentId::MAIN,
        tool: "read".into(),
        kind: Kind::Read,
        subject: subject.into(),
        args: String::new(),
    }
}

fn record_doc_read(policy: &mut CorePolicy, id: u64, canon: &Path, bytes: &[u8]) {
    policy.seen.returned(
        CallId(id),
        AgentId::MAIN,
        canon,
        digest(bytes),
        bytes.len(),
        0..bytes.len(),
    );
    let outcome = Outcome {
        status: Status::Ok,
        text: "1│rules line 1\n2│rules line 2\n".into(),
        receipt: writfold_harness::tool::Receipt {
            record: None,
            source: Some("docs/rust.md@worktree#L1-L2".into()),
            coverage: Coverage::Whole,
            lines: Some(writfold_core::extent::Lines {
                first: 1,
                returned: 2,
                total: 2,
            }),
        },
        did: Vec::new(),
        pictures: Vec::new(),
    };
    let call = read_call(id, "docs/rust.md");
    let post = policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&call),
        outcome: Some(&outcome),
        said: None,
    });
    assert_eq!(post.decision, Ruling::Pass);
}

#[test]
fn withheld_read_revokes_saw_file_read_and_edit_licence_until_reread() -> TestResult {
    let (_guard, root) = kb("withhold-read")?;
    std::fs::create_dir_all(root.join("docs"))?;
    let doc = root.join("docs/rust.md");
    std::fs::write(&doc, "rules line 1\nrules line 2\n")?;
    let read_bytes = std::fs::read(&doc)?;
    let canon = std::fs::canonicalize(&doc)?;

    let mut policy = CorePolicy::open(&root, &root, "s-withhold", Some(1_760_000_000))?;
    let _ = policy.consult(Asked {
        site: Site::SessionStart,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    });

    // 1. Read docs/rust.md -> `saw:file.read:` passes and `seen` holds a whole view.
    record_doc_read(&mut policy, 1, &canon, &read_bytes);
    let src_read = read_call(2, "src/a.rs");
    let check_src = |p: &mut CorePolicy| {
        p.consult(Asked {
            site: Site::PreTool,
            agent: AgentId::MAIN,
            call: Some(&src_read),
            outcome: None,
            said: None,
        })
    };
    assert_eq!(check_src(&mut policy).decision, Ruling::Pass);
    assert!(matches!(
        policy.seen.view(AgentId::MAIN, &canon),
        AgentView::Had(ref r) if r.whole
    ));

    // 2. Provider refuses with 400 and withholds CallId(1) -> revokes saw: and edit view!
    Policy::withheld(&mut policy, AgentId::MAIN, &[CallId(1)]);
    let after = check_src(&mut policy);
    assert_eq!(after.decision, Ruling::Deny, "{after:?}");
    let view = policy.seen.view(AgentId::MAIN, &canon);
    assert_eq!(view, AgentView::Lost(LostWhy::Withheld));
    assert_eq!(
        view.to_splice_view(),
        writfold_core::native::splice::View::Lost
    );
    assert_eq!(
        view.to_change_held(),
        writfold_core::native::change::Held::Lost
    );

    // 3. Re-reading docs/rust.md via CallId(3) restores both `saw:` and edit licence.
    record_doc_read(&mut policy, 3, &canon, &read_bytes);
    assert_eq!(check_src(&mut policy).decision, Ruling::Pass);
    assert!(matches!(
        policy.seen.view(AgentId::MAIN, &canon),
        AgentView::Had(ref r) if r.whole
    ));
    Ok(())
}
