//! A picked path is a call of the harness's own (#1043): judged, released
//! and recorded as any call, and read before the request its prompt goes in.
use super::*;
use crate::{
    event::{Attach, PROMPT_BYTES, Released, Wanted},
    id::Consult,
    site::{Site, Verdict},
    tool::{Coverage, Outcome, Receipt},
};

const BIG: usize = 100 * 1024;

fn read(path: &str) -> Wanted {
    Wanted {
        wants: None,
        unread: false,
        tool: "read".to_owned(),
        kind: Kind::Read,
        subject: path.to_owned(),
        args: String::new(),
        net: false,
        shows: Vec::new(),
        commit: None,
    }
}

/// Run `event` with every site passing and every call returning; `deny`
/// refuses the call on that path at `pre-tool`. All the commands it led to.
fn run(engine: &mut Engine, events: Vec<Event>, deny: &str) -> Vec<Command> {
    let mut all = Vec::new();
    let mut todo: Vec<Command> = (events.into_iter())
        .flat_map(|event| engine.step(event))
        .collect();
    while !todo.is_empty() {
        let mut next = Vec::new();
        for command in &todo {
            match command {
                Command::Consult {
                    agent,
                    site,
                    consult,
                    call,
                    ..
                } => next.extend(engine.step(judged(*agent, *site, *consult, call, deny))),
                Command::Dispatch { permit } => {
                    next.extend(engine.step(returned(permit.call())));
                }
                _ => {}
            }
        }
        all.append(&mut todo);
        todo = next;
    }
    all
}

fn returned(call: &crate::tool::Call) -> Event {
    Event::ToolReturned {
        call: call.id,
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: match call.subject.starts_with("big") {
                true => "x".repeat(BIG),
                false => format!("bytes of {}", call.subject),
            },
            receipt: Receipt {
                record: None,
                source: None,
                // A name ending in `/` stands for a listing: text that
                // says nothing of how much it covers.
                coverage: match call.subject.ends_with('/') {
                    true => Coverage::Unknown,
                    false => Coverage::Whole,
                },
                lines: None,
            },
        },
    }
}

fn judged(
    agent: AgentId,
    site: Site,
    consult: Consult,
    call: &Option<crate::tool::Call>,
    deny: &str,
) -> Event {
    let denied = site == Site::PreTool && call.as_ref().is_some_and(|call| call.subject == deny);
    let verdict = match denied {
        true => Verdict::deny("a rule denies it", "choose another"),
        false => Verdict::pass(),
    };
    Event::Verdict {
        agent,
        site,
        consult,
        call: call.as_ref().map(|call| call.id),
        verdict,
    }
}

fn brings(text: &str, paths: &[&str]) -> Vec<Event> {
    vec![
        Event::Attach(Box::new(Attach {
            named: Vec::new(),
            text: text.to_owned(),
            reads: paths.iter().map(|path| read(path)).collect(),
            unlooked: Vec::new(),
            places: Vec::new(),
        })),
        Event::Prompt {
            agent: AgentId::MAIN,
            text: text.to_owned(),
            blocks: Vec::new(),
        },
    ]
}

/// What each request holds, in short.
fn requests(commands: &[Command]) -> Vec<Vec<String>> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Request { released, .. } => Some(
                (released.iter())
                    .map(|one| match one {
                        Released::Prompt { text, .. } => format!("prompt {text}"),
                        Released::Attached { path, outcome, .. } => {
                            format!("attached {path}: {}", outcome.text)
                        }
                        Released::NotAttached { path, .. } => format!("not attached {path}"),
                        other => format!("{other:?}"),
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn picked_files_are_judged_and_read_in_order_before_the_one_request() {
    let (mut engine, _) = Engine::new();
    let commands = run(&mut engine, brings("look", &["a", "b", "c"]), "b");
    let judged: Vec<&str> = (commands.iter())
        .filter_map(|command| match command {
            Command::Consult {
                site: Site::PreTool,
                call: Some(call),
                ..
            } => Some(call.subject.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(judged, ["a", "b", "c"], "every picked path is judged");
    let ran: Vec<String> = (commands.iter())
        .filter_map(|command| match command {
            Command::Dispatch { permit } => Some(permit.call().subject.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(ran, ["a", "c"], "a refused one does not run");
    assert_eq!(
        requests(&commands),
        [[
            "prompt look",
            "attached a: bytes of a",
            "not attached b",
            "attached c: bytes of c",
        ]]
    );
}

#[test]
fn eight_is_the_most_and_a_prompt_that_brings_nothing_reads_nothing() {
    let (mut engine, _) = Engine::new();
    let names: Vec<String> = (0..12).map(|at| format!("f{at}")).collect();
    let paths: Vec<&str> = names.iter().map(String::as_str).collect();
    let commands = run(&mut engine, brings("many", &paths), "");
    assert_eq!(requests(&commands).concat().len(), 9);
}

#[test]
fn a_refused_prompt_and_an_interrupt_leave_no_read_for_later() {
    let (mut engine, _) = Engine::new();
    let mut events = brings("held", &["a"]);
    let opening = engine.step(events.remove(0));
    assert!(opening.is_empty(), "{opening:?}");
    engine.step(events.remove(0));
    engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    let next = run(
        &mut engine,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "next".into(),
            blocks: Vec::new(),
        }],
        "",
    );
    assert_eq!(requests(&next), [["prompt next"]]);
}

/// A prompt that was interrupted before it was judged takes what it brought
/// with it: the same words sent again, by a paste, say, read nothing.
#[test]
fn an_interrupted_prompt_leaves_nothing_for_the_same_words() {
    let (mut engine, _) = Engine::new();
    for event in brings("same", &["a"]) {
        engine.step(event);
    }
    engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    let again = run(
        &mut engine,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "same".into(),
            blocks: Vec::new(),
        }],
        "",
    );
    assert_eq!(requests(&again), [["prompt same"]]);
}

/// The files of one prompt share 256 KiB: each read is told what is left,
/// and a path after it is used up is named and not read (#1048).
#[test]
fn a_prompts_reads_share_its_bytes_and_the_next_prompt_starts_again() {
    let (mut engine, _) = Engine::new();
    let mut given = |text: &str, paths: &[&str]| {
        let commands = run(&mut engine, brings(text, paths), "");
        let done = Event::ModelDone {
            agent: AgentId::MAIN,
        };
        run(&mut engine, vec![done], "");
        let left: Vec<usize> = (commands.iter())
            .filter_map(|command| match command {
                Command::Dispatch { permit } => crate::event::left_of(&permit.call().args),
                _ => None,
            })
            .collect();
        let said: Vec<String> = (requests(&commands).concat().iter())
            .filter_map(|row| row.split(':').next().map(str::to_owned))
            .collect();
        (left, said)
    };
    let (left, said) = given("one", &["big1", "big2", "big3", "big4"]);
    assert_eq!(
        left,
        [PROMPT_BYTES, PROMPT_BYTES - BIG, PROMPT_BYTES - 2 * BIG]
    );
    assert_eq!(
        said,
        [
            "prompt one",
            "attached big1",
            "attached big2",
            "attached big3",
            "not attached big4",
        ]
    );
    let (left, _) = given("two", &["big5"]);
    assert_eq!(left, [PROMPT_BYTES]);
}

/// The total is of what is sent, whatever the result says it covers.
#[test]
fn a_result_of_unknown_coverage_counts_by_its_text() {
    let (mut engine, _) = Engine::new();
    let commands = run(&mut engine, brings("one", &["big/", "big2"]), "");
    let left: Vec<usize> = (commands.iter())
        .filter_map(|command| match command {
            Command::Dispatch { permit } => crate::event::left_of(&permit.call().args),
            _ => None,
        })
        .collect();
    assert_eq!(left, [PROMPT_BYTES, PROMPT_BYTES - BIG]);
}

/// Queue `waiting` during a turn, release it at the turn's next request with
/// `prompt-submit` refusing the `refused`th of them, and give the files
/// that went to the model.
fn steered(waiting: Vec<Vec<Event>>, refused: Option<usize>) -> Vec<String> {
    let (mut engine, _) = Engine::new();
    let go = Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    };
    run(&mut engine, vec![go], "");
    for event in waiting.into_iter().flatten() {
        engine.step(event);
    }
    let call = Event::ModelCall {
        agent: AgentId::MAIN,
        tool: "read".into(),
        kind: Kind::Read,
        subject: "x".into(),
        args: String::new(),
    };
    let done = Event::ModelDone {
        agent: AgentId::MAIN,
    };
    let mut todo: Vec<Command> = [call, done]
        .into_iter()
        .flat_map(|event| engine.step(event))
        .collect();
    let (mut judged_prompts, mut attached) = (0, Vec::new());
    while !todo.is_empty() {
        let mut next = Vec::new();
        for command in &todo {
            match command {
                Command::Consult {
                    agent,
                    site,
                    consult,
                    call,
                    ..
                } => {
                    let mut verdict = judged(*agent, *site, *consult, call, "");
                    if *site == Site::PromptSubmit {
                        if refused == Some(judged_prompts)
                            && let Event::Verdict { verdict, .. } = &mut verdict
                        {
                            *verdict = Verdict::deny("not this one", "rephrase");
                        }
                        judged_prompts += 1;
                    }
                    next.extend(engine.step(verdict));
                }
                Command::Dispatch { permit } => {
                    next.extend(engine.step(returned(permit.call())));
                }
                Command::Request { released, .. } => {
                    attached.extend(released.iter().filter_map(|one| match one {
                        Released::Attached { path, .. } => Some(path.clone()),
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
        todo = next;
    }
    attached
}

/// Two messages with the same words keep their own files (#1043): neither
/// takes, drops or hides the other's.
#[test]
fn the_same_words_queued_twice_each_bring_their_own_files() {
    let pasted = || {
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "same".into(),
            blocks: Vec::new(),
        }]
    };
    let with = |path| brings("same", &[path]);
    assert_eq!(steered(vec![with("a"), with("b")], None), ["a", "b"]);
    // One of the two is refused: the other keeps its file.
    assert_eq!(steered(vec![with("a"), with("b")], Some(0)), ["b"]);
    assert_eq!(steered(vec![with("a"), with("b")], Some(1)), ["a"]);
    // A pasted twin takes nothing, before or after.
    assert_eq!(
        steered(vec![pasted(), with("a")], Some(1)),
        Vec::<String>::new()
    );
    assert_eq!(
        steered(vec![with("a"), pasted()], Some(0)),
        Vec::<String>::new()
    );
    assert_eq!(steered(vec![pasted(), with("a")], Some(0)), ["a"]);
}
