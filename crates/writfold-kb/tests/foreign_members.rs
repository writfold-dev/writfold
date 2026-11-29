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
            let mut request = w.request(Verb::Policy);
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
    use std::os::unix::fs::PermissionsExt;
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
            let file = w.kb.join(place);
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000))?;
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
