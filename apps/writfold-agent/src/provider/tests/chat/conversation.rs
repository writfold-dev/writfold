//! The conversation as it is sent, turn after turn.
use super::*;

/// Reasoning is kept for the address, model and account that wrote it.
#[test]
fn reasoning_is_not_sent_to_another_model() {
    let (mut model, seen) = on(vec![ok(CALL), ok(TEXT)], &KIMI);
    model.next(MAIN, &prompt("go"));
    model.choose(
        MAIN,
        &ModelChoice {
            id: "k3.1-pro".into(),
            effort: None,
        },
    );
    let steps = model.next(MAIN, &[result("limit = 3")]);
    assert!(
        matches!(steps.first(), Some(ModelStep::Dropped(_))),
        "{steps:?}"
    );
    let second = &bodies(&seen)[1];
    assert!(!second.to_string().contains("The file says the limit."));
    assert_eq!(second["messages"][2]["tool_calls"][0]["id"], "read:0");
}

/// Whatever was released, in whatever order: the calls of an assistant
/// message are answered directly after it, one `tool` message each, in the
/// calls' order, and every other row is there once and in its order. The
/// same releases give the same bytes.
#[test]
fn each_call_is_answered_next_to_its_message_in_order() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut pick = move |of: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % of
    };
    for _ in 0..500 {
        let mut script = Vec::new();
        let (mut made, mut rows) = (0, 0);
        for _ in 0..pick(6) + 1 {
            let calls: Vec<u64> = (0..pick(4)).map(|n| made + n).collect();
            made += calls.len() as u64;
            let mut released = Vec::new();
            let mut owed = calls.len();
            while owed > 0 || pick(3) == 0 {
                if owed > 0 && pick(2) == 0 {
                    released.push(result("done"));
                    owed -= 1;
                } else {
                    rows += 1;
                    released.push(Released::Note {
                        source: "n".into(),
                        text: rows.to_string(),
                    });
                }
            }
            script.push((pick(2) == 0, calls, released));
        }
        let build = || {
            let mut model = speaking("http://127.0.0.1:1".into(), &KIMI);
            model.history.release(MAIN, &prompt("go"));
            for (says, calls, released) in &script {
                let calls = (calls.iter())
                    .map(|n| (format!("c{n}"), "read".into(), "{}".into()))
                    .collect();
                model
                    .history
                    .said(MAIN, if *says { "ok" } else { "" }, calls);
                model.history.release(MAIN, released);
            }
            model.body(MAIN).unwrap_or_default()
        };
        let body = build();
        assert_eq!(body, build());
        let sent: Value = serde_json::from_str(&body).unwrap_or_default();
        let mut due = std::collections::VecDeque::new();
        let (mut answered, mut notes) = (0, Vec::new());
        for message in sent["messages"].as_array().into_iter().flatten() {
            match message["role"].as_str() {
                Some("tool") => {
                    assert_eq!(message["tool_call_id"].as_str(), due.pop_front().as_deref());
                    answered += 1;
                }
                role => {
                    assert!(
                        due.is_empty(),
                        "{role:?} between a call and its result: {body}"
                    );
                    due.extend(
                        (message["tool_calls"].as_array().into_iter().flatten())
                            .filter_map(|call| call["id"].as_str().map(str::to_owned)),
                    );
                    let note = message["content"]
                        .as_str()
                        .and_then(|c| c.strip_prefix("[n] "));
                    notes.extend(note.and_then(|n| n.parse::<u64>().ok()));
                }
            }
        }
        assert!(due.is_empty());
        assert_eq!(answered, made);
        assert_eq!(notes, (1..=rows).collect::<Vec<u64>>());
    }
}

#[test]
fn a_summary_is_asked_for_with_no_tools() {
    let (mut model, seen) = on(vec![ok(TEXT)], &ZAI);
    model.history.release(MAIN, &prompt("go"));
    model.history.said(MAIN, "one", Vec::new());
    model.history.release(MAIN, &prompt("again"));
    assert!(matches!(
        model.history.items(MAIN).first(),
        Some(Item::Prompt(_))
    ));
    let bytes = model.digest_request(MAIN, 1, "").unwrap_or_default();
    let digest = model.digest(MAIN, &bytes);
    assert_eq!(digest.text.as_deref(), Ok("Café is open."));
    let sent = bodies(&seen).remove(0);
    assert!(sent.get("tools").is_none());
    assert_eq!(sent["messages"][0]["role"], "system");
    assert_eq!(sent["reasoning_effort"], "low");
}

/// What the engine decides does not depend on the wire: a session with a
/// stop rule that is never met, over each form, leaves the same events but
/// for the kept items and the counts, and asks the policy the same things.
#[test]
fn a_session_under_policy_runs_the_same_over_both_wires() {
    let run = |mut model: Adapter| {
        let tools = MockTools {
            tools: vec![Canned {
                name: "read",
                kind: Kind::Read,
                replies: vec![Said {
                    subject: "config",
                    progress: &[],
                    text: "limit = 3",
                    source: "src/config.rs@abc#L1-L9",
                    coverage: Coverage::Whole,
                }],
            }],
        };
        let mut policy = MockPolicy::default();
        policy.owed.push(Owed {
            site: Site::Stop,
            agent: None,
            kind: None,
            subject: "",
            until: "never done",
            reason: "a gate is owed",
            fix: "run the gate",
            rule: None,
        });
        let (mut engine, _) = Engine::new();
        let (mut journal, mut driver) = (MemoryJournal::default(), Driver::default());
        driver.push(Event::Prompt {
            agent: MAIN,
            text: "check the limit".into(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        driver.settle(&mut engine, &mut ports, 200);
        let kept: Vec<Event> = (journal.events.into_iter())
            .filter(|event| !matches!(event, Event::ModelItems { .. } | Event::ModelUsage { .. }))
            .collect();
        (kept, policy.asked)
    };
    let responses = {
        let (base, _) = serve(vec![
            ok(crate::provider::tests::CALL),
            ok(crate::provider::tests::TEXT),
            ok(crate::provider::tests::TEXT),
        ]);
        let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
        run(Adapter::new(Endpoint::new(base, key), "test-model".into()))
    };
    let chat = run(on(vec![ok(CALL), ok(TEXT), ok(TEXT)], &KIMI).0);
    assert!(chat.0.len() > 4);
    assert_eq!(chat, responses);
}
