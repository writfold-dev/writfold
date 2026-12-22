//! The harness's `deliver` site (#475): the candidate's checks are the
//! verb's own. The site's answer equals `writfold kb deliver check` for
//! the same bytes (ready exactly when the verb exits 0, the same
//! findings with their rule, line and fix), a repaired candidate passes,
//! and a 2,000-word candidate is checked within the budget (p95 200 ms,
//! reported here, asserted far above it on a shared machine).
mod support;

use std::time::Instant;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::deliver::candidate::Prepare;
use writfold_kb::deliver::site;

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const MODE: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"slack-summary\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 40\n";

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
    let mut request = w.request(Verb::Deliver(DeliverVerb::Prepare(p)));
    request.now = Some(at);
    let (out, exit) = w.run(&request)?;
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

/// The verb's report without the lines naming the receipts it wrote; a
/// receipt's own name ends in a time and six random hex digits.
fn findings(text: &str) -> Vec<String> {
    let name = regex::Regex::new(r"\d{8}T\d{6}Z-[0-9a-f]{6}\.json").ok();
    text.lines()
        .filter(|l| !l.contains("recorded ") && !l.starts_with('#'))
        .map(|l| {
            name.as_ref().map_or(l.to_owned(), |re| {
                re.replace_all(l, "<RECEIPT>.json").into_owned()
            })
        })
        .collect()
}

fn verb(w: &World, id: &str, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Deliver(DeliverVerb::Check {
        candidate: Some(id.into()),
        check: None,
        run: Some(RUN.into()),
        mode: None,
    }));
    request.now = Some(at);
    w.run(&request)
}

fn at_site(w: &World, id: &str, at: i64) -> TestResult<site::Checked> {
    Ok(site::check(
        &w.kb,
        &w.base,
        "s1",
        (id, Some(RUN)),
        Some(at),
    )?)
}

#[test]
fn the_site_answers_as_the_verb_does_for_the_same_bytes() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(w.kb.join(".writfold/deliveries"))?;
    std::fs::write(w.kb.join(".writfold/deliveries/slack-summary.toml"), MODE)?;
    let long = "word ".repeat(60);
    let bad = prepare(&w, &format!("{long}\n"), NOW)?;
    let good = prepare(&w, "one two three\n", NOW + 60)?;
    for (id, ready) in [(&bad, false), (&good, true)] {
        let (said, exit) = verb(&w, id, NOW + 120)?;
        let site = at_site(&w, id, NOW + 180)?;
        assert_eq!(site.ready, ready, "{id}: {}", site.text);
        assert_eq!(site.ready, exit == 0, "the verb exited {exit}");
        let ours = findings(&site.text.replace(&w.base.display().to_string(), "<WORLD>"));
        assert_eq!(ours, findings(&said), "the same findings for {id}");
    }
    let report = at_site(&w, &bad, NOW + 240)?.text;
    assert!(report.contains("max-40-words (60 words)"), "{report}");
    Ok(())
}

#[test]
fn a_candidate_that_is_not_named_cannot_be_checked() -> TestResult {
    let w = world(&[])?;
    let out = site::check(&w.kb, &w.base, "s1", ("nope", Some(RUN)), Some(NOW));
    assert!(out.is_err() || out.is_ok_and(|c| !c.ready));
    Ok(())
}

#[test]
fn a_two_thousand_word_candidate_is_checked_within_the_budget() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(w.kb.join(".writfold/deliveries"))?;
    let mode = MODE.replace("paragraph_words = 40", "paragraph_words = 100");
    std::fs::write(w.kb.join(".writfold/deliveries/slack-summary.toml"), mode)?;
    let paragraph = "word ".repeat(50);
    let text = (0..40)
        .map(|_| paragraph.trim().to_owned())
        .collect::<Vec<_>>()
        .join("\n\n");
    let id = prepare(&w, &format!("{text}\n"), NOW)?;
    let mut ms: Vec<u128> = Vec::new();
    for n in 0..10 {
        let started = Instant::now();
        let site = at_site(&w, &id, NOW + 60 + n)?;
        ms.push(started.elapsed().as_millis());
        assert!(site.ready, "{}", site.text);
    }
    ms.sort_unstable();
    println!(
        "deliver site, 2,000 words, p50/max ms: {} / {}",
        ms[5], ms[9]
    );
    // The median: another program on the machine only ever adds time.
    assert!(ms[5] < 5_000);
    Ok(())
}
