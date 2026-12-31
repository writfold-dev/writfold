//! End-to-end multi-provider child tests (#1125):
//! - Loopback parent on OpenAI + child on Kimi: each key reaches its own host
//!   only; journal names each agent's model in full.
//! - Spent child provider (HTTP 429) fails once, is never retried, is never
//!   moved to the parent's provider, and returns unspent reservation.
//! - Unsigned provider child models are omitted with one startup note.
use super::chat::{TestResult, chat_text_sse};
use super::loopback::{Reply, ok, serve};
use super::multi_provider::{KIMI_KEY, OPENAI_KEY, kimi_endpoint, openai_endpoint};
use super::*;
use crate::provider::OpenAi;
use writfold_harness::{
    children::{Listed, Told},
    drive::{Driver, Ports},
    engine::Engine,
    event::{Answer, Event, ModelChoice, View},
    id::{AgentId, RequestId},
    mock::{MemoryJournal, MockPolicy, MockTools},
};

const SPAWN_KIMI_SSE: &str = concat!(
    "event: response.output_item.done\n",
    "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"id\":\"fc_sp\",\"call_id\":\"call_sp\",\"name\":\"spawn\",\"arguments\":\"{\\\"name\\\":\\\"scout\\\",\\\"prompt\\\":\\\"check files\\\",\\\"model\\\":\\\"kimi/k3.1-pro\\\"}\"}}\n\n",
    "event: response.completed\n",
    "data: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"input_tokens\":40,\"output_tokens\":10,\"total_tokens\":50}}}\n\n",
);

fn two_provider_told() -> Told {
    Told {
        session: ModelChoice {
            id: "openai/gpt-6.3-astra".into(),
            effort: None,
        },
        operator: vec![Listed {
            id: "kimi/k3.1-pro".into(),
            ..Listed::default()
        }],
        providers: vec!["openai".into(), "kimi".into()],
        provider_names: vec![
            ("openai".into(), "OpenAI".into()),
            ("kimi".into(), "Kimi Code".into()),
        ],
        ..Told::default()
    }
}

fn push_start(driver: &mut Driver) {
    driver.push(Event::Children(Box::new(two_provider_told())));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "spawn scout on kimi".into(),
        blocks: Vec::new(),
    });
}

fn assert_isolated(oa_reqs: &[String], kimi_reqs: &[String]) {
    for r in oa_reqs {
        assert!(r.contains(OPENAI_KEY) && !r.contains(KIMI_KEY));
    }
    for r in kimi_reqs {
        assert!(r.contains(KIMI_KEY) && !r.contains(OPENAI_KEY));
    }
}

#[test]
fn loopback_parent_on_openai_child_on_kimi_isolates_keys_and_journals_full_names() -> TestResult {
    let (oa_base, oa_seen) = serve(vec![ok(SPAWN_KIMI_SSE), ok(TEXT)]);
    let (kimi_base, kimi_seen) = serve(vec![ok(&chat_text_sse(&["Kimi child report."], None))]);

    let mut model = OpenAi::new(
        openai_endpoint(oa_base, OPENAI_KEY)?,
        "gpt-6.3-astra".to_owned(),
    );
    model.add_provider_endpoint("kimi", kimi_endpoint(kimi_base, KIMI_KEY)?);

    let (mut engine, _) = Engine::new();
    let (mut policy, tools, mut journal, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        MemoryJournal::default(),
        Driver::default(),
    );
    push_start(&mut driver);
    let views1 = driver.settle(
        &mut engine,
        &mut Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        },
        1_000,
    );
    let (req_id, digest): (RequestId, String) = views1
        .iter()
        .find_map(|v| match v {
            View::Asked {
                request, detail, ..
            } if detail.send_provider().is_some() => Some((*request, detail.digest.clone())),
            _ => None,
        })
        .ok_or("expected cross-provider approval box")?;

    driver.push(Event::OperatorAnswer {
        request: req_id,
        answer: Answer::Once,
        words: 0,
        said: None,
        folders: false,
        digest,
    });
    let views2 = driver.settle(
        &mut engine,
        &mut Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        },
        1_000,
    );
    assert!(
        views2
            .iter()
            .any(|v| matches!(v, View::AgentAdded { name, .. } if name == "scout")),
        "{views2:?}"
    );
    assert!(
        views2.iter().any(|v| matches!(
            v,
            View::AgentModel { choice, .. } if choice.id == "kimi/k3.1-pro"
        )),
        "{views2:?}"
    );

    let oa_reqs = oa_seen.lock().map_err(|e| e.to_string())?;
    let kimi_reqs = kimi_seen.lock().map_err(|e| e.to_string())?;
    assert_eq!((oa_reqs.len(), kimi_reqs.len()), (2, 1));
    assert_isolated(&oa_reqs, &kimi_reqs);
    assert!(journal.events.iter().any(|e| matches!(
        e,
        Event::Children(told) if told.operator.iter().any(|l| l.id == "kimi/k3.1-pro")
    )));
    Ok(())
}

#[test]
fn spent_child_provider_429_fails_once_never_retries_and_never_moves_to_parent() -> TestResult {
    let (oa_base, oa_seen) = serve(vec![ok(SPAWN_KIMI_SSE), ok(TEXT)]);
    let (kimi_base, kimi_seen) = serve(vec![
        Reply {
            status: 429,
            head: String::new(),
            body: br#"{"error":{"message":"5-hour quota spent, resets at 18:00 UTC"}}"#.to_vec(),
        },
        ok(&chat_text_sse(&["must never retry"], None)),
    ]);

    let mut model = OpenAi::new(
        openai_endpoint(oa_base, OPENAI_KEY)?,
        "gpt-6.3-astra".to_owned(),
    );
    model.add_provider_endpoint("kimi", kimi_endpoint(kimi_base, KIMI_KEY)?);

    let (mut engine, _) = Engine::new();
    engine.allow_provider("kimi");
    let (mut policy, tools, mut journal, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        MemoryJournal::default(),
        Driver::default(),
    );
    push_start(&mut driver);
    let views = driver.settle(
        &mut engine,
        &mut Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        },
        1_000,
    );

    assert_eq!(kimi_seen.lock().map_err(|e| e.to_string())?.len(), 1);
    let oa_reqs = oa_seen.lock().map_err(|e| e.to_string())?;
    assert_eq!(oa_reqs.len(), 2);
    let failed_reason = views.iter().find_map(|v| match v {
        View::RequestFailed { agent, reason, .. } if *agent != AgentId::MAIN => {
            Some(reason.clone())
        }
        _ => None,
    });
    assert!(
        failed_reason
            .as_deref()
            .is_some_and(|r| r.contains("Kimi Code") && r.contains("5-hour quota spent")),
        "{failed_reason:?}"
    );
    assert!(
        oa_reqs[1].contains("read agent:main/scout"),
        "parent's second request should receive read agent:main/scout"
    );
    Ok(())
}

#[test]
fn unsigned_provider_child_models_are_filtered_with_one_startup_note() -> TestResult {
    let mut told = Told {
        session: ModelChoice {
            id: "openai/gpt-6.3-astra".into(),
            effort: None,
        },
        operator: vec![
            Listed {
                id: "openai/gpt-6.2-sol".into(),
                ..Listed::default()
            },
            Listed {
                id: "kimi/k3.1-pro".into(),
                ..Listed::default()
            },
        ],
        providers: vec!["openai".into(), "kimi".into()],
        provider_names: vec![
            ("openai".into(), "OpenAI".into()),
            ("kimi".into(), "Kimi Code".into()),
        ],
        ..Told::default()
    };
    let note = crate::child_models::filter_unsigned(&mut told, &["openai".into()])
        .ok_or("expected one-row note for unsigned provider")?;
    assert_eq!(told.operator.len(), 1);
    assert_eq!(told.operator[0].id, "openai/gpt-6.2-sol");
    assert!(
        note.contains("kimi/k3.1-pro") && note.contains("Kimi Code") && note.contains("/login"),
        "{note}"
    );
    Ok(())
}
