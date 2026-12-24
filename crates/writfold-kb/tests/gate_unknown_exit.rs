//! `unknown_exit` (#238): the exit statuses that mean the check did not
//! run read `unknown`, every other nonzero status stays `failed`; adding
//! the key moves the digest, so an earlier receipt reads `stale`, never
//! `unknown`; a receipt whose recorded list is removed by hand reads
//! `[invalid]`; a candidate gate decides through the same kernel.
mod checklist;
mod support;

use checklist::{RUN, gate, put, status};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::deliver::candidate::Prepare;
use writfold_kb::gate::GateVerb;

fn define(w: &World, code: i32, extra: &str) -> TestResult {
    put(
        &w.kb.join(".writfold/gates/check.toml"),
        &format!(
            "schema = \"writfold-gate/1\"\nid = \"check\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"sh\", \"-c\", \"exit {code}\"]\ntimeout_seconds = 30\nscope = [\"src/ledger.rs\"]\n{extra}"
        ),
    )
}

fn run(w: &World) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Run {
            about: Vec::new(),
            id: "check".into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        },
    )
}

fn standing(text: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix("gate check ["))
        .and_then(|rest| rest.split(']').next())
        .unwrap_or("absent")
        .to_owned()
}

#[test]
fn a_listed_exit_is_unknown_and_another_fails() -> TestResult {
    let w = world(&[])?;
    define(&w, 127, "unknown_exit = [127]\n")?;
    run(&w)?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text), "unknown", "{text}");
    assert!(
        text.contains("exit=127 (listed in unknown_exit: the check did not run)"),
        "{text}"
    );
    define(&w, 128, "unknown_exit = [127]\n")?;
    run(&w)?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text), "failed", "{text}");
    Ok(())
}

#[test]
fn adding_the_key_stales_an_earlier_fail_and_a_hand_edit_is_invalid() -> TestResult {
    let w = world(&[])?;
    define(&w, 127, "")?;
    run(&w)?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text), "failed", "{text}");
    define(&w, 127, "unknown_exit = [127]\n")?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text), "stale", "{text}");
    run(&w)?;
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let newest = (std::fs::read_dir(&dir)?.flatten().map(|e| e.path()))
        .find(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("unknown_exit")))
        .ok_or("no receipt with unknown_exit")?;
    let edited =
        std::fs::read_to_string(&newest)?.replace("\"unknown_exit\": [\n      127\n    ],", "");
    assert!(!edited.contains("unknown_exit"), "{edited}");
    std::fs::write(&newest, edited)?;
    let (text, _) = status(&w)?;
    assert!(text.contains("invalid=1"), "{text}");
    Ok(())
}

#[test]
fn a_candidate_gate_reads_a_listed_exit_as_unknown() -> TestResult {
    let w = world(&["commit-message"])?;
    let gate = |id: &str, code: i32, extra: &str| {
        format!(
            "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nsubject = \"candidate\"\nargv = [\"sh\", \"-c\", \"exit {code}\", \"x\", \"{{candidate}}\"]\ntimeout_seconds = 5\n{extra}"
        )
    };
    put(
        &w.kb.join(".writfold/gates/missing.toml"),
        &gate("missing", 127, "unknown_exit = [127]\n"),
    )?;
    put(
        &w.kb.join(".writfold/gates/plain.toml"),
        &gate("plain", 127, ""),
    )?;
    put(
        &w.kb.join(".writfold/deliveries/m.toml"),
        "schema = \"writfold-delivery-mode/1\"\nmode = \"m\"\ngates = [\"missing\", \"plain\"]\n",
    )?;
    let from = w.base.join("message.txt");
    std::fs::write(&from, "Batch ledger writes\n")?;
    let deliver = |verb: DeliverVerb, at: i64| -> TestResult<(String, u8)> {
        let mut request = w.request(Verb::Deliver(verb));
        request.now = Some(at);
        w.run(&request)
    };
    deliver(
        DeliverVerb::Prepare(Prepare {
            parts: Vec::new(),
            mode: "m".into(),
            from,
            audience: Some("external".into()),
            destination: Some("harbor main".into()),
            run: Some(RUN.into()),
            invocation: None,
        }),
        NOW,
    )?;
    let check = DeliverVerb::Check {
        candidate: None,
        check: None,
        run: Some(RUN.into()),
        mode: None,
    };
    let (text, _) = deliver(check, NOW + 60)?;
    let state = |id: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("  check: {id} [")))
            .and_then(|rest| rest.split(']').next())
            .unwrap_or("absent")
            .to_owned()
    };
    assert_eq!(state("missing"), "unknown", "{text}");
    assert_eq!(state("plain"), "failed", "{text}");
    assert!(text.contains("listed in unknown_exit"), "{text}");
    Ok(())
}
