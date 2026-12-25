//! What was asked. The journal holds the answers and not the questions, so
//! the events are replayed into an engine, as `/usage` does, and the boxes it
//! would show are read. An answer that names no box it shows is counted under
//! a right that is not recorded.
use super::{CallId, Command, Event, Read, RequestId, ScriptedModel, View};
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
        let asked = Asked {
            right,
            call: Some(call),
            answer: Given::None,
        };
        boxes.push((request, asked));
    }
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
