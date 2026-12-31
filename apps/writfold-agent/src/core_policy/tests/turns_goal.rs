//! Whole turns through the engine with Core's policy and a scripted model
//! (#1600): early ends, the claim and the operator's pick, the journal.
use super::*;
use crate::{
    goal::{Happened, How, claim},
    journal::FileJournal,
};
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, Released, View},
    id::RequestId,
    mock::{MockTools, ScriptedModel},
    port::ModelStep,
    question::Choice,
};
use writfold_harness_view::goal::{REFUSAL, Stated};

fn says(text: &str) -> Vec<ModelStep> {
    vec![ModelStep::Text(text.into()), ModelStep::Done]
}

fn claims() -> Vec<ModelStep> {
    let asked = ModelStep::Call {
        tool: "ask".into(),
        kind: Kind::Ask,
        subject: "all are merged".into(),
        args: claim("all are merged").encode(),
    };
    vec![asked, ModelStep::Done]
}

struct Session {
    policy: CorePolicy,
    driver: Driver,
    engine: Engine,
    model: ScriptedModel,
    journal: FileJournal,
}

impl Session {
    fn open(at: &Path, script: Vec<Vec<ModelStep>>) -> TestResult<Session> {
        let policy = CorePolicy::open(at, at, "s1", None)?;
        let (mut journal, _) =
            FileJournal::open(&at.join(".git/goal.jsonl")).map_err(|why| why.to_string())?;
        journal.hears(policy.goal.clone());
        let mut model = ScriptedModel::default();
        model.script(AgentId::MAIN, script);
        let (engine, _) = Engine::new();
        Ok(Session {
            policy,
            driver: Driver::default(),
            engine,
            model,
            journal,
        })
    }

    fn after(&mut self, event: Event) -> Vec<View> {
        self.driver.push(event);
        let tools = MockTools { tools: vec![] };
        let mut ports = Ports {
            model: &mut self.model,
            policy: &mut self.policy,
            tools: &tools,
            journal: Some(&mut self.journal),
        };
        self.driver.settle(&mut self.engine, &mut ports, 400)
    }

    fn prompt(&mut self, text: &str) -> Vec<View> {
        self.after(Event::Prompt {
            agent: AgentId::MAIN,
            text: text.into(),
            blocks: Vec::new(),
        })
    }

    fn told(&self) -> String {
        format!("{:?}", self.model.seen)
    }
}

fn asked(views: &[View]) -> TestResult<RequestId> {
    let found = views.iter().find_map(|view| match view {
        View::Asked { request, .. } => Some(*request),
        _ => None,
    });
    Ok(found.ok_or("no box")?)
}

fn early(views: &[View]) -> usize {
    (views.iter())
        .filter(|view| {
            matches!(view, View::Refused { parts: Some(parts), .. }
                if parts.rule.as_deref() == Some(REFUSAL))
        })
        .count()
}

fn ended(views: &[View]) -> Option<Ended> {
    views.iter().find_map(|view| match view {
        View::TurnEnded { agent, how } if *agent == AgentId::MAIN => Some(*how),
        _ => None,
    })
}

#[test]
fn a_turn_goes_on_past_early_ends_until_the_operator_says_yes() -> TestResult {
    let (_dir, at) = kb("goal-turns")?;
    let script = vec![
        says("three are merged"),
        says("44 waits for a review"),
        claims(),
        claims(),
        says("all are merged"),
    ];
    let mut session = Session::open(&at, script)?;
    let stated = Stated {
        words: "merge all four".into(),
        until: None,
        ..Stated::default()
    };
    let set = session.policy.goal.set(stated, true).ok_or("not set")?;
    session.journal.log().goal(&set)?;

    let views = session.prompt("Work until the goal is reached: merge all four");
    assert_eq!((early(&views), ended(&views)), (2, None), "{views:?}");
    let note = session.model.seen.iter().any(|(_, row)| {
        matches!(row, Released::Note { source, text }
            if source == "goal" && text.contains("merge all four"))
    });
    assert!(note, "{}", session.told());

    let request = asked(&views)?;
    let views = session.after(Event::OperatorChose {
        request,
        choice: Choice::Typed("yes".into()),
    });
    assert!(session.policy.goal.open().is_some(), "typed words are a no");
    assert!(session.told().contains("no, and wrote: yes"));

    let request = asked(&views)?;
    let views = session.after(Event::OperatorChose {
        request,
        choice: Choice::Picks(vec![1]),
    });
    assert_eq!(ended(&views), Some(Ended::Settled), "{views:?}");
    assert_eq!(session.policy.goal.open(), None);
    assert_eq!(session.policy.goal.happened(), [Happened::Ended(How::Said)]);
    Ok(())
}

#[test]
fn a_goal_the_model_never_claims_ends_unsettled_and_stays_open() -> TestResult {
    let (_dir, at) = kb("goal-held")?;
    let script = vec![says("a"), says("b"), says("c")];
    let mut session = Session::open(&at, script)?;
    let stated = Stated {
        words: "merge all four".into(),
        until: None,
        ..Stated::default()
    };
    let set = session.policy.goal.set(stated.clone(), false);
    session.journal.log().goal(&set.ok_or("not set")?)?;
    let views = session.prompt("go on");
    assert_eq!(ended(&views), Some(Ended::Unsettled), "{views:?}");
    assert_eq!(session.policy.goal.open(), Some(stated.clone()));
    // The journal holds it for the resume.
    let read = crate::journal::view(&at.join(".git/goal.jsonl"))
        .map_err(|why| why.to_string())?
        .ok_or("no journal")?;
    assert_eq!(read.goal(), Some(stated));
    Ok(())
}

#[test]
fn the_words_of_goal_in_a_prompt_open_nothing() -> TestResult {
    let (_dir, at) = kb("goal-words-only")?;
    let mut session = Session::open(&at, vec![says("ok")])?;
    let views = session.prompt("/goal merge all four");
    assert_eq!(ended(&views), Some(Ended::Settled));
    assert_eq!(session.policy.goal.open(), None);
    Ok(())
}

/// The claim is declared only while a goal is open: a request of a session
/// with none is as it was.
#[test]
fn the_model_is_told_of_the_claim_only_while_a_goal_is_open() -> TestResult {
    use crate::provider::{Endpoint, OpenAi, Secret};
    let goal = crate::goal::Shared::default();
    let key = Secret::new("sk-test-goal".into())?;
    let endpoint = Endpoint::new("http://127.0.0.1:9".into(), key);
    let mut model = OpenAi::new(endpoint, "gpt-6.3-astra".into());
    writfold_harness::port::Model::claims(&mut model, goal.flag());
    let before = model.body(AgentId::MAIN);
    let stated = Stated {
        words: "merge all four".into(),
        until: None,
        ..Stated::default()
    };
    goal.set(stated, false);
    let held = model.body(AgentId::MAIN);
    assert!(!before.contains("\"goal\":{") && held.contains("\"goal\":{"));
    assert_eq!(model.body(AgentId(1)), before);
    goal.end(How::Dropped);
    assert_eq!(model.body(AgentId::MAIN), before);
    Ok(())
}

/// A turn that ended owing a rule ends the next one with the same debt at
/// once (#916), unless a goal is open: the goal was never carried.
#[test]
fn a_rule_refused_in_the_turn_after_one_that_owed_it_goes_on_under_a_goal() -> TestResult {
    let (_dir, at) = kb("goal-carried")?;
    let rule = "schema = \"writfold-guard-rule/1\"\nid = \"ask-first\"\nevent = \"stop\"\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"block\"\nlimit = 1\n";
    std::fs::write(at.join(".writfold/guards/ask-first.toml"), rule)?;
    let script = ["a", "b", "c", "d", "e", "f"].map(says).to_vec();
    let mut session = Session::open(&at, script)?;
    let refusals = |views: &[View]| {
        (views.iter())
            .filter_map(|view| match view {
                View::Refused { reason, .. } => Some(reason.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let owed = session.prompt("go");
    assert_eq!(ended(&owed), Some(Ended::Unsettled), "{owed:?}");
    let stated = Stated {
        words: "these are merged".into(),
        until: None,
        ..Stated::default()
    };
    let set = session.policy.goal.set(stated, false);
    session.journal.log().goal(&set.ok_or("not set")?)?;
    let views = session.prompt("go on");
    assert_eq!(ended(&views), Some(Ended::Unsettled), "{views:?}");
    let refused = refusals(&views);
    assert_eq!(refused.len(), 3, "{refused:?}");
    assert!(
        refused
            .iter()
            .all(|reason| reason.ends_with("\nthe goal is open too: these are merged")),
        "{refused:?}"
    );
    Ok(())
}
