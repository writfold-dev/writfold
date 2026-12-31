//! The limits a response states (#880): read as stated, or absent.
use super::loopback::{Reply, ok, serve};
use super::*;
use crate::provider::limits::{Head, READERS, reader};
use crate::provider::{Endpoint, OpenAi, Secret, Tape};
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, Released, Resets, Used, View, Window},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy, MockTools},
    port::{Model, ModelStep},
    replay::replay_in,
};

type TestResult = Result<(), String>;

fn read(head: &[(&str, &str)]) -> Vec<Window> {
    let head: Head = (head.iter())
        .map(|(name, said)| ((*name).to_owned(), (*said).to_owned()))
        .collect();
    reader(false).map_or_else(Vec::new, |reader| (reader.read)(&head, None))
}

const SIX: [(&str, &str); 6] = [
    ("x-ratelimit-limit-requests", "500"),
    ("x-ratelimit-remaining-requests", "499"),
    ("x-ratelimit-reset-requests", "120ms"),
    ("x-ratelimit-limit-tokens", "30000"),
    ("x-ratelimit-remaining-tokens", "17"),
    ("x-ratelimit-reset-tokens", "6m0s"),
];

fn window(name: &str, left: (u64, u64), after: u64, said: &str) -> Window {
    Window {
        name: name.into(),
        left: Some(left),
        resets: Some(Resets::After(after, said.into())),
        ..Window::default()
    }
}

#[test]
fn the_six_headers_are_two_windows() {
    let want = [
        window("requests", (499, 500), 1, "120ms"),
        window("tokens", (17, 30_000), 360, "6m0s"),
    ];
    assert_eq!(read(&SIX), want);
    for (said, after) in [("1s", 1), ("1h2m3.5s", 3_724), ("7.66s", 8), ("0s", 0)] {
        let got = read(&[("x-ratelimit-reset-tokens", said)]);
        let want = Some(Resets::After(after, said.into()));
        assert_eq!(got.first().and_then(|w| w.resets.clone()), want, "{said}");
    }
}

#[test]
fn some_missing_none_and_malformed_yield_no_part() {
    assert_eq!(read(&[]), []);
    assert_eq!(read(&[("retry-after", "3")]), []);
    let alone = read(&[("x-ratelimit-limit-requests", "500")]);
    assert_eq!(alone, [], "a limit with nothing left of it says no window");
    for bad in [
        "",
        "-1",
        "1e3",
        "12 ",
        "+5",
        "99999999999999999999",
        "soon",
        "5",
        "1d",
        "..s",
        "m",
    ] {
        for name in [
            "x-ratelimit-remaining-requests",
            "x-ratelimit-reset-requests",
        ] {
            // `5` is a count, and no length.
            if bad == "5" && name.contains("remaining") {
                continue;
            }
            let head = [("x-ratelimit-limit-requests", "500"), (name, bad)];
            assert_eq!(read(&head), [], "{name}: {bad:?}");
        }
    }
    for row in READERS {
        assert!(!row.id.is_empty() && row.says.starts_with("OpenAI"));
        assert!(row.page.is_some_and(|page| page.starts_with("https://")));
    }
    let plan = reader(true).map(|reader| (reader.read)(&Head::new(), None));
    assert_eq!(plan, Some(Vec::new()));
}

/// Stated or absent: every number of a window is a header's, taking a header
/// away takes exactly what was read from it, and nothing is supplied. Break:
/// count a missing remaining as zero.
#[test]
fn a_window_holds_only_what_a_header_said() {
    let mut dice = 0x5eed_u64;
    let mut roll = move |sides: u64| {
        dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (dice >> 33) % sides
    };
    for _ in 0..2_000 {
        let numbers: Vec<u64> = (0..6).map(|_| roll(1_000_000)).collect();
        let kept: Vec<usize> = (0..6).filter(|_| roll(3) > 0).collect();
        let said = |at: usize| match at % 3 {
            2 => format!("{}s", numbers[at]),
            _ => numbers[at].to_string(),
        };
        let texts: Vec<String> = (0..6).map(said).collect();
        let head: Vec<(&str, &str)> = (kept.iter())
            .map(|&at| (SIX[at].0, texts[at].as_str()))
            .collect();
        let got = read(&head);
        let has = |at: usize| kept.contains(&at);
        let want: Vec<Window> = [("requests", 0), ("tokens", 3)]
            .into_iter()
            .filter_map(|(name, at)| {
                let left = (has(at) && has(at + 1)).then(|| (numbers[at + 1], numbers[at]));
                let resets =
                    has(at + 2).then(|| Resets::After(numbers[at + 2], texts[at + 2].clone()));
                (left.is_some() || resets.is_some()).then(|| Window {
                    name: name.into(),
                    left,
                    resets,
                    ..Window::default()
                })
            })
            .collect();
        assert_eq!(got, want, "{head:?}");
    }
}

/// The steps and the request bytes of one exchange, with these headers.
fn exchange(head: &str, tape: Tape) -> Result<(Vec<ModelStep>, String), String> {
    let mut first = ok(TEXT);
    first.head = head.to_owned();
    let (base, seen) = serve(vec![first, ok(TEXT)]);
    let endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    let mut model = OpenAi::new(endpoint, "test-model".into());
    model.set_tape(tape);
    let say = |text: &str| {
        [Released::Prompt {
            text: text.into(),
            blocks: Vec::new(),
        }]
    };
    let steps = model.next(AgentId::MAIN, &say("one"));
    model.next(AgentId::MAIN, &say("two"));
    let seen = seen.lock().map_err(|e| e.to_string())?;
    let next = seen.get(1).and_then(|raw| raw.split_once("\r\n\r\n"));
    Ok((steps, next.ok_or("no second request")?.1.to_owned()))
}

/// The headers reach the reader through the transport and through a
/// recording, and the next request is the same with them and without.
#[test]
fn a_statement_reaches_the_steps_and_no_request() -> TestResult {
    let head = "X-RateLimit-Limit-Tokens: 30000\r\nX-RateLimit-Remaining-Tokens: 17\r\n";
    let stated = |steps: &[ModelStep]| match steps.first() {
        Some(ModelStep::Stated(stated)) => Some(stated.windows.clone()),
        _ => None,
    };
    let want = Some(vec![Window {
        name: "tokens".into(),
        left: Some((17, 30_000)),
        ..Window::default()
    }]);
    let dir = writfold_runtime::testdir::Dir::new("limits").map_err(|e| e.to_string())?;
    let at = dir.join("tape.jsonl");
    let (steps, with) = exchange(head, Tape::record(&at)?)?;
    assert_eq!(stated(&steps), want);
    let (steps, without) = exchange("", Tape::Off)?;
    assert_eq!(stated(&steps), None);
    assert_eq!(with, without, "a statement changes no request");
    let mut again = OpenAi::new(
        Endpoint::new("replay".into(), Secret::new("replay".into())?),
        "test-model".into(),
    );
    again.set_tape(Tape::replay(&at)?);
    let one = [Released::Prompt {
        text: "one".into(),
        blocks: Vec::new(),
    }];
    assert_eq!(stated(&again.next(AgentId::MAIN, &one)), want);
    Ok(())
}

/// A limit reached is when the numbers matter: a refused request's headers
/// are read too, and a recording keeps them.
#[test]
fn a_refused_request_states_its_windows() -> TestResult {
    let refused = || Reply {
        status: 429,
        head: "X-RateLimit-Limit-Tokens: 30000\r\nX-RateLimit-Remaining-Tokens: 0\r\n".into(),
        body: br#"{"error":{"message":"Rate limit reached","code":"insufficient_quota"}}"#.to_vec(),
    };
    let (base, _) = serve(vec![refused()]);
    let endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    let mut model = OpenAi::new(endpoint, "test-model".into());
    let dir = writfold_runtime::testdir::Dir::new("limits-refused").map_err(|e| e.to_string())?;
    let at = dir.join("tape.jsonl");
    model.set_tape(Tape::record(&at)?);
    let mut again = OpenAi::new(
        Endpoint::new("replay".into(), Secret::new("replay".into())?),
        "test-model".into(),
    );
    let one = [Released::Prompt {
        text: "one".into(),
        blocks: Vec::new(),
    }];
    let steps = model.next(AgentId::MAIN, &one);
    again.set_tape(Tape::replay(&at)?);
    for steps in [steps, again.next(AgentId::MAIN, &one)] {
        let [
            ModelStep::Stated(stated),
            ModelStep::Usage(used),
            ModelStep::Failed(_),
        ] = steps.as_slice()
        else {
            return Err(format!("{steps:?}"));
        };
        assert_eq!(
            stated.windows.first().and_then(|w| w.left),
            Some((0, 30_000))
        );
        assert_eq!(*used, Used::default(), "no token is counted");
    }
    Ok(())
}

/// The screen of a replayed session is told what the live one was.
#[test]
fn a_replayed_journal_states_the_same_windows() -> TestResult {
    let mut first = ok(TEXT);
    first.head = "X-RateLimit-Reset-Tokens: 6m0s\r\n".to_owned();
    let (base, _) = serve(vec![first]);
    let endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    let mut model = OpenAi::new(endpoint, "test-model".into());
    let (mut engine, _) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let (tools, mut driver) = (MockTools { tools: Vec::new() }, Driver::default());
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "one".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 100);
    let mut again = OpenAi::new(
        Endpoint::new("replay".into(), Secret::new("replay".into())?),
        "test-model".into(),
    );
    let (engine, commands) = Engine::new();
    let (_, commands) = replay_in(engine, commands, journal.events, &mut again);
    let told = commands.iter().find_map(|command| match command {
        Command::Show(View::Limits {
            request, stated, ..
        }) => Some((*request, stated.windows.clone())),
        _ => None,
    });
    let window = Window {
        name: "tokens".into(),
        resets: Some(Resets::After(360, "6m0s".into())),
        ..Window::default()
    };
    assert_eq!(told, Some((1, vec![window])));
    Ok(())
}
