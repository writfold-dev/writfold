//! Foreign members in two more readers (#190): a file the reader cannot
//! take in the guard rule directory and in the gate definition directory
//! is reported and counted, never read as "no such rule" or "no gate".
mod support;

use support::foreign::assert_foreign_counted;
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::guard::GuardVerb;

fn put(w: &World, path: &str) -> TestResult {
    let file = w.kb.join(path);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(file, "this is not a definition\n")?;
    Ok(())
}

#[test]
fn a_foreign_file_among_guard_rules_is_counted_invalid() -> TestResult {
    assert_foreign_counted(
        &[".writfold/guards/foreign.toml"],
        || world(&[]),
        put,
        |w| w.run(&w.request(Verb::Guard(GuardVerb::Status))),
        |text, code| code == 2 && text.contains("invalid=1"),
    )
}

#[test]
fn a_foreign_file_among_gate_definitions_is_reported() -> TestResult {
    assert_foreign_counted(
        &[".writfold/gates/foreign.toml"],
        || world(&[]),
        put,
        |w| {
            let mut request = w.request(Verb::Policy(writfold_kb::PolicyVerb::Show));
            request.json = true;
            w.run(&request)
        },
        |text, code| code != 0 && text.contains("foreign.toml"),
    )
}

fn manifest_of(w: &World) -> TestResult<(String, u8, serde_json::Value)> {
    let file = w.base.join("scope.json");
    let verb = Verb::Impact {
        target: "HBR-99".into(),
        depth: 3,
        direction: writfold_kb::verbs::impact::Direction::Out,
        inferred: false,
        manifest: Some(file.clone()),
    };
    let (text, code) = w.run(&w.request(verb))?;
    let kept = serde_json::from_str(&std::fs::read_to_string(&file)?)?;
    Ok((text, code, kept))
}

/// #220: a KB file that does not read is left over, so the manifest says
/// `partial` as the answer does, never `complete` over the members it saw.
#[test]
fn an_unreadable_manifest_member_is_left_over() -> TestResult {
    let (_, _, before) = manifest_of(&world(&[])?)?;
    assert_eq!(before["coverage"], "complete", "{before}");
    assert_eq!(before["unreadable"], 0);
    let first = before["members"][0]["path"]
        .as_str()
        .ok_or("no member")?
        .to_owned();
    assert_foreign_counted(
        &[first.as_str()],
        || world(&[]),
        |w, place| {
            // A dangling symlink: no one, root included, reads its bytes.
            let file = w.kb.join(place);
            std::fs::remove_file(&file)?;
            std::os::unix::fs::symlink(w.base.join("nowhere.json"), &file)?;
            Ok(())
        },
        |w| {
            let (text, code, kept) = manifest_of(w)?;
            Ok((format!("{text}\n{kept}"), code))
        },
        |text, code| {
            code == 2 && text.contains("\"coverage\":\"partial\"") && text.contains("unreadable=1")
        },
    )
}

/// #218: a record file Git ignores is outside the index's universe by the
/// KB's own `.gitignore`; `index status` counts it and says so.
#[test]
fn a_record_git_ignores_is_declared_out_by_index_status() -> TestResult {
    let w = world(&[])?;
    let (text, _) = w.run(&w.request(Verb::IndexStatus))?;
    assert!(text.contains(" ignored=0"), "{text}");
    std::fs::write(w.kb.join(".gitignore"), "scratch/\n")?;
    support::git(&w.kb, &["add", ".gitignore"])?;
    support::git(&w.kb, &["commit", "-qm", "ignore scratch"])?;
    std::fs::create_dir_all(w.kb.join("scratch"))?;
    std::fs::write(
        w.kb.join("scratch/draft.md"),
        "---\nid: draft-note\nkind: note\n---\nA draft.\n",
    )?;
    let (text, _) = w.run(&w.request(Verb::IndexStatus))?;
    assert!(text.contains(" ignored=1"), "{text}");
    assert!(
        text.contains(
            "ignored: 1, declared out by .gitignore (not indexed, not counted): scratch/draft.md"
        ),
        "{text}"
    );
    Ok(())
}

/// #217: a citation in a file that is not a KB record kind is neither
/// judged nor silently left out: `kb stale` counts it and is partial.
#[test]
fn a_citation_stale_does_not_scan_is_counted() -> TestResult {
    let stale = |w: &World| {
        w.run(&w.request(Verb::Stale {
            scope: None,
            offline: true,
            cached: false,
        }))
    };
    let (before, _) = stale(&world(&[])?)?;
    assert!(!before.contains("unscanned="), "{before}");
    assert_foreign_counted(
        &["notes/plan.txt", "harbor/notes.yaml"],
        || world(&[]),
        |w, place| {
            let file = w.kb.join(place);
            std::fs::create_dir_all(file.parent().ok_or("no parent")?)?;
            std::fs::write(
                file,
                "see ⟦cite kind=web url=https://example.invalid/x seen=2026-01-01T00:00Z ttl=1d⟧\n",
            )?;
            Ok(())
        },
        stale,
        |text, code| {
            code == 2
                && text.contains("coverage=partial")
                && text.contains("unscanned=1")
                && text.contains("files hold citation tokens kb stale does not scan")
        },
    )
}
