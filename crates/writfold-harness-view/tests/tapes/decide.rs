//! The decision box (#551): one request open, the box armed or not, a long
//! command, an escaped one, an answer and a refusal with words.
use super::{Step, TESTER, concat, prompt, start, tester, v};
use writfold_harness::question::Question;
use writfold_harness::{
    event::{Closure, View},
    id::{CallId, RequestId},
};
use writfold_harness_view::decide::Key;

fn raised(request: u64, place: usize, subject: &str) -> Step {
    let argv = (!subject.contains(['\n', ';', '\u{1b}', '\u{202e}']))
        .then(|| subject.split(' ').map(str::to_owned).collect());
    v(View::Asked {
        request: RequestId(request),
        agent: TESTER,
        call: CallId(request),
        place,
        tool: "shell".into(),
        subject: subject.into(),
        argv,
        question: None,
        detail: Box::default(),
    })
}

fn closed(request: u64) -> Step {
    v(View::Closed {
        request: RequestId(request),
        how: Closure::Answered,
    })
}

fn ask(key: Key) -> Step {
    Step::Ask(key)
}

/// A tape with a child at work that asks: the box was drawn at 1000 ms and
/// is armed 300 ms later.
fn asking(subject: &str) -> Vec<Step> {
    let mut tape = vec![prompt("push it")];
    tape.extend(tester());
    tape.push(start(TESTER, 1, "shell", subject));
    tape.push(raised(1, 0, subject));
    tape.push(Step::Frame(1_000));
    tape
}

/// A request that names its rung, reason and folders (#547).
fn asking_with(subject: &str, call: &writfold_harness::tool::Call) -> Vec<Step> {
    let mut tape = vec![prompt("push it")];
    tape.extend(tester());
    tape.push(start(TESTER, 1, "run", subject));
    tape.push(v(View::Asked {
        request: RequestId(1),
        agent: TESTER,
        call: CallId(1),
        place: 0,
        tool: "run".into(),
        subject: subject.into(),
        argv: None,
        question: None,
        detail: Box::new(writfold_harness::detail::of(
            call,
            writfold_harness::digest::canonical(call),
        )),
    }));
    tape.extend([Step::Frame(1_000), Step::Frame(1_300)]);
    tape
}

fn reaching(args: &str) -> writfold_harness::tool::Call {
    writfold_harness::tool::Call {
        net: false,
        id: CallId(1),
        agent: TESTER,
        tool: "run".into(),
        kind: writfold_harness::tool::Kind::Shell,
        subject: String::new(),
        args: args.into(),
    }
}

fn armed(mut tape: Vec<Step>) -> Vec<Step> {
    tape.push(Step::Frame(1_300));
    tape
}

fn long_command() -> String {
    format!(
        "cargo test -p harbor {}",
        "--features some-long-feature-name ".repeat(12)
    )
}

fn asking_question(many: bool) -> Vec<Step> {
    let question = Question {
        text: "Which default should the loader fall back to?".into(),
        options: vec![
            ("1 ms".into(), "as fast as the clock allows".into()),
            ("5 ms, and 50 ms in tests".into(), "the old default".into()),
            ("50 ms".into(), "slow, and safe on a busy host".into()),
        ],
        many,
        typed: true,
    };
    let mut tape = vec![prompt("pick it")];
    tape.extend(tester());
    tape.push(start(TESTER, 1, "ask", &question.text));
    tape.push(v(View::Asked {
        request: RequestId(1),
        agent: TESTER,
        call: CallId(1),
        place: 0,
        tool: "ask".into(),
        subject: question.text.clone(),
        argv: None,
        question: Some(question),
        detail: Box::default(),
    }));
    tape.extend([Step::Frame(1_000), Step::Frame(1_300)]);
    tape
}

fn questions() -> Vec<(&'static str, Vec<Step>)> {
    vec![
        ("ask_question", concat(vec![asking_question(false)])),
        ("ask_question_picked", {
            let mut tape = asking_question(false);
            tape.push(ask(Key::Digit(2)));
            concat(vec![tape])
        }),
        ("ask_question_many", {
            let mut tape = asking_question(true);
            tape.extend([ask(Key::Digit(1)), ask(Key::Down), ask(Key::Down)]);
            tape.push(ask(Key::Char(' ')));
            concat(vec![tape])
        }),
        ("ask_question_many_confirmed", {
            let mut tape = asking_question(true);
            tape.extend([ask(Key::Digit(1)), ask(Key::Digit(3)), ask(Key::Enter)]);
            concat(vec![tape])
        }),
        ("ask_question_typed", {
            let mut tape = asking_question(false);
            tape.push(ask(Key::Tab));
            tape.extend("use 7 ms".chars().map(|c| ask(Key::Char(c))));
            concat(vec![tape])
        }),
        ("ask_question_dismissed", {
            let mut tape = asking_question(false);
            tape.push(ask(Key::Esc));
            concat(vec![tape])
        }),
    ]
}

/// Requests that name their rung, reason and folders (#547).
fn reasoned() -> Vec<(&'static str, Vec<Step>)> {
    vec![
        (
            "ask_outside_reasoned",
            concat(vec![asking_with(
                "gh pr create --fill --base main",
                &reaching(
                    r#"{"outside":true,"why":"the pull request needs the operator's login"}"#,
                ),
            )]),
        ),
        (
            "ask_owed",
            concat(vec![{
                let mut tape = asking_with("git push origin main", &reaching("{}"));
                // The site's own ask for something owed, not a standing's.
                for step in &mut tape {
                    if let Step::View(View::Asked { detail, .. }) = step {
                        detail.owed = Some((
                            "the unit gate has not passed on this change".into(),
                            Some("run `writfold kb gate run unit`".into()),
                        ));
                    }
                }
                tape
            }]),
        ),
        (
            "ask_network_reasoned",
            concat(vec![asking_with(
                "curl -fsSLO https://example.org/schema.json",
                &reaching(r#"{"network":true,"why":"the schema is only published online"}"#),
            )]),
        ),
        (
            "ask_folders_reasoned",
            concat(vec![asking_with(
                "cargo doc",
                &reaching(
                    r#"{"read":["/usr/share/doc"],"write":["~/out"],"why":"the docs are built outside the tree"}"#,
                ),
            )]),
        ),
    ]
}

pub fn decisions() -> Vec<(&'static str, Vec<Step>)> {
    let push = "git push origin main";
    questions()
        .into_iter()
        .chain(reasoned())
        .chain(vec![
            ("ask_box", concat(vec![armed(asking(push))])),
            ("ask_unarmed", {
                let mut tape = asking(push);
                tape.extend([Step::Frame(1_100), ask(Key::Yes)]);
                concat(vec![tape])
            }),
            ("ask_queued", {
                let mut tape = asking(push);
                tape.push(raised(2, 1, "npm publish --access public"));
                tape.push(raised(3, 2, "rm -r build"));
                concat(vec![armed(tape)])
            }),
            ("ask_session", {
                let mut tape = armed(asking(push));
                tape.extend([ask(Key::Digit(2))]);
                concat(vec![tape])
            }),
            ("ask_session_wider", {
                let mut tape = armed(asking(push));
                tape.extend([ask(Key::Longer), ask(Key::Digit(2))]);
                concat(vec![tape])
            }),
            ("ask_say", {
                let mut tape = armed(asking(push));
                tape.push(ask(Key::Tab));
                tape.extend("use git stash".chars().map(|c| ask(Key::Char(c))));
                tape.push(ask(Key::Enter));
                concat(vec![tape])
            }),
            ("ask_refused_by_esc", {
                let mut tape = armed(asking(push));
                tape.extend([ask(Key::Esc), closed(1)]);
                concat(vec![tape])
            }),
            ("ask_long_unread", {
                let long = long_command();
                let mut tape = armed(asking(&long));
                tape.extend([ask(Key::Yes), ask(Key::Digit(1))]);
                concat(vec![tape])
            }),
            ("ask_long_read", {
                let long = long_command();
                let mut tape = armed(asking(&long));
                tape.extend((0..12).map(|_| ask(Key::Down)));
                tape.push(ask(Key::Yes));
                concat(vec![tape])
            }),
            (
                "ask_escaped",
                concat(vec![armed(asking(
                    "echo \u{1b}[2J\u{202e}gnihton; ls\nrm x",
                ))]),
            ),
            ("ask_next_shown", {
                let mut tape = asking(push);
                tape.push(raised(2, 1, "npm publish --access public"));
                tape.extend([
                    Step::Frame(1_300),
                    ask(Key::Digit(1)),
                    closed(1),
                    Step::Frame(1_400),
                ]);
                concat(vec![tape])
            }),
        ])
        .collect()
}
