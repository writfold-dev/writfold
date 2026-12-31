//! Noninterference property tests for the agent picker (#530):
//! for any engine event tape and any sequence of non-action picker keys
//! (moving, opening, closing, clicking, cancelled stop/mail), the picker emits
//! no `Action` and the engine produces the exact same `Command`s (and parent
//! `Released` trace) with and without them.
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, Released, View, Wanted},
    id::AgentId,
    mock::demo,
    site::Verdict,
};
use writfold_harness_view::{
    picker::{self, Action, Item, Key, Picker},
    scene::Scene,
};

struct Rng(u64);

impl Rng {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap_or(0) % bound.max(1)
    }
}

fn non_action_burst(rng: &mut Rng, roster: &[Item]) -> Vec<Key> {
    let mut out = Vec::new();
    for _ in 0..(1 + rng.next(5)) {
        match rng.next(10) {
            0 => out.push(Key::Down),
            1 => out.push(Key::Up),
            2 => out.push(Key::Enter),
            3 => out.push(Key::Esc),
            4 => out.push(Key::Tab),
            5 => out.push(Key::Jump),
            6 => out.extend(roster.get(rng.next(roster.len())).copied().map(Key::Click)),
            7 => out.extend([Key::Stop, Key::Other]),
            8 => out.extend([Key::Mail, Key::Cancel]),
            _ => out.push(Key::Other),
        }
    }
    out
}

fn views_of(commands: &[Command]) -> Vec<View> {
    commands
        .iter()
        .filter_map(|c| match c {
            Command::Show(v) => Some(v.clone()),
            _ => None,
        })
        .collect()
}

fn run_demo_driver(mut on_views: impl FnMut(&[View]) -> Vec<Event>) -> Vec<Released> {
    let (mut engine, first) = Engine::new();
    let mut driver = Driver::default();
    let (mut model, mut policy, tools) = (demo::model(), demo::policy(), demo::tools());
    on_views(&views_of(&first))
        .into_iter()
        .for_each(|e| driver.push(e));
    driver.push(Event::Children(Box::new(demo::models())));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: demo::PROMPT.to_owned(),
        blocks: Vec::new(),
    });
    loop {
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: None,
        };
        let Some(step_views) = driver.pump(&mut engine, &mut ports) else {
            break;
        };
        on_views(&step_views)
            .into_iter()
            .for_each(|e| driver.push(e));
    }
    model
        .seen
        .into_iter()
        .filter_map(|(agent, released)| (agent == AgentId::MAIN).then_some(released))
        .collect()
}

struct DirectRun<F> {
    engine: Engine,
    commands: Vec<Command>,
    answered: usize,
    on_views: F,
}

impl<F: FnMut(&[View]) -> Vec<Event>> DirectRun<F> {
    fn new(mut on_views: F) -> Self {
        let (engine, commands) = Engine::new();
        let _ = on_views(&views_of(&commands));
        Self {
            engine,
            commands,
            answered: 0,
            on_views,
        }
    }

    fn apply(&mut self, event: Event) {
        let step = self.engine.step(event);
        let extra = (self.on_views)(&views_of(&step));
        self.commands.extend(step);
        for injected in extra {
            self.commands.extend(self.engine.step(injected));
        }
    }

    fn pass_pending(&mut self) {
        loop {
            let pending: Vec<_> = self
                .commands
                .iter()
                .filter_map(|cmd| match cmd {
                    Command::Consult {
                        agent,
                        site,
                        consult,
                        call,
                        ..
                    } => Some((*agent, *site, *consult, call.as_ref().map(|c| c.id))),
                    _ => None,
                })
                .skip(self.answered)
                .collect();
            if pending.is_empty() {
                break;
            }
            self.answered += pending.len();
            for (agent, site, consult, call) in pending {
                self.apply(Event::Verdict {
                    agent,
                    site,
                    consult,
                    call,
                    verdict: Verdict::pass(),
                });
            }
        }
    }
}

fn run_direct_engine(on_views: impl FnMut(&[View]) -> Vec<Event>) -> Vec<Command> {
    let mut run = DirectRun::new(on_views);
    run.apply(Event::Children(Box::new(demo::models())));
    run.apply(Event::Prompt {
        agent: AgentId::MAIN,
        text: "spawn two children".into(),
        blocks: Vec::new(),
    });
    run.pass_pending();
    run.apply(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![
            Wanted::spawn("reviewer".into(), r#"{"task":"check config"}"#.into()),
            Wanted::spawn("tester".into(), r#"{"task":"run tests"}"#.into()),
        ],
    });
    run.pass_pending();
    for child in [AgentId(1), AgentId(2)] {
        run.apply(Event::ModelText {
            agent: child,
            text: format!("child {} done", child.0),
        });
        run.apply(Event::ModelDone { agent: child });
        run.pass_pending();
    }
    run.apply(Event::ModelText {
        agent: AgentId::MAIN,
        text: "all done".into(),
    });
    run.apply(Event::ModelDone {
        agent: AgentId::MAIN,
    });
    run.pass_pending();
    run.commands
}

fn apply_non_action(
    views: &[View],
    scene: &mut Scene,
    picker: &mut Picker,
    rng: &mut Rng,
    saw_children: &mut bool,
) -> Vec<Event> {
    for view in views {
        scene.apply(view);
    }
    let roster = picker::items(scene);
    picker.settle(&roster);
    if !roster.is_empty() {
        *saw_children = true;
        for key in non_action_burst(rng, &roster) {
            assert_eq!(picker.key(key, &roster), None, "key={key:?}");
        }
    }
    Vec::new()
}

/// Noninterference (#530): running both the direct `Engine::step` command tape
/// and the full multi-agent `Driver` demo with arbitrary non-action picker keys
/// yields zero picker `Action`s and identical engine `Command`s at every step.
#[test]
fn noninterference_engine_commands_identical_with_non_action_picker_keys() {
    let direct_base = run_direct_engine(|_| Vec::new());
    for seed in 0..50_u64 {
        let (mut rng, mut scene, mut picker, mut saw) = (
            Rng(seed.wrapping_add(11)),
            Scene::default(),
            Picker::default(),
            false,
        );
        let got =
            run_direct_engine(|v| apply_non_action(v, &mut scene, &mut picker, &mut rng, &mut saw));
        assert!(saw, "seed={seed} never saw children");
        assert_eq!(got, direct_base, "seed={seed}: commands diverged");
    }

    let demo_base = run_demo_driver(|_| Vec::new());
    for seed in 0..20_u64 {
        let (mut rng, mut scene, mut picker, mut saw) = (
            Rng(seed.wrapping_add(101)),
            Scene::default(),
            Picker::default(),
            false,
        );
        let got =
            run_demo_driver(|v| apply_non_action(v, &mut scene, &mut picker, &mut rng, &mut saw));
        assert!(saw, "seed={seed} never exercised non-empty roster");
        assert_eq!(got, demo_base, "seed={seed}: demo trace diverged");
    }

    // Calibration: a real Stop action (x then y) DOES change engine commands.
    let (mut scene, mut picker, mut stopped) = (Scene::default(), Picker::default(), false);
    let with_stop = run_direct_engine(|views| {
        views.iter().for_each(|v| scene.apply(v));
        let roster = picker::items(&scene);
        picker.settle(&roster);
        if !stopped && roster.len() >= 2 {
            stopped = true;
            assert_eq!(picker.key(Key::Down, &roster), None);
            assert_eq!(picker.key(Key::Stop, &roster), None);
            if let Some(Action::Stop(agent)) = picker.key(Key::Yes, &roster) {
                return vec![Event::Interrupt { agent }];
            }
        }
        Vec::new()
    });
    assert!(stopped);
    assert_ne!(
        with_stop, direct_base,
        "Stop action must affect engine commands"
    );
}

/// Property test over 200 seeded dynamic rosters (up to 16 children + tasks,
/// additions and retirements): non-action keys never emit any `Action`.
#[test]
fn noninterference_property_over_seeded_rosters_and_non_action_keys() {
    for seed in 0..200_u64 {
        let mut rng = Rng(seed.wrapping_mul(17).wrapping_add(3));
        let mut picker = Picker::default();
        let mut roster = vec![Item::Agent(AgentId::MAIN)];
        let (mut next_agent, mut next_task) = (1_u32, 1_u64);
        for _ in 0..40 {
            match rng.next(4) {
                0 if roster.len() < 17 => {
                    roster.push(Item::Agent(AgentId(next_agent)));
                    next_agent = next_agent.saturating_add(1);
                }
                1 if roster.len() < 19 => {
                    roster.push(Item::Task(next_task));
                    next_task = next_task.saturating_add(1);
                }
                2 if roster.len() > 2 => {
                    roster.remove(1 + rng.next(roster.len() - 1));
                }
                _ => {}
            }
            let effective: &[Item] = if roster.len() <= 1 { &[] } else { &roster };
            picker.settle(effective);
            for key in non_action_burst(&mut rng, effective) {
                assert_eq!(picker.key(key, effective), None, "seed={seed} key={key:?}");
            }
        }
    }
}
