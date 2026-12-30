//! #1591: native harness wiring tests and acceptance tests — a look is not a
//! read, non-text `read` records a plain tool call keeping its path, and
//! `saw:file.read:<glob>` emits the exact picture explanation.
use super::*;
use writfold_kb::guard::binding::Binding;
use writfold_kb::guard::event::Kind as EventKind;

const PNG_RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"guidelines-first\"\nevent = \"pre-tool-use\"\ntools = [\"edit\"]\npaths = [\"src/**\"]\nrequire = [\"saw:file.read:docs/*.png\"]\naction = \"deny\"\n";
const WHOLE_PNG_RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"guidelines-first\"\nevent = \"pre-tool-use\"\ntools = [\"edit\"]\npaths = [\"src/**\"]\nrequire = [\"saw:file.read.whole:docs/*.png\"]\naction = \"deny\"\n";

#[test]
fn native_look_is_unmet_with_exact_wording_and_records_no_file_read() -> TestResult {
    let (_dir, at) = kb("native-look")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join(".writfold/guards/guidelines-first.toml"), PNG_RULE)?;
    std::fs::write(at.join("docs/a.png"), b"\x89PNG\r\n\x1a\nPAYLOAD")?;
    let mut policy = CorePolicy::open(&at, &at, "s-look", Some(1_800_000_000))?;
    let read_tool = crate::tools::Read {
        pictures: Default::default(),
        tree: at.clone(),
        kb: at.clone(),
        trees: Default::default(),
        work: Default::default(),
        seen: policy.seen.clone(),
        retained: Default::default(),
        pins: Default::default(),
    };
    let look = call(1, "read", Kind::Read, "docs/a.png");
    let done = crate::tools::done(&read_tool, &look);
    assert!(done.text.starts_with("path only:"), "{}", done.text);
    assert!(!done.text.contains("PAYLOAD"), "{}", done.text);
    assert_eq!(done.receipt.coverage, Coverage::Unknown);
    let rec = policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&look),
        outcome: Some(&done),
        said: None,
    });
    assert_eq!(rec.decision, Decision::Pass);
    let path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger")?;
    let log = std::fs::read_to_string(&path)?;
    assert!(log.contains("\"kind\":\"tool\""), "{log}");
    assert!(log.contains("\"path\":\"docs/a.png\""), "{log}");
    assert!(!log.contains("\"kind\":\"file.read\""), "{log}");
    // Nothing recorded as seen for edit.
    let canon = std::fs::canonicalize(at.join("docs/a.png"))?;
    assert!(policy.seen.read(AgentId::MAIN, &canon).is_none());

    let edit_call = call(2, "edit", Kind::Write, "src/a.rs");
    let refused = ask(&mut policy, Site::PreTool, &edit_call);
    assert_eq!(refused.decision, Decision::Deny);
    let exact = "saw:file.read:docs/*.png is not met: docs/a.png was looked at, and a look is not a read. Nothing the agent can do meets this for a picture: narrow the rule's glob, or set the rule to mode = \"audit\".";
    assert!(refused.reason.contains(exact), "{}", refused.reason);

    // A text file under the same glob meets the rule.
    std::fs::write(at.join("docs/note.png"), "plain text\n")?;
    let text_call = call(3, "read", Kind::Read, "docs/note.png");
    let text_done = crate::tools::done(&read_tool, &text_call);
    assert_eq!(text_done.receipt.coverage, Coverage::Whole);
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&text_call),
        outcome: Some(&text_done),
        said: None,
    });
    assert_eq!(
        ask(&mut policy, Site::PreTool, &edit_call).decision,
        Decision::Pass
    );
    Ok(())
}

#[test]
fn native_look_stays_unmet_for_saw_file_read_whole() -> TestResult {
    let (_dir, at) = kb("native-whole-look")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(
        at.join(".writfold/guards/guidelines-first.toml"),
        WHOLE_PNG_RULE,
    )?;
    std::fs::write(at.join("docs/a.png"), b"\x89PNG\r\n\x1a\nPAYLOAD")?;
    let mut policy = CorePolicy::open(&at, &at, "s-wlook", Some(1_800_000_000))?;
    let look = call(1, "read", Kind::Read, "docs/a.png");
    returned(&mut policy, &look, Coverage::Unknown);
    let edit_call = call(2, "edit", Kind::Write, "src/a.rs");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &edit_call).decision,
        Decision::Deny
    );
    Ok(())
}

/// Wiring test with a planted miswire for the native harness (#1591):
/// if a non-text reply were recorded as `file.read`, the invariant fails.
#[test]
fn wiring_native_non_text_reply_is_never_file_read() -> TestResult {
    let (_dir, at) = kb("wiring-native")?;
    let policy = CorePolicy::open(&at, &at, "s-wire", Some(1_800_000_000))?;
    let look = call(1, "read", Kind::Read, "docs/a.png");
    let done = Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "path only: an image, 16 bytes: this model takes no pictures\n".into(),
        receipt: writfold_harness::tool::Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    };
    let check_host = |miswire: bool| -> bool {
        let mut raw = crate::site_event::native_read_event(&policy, 0, &look, &done);
        if miswire {
            raw.insert("tool_response".into(), serde_json::json!({"type": "text"}));
        }
        let ev = Binding::native().read_result(&raw, super::VIA);
        ev.kind == EventKind::Tool && ev.looked && ev.subject.as_deref() == Some("docs/a.png")
    };
    assert!(
        check_host(false),
        "real native read event must record non-text as plain tool call"
    );
    assert!(
        !check_host(true),
        "planted miswire (recording as file.read) must fail the check"
    );
    Ok(())
}
