//! A child's model (#975): chosen once, at its start, from the spawn, its
//! profile, the session and the operator's list.
use crate::children::{Listed, Takes, Told};
use crate::engine::Engine;
use crate::engine::tests::ask::answer;
use crate::engine::tests::batch::started;
use crate::engine::tests::fleet::{settle, spawn_wanted};
use crate::engine::tests::lent::{boxed, judged};
use crate::event::{Answer, Command, Event, Mode, ModelChoice, View};
use crate::id::AgentId;

fn choice(id: &str) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        effort: None,
    }
}

fn told() -> Told {
    let listed = |id: &str| Listed {
        id: id.into(),
        ..Listed::default()
    };
    Told {
        session: choice("big"),
        operator: vec![listed("small")],
        ..Told::default()
    }
}

fn engine() -> Engine {
    let mut engine = started();
    engine.step(Event::Children(Box::new(told())));
    engine
}

fn spawn(engine: &mut Engine, args: &str) -> (String, Vec<AgentId>, Vec<(AgentId, String)>) {
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted("scout", args)],
    });
    let (shown, kids) = settle(engine, first);
    let used = shown
        .iter()
        .filter_map(|command| match command {
            Command::Use { agent, choice } => Some((*agent, choice.id.clone())),
            _ => None,
        })
        .collect();
    let said = format!("{shown:?} {:?}", engine.agents[&AgentId::MAIN].released);
    (said, kids, used)
}

#[test]
fn a_child_is_named_its_model_at_its_start() {
    let mut engine = engine();
    let (said, kids, used) = spawn(&mut engine, r#"{"task":"look","model":"small"}"#);
    assert_eq!(used, [(kids[0], "small".to_owned())]);
    assert!(
        said.contains("model=small effort=default source=spawn"),
        "{said}"
    );
}

#[test]
fn a_child_that_names_none_takes_what_model_chose_last() {
    let mut engine = engine();
    engine.step(Event::Model(choice("other")));
    let (_, kids, used) = spawn(&mut engine, "look");
    assert_eq!(used, [(kids[0], "other".to_owned())]);
}

const HUGE: &str = r#"{"task":"look","model":"huge"}"#;

/// Ask for the child, and answer its box yes, keeping the model or not.
fn asked_then_yes(engine: &mut Engine, keep: bool) -> (String, Vec<AgentId>) {
    let first = judged(engine, AgentId::MAIN, spawn_wanted("scout", HUGE));
    let Some((detail, form)) = boxed(&first) else {
        return (format!("{first:?}"), Vec::new());
    };
    let said = format!("{} {} {form}", detail.does, detail.asks.join("; "));
    let request = engine.next_request;
    let mut yes = answer(engine, request, Answer::Once);
    if let Event::OperatorAnswer { folders, .. } = &mut yes {
        *folders = keep;
    }
    let out = engine.step(yes);
    let (all, _) = settle(engine, out);
    let kids = (all.iter())
        .filter_map(|command| match command {
            Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
            _ => None,
        })
        .collect();
    (said, kids)
}

/// A model on no list is asked about, naming it and its effort; a yes starts
/// the child once, and keeping it lists it (#1350).
#[test]
fn a_model_on_no_list_is_asked_about() {
    for keep in [false, true] {
        let mut engine = engine();
        let (said, kids) = asked_then_yes(&mut engine, keep);
        assert!(
            said.starts_with("start a child on a model on no list the model huge, effort default,"),
            "{said}"
        );
        assert_eq!(kids.len(), 1, "{said}");
        let listed = (engine.children.as_ref())
            .is_some_and(|told| told.operator.iter().any(|one| one.id == "huge"));
        assert_eq!(listed, keep);
    }
}

/// In open it is held; a project's list without it refuses in any mode.
#[test]
fn a_model_on_no_list_is_held_in_open_and_a_projects_list_refuses_it() {
    let mut open = engine().with_standings(Default::default());
    open.mode = Some(Mode::Open);
    let (_, kids, used) = spawn(&mut open, HUGE);
    assert_eq!(used, [(kids[0], "huge".to_owned())]);
    let mut theirs = started();
    theirs.step(Event::Children(Box::new(Told {
        project: Some(Vec::new()),
        ..told()
    })));
    theirs.mode = Some(Mode::Open);
    let (said, kids, _) = spawn(&mut theirs, HUGE);
    assert!(kids.is_empty(), "{said}");
}

#[test]
fn a_refused_model_starts_no_child_and_takes_no_budget() {
    let mut engine = engine();
    engine.no_operator = true;
    let before = engine.agents[&AgentId::MAIN].budget;
    let (said, kids, used) = spawn(&mut engine, HUGE);
    assert!(kids.is_empty() && used.is_empty(), "{kids:?} {used:?}");
    assert!(
        said.contains("refused at subagent-start: the model huge"),
        "{said}"
    );
    // One request less: the parent's own next one, and nothing for a child.
    let after = engine.agents[&AgentId::MAIN].budget;
    assert_eq!((after.fuel + 1, after.reserved), (before.fuel, 0));
}

#[test]
fn a_childs_refused_request_is_its_report_with_the_providers_words() {
    let mut engine = engine();
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted("scout", r#"{"task":"look","model":"small"}"#)],
    });
    let (_, kids) = settle(&mut engine, first);
    let mut shown = engine.step(Event::ModelFailed {
        agent: kids[0],
        reason: "no such model on your plan".into(),
    });
    let counted = engine.step(Event::Counted {
        agent: kids[0],
        tally: Default::default(),
    });
    shown.extend(settle(&mut engine, counted).0);
    let said = format!("{shown:?} {:?}", engine.agents[&AgentId::MAIN].released);
    assert!(
        said.contains("its model request failed: no such model on your plan"),
        "{said}"
    );
    assert!(!said.contains("stopped by the operator"), "{said}");
}

#[test]
fn a_request_is_counted_after_the_view_hears_its_model() {
    let mut engine = engine();
    engine.step(Event::Model(choice("other")));
    // The parent's next request follows its child's report.
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted("scout", "look")],
    });
    let (_, kids) = settle(&mut engine, first);
    let failed = engine.step(Event::ModelFailed {
        agent: kids[0],
        reason: "gone".into(),
    });
    let (mut all, _) = settle(&mut engine, failed);
    let counted = engine.step(Event::Counted {
        agent: kids[0],
        tally: Default::default(),
    });
    all.extend(settle(&mut engine, counted).0);
    let at = |wanted: fn(&View) -> bool| {
        all.iter()
            .position(|command| matches!(command, Command::Show(view) if wanted(view)))
    };
    let said = at(|view| {
        matches!(
            view,
            View::AgentModel {
                agent: AgentId::MAIN,
                ..
            }
        )
    });
    let counted = at(|view| {
        matches!(
            view,
            View::Usage {
                agent: AgentId::MAIN,
                ..
            }
        )
    });
    assert!(
        said.is_some() && said < counted,
        "{said:?} {counted:?}: {all:?}"
    );
}

#[test]
fn a_changed_list_is_read_with_the_next_request_and_an_unchanged_one_is_not() {
    let mut engine = engine();
    let notes = |engine: &Engine| format!("{:?}", engine.agents[&AgentId::MAIN].released);
    engine.step(Event::Children(Box::new(told())));
    assert!(
        !notes(&engine).contains("A CHILD MAY"),
        "{}",
        notes(&engine)
    );
    let mut more = told();
    more.operator.push(Listed {
        id: "added".into(),
        ..Listed::default()
    });
    more.takes.push(Takes {
        id: "added".into(),
        efforts: vec!["low".into()],
    });
    engine.step(Event::Children(Box::new(more)));
    assert!(
        notes(&engine).contains("- added (efforts"),
        "{}",
        notes(&engine)
    );
    engine.step(Event::Children(Box::new(Told {
        session: choice("big"),
        ..Told::default()
    })));
    assert!(
        notes(&engine).contains("your own model only"),
        "{}",
        notes(&engine)
    );
}

/// Among providers (#1119) a request names the model in full, and screens and
/// the agent read the session's own bare.
#[test]
fn a_name_is_full_to_the_adapter_and_bare_on_screen() {
    let providers = vec!["openai".to_owned(), "acme".to_owned()];
    let told = Told {
        session: choice("openai/big"),
        operator: vec![
            Listed {
                id: "openai/small".into(),
                ..Listed::default()
            },
            Listed {
                id: "acme/large".into(),
                ..Listed::default()
            },
        ],
        providers,
        ..told()
    };
    for (named, full, shown) in [
        ("small", "openai/small", "small"),
        ("openai/small", "openai/small", "small"),
        ("acme/large", "acme/large", "acme/large"),
    ] {
        let mut engine = started();
        engine.allow_provider("acme");
        engine.step(Event::Children(Box::new(told.clone())));
        let args = format!(r#"{{"task":"look","model":"{named}"}}"#);
        let (said, kids, used) = spawn(&mut engine, &args);
        assert_eq!(used, [(kids[0], full.to_owned())]);
        assert!(said.contains(&format!("model={shown} effort")), "{said}");
    }
    let mut engine = started();
    engine.step(Event::Children(Box::new(told.clone())));
    let out = engine.step(Event::Model(choice("other")));
    assert!(
        out.iter().any(|command| matches!(command,
            Command::Use { choice, .. } if choice.id == "openai/other")),
        "{out:?}"
    );
    assert!(
        out.iter().any(|command| matches!(command,
            Command::Show(View::Model(choice)) if choice.id == "other")),
        "{out:?}"
    );
    let (said, kids, _) = spawn(&mut engine, r#"{"task":"look","model":"acmee/large"}"#);
    assert!(
        kids.is_empty() && said.contains("did you mean acme/large?"),
        "{said}"
    );
}

/// `/effort` is `Event::Model`: a child started afterwards runs at the new
/// effort, and one that runs keeps what its spawn reported.
#[test]
fn a_child_takes_the_effort_set_before_its_start_and_a_running_one_keeps_its_own() {
    let at = |word: &str| ModelChoice {
        effort: Some(word.into()),
        ..choice("big")
    };
    let used = |shown: &[Command]| -> Vec<(AgentId, Option<String>)> {
        (shown.iter())
            .filter_map(|command| match command {
                Command::Use { agent, choice } => Some((*agent, choice.effort.clone())),
                _ => None,
            })
            .collect()
    };
    let mut engine = engine();
    engine.step(Event::Model(at("low")));
    let spawn = |engine: &mut Engine| {
        let first = engine.step(Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn_wanted("scout", "look")],
        });
        settle(engine, first)
    };
    let (shown, kids) = spawn(&mut engine);
    assert_eq!(used(&shown), [(kids[0], Some("low".to_owned()))]);
    let changed = engine.step(Event::Model(at("high")));
    assert_eq!(used(&changed), [(AgentId::MAIN, Some("high".to_owned()))]);
}

#[path = "models/providers.rs"]
mod providers;
