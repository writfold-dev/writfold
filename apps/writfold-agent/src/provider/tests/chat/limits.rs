//! What a request may ask, and which limits are asked again.
use super::*;

fn refused(status: u16, head: &str, body: &str) -> Reply {
    Reply {
        status,
        head: head.to_owned(),
        body: body.as_bytes().to_vec(),
    }
}

/// A 429 is asked again only when its provider documents it as passing, and
/// every other one is final with the provider's words.
#[test]
fn only_a_documented_passing_limit_is_asked_again() {
    let kimi =
        |kind: &str, said: &str| json!({"error": {"type": kind, "message": said}}).to_string();
    let zai =
        |code: &str, said: &str| json!({"error": {"code": code, "message": said}}).to_string();
    let cases: [(&'static Chat, u16, String, usize); 7] = [
        (
            &KIMI,
            429,
            kimi(
                "rate_limit_reached_error",
                "Organization-level concurrency limit reached",
            ),
            2,
        ),
        (
            &KIMI,
            429,
            kimi(
                "rate_limit_reached_error",
                "Organization-level TPD limit reached",
            ),
            1,
        ),
        (
            &KIMI,
            429,
            kimi(
                "exceeded_current_quota_error",
                "Token quota is insufficient",
            ),
            1,
        ),
        (&KIMI, 429, kimi("a_new_error", "Something else"), 1),
        (&ZAI, 429, zai("1302", "Rate limit reached for requests"), 2),
        (&ZAI, 429, zai("1308", "Usage limit reached for 5 hour"), 1),
        (
            &KIMI,
            401,
            kimi("invalid_authentication_error", "Invalid Authentication"),
            1,
        ),
    ];
    for (facts, status, body, requests) in cases {
        let first = refused(status, "Retry-After: 0\r\n", &body);
        let (mut model, seen) = on(vec![first, ok(TEXT)], facts);
        let steps = model.next(MAIN, &prompt("hi"));
        assert_eq!(count(&seen), requests, "{body}");
        if requests == 2 {
            assert_eq!(steps.last(), Some(&ModelStep::Done), "{body}");
        } else {
            let said = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let said = said["error"]["message"].as_str().unwrap_or("?").to_owned();
            assert!(
                matches!(steps.last(), Some(ModelStep::Failed(why))
                    if why.contains(&said) && why.contains(&status.to_string())),
                "{steps:?}"
            );
        }
    }
}

#[test]
fn an_interrupt_ends_the_wait_to_ask_again() {
    let body = json!({"error": {"code": "1305", "message": "overloaded"}}).to_string();
    let first = refused(429, "Retry-After: 30\r\n", &body);
    let (mut model, seen) = on(vec![first, ok(TEXT)], &ZAI);
    let cancels = model.canceller();
    let stop = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        cancels.stop(MAIN, &[MAIN]);
    });
    let begun = std::time::Instant::now();
    let steps = model.next(MAIN, &prompt("hi"));
    let _ = stop.join();
    assert!(begun.elapsed() < std::time::Duration::from_secs(20));
    assert!(matches!(steps.last(), Some(ModelStep::Failed(why)) if why == "interrupted"));
    assert_eq!(count(&seen), 1);
}

#[test]
fn a_request_says_what_its_providers_row_says_and_no_more() {
    let (mut kimi, seen) = on(vec![ok(TEXT)], &KIMI);
    kimi.effort = Some("high".into());
    kimi.brief("the project's rules");
    kimi.next(MAIN, &prompt("hi"));
    let sent = bodies(&seen).remove(0);
    assert_eq!(sent["model"], "k3");
    assert_eq!(sent["reasoning_effort"], "high");
    assert_eq!(sent["stream_options"], json!({"include_usage": true}));
    assert!(sent.get("tool_stream").is_none() && sent.get("thinking").is_none());
    assert_eq!(sent["messages"][1]["content"], "the project's rules");
    let first = &sent["tools"][0];
    assert_eq!(first["type"], "function");
    assert_eq!(first["function"]["name"], "read");
    assert!(first["function"]["parameters"]["properties"]["path"].is_object());

    let (mut zai, seen) = on(vec![ok(TEXT)], &ZAI);
    zai.next(MAIN, &prompt("hi"));
    let sent = bodies(&seen).remove(0);
    assert_eq!(sent["tool_stream"], true);
    assert_eq!(
        sent["thinking"],
        json!({"type": "enabled", "clear_thinking": false})
    );
    assert!(sent.get("stream_options").is_none() && sent.get("reasoning_effort").is_none());
}

#[test]
fn an_effort_the_model_does_not_take_sends_nothing() {
    let (mut model, seen) = on(vec![ok(TEXT)], &KIMI);
    model.effort = Some("medium".into());
    let steps = model.next(MAIN, &prompt("hi"));
    assert!(matches!(steps.last(), Some(ModelStep::Failed(why))
        if why == "k3 does not take effort `medium`; it takes low, high, max"));
    model.choose(
        MAIN,
        &ModelChoice {
            id: "kimi-for-coding-highspeed".into(),
            effort: Some("high".into()),
        },
    );
    let steps = model.next(MAIN, &[]);
    assert!(matches!(steps.last(), Some(ModelStep::Failed(why))
        if why.contains("takes no effort setting")));
    assert_eq!(count(&seen), 0);
}

/// The wait before a request is sent again is said, and its end.
#[test]
fn the_wait_to_ask_again_is_said() {
    let body = json!({"error": {"code": "1302", "message": "Rate limit reached"}}).to_string();
    let first = refused(429, "Retry-After: 1\r\n", &body);
    let (mut model, _) = on(vec![first, ok(TEXT)], &ZAI);
    let waits = Arc::new(Mutex::new(Vec::new()));
    let log = waits.clone();
    model.set_live(Arc::new(move |_, heard| {
        if let (Heard::Resting(seconds), Ok(mut all)) = (heard, log.lock()) {
            all.push(seconds);
        }
    }));
    let steps = model.next(MAIN, &prompt("hi"));
    assert_eq!(steps.last(), Some(&ModelStep::Done));
    assert_eq!(
        waits.lock().map(|all| all.clone()).unwrap_or_default(),
        [1, 0]
    );
}

#[test]
fn no_request_is_built_with_an_effort_the_model_does_not_take() {
    let (mut model, _) = on(Vec::new(), &KIMI);
    model.effort = Some("medium".into());
    model.history.release(MAIN, &prompt("go"));
    assert!(model.body(MAIN).is_err_and(|why| why.contains("`medium`")));
}
