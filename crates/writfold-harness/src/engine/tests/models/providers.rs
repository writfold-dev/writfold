//! Cross-provider child spawn tests (#1125).
use super::*;

/// #1125: a child spawn on a provider outside the allowed set raises the
/// consent box; No refuses with the allowed providers and costs no request;
/// Yes allows it for this session only (a fresh session asks again).
#[test]
fn cross_provider_child_asks_and_no_refuses_without_starting() -> Result<(), String> {
    let told = Told {
        session: choice("openai/big"),
        operator: vec![Listed {
            id: "kimi/k3.2-flash".into(),
            ..Listed::default()
        }],
        providers: vec!["openai".into(), "kimi".into()],
        provider_names: vec![
            ("openai".into(), "OpenAI".into()),
            ("kimi".into(), "Kimi Code".into()),
        ],
        ..Told::default()
    };
    let args = r#"{"task":"search files","model":"kimi/k3.2-flash"}"#;

    // 1) No refuses the spawn with the allowed providers and starts no child.
    let mut engine = started();
    engine.step(Event::Children(Box::new(told.clone())));
    let before = engine.agents[&AgentId::MAIN].budget;
    let first = judged(&mut engine, AgentId::MAIN, spawn_wanted("scout", args));
    let (detail, _) = boxed(&first).ok_or_else(|| format!("expected consent box: {first:?}"))?;
    assert!(
        detail
            .asks
            .iter()
            .any(|row| row.contains("Kimi Code would receive what this child reads")),
        "{detail:?}"
    );
    let sp = detail
        .send_provider()
        .ok_or_else(|| format!("send_provider set: {detail:?}"))?;
    assert_eq!(sp.id, "kimi");
    assert_eq!(sp.name, "Kimi Code");
    assert_eq!(sp.model, "kimi/k3.2-flash");
    let no = answer(&engine, engine.next_request, Answer::Refuse);
    let out = engine.step(no);
    let (all, kids) = settle(&mut engine, out);
    assert!(kids.is_empty(), "{all:?}");
    let refused_text = format!("{all:?} {:?}", engine.agents[&AgentId::MAIN].released);
    assert!(
        refused_text.contains("allowed providers: openai"),
        "{refused_text}"
    );
    let after = engine.agents[&AgentId::MAIN].budget;
    assert_eq!(after.reserved, 0);
    assert_eq!(after.fuel + 1, before.fuel);

    // 2) Yes allows it for this session (starts child and second spawn does not ask again).
    let mut engine = started();
    engine.step(Event::Children(Box::new(told.clone())));
    let first = judged(&mut engine, AgentId::MAIN, spawn_wanted("scout", args));
    assert!(boxed(&first).is_some());
    let yes = answer(&engine, engine.next_request, Answer::Once);
    let out = engine.step(yes);
    let (all, _) = settle(&mut engine, out);
    let kids: Vec<AgentId> = all
        .iter()
        .filter_map(|command| match command {
            Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
            _ => None,
        })
        .collect();
    assert_eq!(kids.len(), 1, "{all:?}");
    assert!(engine.allowed_providers().contains(&"kimi".to_owned()));

    // A second session starts fresh: session-only approval is NOT kept.
    let mut fresh = started();
    fresh.step(Event::Children(Box::new(told)));
    let first = judged(&mut fresh, AgentId::MAIN, spawn_wanted("scout", args));
    assert!(boxed(&first).is_some(), "fresh session must ask again");
    Ok(())
}

/// #1125: with no operator, a spawn on an unallowed provider is refused
/// cleanly and no child is started or request sent.
#[test]
fn cross_provider_child_with_no_operator_is_refused() {
    let told = Told {
        session: choice("openai/big"),
        operator: vec![Listed {
            id: "kimi/k3.2-flash".into(),
            ..Listed::default()
        }],
        providers: vec!["openai".into(), "kimi".into()],
        provider_names: vec![
            ("openai".into(), "OpenAI".into()),
            ("kimi".into(), "Kimi Code".into()),
        ],
        ..Told::default()
    };
    let mut engine = started();
    engine.no_operator = true;
    engine.step(Event::Children(Box::new(told)));
    let (said, kids, used) = spawn(
        &mut engine,
        r#"{"task":"search","model":"kimi/k3.2-flash"}"#,
    );
    assert!(kids.is_empty() && used.is_empty(), "{said}");
    assert!(said.contains("not allowed here"), "{said}");
    assert!(said.contains("allowed providers: openai"), "{said}");
}

/// #1125: a child whose provider hits 429/limit fails once, returns its
/// unspent reservation to the parent, names `read agent:...`, and is not moved.
#[test]
fn spent_provider_child_fails_once_returns_reservation_and_names_read_agent() {
    let mut engine = started();
    engine.allow_provider("kimi");
    engine.step(Event::Children(Box::new(Told {
        session: choice("openai/big"),
        operator: vec![Listed {
            id: "kimi/k3.2-flash".into(),
            ..Listed::default()
        }],
        providers: vec!["openai".into(), "kimi".into()],
        ..Told::default()
    })));
    let fuel_before_spawn = engine.agents[&AgentId::MAIN].budget.fuel;
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted(
            "scout",
            r#"{"task":"search","model":"kimi/k3.2-flash","requests":10}"#,
        )],
    });
    let (_, kids) = settle(&mut engine, first);
    assert_eq!(kids.len(), 1);
    let kid = kids[0];
    assert_eq!(engine.agents[&AgentId::MAIN].budget.reserved, 10);

    let failed = engine.step(Event::ModelFailed {
        agent: kid,
        reason: "Kimi Code's 5-hour limit was reached (429); resets 16:15".into(),
    });
    let mut all = settle(&mut engine, failed).0;
    let counted = engine.step(Event::Counted {
        agent: kid,
        tally: Default::default(),
    });
    all.extend(settle(&mut engine, counted).0);
    assert_eq!(engine.agents[&AgentId::MAIN].budget.reserved, 0);
    assert!(engine.agents[&AgentId::MAIN].budget.fuel >= fuel_before_spawn - 3);
    let said = format!("{all:?} {:?}", engine.agents[&AgentId::MAIN].released);
    assert!(
        said.contains("Kimi Code's 5-hour limit was reached"),
        "{said}"
    );
    assert!(said.contains("read agent:main/scout"), "{said}");
}

/// #1125: a grandchild's set of models and providers never grows beyond what
/// is already allowed (a child cannot widen providers even by raising a box).
#[test]
fn grandchild_cannot_widen_models_or_providers() {
    let mut engine = started();
    engine.step(Event::Children(Box::new(Told {
        session: choice("openai/big"),
        operator: vec![
            Listed {
                id: "openai/small".into(),
                ..Listed::default()
            },
            Listed {
                id: "kimi/k3.2-flash".into(),
                ..Listed::default()
            },
        ],
        providers: vec!["openai".into(), "kimi".into()],
        provider_names: vec![
            ("openai".into(), "OpenAI".into()),
            ("kimi".into(), "Kimi Code".into()),
        ],
        ..Told::default()
    })));
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted(
            "lead",
            r#"{"task":"delegate","model":"openai/small","askable":["spawn"]}"#,
        )],
    });
    let (_, kids) = settle(&mut engine, first);
    let child = kids[0];
    let out = engine.step(Event::ModelCalls {
        agent: child,
        calls: vec![spawn_wanted(
            "grand",
            r#"{"task":"peek","model":"kimi/k3.2-flash"}"#,
        )],
    });
    let (all, grandkids) = settle(&mut engine, out);
    assert!(grandkids.is_empty(), "grandchild must not start: {all:?}");
    assert!(
        engine.asks.is_empty(),
        "child must not raise a provider-widening box"
    );
    let said = format!("{all:?} {:?}", engine.agents[&child].released);
    assert!(said.contains("not allowed here"), "{said}");
}
