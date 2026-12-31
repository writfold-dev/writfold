use super::loopback::{Reply, ok, serve, serve_but_stick};
use super::*;
use crate::provider::{Endpoint, OpenAi, Secret};
use std::sync::atomic::Ordering;
use writfold_harness::event::Used;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, View},
    id::AgentId,
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Reply as Canned1},
    port::{Model, ModelStep},
    tool::{Coverage, Kind},
};

fn model(base: String) -> OpenAi {
    let endpoint = Endpoint::new(base, key());
    OpenAi::new(endpoint, "test-model".into())
}

fn key() -> Secret {
    Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort())
}

/// The view a command shows, if it shows one.
fn shown(command: &writfold_harness::event::Command) -> Option<&View> {
    match command {
        writfold_harness::event::Command::Show(view) => Some(view),
        _ => None,
    }
}

fn prompt(text: &str) -> Vec<writfold_harness::event::Released> {
    vec![writfold_harness::event::Released::Prompt {
        text: text.into(),
        blocks: Vec::new(),
    }]
}

fn used(input: u64, cached: Option<u64>, output: u64) -> Used {
    Used {
        total: Some(input.saturating_add(output)),
        input: Some(input),
        cached,
        output: Some(output),
        written: None,
        after: None,
    }
}

/// What the provider reports is kept as it arrived, and what it does not
/// report is not known.
#[test]
fn the_three_counts_are_kept_and_nothing_is_guessed() {
    let end = |usage: &str| {
        format!(
            "event: response.completed\ndata: {{\"type\":\"response.completed\",\"response\":{{{usage}}}}}\n\n"
        )
    };
    let full = r#""usage":{"input_tokens":900,"input_tokens_details":{"cached_tokens":800,"cache_write_tokens":64},"output_tokens":20,"total_tokens":920}"#;
    for (usage, want) in [
        (
            full,
            Used {
                written: Some(64),
                ..used(900, Some(800), 20)
            },
        ),
        ("", Used::default()),
        (
            r#""usage":{"output_tokens":7}"#,
            Used {
                output: Some(7),
                ..Used::default()
            },
        ),
    ] {
        let (base, _) = serve(vec![ok(&end(usage))]);
        let steps = model(base).next(AgentId::MAIN, &prompt("hi"));
        assert_eq!(steps, [ModelStep::Usage(want), ModelStep::Done]);
    }
}

#[test]
fn a_text_response_becomes_usage_text_and_done() {
    let (base, seen) = serve(vec![ok(TEXT)]);
    let steps = model(base).next(AgentId::MAIN, &prompt("hi"));
    assert_eq!(
        steps,
        [
            ModelStep::Usage(used(120, None, 30)),
            ModelStep::Text("Café is open.".into()),
            ModelStep::Done
        ]
    );
    let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].starts_with("POST /responses "));
    assert!(
        sent[0]
            .to_lowercase()
            .contains(&format!("authorization: bearer {KEY}").to_lowercase())
    );
    let agent = format!("user-agent: writfold/{}\r\n", env!("CARGO_PKG_VERSION"));
    assert!(
        (sent.iter()).all(|request| request.to_lowercase().contains(&agent)),
        "the program and its version, and nothing else"
    );
    let body = sent[0].split("\r\n\r\n").nth(1).unwrap_or("");
    assert!(
        !body.contains(KEY),
        "the key is a header, never in the body"
    );
    assert!(body.contains(r#""store":false"#) && body.contains(r#""parallel_tool_calls":true"#));
}

/// The model's own effort is what a response reports for a request that
/// sent none (#1573): never what was asked, and nothing where none is said.
#[test]
fn a_response_to_no_effort_says_the_models_own() {
    let end = |reasoning: &str| {
        format!(
            "event: response.completed\ndata: {{\"type\":\"response.completed\",\"response\":{{{reasoning}}}}}\n\n"
        )
    };
    let said = r#""reasoning":{"effort":"medium"}"#;
    for (sent, reasoning, want) in [
        (None, said, Some("medium")),
        (Some("high"), said, None),
        (None, "", None),
        (None, r#""reasoning":{"effort":null}"#, None),
        (None, r#""reasoning":{"effort":"A\u001bB"}"#, None),
    ] {
        let (base, _) = serve(vec![ok(&end(reasoning))]);
        let mut model = model(base);
        model.effort = sent.map(str::to_owned);
        let reported = crate::providers::reported::Reported::default();
        model.set_reported(reported.clone());
        model.next(AgentId::MAIN, &prompt("hi"));
        let own = reported.of("test-model").map(|own| own.word);
        assert_eq!(own.as_deref(), want, "{sent:?} {reasoning}");
    }
}

#[test]
fn a_call_response_becomes_one_complete_call() {
    let (base, _) = serve(vec![ok(CALL)]);
    let steps = model(base).next(AgentId::MAIN, &prompt("go"));
    assert!(matches!(steps.first(), Some(ModelStep::Items { .. })));
    let steps = &steps[1..];
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0], ModelStep::Usage(used(200, None, 40)));
    assert_eq!(steps[1], ModelStep::Text("Reading it.".into()));
    assert_eq!(
        steps[2],
        ModelStep::Call {
            tool: "read".into(),
            kind: Kind::Read,
            subject: "src/config.rs".into(),
            args: "L1-L9".into()
        }
    );
}

#[test]
fn failed_cut_and_incomplete_streams_run_no_call() {
    for (stream, why) in [
        (FAILED, "internal error"),
        (TRUNCATED, "stopped inside a frame"),
        (INCOMPLETE, "max_output_tokens"),
        (UNFINISHED_CALL, "never finished"),
    ] {
        let (base, _) = serve(vec![ok(stream)]);
        let steps = model(base).next(AgentId::MAIN, &prompt("go"));
        assert!(
            steps
                .iter()
                .all(|s| !matches!(s, ModelStep::Call { .. } | ModelStep::Done)),
            "{why}"
        );
        assert!(
            matches!(steps.last(), Some(ModelStep::Failed(text)) if text.contains(why)),
            "{why}: {steps:?}"
        );
    }
}

#[test]
fn a_busy_provider_is_retried_once_and_a_bad_key_never_is() {
    let busy = Reply {
        status: 503,
        head: String::new(),
        body: b"{}".to_vec(),
    };
    let (base, seen) = serve(vec![busy, ok(TEXT)]);
    let steps = model(base).next(AgentId::MAIN, &prompt("hi"));
    assert_eq!(steps.last(), Some(&ModelStep::Done));
    assert_eq!(seen.lock().map(|l| l.len()).unwrap_or(0), 2);

    let said = format!(r#"{{"error":{{"message":"Incorrect API key provided: {KEY}."}}}}"#);
    let (base, seen) = serve(vec![
        Reply {
            status: 401,
            head: String::new(),
            body: said.into_bytes(),
        },
        ok(TEXT),
    ]);
    let steps = model(base).next(AgentId::MAIN, &prompt("hi"));
    assert_eq!(
        seen.lock().map(|l| l.len()).unwrap_or(0),
        1,
        "a 401 is final"
    );
    assert!(matches!(steps.last(), Some(ModelStep::Failed(text)) if text.contains("401")));
    assert!(
        !format!("{steps:?}").contains(KEY),
        "the key is scrubbed from what the provider echoes"
    );
}

#[test]
fn the_key_is_in_no_debug_text_and_the_base_must_be_safe() {
    let adapter = model("http://127.0.0.1:1".into());
    assert!(!format!("{:?}", adapter.endpoint).contains(KEY));
    let open = Endpoint::new("http://example.com/v1".into(), key());
    assert!(open.check().is_err_and(|why| !why.contains(KEY)));
    assert!(Secret::new("has space".into()).is_err());
}

#[test]
fn an_interrupt_stops_the_request_in_flight() {
    // A server that accepts and never answers.
    let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") else {
        return;
    };
    let base = listener
        .local_addr()
        .map(|a| format!("http://{a}"))
        .unwrap_or_default();
    let mut adapter = model(base);
    let cancels = adapter.canceller();
    let stop = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        cancels.stop(AgentId::MAIN, &[AgentId::MAIN]);
    });
    let begun = std::time::Instant::now();
    let steps = adapter.next(AgentId::MAIN, &prompt("hi"));
    let _ = stop.join();
    assert!(begun.elapsed() < std::time::Duration::from_secs(50));
    assert!(matches!(steps.last(), Some(ModelStep::Failed(text)) if text == "interrupted"));
    drop(listener);
}

#[test]
fn a_session_runs_end_to_end_and_its_journal_replays_without_asking_again() {
    let (base, seen) = serve(vec![ok(CALL), ok(TEXT)]);
    let mut adapter = model(base);
    let (mut engine, first) = Engine::new();
    let tools = MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![Canned1 {
                subject: "config",
                progress: &[],
                text: "limit = 3",
                source: "src/config.rs@abc#L1-L9",
                coverage: Coverage::Whole,
            }],
        }],
    };
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "check the limit".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut adapter,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let views = driver.settle(&mut engine, &mut ports, 200);
    let mut usage: Vec<u64> = views
        .iter()
        .filter_map(|v| match v {
            View::Usage { spent, .. } => spent.used.total,
            _ => None,
        })
        .collect();
    // Said again as each request leaves.
    usage.dedup();
    assert_eq!(usage, [240, 390], "usage accumulates per agent");
    assert!(
        views
            .iter()
            .any(|v| matches!(v, View::Text { text, .. } if text == "Café is open."))
    );
    let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
    assert_eq!(sent.len(), 2);
    let second = sent[1].split("\r\n\r\n").nth(1).unwrap_or("");
    assert!(second.contains(r#""call_id":"call_abc""#) && second.contains("limit = 3"));
    assert!(second.contains(r#""content":"check the limit""#));

    let (replayed, commands) = writfold_harness::replay::replay(journal.events.clone());
    assert_eq!(replayed.applied(), engine.applied());
    assert!(commands.iter().any(|c| matches!(
        c,
        writfold_harness::event::Command::Show(View::Usage { spent, .. }) if spent.used.total == Some(390)
    )));
    // A resumed session shows the context the last response reported (#560).
    let scene = |views: &mut dyn Iterator<Item = &View>| {
        let mut scene = writfold_harness_view::scene::Scene::default();
        views.for_each(|view| scene.apply(view));
        scene
    };
    let before = scene(&mut first.iter().filter_map(shown).chain(&views));
    let after = scene(&mut commands.iter().filter_map(shown));
    assert!(before.context(AgentId::MAIN).is_some_and(|used| used > 0));
    assert_eq!(after, before, "a replay draws the same screen (#470)");
    assert_eq!(
        seen.lock().map(|l| l.len()).unwrap_or(0),
        2,
        "replay asks nothing"
    );
    assert!(!format!("{:?}", journal.events).contains(KEY));
}

#[test]
fn the_request_is_the_same_bytes_for_the_same_releases() {
    let build = || {
        let mut adapter = model("http://127.0.0.1:1".into());
        adapter.history.release(AgentId::MAIN, &prompt("go"));
        adapter.body(AgentId::MAIN)
    };
    assert_eq!(build(), build());
    assert!(build().starts_with(r#"{"input":[{"content":"go","role":"user"}],"instructions":"#));
}

/// Two children stream at once; the operator stops one. Its request ends as
/// interrupted, and the other's finishes its request and its turn untouched
/// (#529): the flag is the agent's own.
#[test]
fn stopping_one_streaming_child_leaves_the_other_untouched() {
    let endpoint = Endpoint::new(serve_but_stick(TEXT), key());
    let cancels = std::sync::Arc::new(crate::cancels::Cancels::default());
    let (stopped, other) = (AgentId(1), AgentId(2));
    let post = |agent: AgentId, body: &'static str| {
        let (endpoint, flag) = (endpoint.clone(), cancels.flag(agent));
        std::thread::spawn(move || {
            endpoint
                .post(body, &flag)
                .map(|got| got.body.len())
                .map_err(|lost| lost.why)
        })
    };
    let (first, second) = (post(stopped, "stuck"), post(other, "fine"));
    std::thread::sleep(std::time::Duration::from_millis(100));
    cancels.stop(stopped, &[stopped]);
    let began = std::time::Instant::now();
    let first = first.join().unwrap_or(Err("panicked".to_owned()));
    assert_eq!(first, Err("interrupted".to_owned()));
    assert!(began.elapsed() < std::time::Duration::from_secs(50));
    let second = second.join().unwrap_or(Err("panicked".into()));
    assert!(second.is_ok_and(|bytes| bytes > 0));
    assert!(!cancels.flag(other).load(Ordering::Relaxed));
    cancels.settle(stopped);
    assert!(!cancels.flag(stopped).load(Ordering::Relaxed));
}

/// Every response is recorded with its counts (#883), and a record that
/// cannot be written changes no step and no byte of the request.
#[test]
fn a_response_is_recorded_and_a_broken_record_changes_nothing() {
    let dir = writfold_runtime::testdir::Dir::new("usage-adapter")
        .unwrap_or_else(|_| std::process::abort());
    let plain = dir.path().join("plain");
    std::fs::write(&plain, "x").ok();
    let good = crate::usage::Record::at(dir.path().join("usage"));
    let broken = crate::usage::Record::at(plain.join("usage"));
    let mut runs = Vec::new();
    for record in [None, Some(good.clone()), Some(broken.clone())] {
        let (base, seen) = serve(vec![ok(TEXT)]);
        let mut adapter = model(base);
        if let Some(record) = record {
            adapter.set_record(record);
        }
        let steps = adapter.next(AgentId::MAIN, &prompt("hi"));
        let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
        let body = sent[0].split("\r\n\r\n").nth(1).unwrap_or("").to_owned();
        runs.push((steps, body));
    }
    assert!(runs.iter().all(|run| *run == runs[0]));
    assert_eq!(good.failed(), None);
    assert!(broken.failed().is_some());
    let got = crate::usage::read::read(&dir.path().join("usage"), "2026-12-22");
    let sums = got.unwrap_or_default().models["test-model"].sums;
    assert_eq!((sums.requests, sums.input, sums.output), (1, 120, 30));
}
