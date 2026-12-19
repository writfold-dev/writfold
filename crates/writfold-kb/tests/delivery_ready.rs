//! `delivery.ready[:<mode>]` (#475): a stop rule can require every live
//! candidate of a mode to be ready. Unmet by one that is not, met by a
//! run with none (every one of none), and a withdrawn candidate is not
//! live.
#[path = "guard_status/helpers.rs"]
mod helpers;
mod support;

use helpers::*;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::deliver::candidate::Prepare;

const MODE: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"slack-summary\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 5\n";
const BLOCK: &str = "schema = \"writfold-guard-rule/1\"\nid = \"finish\"\nevent = \"stop\"\nrequire = [\"delivery.ready:slack-summary\"]\naction = \"block\"\nlimit = 1\n";

fn deliver(w: &World, verb: DeliverVerb, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Deliver(verb));
    request.now = Some(at);
    w.run(&request)
}

fn prepare(w: &World, text: &str, at: i64) -> TestResult<String> {
    let from = w.base.join(format!("summary-{at}.md"));
    std::fs::write(&from, text)?;
    let p = Prepare {
        parts: Vec::new(),
        mode: "slack-summary".into(),
        from,
        audience: Some("internal".into()),
        destination: Some("#team".into()),
        run: Some(RUN.into()),
        invocation: None,
    };
    let (out, exit) = deliver(w, DeliverVerb::Prepare(p), at)?;
    assert_eq!(exit, 0, "{out}");
    let dir = std::fs::read_dir(w.kb.join(format!("runs/{RUN}/deliveries")))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .max()
        .ok_or("no candidate")?;
    Ok(dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default())
}

fn check(w: &World, id: &str, at: i64) -> TestResult<u8> {
    let verb = DeliverVerb::Check {
        candidate: Some(id.into()),
        check: None,
        run: Some(RUN.into()),
        mode: None,
    };
    Ok(deliver(w, verb, at)?.1)
}

fn setup() -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/deliveries/slack-summary.toml"), MODE)?;
    rule(&w.kb, "finish", BLOCK)?;
    current(&w)?;
    Ok(w)
}

fn blocked(w: &World, session: &str) -> Option<String> {
    let out = hook(w, true, session);
    serde_json::from_str::<serde_json::Value>(&out.stdout)
        .ok()
        .and_then(|v| v["reason"].as_str().map(str::to_owned))
}

#[test]
fn a_run_with_no_candidate_of_the_mode_holds_it() -> TestResult {
    let w = setup()?;
    assert_eq!(blocked(&w, "s1"), None);
    Ok(())
}

#[test]
fn one_candidate_that_is_not_ready_blocks_and_a_check_that_passes_meets_it() -> TestResult {
    let w = setup()?;
    let id = prepare(&w, "one two three\n", NOW)?;
    let reason = blocked(&w, "s2").ok_or("not blocked")?;
    assert!(
        reason.contains(&format!(
            "delivery candidate {id} of mode slack-summary is not ready"
        )),
        "{reason}"
    );
    assert!(
        reason.contains("next: writfold kb deliver check"),
        "{reason}"
    );
    assert_eq!(check(&w, &id, NOW + 60)?, 0);
    assert_eq!(blocked(&w, "s3"), None, "ready after its check passed");
    // A second candidate, unchecked, holds it again.
    let second = prepare(&w, "four five six\n", NOW + 120)?;
    assert!(blocked(&w, "s4").is_some());
    // Withdrawn, it is no longer live.
    let say = DeliverVerb::Withdraw {
        candidate: Some(second),
        reason: "not meant".into(),
        by: "me".into(),
        run: Some(RUN.into()),
        mode: None,
    };
    assert_eq!(deliver(&w, say, NOW + 180)?.1, 0);
    assert_eq!(blocked(&w, "s5"), None);
    Ok(())
}

#[test]
fn a_candidate_of_another_mode_is_not_asked() -> TestResult {
    let w = setup()?;
    rule(
        &w.kb,
        "finish",
        &BLOCK.replace("delivery.ready:slack-summary", "delivery.ready:pr-comment"),
    )?;
    prepare(&w, "one two three four five six seven eight\n", NOW)?;
    assert_eq!(blocked(&w, "s6"), None);
    Ok(())
}
