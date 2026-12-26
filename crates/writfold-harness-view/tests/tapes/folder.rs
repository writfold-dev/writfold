//! The tape of a grant (#956), and a command too long for the box, apart
//! from `decide.rs` for its size.
use super::{Step, prompt, v};
use writfold_harness::{
    event::View,
    id::{CallId, RequestId},
    question::Question,
};

/// The host's question about a folder commands cannot see (#956).
pub(super) fn tape() -> Vec<Step> {
    let text = "gh is installed at ~/.local/bin, which commands cannot see. Show that folder \
                read-only in this project, until you remove it?";
    let question = Question {
        text: text.into(),
        options: vec![
            (
                "Yes".into(),
                "kept in ~/.config/writfold/added-tool-roots".into(),
            ),
            ("No".into(), "not now".into()),
        ],
        many: false,
        typed: false,
        grant: true,
        claim: false,
    };
    let mut tape = vec![prompt("open the pull request")];
    tape.push(v(View::Asked {
        request: RequestId(1),
        agent: writfold_harness::id::AgentId::MAIN,
        call: CallId(0),
        place: 0,
        tool: "roots".into(),
        subject: question.text.clone(),
        argv: None,
        question: Some(question),
        detail: Box::default(),
    }));
    tape.extend([Step::Frame(1_000), Step::Frame(1_300)]);
    tape
}

pub(super) fn long_command() -> String {
    format!(
        "cargo test -p harbor {}",
        "--features some-long-feature-name ".repeat(12)
    )
}
