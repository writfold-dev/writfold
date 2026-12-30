//! What was asked (#1419, #1514). Contract 1 journals write an `asked` line
//! naming the right/rung directly, so `of` reads those lines without replaying
//! the engine. Older journals without `asked` lines fall back to replaying
//! the events into an engine to recover the boxes.
use super::{CallId, Command, Event, Line, Read, RequestId, ScriptedModel, View};
use writfold_harness::{engine::Engine, event::Answer, replay};

pub const UNKNOWN: &str = "not recorded";

#[derive(Clone, Copy)]
pub enum Given {
    Once,
    Session,
    Refused,
    None,
}

pub struct Asked {
    pub right: &'static str,
    pub call: Option<CallId>,
    pub answer: Given,
}

pub struct Questions {
    pub asked: Vec<Asked>,
    /// An answer had no box.
    pub lost: bool,
}

/// The name a harness file gives a right, for the words a box or a journal
/// line says it with.
pub fn right(words: &str) -> &'static str {
    match words {
        "ask" => "a question of the model's",
        "the network" | "network" => "network",
        "a commit" | "commit" => "commit",
        "the work tree" | "change" => "change",
        "folders" => "folders",
        "no sandbox" | "outside" => "outside",
        "a web page" | "web" => "web",
        "publishing" | "publish" => "publish",
        "delivery" | "deliver" => "deliver",
        _ => "other",
    }
}

pub fn of(read: &Read) -> Questions {
    let direct: Vec<(RequestId, Asked)> = recorded_asked(read);
    let mut boxes = if !direct.is_empty() || read.contract.is_some_and(|c| c >= 1) {
        direct
    } else {
        replayed_asked(read)
    };
    let mut lost = false;
    for event in &read.events {
        let (request, answer) = match event {
            Event::OperatorAnswer {
                request, answer, ..
            } => {
                let given = match answer {
                    Answer::Once => Given::Once,
                    Answer::Session => Given::Session,
                    Answer::Refuse => Given::Refused,
                };
                (*request, given)
            }
            Event::OperatorChose { request, .. } => (*request, Given::Once),
            _ => continue,
        };
        match boxes.iter_mut().find(|(known, _)| *known == request) {
            Some((_, asked)) => asked.answer = answer,
            None => {
                lost = true;
                let asked = Asked {
                    right: UNKNOWN,
                    call: None,
                    answer,
                };
                boxes.push((request, asked));
            }
        }
    }
    Questions {
        asked: boxes.into_iter().map(|(_, asked)| asked).collect(),
        lost,
    }
}

fn recorded_asked(read: &Read) -> Vec<(RequestId, Asked)> {
    let mut boxes: Vec<(RequestId, Asked)> = Vec::new();
    for row in &read.rows {
        let Line::Asked {
            request,
            call,
            right: name,
            ..
        } = row
        else {
            continue;
        };
        if boxes.iter().any(|(known, _)| known == request) {
            continue;
        }
        boxes.push((
            *request,
            Asked {
                right: right(name),
                call: Some(*call),
                answer: Given::None,
            },
        ));
    }
    boxes
}

fn replayed_asked(read: &Read) -> Vec<(RequestId, Asked)> {
    let (fresh, first) = Engine::new();
    let engine = fresh.with_digest(crate::digest::of);
    let mut model = ScriptedModel::default();
    let (_, commands) = replay::replay_in(engine, first, read.events.clone(), &mut model);
    let mut boxes: Vec<(RequestId, Asked)> = Vec::new();
    for command in commands {
        let Command::Show(View::Asked {
            request,
            call,
            tool,
            question,
            detail,
            ..
        }) = command
        else {
            continue;
        };
        if boxes.iter().any(|(known, _)| *known == request) {
            continue;
        }
        let right = match (&question, detail.rung.split(" and ").next()) {
            (Some(_), _) => "a question of the model's",
            (None, Some("") | None) if matches!(tool.as_str(), "edit" | "write") => "change",
            (None, words) => right(words.unwrap_or_default()),
        };
        boxes.push((
            request,
            Asked {
                right,
                call: Some(call),
                answer: Given::None,
            },
        ));
    }
    boxes
}
