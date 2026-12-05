//! `length.bounded` (delivery-modes second round, D18; #12): a fourth
//! built-in check on the whole payload, never on by default.
mod support;

use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::deliver::candidate::Prepare;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn deliver(w: &World, verb: DeliverVerb, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Deliver(verb));
    request.now = Some(at);
    w.run(&request)
}

fn prepare(w: &World, mode: &str, text: &str) -> TestResult<(String, u8)> {
    let from = w.base.join("message.txt");
    std::fs::write(&from, text)?;
    let verb = DeliverVerb::Prepare(Prepare {
        parts: Vec::new(),
        mode: mode.into(),
        from,
        audience: Some("internal".into()),
        destination: Some("harbor main".into()),
        run: Some(RUN.into()),
        invocation: None,
    });
    deliver(w, verb, NOW)
}

fn checked(w: &World) -> TestResult<(String, u8)> {
    let verb = DeliverVerb::Check {
        candidate: None,
        check: None,
        run: Some(RUN.into()),
        mode: None,
    };
    deliver(w, verb, NOW + 60)
}

fn mode(w: &World, name: &str, keys: &str) -> TestResult {
    let dir = w.kb.join(".writfold/deliveries");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!("{name}.toml")),
        format!(
            "schema = \"writfold-delivery-mode/1\"\nmode = \"{name}\"\nchecks = [\"length.bounded\"]\n{keys}"
        ),
    )?;
    Ok(())
}

#[test]
fn a_payload_over_its_bound_fails_naming_the_line() -> TestResult {
    let w = world(&[])?;
    mode(&w, "short", "max_lines = 2\nmax_chars = 1000\n")?;
    let (text, exit) = prepare(&w, "short", "one\ntwo\nthree\n")?;
    assert_eq!(exit, 0, "{text}");
    let (text, exit) = checked(&w)?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("length.bounded"), "{text}");
    let drawn = drawn(&w)?;
    assert!(drawn.contains("(max_lines) (1 over)"), "{drawn}");
    assert!(
        text.contains("3 lines; this mode takes at most 2 (max_lines)"),
        "{text}"
    );
    // Within both bounds it passes.
    let w = world(&[])?;
    mode(&w, "short", "max_lines = 2\nmax_chars = 9\n")?;
    prepare(&w, "short", "one\ntwo\n")?;
    let (text, exit) = checked(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn length_bounded_without_a_bound_is_refused_and_built_ins_do_not_run_it() -> TestResult {
    let w = world(&[])?;
    mode(&w, "short", "")?;
    let why = match prepare(&w, "short", "x\n") {
        Ok((text, _)) => text,
        Err(e) => e.to_string(),
    };
    assert!(
        why.contains("length.bounded needs max_chars or max_lines"),
        "{why}"
    );
    // A built-in mode's defaults do not include it.
    let w = world(&[])?;
    let long = "word ".repeat(20) + "\n";
    prepare(&w, "pr-comment", &long.repeat(200))?;
    let (text, _) = checked(&w)?;
    assert!(!text.contains("length.bounded"), "{text}");
    Ok(())
}

/// #396: a bound finding is drawn with how far it is over, and two
/// paragraphs over add one line with the total; the receipt is unchanged.
#[test]
fn a_bound_finding_states_its_excess_and_the_total() -> TestResult {
    let w = world(&[])?;
    mode(&w, "short", "max_chars = 10\n")?;
    prepare(&w, "short", "twelve chars\n")?;
    let text = drawn(&w)?;
    assert!(
        text.contains("13 characters; this mode takes at most 10 (max_chars) (3 over)"),
        "{text}"
    );
    let w = world(&[])?;
    let dir = w.kb.join(".writfold/deliveries");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("terse.toml"),
        "schema = \"writfold-delivery-mode/1\"\nmode = \"terse\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 3\n",
    )?;
    prepare(&w, "terse", "a b c d e\n\nshort one\n\nf g h i j k\n")?;
    let text = drawn(&w)?;
    assert!(
        text.contains("the paragraph at line 1 has 5 words; this mode takes at most 3 (2 over)"),
        "{text}"
    );
    assert!(text.contains("(3 over)"), "{text}");
    assert!(
        text.contains("failed[paragraphs.bounded]: 2 paragraphs are over by 5 words in all"),
        "{text}"
    );
    let receipts = walk(&w.kb.join(format!("runs/{RUN}/deliveries")))?;
    assert!(
        receipts.iter().all(|t| !t.contains(" over")),
        "a receipt records the detail as before"
    );
    Ok(())
}

/// What `deliver check` draws on stderr.
fn drawn(w: &World) -> TestResult<String> {
    let verb = DeliverVerb::Check {
        candidate: None,
        check: None,
        run: Some(RUN.into()),
        mode: None,
    };
    let mut request = w.request(Verb::Deliver(verb));
    request.now = Some(NOW + 60);
    Ok(writfold_kb::run(&request)?.drawn.unwrap_or_default())
}

fn walk(dir: &std::path::Path) -> TestResult<Vec<String>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            out.extend(walk(&path)?);
        } else if path.extension().is_some_and(|e| e == "json") {
            out.push(std::fs::read_to_string(&path)?);
        }
    }
    Ok(out)
}
