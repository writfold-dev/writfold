//! One cell: an engine with the files' words, in a mode, asked for one call.
use super::admission::Place;
use super::rows::{self, Row};
use super::{Mode, Said};
use writfold_harness::children::{Listed, Told};
use writfold_harness::engine::{Engine, Permit};
use writfold_harness::event::{Command, Event, ModelChoice, Released, View, Wanted};
use writfold_harness::id::AgentId;
use writfold_harness::site::Verdict;

/// How the engine judged the call.
enum Judged {
    Held(Box<Permit>),
    /// Run by the engine itself, with no permit: a spawn, mail, a question.
    Engine,
    Asks,
    Refused(String),
}

/// Pass every site the commands wait on and those that follow.
fn settle(engine: &mut Engine, mut all: Vec<Command>) -> Vec<Command> {
    let mut at = 0;
    while at < all.len() {
        let passed = match &all[at] {
            Command::Consult {
                agent,
                site,
                consult,
                call,
                ..
            } => Some(Event::Verdict {
                agent: *agent,
                site: *site,
                consult: *consult,
                call: call.as_ref().map(|call| call.id),
                verdict: Verdict::pass(),
            }),
            _ => None,
        };
        at += 1;
        if let Some(passed) = passed {
            all.extend(engine.step(passed));
        }
    }
    all
}

fn started(place: &Place, row: &Row, (said, mode): (Said, Mode)) -> Result<Engine, String> {
    let (engine, _) = Engine::new();
    let mut engine = engine.with_standings(place.standings(said, row.never)?);
    if said == Said::NoOperator {
        engine = engine.without_operator();
    }
    let prompt = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    });
    settle(&mut engine, prompt);
    let listed = Listed {
        id: "small".into(),
        ..Listed::default()
    };
    engine.step(Event::Children(Box::new(Told {
        session: ModelChoice {
            id: "big".into(),
            effort: None,
        },
        operator: vec![listed],
        ..Told::default()
    })));
    if mode == Mode::Open {
        engine.step(Event::AllowOpen { keep: false });
    }
    engine.step(Event::Mode(mode));
    Ok(engine)
}

/// A child of one spawn: a plain one may not write.
fn child(engine: &mut Engine, spawn: Wanted) -> Option<AgentId> {
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn],
    });
    let all = settle(engine, first);
    all.iter().find_map(|command| match command {
        Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
        _ => None,
    })
}

fn judged(engine: &mut Engine, agent: AgentId, row: &Row) -> Result<Judged, String> {
    let first = engine.step(Event::ModelCalls {
        agent,
        calls: vec![row.wanted.clone()],
    });
    let all = settle(engine, first);
    if all.is_empty() {
        return Err(format!("{}: the engine took no call", row.name));
    }
    let mut refused = None;
    for command in all {
        match command {
            Command::Ask { .. } => return Ok(Judged::Asks),
            Command::Dispatch { permit, .. } if permit.call().agent == agent => {
                return Ok(Judged::Held(Box::new(permit)));
            }
            Command::Request { released, .. } => {
                for item in released {
                    match item {
                        Released::Refusal { reason, .. } => refused = Some(reason),
                        Released::Result { outcome, .. } => refused = Some(outcome.text),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(refused.map_or(Judged::Engine, Judged::Refused))
}

/// The first words of a refusal, which say who.
fn first_words(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let words: Vec<&str> = line.split_whitespace().take(9).collect();
    words.join(" ")
}

pub(super) fn cell(place: &Place, row: &Row, at: (Said, Mode)) -> Result<String, String> {
    let mut engine = started(place, row, at)?;
    if engine.mode() != at.1 {
        return Ok("no such session".into());
    }
    let agent = match at.0 {
        Said::Child => child(&mut engine, rows::plain_spawn()).ok_or("no child was started")?,
        Said::Writer => child(&mut engine, rows::writing_spawn()).ok_or("no writer was started")?,
        _ => AgentId::MAIN,
    };
    Ok(match judged(&mut engine, agent, row)? {
        Judged::Asks => "asks".into(),
        Judged::Engine => "held".into(),
        Judged::Refused(text) => format!("refused ({})", first_words(&text)),
        Judged::Held(permit) => format!("held{}", place.admit(row, &permit)?),
    })
}
