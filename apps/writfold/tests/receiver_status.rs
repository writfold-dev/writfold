//! The offline half of #373: the actual wrapper, with local Git refs in
//! place of the public upstream. No claim about GitHub dispatch or merging.
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn rehearsal() -> Result<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new("sh")
        .arg(root.join("docs/guide/recipes/receiver-status-rehearsal.sh"))
        .arg(env!("CARGO_BIN_EXE_writfold"))
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("WRITFOLD_KB", "/no-ambient-kb")
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    assert!(output.status.success(), "{text}\n{:?}", output.stderr);
    Ok(text)
}

#[test]
fn only_the_event_head_under_the_receivers_unchanged_policy_can_pass() -> Result {
    let text = rehearsal()?;
    let section = |title: &str| {
        text.split("\n## ")
            .find_map(|s| s.strip_prefix(title).and_then(|s| s.strip_prefix('\n')))
            .unwrap_or_default()
    };
    let passed = section("pass");
    assert!(passed.contains("handoff=accepted received=yes"), "{text}");
    assert!(passed.ends_with("exit=0\n"), "{text}");
    let origins = "origins: required=approved definitions=approved procedure=own evidence=own";
    assert!(passed.contains(origins), "{passed}");
    for name in ["failing", "weakened", "empty", "forged", "procedure"] {
        let answer = section(name);
        assert!(answer.contains(origins), "{name}: {answer}");
        assert!(
            answer.contains("handoff test [refused] not-passed"),
            "{name}: {answer}"
        );
        assert!(answer.contains("handoff=refused received=no"), "{answer}");
        assert!(answer.ends_with("exit=2\n"), "{answer}");
    }
    for name in ["stale-head", "wrong-procedure", "moved-base"] {
        let answer = section(name);
        assert!(answer.ends_with("exit=3\n"), "{name}: {answer}");
        assert!(!answer.contains("received="), "{answer}");
    }
    Ok(())
}

#[test]
fn example_uses_the_workflow_revision_and_does_not_persist_credentials() -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workflow =
        std::fs::read_to_string(root.join("docs/guide/recipes/receiver/handoff-status.yml"))?;
    let lines: Vec<_> = workflow.lines().map(str::trim).collect();
    for required in [
        "pull_request_target:",
        "branches: [main]",
        "contents: read",
        "ref: ${{ github.workflow_sha }}",
        "persist-credentials: false",
        "BASE: ${{ github.event.pull_request.base.sha }}",
        "CANDIDATE: ${{ github.event.pull_request.head.sha }}",
    ] {
        assert!(lines.contains(&required), "missing: {required}");
    }
    assert!(!lines.contains(&"pull_request:"));
    assert!(!workflow.contains(": write"));
    assert!(!workflow.contains("secrets."));
    assert!(workflow.contains("sh docs/guide/recipes/receiver/handoff-status.sh"));
    Ok(())
}
