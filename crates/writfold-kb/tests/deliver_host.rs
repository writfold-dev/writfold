//! The host's publish (#469): the host sends a ready candidate's exact
//! bytes through a route of `guard.toml`, only when the delivery guard
//! passes that candidate with those bytes, and records the post. A
//! candidate that is not ready, a route that is not named, a candidate
//! already posted and a route whose body the host cannot supply are
//! refused, and nothing is performed.
mod support;

use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::deliver::candidate::Prepare;
use writfold_kb::deliver::{DeliverVerb, host, site};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const MODE: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"slack-summary\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 40\n";
const GUARD: &str = "schema = \"writfold-guard/1\"\nroutes = [\n  \"post-it: mode=slack-summary body=--text\",\n  \"post-file: mode=slack-summary file=--from\",\n  \"mcp__slack__post: mode=slack-summary field=text\",\n  \"gh gist create: mode=slack-summary file=@last\",\n]\n";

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
        .filter(|p| p.is_dir() && p.join("candidate.md").exists())
        .max_by_key(|p| {
            std::fs::metadata(p.join("candidate.md"))
                .and_then(|m| m.modified())
                .ok()
        })
        .ok_or("no candidate")?;
    Ok(dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default())
}

fn setup(w: &World) -> TestResult {
    std::fs::create_dir_all(w.kb.join(".writfold/deliveries"))?;
    std::fs::write(w.kb.join(".writfold/deliveries/slack-summary.toml"), MODE)?;
    std::fs::write(w.kb.join(".writfold/deliveries/guard.toml"), GUARD)?;
    Ok(())
}

/// A candidate that was prepared and checked: ready.
fn ready(w: &World, text: &str, at: i64) -> TestResult<String> {
    let id = prepare(w, text, at)?;
    let checked = site::check(&w.kb, &w.base, "s1", (&id, Some(RUN)), Some(at + 30))?;
    assert!(checked.ready, "{}", checked.text);
    Ok(id)
}

fn plan(w: &World, id: &str, route: &str) -> Result<host::Planned, String> {
    host::plan(&w.kb, &w.base, "s1", (id, route), (Some(RUN), NOW + 600))
}

#[test]
fn a_ready_candidate_is_posted_with_its_exact_bytes_and_recorded() -> TestResult {
    let w = world(&[])?;
    setup(&w)?;
    let text = "one two three\n\nfour five six\n";
    let id = ready(&w, text, NOW)?;
    let mut posted: Vec<Vec<String>> = Vec::new();
    let mut bytes: Vec<Vec<u8>> = Vec::new();
    let done = host::publish(
        &w.kb,
        &w.base,
        "s1",
        (&id, "post-it"),
        (Some(RUN), NOW + 600),
        &mut |planned| {
            posted.push(planned.argv(&String::from_utf8_lossy(&planned.payload)));
            bytes.push(planned.payload.clone());
            Ok("sent".into())
        },
    )?;
    assert_eq!(bytes, vec![text.as_bytes().to_vec()], "byte equality");
    assert_eq!(posted[0][..2], ["post-it".to_owned(), "--text".to_owned()]);
    assert_eq!(done.planned.candidate, id);
    assert!(done.record.contains("recorded"), "{}", done.record);
    let again = plan(&w, &id, "post-it");
    let why = again.err().ok_or("a posted candidate was planned again")?;
    assert!(why.contains("posted") || why.contains("post"), "{why}");
    Ok(())
}

#[test]
fn a_candidate_that_is_not_ready_is_refused_and_nothing_is_performed() -> TestResult {
    let w = world(&[])?;
    setup(&w)?;
    let long = format!("{}\n", "word ".repeat(60));
    let id = prepare(&w, &long, NOW)?;
    let mut performed = 0;
    let out = host::publish(
        &w.kb,
        &w.base,
        "s1",
        (&id, "post-it"),
        (Some(RUN), NOW + 600),
        &mut |_| {
            performed += 1;
            Ok(String::new())
        },
    );
    let why = out.err().ok_or("an unready candidate was posted")?;
    assert!(why.contains("owes paragraphs.bounded"), "{why}");
    assert_eq!(performed, 0);
    Ok(())
}

#[test]
fn a_route_the_host_cannot_supply_or_does_not_know_is_refused_and_an_mcp_tool_route_plans()
-> TestResult {
    let w = world(&[])?;
    setup(&w)?;
    let id = ready(&w, "one two three\n", NOW)?;
    for route in ["gh gist create", "nothing"] {
        let why = plan(&w, &id, route).err().ok_or("planned a bad route")?;
        assert!(why.contains("route"), "{route}: {why}");
    }
    // An MCP tool route is plannable here (#469): the KB cannot know which
    // servers the operator's own file names. The agent refuses it at send
    // when there is no `[mcp.slack]` entry (`apps/writfold-agent/tests/publish.rs`).
    let tool = plan(&w, &id, "mcp__slack__post").map_err(|e| e.to_string())?;
    assert_eq!((tool.via, tool.flag.as_str()), (host::Via::Field, "text"));
    let file = plan(&w, &id, "post-file").map_err(|e| e.to_string())?;
    assert_eq!(file.via, host::Via::File);
    assert!(plan(&w, "zzzz", "post-it").is_err());
    Ok(())
}

#[test]
fn a_failed_send_records_no_post() -> TestResult {
    let w = world(&[])?;
    setup(&w)?;
    let id = ready(&w, "one two three\n", NOW)?;
    let out = host::publish(
        &w.kb,
        &w.base,
        "s1",
        (&id, "post-it"),
        (Some(RUN), NOW + 600),
        &mut |_| Err("exit 1".into()),
    );
    assert_eq!(out.err().as_deref(), Some("exit 1"));
    assert!(
        plan(&w, &id, "post-it").is_ok(),
        "a failed send spends nothing"
    );
    Ok(())
}
