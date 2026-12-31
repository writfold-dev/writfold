//! One cell: an engine with the files' words, in a mode, asked for one call.
use super::admission::{Place, Then};
use super::rows::{self, Row};
use super::{Mode, Said};
use writfold_core::guard::Decision;
use writfold_harness::children::{Listed, Told};
use writfold_harness::engine::{Engine, Permit};
use writfold_harness::event::Answer;
use writfold_harness::event::{Attach, Command, Event, ModelChoice, Released, View, Wanted};
use writfold_harness::id::{AgentId, RequestId};
use writfold_harness::site::{Origin, Ruling, Verdict};

/// How the engine judged the call.
enum Judged {
    Held(Box<Permit>),
    /// Run by the engine itself, with no permit: a spawn, mail, a question.
    Engine,
    Asks(RequestId, String),
    Refused(String),
}

/// What a rule says of the call under judgement: a deny, a question it was
/// written with, or a deny for something owed that became a question.
fn ruled(said: Said) -> Verdict {
    let mut verdict = match said {
        Said::RuleDeny | Said::RuleAsk | Said::RuleOwed => {
            Verdict::deny("a rule of this policy says so", "no way")
        }
        _ => return Verdict::pass(),
    };
    if said == Said::RuleAsk {
        verdict.decision = Decision::Ask.into();
        verdict.fix = None;
    }
    if said == Said::RuleOwed {
        verdict.decision = Ruling::Ask(Origin::Owed);
    }
    verdict
}

/// Answer every site the commands wait on and those that follow: a call's
/// pre-tool and like sites with `rule`, the rest with a pass.
fn settle(engine: &mut Engine, mut all: Vec<Command>, rule: &Verdict) -> Vec<Command> {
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
                verdict: match call {
                    Some(_) => rule.clone(),
                    None => Verdict::pass(),
                },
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

pub(super) fn started(
    place: &Place,
    row: &Row,
    (said, mode): (Said, Mode),
) -> Result<Engine, String> {
    let (engine, _) = Engine::new();
    let mut engine = engine.with_standings(place.standings(said, row.never)?);
    if said == Said::NoOperator {
        engine = engine.without_operator();
    }
    let prompt = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    settle(&mut engine, prompt, &Verdict::pass());
    // A model of the session's provider and one of another.
    let listed = |id: &str| Listed {
        id: id.into(),
        ..Listed::default()
    };
    engine.step(Event::Children(Box::new(Told {
        session: ModelChoice {
            id: "big".into(),
            effort: None,
        },
        providers: vec!["one".into(), "two".into()],
        operator: vec![listed("small"), listed("two/far")],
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
    let all = settle(engine, first, &Verdict::pass());
    all.iter().find_map(|command| match command {
        Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
        _ => None,
    })
}

/// The operator's next prompt, which brings `read`.
fn attached(engine: &mut Engine, read: Wanted) -> Vec<Command> {
    let agent = AgentId::MAIN;
    let done = engine.step(Event::ModelDone { agent });
    settle(engine, done, &Verdict::pass());
    let text = "see it".to_owned();
    engine.step(Event::Attach(Box::new(Attach {
        text: text.clone(),
        named: Vec::new(),
        reads: vec![read],
        unlooked: Vec::new(),
        places: Vec::new(),
    })));
    engine.step(Event::Prompt {
        agent,
        text,
        blocks: Vec::new(),
    })
}

fn judged(
    (engine, place): (&mut Engine, &Place),
    (agent, row): (AgentId, &Row),
    rule: &Verdict,
) -> Result<Judged, String> {
    let mut wanted = row.wanted.clone();
    wanted.wants = place.said(row).map(|said| said.map(Box::new));
    let first = match row.then {
        Then::Attached => attached(engine, wanted),
        _ => engine.step(Event::ModelCalls {
            agent,
            calls: vec![wanted],
        }),
    };
    let all = settle(engine, first, rule);
    if all.is_empty() {
        return Err(format!("{}: the engine took no call", row.name));
    }
    Ok(outcome(agent, all))
}

/// What the commands say became of the agent's call.
fn outcome(agent: AgentId, all: Vec<Command>) -> Judged {
    let mut refused = None;
    let mut asked = None;
    for command in all {
        match command {
            Command::Show(View::Asked {
                request, detail, ..
            }) => asked = Some((request, detail.digest.clone())),
            Command::Dispatch { permit } if permit.call().agent == agent => {
                return Judged::Held(Box::new(permit));
            }
            Command::Request { released, .. } => {
                for item in released {
                    match item {
                        Released::Refusal { reason, .. } => refused = Some(reason),
                        Released::Result { outcome, .. } => refused = Some(outcome.text),
                        Released::NotAttached { reason, .. } => refused = Some(reason),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    match (asked, refused) {
        (Some((request, digest)), _) => Judged::Asks(request, digest),
        (None, Some(text)) => Judged::Refused(text),
        (None, None) => Judged::Engine,
    }
}

/// What the call runs as once the operator allowed it this once.
fn allowed(
    (place, row): (&Place, &Row),
    (engine, agent): (&mut Engine, AgentId),
    (request, digest): (RequestId, String),
    rule: &Verdict,
) -> Result<String, String> {
    let first = engine.step(Event::OperatorAnswer {
        request,
        answer: Answer::Once,
        words: 0,
        said: None,
        folders: false,
        digest,
    });
    let all = settle(engine, first, rule);
    Ok(match outcome(agent, all) {
        Judged::Held(permit) => format!("held{}", place.admit(row, &permit)?),
        Judged::Engine => "held".into(),
        Judged::Asks(..) => "asks again".into(),
        Judged::Refused(text) => format!("refused ({})", first_words(&text)),
    })
}

/// The first words of a refusal, which say who.
fn first_words(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let words: Vec<&str> = line.split_whitespace().take(9).collect();
    words.join(" ")
}

/// The call asked, a yes for the session as its box sends one, the call's
/// return, and the same call once more.
pub(super) fn again(place: &Place, row: &Row, at: (Said, Mode)) -> Result<String, String> {
    let mut engine = started(place, row, at)?;
    let rule = ruled(at.0);
    let digest = match judged((&mut engine, place), (AgentId::MAIN, row), &rule)? {
        Judged::Asks(request, digest) => (request, digest),
        Judged::Held(_) | Judged::Engine => return Ok("not asked".into()),
        Judged::Refused(_) => return Ok("refused".into()),
    };
    // The box of the network names no words; an ordinary one names two.
    let network = at.0 == Said::Nothing && at.1 == Mode::Flow && row.name == "run with network";
    let first = engine.step(Event::OperatorAnswer {
        request: digest.0,
        answer: Answer::Session,
        words: if network { 0 } else { 2 },
        said: None,
        folders: false,
        digest: digest.1,
    });
    for command in settle(&mut engine, first, &rule) {
        if let Command::Dispatch { permit } = command {
            let done = engine.step(Event::ToolReturned {
                call: permit.call().id,
                outcome: writfold_harness::tool::Outcome {
                    pictures: Vec::new(),
                    status: writfold_harness::tool::Status::Ok,
                    text: String::new(),
                    receipt: writfold_harness::tool::Receipt {
                        record: None,
                        source: None,
                        coverage: writfold_harness::tool::Coverage::Unknown,
                        lines: None,
                    },
                    did: Vec::new(),
                },
            });
            settle(&mut engine, done, &Verdict::pass());
        }
    }
    // A child makes the call again: the session's yes is not its own.
    let agent = match at.0 {
        Said::Child => child(&mut engine, rows::plain_spawn()).ok_or("no child was started")?,
        Said::Writer => child(&mut engine, rows::writing_spawn()).ok_or("no writer was started")?,
        _ => AgentId::MAIN,
    };
    Ok(match judged((&mut engine, place), (agent, row), &rule)? {
        Judged::Held(_) | Judged::Engine => "held".into(),
        Judged::Asks(..) => "asks again".into(),
        Judged::Refused(_) => "refused".into(),
    })
}

/// The engine after the agent's call was asked and answered for the session.
pub(super) fn yes_for_the_session(
    place: &Place,
    row: &Row,
    (mode, folders): (Mode, bool),
) -> Result<Engine, String> {
    let mut engine = started(place, row, (Said::Nothing, mode))?;
    let rule = ruled(Said::Nothing);
    let asked = judged((&mut engine, place), (AgentId::MAIN, row), &rule)?;
    let Judged::Asks(request, digest) = asked else {
        return Err(format!("{}: nothing was asked", row.name));
    };
    let first = engine.step(Event::OperatorAnswer {
        request,
        answer: Answer::Session,
        words: 2,
        said: None,
        folders,
        digest,
    });
    settle(&mut engine, first, &rule);
    Ok(engine)
}

pub(super) fn cell(place: &Place, row: &Row, at: (Said, Mode)) -> Result<String, String> {
    let mut engine = started(place, row, at)?;
    if engine.mode() != at.1 {
        return Ok("no such session".into());
    }
    let agent = match at.0 {
        Said::Child => child(&mut engine, rows::plain_spawn()).ok_or("no child was started")?,
        Said::Writer => child(&mut engine, rows::writing_spawn()).ok_or("no writer was started")?,
        said @ (Said::EveryRight | Said::NoNetwork | Said::NamesNetwork) => {
            let (mut profile, spawn) = rows::profiled(said == Said::EveryRight);
            if said == Said::NamesNetwork {
                profile.askable = writfold_harness::profile::acts_named(["network"]);
            }
            engine.step(Event::Profiles(vec![profile]));
            child(&mut engine, spawn).ok_or("no child of the profile was started")?
        }
        _ => AgentId::MAIN,
    };
    // Only the operator's own prompt brings files.
    if matches!(row.then, Then::Attached) && agent != AgentId::MAIN {
        return Ok("main agent only".into());
    }
    let rule = ruled(at.0);
    Ok(match judged((&mut engine, place), (agent, row), &rule)? {
        Judged::Asks(request, digest) => {
            let asked = (request, digest);
            let then = allowed((place, row), (&mut engine, agent), asked, &rule)?;
            format!("asks; yes: {then}")
        }
        Judged::Engine => "held".into(),
        Judged::Refused(text) => format!("refused ({})", first_words(&text)),
        Judged::Held(permit) => format!("held{}", place.admit(row, &permit)?),
    })
}
