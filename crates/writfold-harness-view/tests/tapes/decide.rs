//! The decision box (#551): one request open, the box armed or not, a long
//! command, an escaped one, an answer and a refusal with words.
use super::{Step, TESTER, concat, folder::long_command, prompt, start, tester, v};
use writfold_harness::question::Question;
use writfold_harness::wants::{Act, At, Want};
use writfold_harness::{
    event::{Closure, View},
    id::{CallId, RequestId},
};
use writfold_harness_view::decide::Key;

mod commits;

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
        answer: None,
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
            &wants_of(call),
        )),
    }));
    tape.extend([Step::Frame(1_000), Step::Frame(1_300)]);
    tape
}

/// What the run tool declares of `call`, as far as its box reads it.
fn wants_of(call: &writfold_harness::tool::Call) -> Vec<Want> {
    let asks = |key: &str| call.args.contains(&format!("\"{key}\":"));
    let beyond = |act| Want::new(act, At::Beyond, Vec::new());
    let mut all = Vec::new();
    if call.kind == writfold_harness::tool::Kind::Commit {
        all.push(Want::tree(Act::Commit));
    }
    if writfold_harness::standings::posts(&call.subject) {
        all.push(Want::tree(Act::Publish));
    }
    if asks("outside") {
        all.push(Want::new(Act::Run, At::Guarded, Vec::new()));
    }
    if asks("network") {
        all.push(beyond(Act::Reach));
    }
    if asks("read") {
        all.push(beyond(Act::Read));
    }
    if asks("write") {
        all.extend([beyond(Act::Write), Want::tree(Act::Write)]);
    }
    all
}

fn reaching(args: &str) -> writfold_harness::tool::Call {
    writfold_harness::tool::Call {
        net: false,
        shows: Vec::new(),
        commit: None,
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

/// The frames that show what just opened, and let it take keys.
fn read(at: u64) -> [Step; 2] {
    [Step::Frame(at), Step::Frame(at + 300)]
}

/// Three that wait when the box opens: two permissions and a question.
fn three() -> Vec<Step> {
    let mut tape = vec![prompt("push it")];
    tape.extend(tester());
    tape.push(start(TESTER, 1, "shell", "git push origin main"));
    tape.push(raised(1, 0, "git push origin main"));
    tape.push(raised(2, 1, "npm publish --access public"));
    tape.push(v(View::Asked {
        request: RequestId(3),
        agent: TESTER,
        call: CallId(3),
        place: 2,
        tool: "ask".into(),
        subject: "What else should this change cover?".into(),
        argv: None,
        question: Some(Question {
            text: "What else should this change cover?".into(),
            options: vec![
                ("The changelog".into(), "an entry under Fixed".into()),
                (
                    "The guide".into(),
                    "docs/config.md still says 50 ms, and the page of the loader repeats it in \
                     two places"
                        .into(),
                ),
            ],
            many: true,
            typed: true,
            grant: false,
        }),
        detail: Box::default(),
    }));
    tape.extend(read(1_000));
    tape
}

fn then(mut tape: Vec<Step>, keys: &[Key]) -> Vec<Step> {
    for (at, key) in (0..).zip(keys) {
        tape.push(ask(key.clone()));
        tape.extend(read(2_000 + at * 1_000));
    }
    tape
}

/// Kept answers, Review, and what each state looks like.
fn several() -> Vec<(&'static str, Vec<Step>)> {
    let ticked = [Key::Char(' '), Key::Digit(1), Key::Enter];
    let mut because = vec![Key::Yes, Key::Other];
    because.extend("use the copy in tests/fixtures".chars().map(Key::Char));
    let review = [Key::Yes, Key::No, Key::Digit(1), Key::Enter];
    vec![
        ("ask_three", concat(vec![three()])),
        (
            "ask_three_one_kept",
            concat(vec![then(three(), &[Key::Yes])]),
        ),
        ("ask_three_because", concat(vec![then(three(), &because)])),
        (
            "ask_checkboxes",
            concat(vec![then(
                three(),
                &[&[Key::Left, Key::Left][..], &ticked[1..2]].concat(),
            )]),
        ),
        ("ask_review", concat(vec![then(three(), &review)])),
        (
            "ask_review_waiting",
            concat(vec![then(three(), &[Key::Right, Key::No, Key::Right])]),
        ),
        (
            "ask_withdrawn",
            concat(vec![{
                let mut tape = then(three(), &[Key::Yes]);
                tape.push(closed(2));
                tape
            }]),
        ),
        (
            "ask_wider_ticked",
            concat(vec![then(
                armed(asking("git push origin main")),
                &[Key::Digit(4)],
            )]),
        ),
        (
            "ask_arrival",
            concat(vec![{
                let mut tape = armed(asking("git push origin main"));
                tape.push(raised(2, 1, "npm publish --access public"));
                tape.extend(read(2_000));
                tape
            }]),
        ),
        (
            "ask_no_colour",
            concat(vec![{
                let mut tape = vec![Step::NoColour];
                tape.extend(then(three(), &[Key::Yes]));
                tape
            }]),
        ),
        (
            "ask_heredoc",
            concat(vec![armed(asking(
                "cat > notes.md <<'END'\nfirst line\na written \\n stays\n\nEND\ngit add notes.md && git commit -m \"notes: what the loader does when the file is not there\"",
            ))]),
        ),
        (
            "ask_over_a_draft",
            concat(vec![{
                let mut tape = vec![Step::Drafting];
                tape.extend(then(asking("git push origin main"), &[]));
                tape.extend([Step::Frame(1_300), ask(Key::Yes)]);
                tape
            }]),
        ),
    ]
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
        grant: false,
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
        ("ask_folder", concat(vec![super::folder::tape()])),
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
            tape.push(ask(Key::Other));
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

/// A compound command that asks two folders: the session answer for them,
/// ticked (#981).
fn folders_kept() -> Vec<Step> {
    let call = reaching(r#"{"read":["~/.cargo/bin","~/.rustup"],"why":"the build"}"#);
    let mut tape = asking_with("RUSTFLAGS=-Dwarnings; cargo test", &call);
    for step in &mut tape {
        if let Step::View(View::Asked { detail, .. }) = step {
            detail.asks = vec!["folders: your settings say it asks".into()];
            detail.offered = vec!["/home/op/.cargo/bin".into(), "/home/op/.rustup".into()];
        }
    }
    tape.push(ask(Key::Digit(4)));
    tape
}

pub fn decisions() -> Vec<(&'static str, Vec<Step>)> {
    let push = "git push origin main";
    questions()
        .into_iter()
        .chain(several())
        .chain(reasoned())
        .chain([("ask_folders_session", concat(vec![folders_kept()]))])
        .chain(commits::all())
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
                tape.extend([ask(Key::Digit(4))]);
                concat(vec![tape])
            }),
            ("ask_session_wider", {
                let mut tape = armed(asking(push));
                tape.extend([ask(Key::Longer), ask(Key::Digit(4)), ask(Key::Yes)]);
                concat(vec![tape])
            }),
            ("ask_say", {
                let mut tape = armed(asking(push));
                tape.push(ask(Key::Other));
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
                tape.push(ask(Key::Up));
                concat(vec![tape])
            }),
            ("ask_long_read", {
                let long = long_command();
                let mut tape = armed(asking(&long));
                tape.push(ask(Key::PageDown));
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
