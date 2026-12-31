//! Pure-view replay determinism test for the agent picker (#530):
//! every frame is a pure function of the view events and picker key log;
//! replaying both from fresh state yields identical frames.
use writfold_harness::{
    bus::Sender,
    event::{Spent, Used, View},
    id::{AgentId, CallId},
    tool::Status,
    turn::Ended,
};
use writfold_harness_view::{
    cells::{Draw, Room},
    picker::{Item, Key},
    tape::{self, Session, Step},
};

fn spawn_sixteen_steps() -> Vec<Step> {
    let mut steps = vec![
        Step::Frame(0),
        Step::View(View::AgentAdded {
            agent: AgentId::MAIN,
            parent: None,
            name: "main".into(),
        }),
        Step::View(View::Prompt {
            agent: AgentId::MAIN,
            text: "Audit the 16 modules".into(),
            places: Vec::new(),
            blocks: Vec::new(),
        }),
    ];
    for n in 1..=16_u32 {
        let agent = AgentId(n);
        steps.push(Step::View(View::AgentAdded {
            agent,
            parent: Some(AgentId::MAIN),
            name: format!("worker-{n}"),
        }));
        steps.push(Step::View(View::CallStarted {
            agent,
            call: CallId(u64::from(n)),
            tool: "read".into(),
            subject: format!("src/mod_{n}.rs"),
        }));
        if n % 2 == 0 {
            steps.push(Step::View(View::Usage {
                agent,
                spent: Spent {
                    requests: u64::from(n),
                    answered: u64::from(n),
                    failed: 0,
                    granted: Some(20),
                    used: Used::of(u64::from(n) * 1_500),
                },
                context: None,
            }));
        }
    }
    steps
}

fn rich_picker_tape() -> Vec<Step> {
    let mut steps = spawn_sixteen_steps();
    let mail = View::MailQueued {
        from: Sender::Operator,
        to: AgentId(2),
        text: "check edge case".into(),
    };
    let delivered = View::MailDelivered {
        from: Sender::Operator,
        to: AgentId(2),
        text: "check edge case".into(),
    };
    let finished = View::CallFinished {
        pictures: Vec::new(),
        call: CallId(1),
        status: Status::Ok,
        did: Vec::new(),
        trailer: "# coverage=complete record=ledger:1".into(),
    };
    let keys = [
        Key::Down,
        Key::Down,
        Key::Down,
        Key::Down,
        Key::Down,
        Key::Enter,
    ];
    steps.extend([Step::Frame(1_200), Step::View(mail)]);
    steps.extend(keys.into_iter().map(Step::Key));
    steps.push(Step::View(View::Text {
        agent: AgentId(5),
        text: "Inspecting mod_5".into(),
    }));
    steps.extend(
        [
            Key::Tab,
            Key::Mail,
            Key::Cancel,
            Key::Stop,
            Key::Other,
            Key::Esc,
        ]
        .into_iter()
        .map(Step::Key),
    );
    steps.extend([
        Step::View(delivered),
        Step::View(finished),
        Step::View(View::TurnEnded {
            agent: AgentId(1),
            how: Ended::Settled,
        }),
        Step::Key(Key::Click(Item::Agent(AgentId(2)))),
        Step::Key(Key::Click(Item::Agent(AgentId(2)))),
        Step::Frame(2_500),
    ]);
    steps
}

#[test]
fn pure_view_replay_yields_identical_frames() {
    let tape = rich_picker_tape();
    let mk = |width, measure| Room {
        width,
        measure,
        draw: Draw::Full,
    };
    let configs = [
        (mk(100, tape::cells), false),
        (mk(60, tape::cells), false),
        (mk(100, tape::ascii_cells), true),
    ];
    for (room, ascii) in configs {
        let mut first = Session {
            room: Some(room),
            ..Session::default()
        };
        let mut second = Session {
            room: Some(room),
            ..Session::default()
        };
        for (idx, step) in tape.iter().enumerate() {
            first.step(step);
            second.step(step);
            let (a, b) = (first.shown(room), second.shown(room));
            assert_eq!(a, b, "step {idx} width={} ascii={ascii}", room.width);
            assert_eq!(
                tape::render(&a, ascii),
                tape::render(&b, ascii),
                "render step {idx}"
            );
        }
        assert_eq!(tape::play(&tape, room), tape::play(&tape, room));
    }
}
