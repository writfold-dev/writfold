//! The payload-labels recipe (#251): a candidate gate whose script checks
//! only the labels of a JSON or SVG payload against a deny list. A denied
//! label holds the candidate back and is named; the same word in a key or
//! an `id` attribute does not; editing the script moves the gate's digest.
mod support;

use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::deliver::candidate::Prepare;

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const GATE: &str = "schema = \"writfold-gate/1\"\nid = \"labels\"\nversion = 1\nclass = \"mechanical\"\nsubject = \"candidate\"\nargv = [\"sh\", \"{gate}/payload-labels.sh\", \"{candidate}\", \"{gate}/deny-labels.txt\"]\ntimeout_seconds = 30\nunknown_exit = [2]\n";
const MODE: &str =
    "schema = \"writfold-delivery-mode/1\"\nmode = \"diagram\"\ngates = [\"labels\"]\n";

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn setup(w: &World) -> TestResult {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/recipes/payload-labels.sh");
    put(
        &w.kb.join(".writfold/gates/payload-labels.sh"),
        &std::fs::read_to_string(script)?,
    )?;
    put(
        &w.kb.join(".writfold/gates/deny-labels.txt"),
        "# words no label may hold\nproject falcon\n",
    )?;
    put(&w.kb.join(".writfold/gates/labels.toml"), GATE)?;
    put(&w.kb.join(".writfold/deliveries/diagram.toml"), MODE)
}

fn check(payload: &str, name: &str, at: i64) -> TestResult<String> {
    let w = &world(&[])?;
    setup(w)?;
    let from = w.base.join(name);
    std::fs::write(&from, payload)?;
    let deliver = |verb: DeliverVerb| -> TestResult<(String, u8)> {
        let mut request = w.request(Verb::Deliver(verb));
        request.now = Some(at);
        w.run(&request)
    };
    deliver(DeliverVerb::Prepare(Prepare {
        parts: Vec::new(),
        mode: "diagram".into(),
        from,
        audience: Some("external".into()),
        destination: Some("docs site".into()),
        run: Some(RUN.into()),
        invocation: None,
    }))?;
    let (text, _) = deliver(DeliverVerb::Check {
        candidate: None,
        check: None,
        run: Some(RUN.into()),
        mode: None,
    })?;
    Ok(text)
}

fn state(text: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix("  check: labels ["))
        .and_then(|rest| rest.split(']').next())
        .unwrap_or("absent")
        .to_owned()
}

#[test]
fn only_labels_are_checked() -> TestResult {
    let held = check(
        r#"{"nodes": [{"id": "a", "label": "Project Falcon rollout"}]}"#,
        "a.json",
        NOW,
    )?;
    assert_eq!(state(&held), "failed", "{held}");
    let key = check(
        r#"{"project falcon": {"id": "project falcon", "label": "Rollout"}}"#,
        "b.json",
        NOW,
    )?;
    assert_eq!(
        state(&key),
        "satisfied",
        "a key or an id is not a label: {key}"
    );
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><g id="project falcon"><text>Rollout plan</text></g></svg>"#;
    assert_eq!(state(&check(svg, "c.svg", NOW)?), "satisfied");
    let bad = r#"<svg xmlns="http://www.w3.org/2000/svg"><text>Project Falcon</text></svg>"#;
    assert_eq!(state(&check(bad, "d.svg", NOW)?), "failed");
    Ok(())
}
