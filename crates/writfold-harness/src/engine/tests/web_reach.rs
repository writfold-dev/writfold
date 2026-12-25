//! The `web` call (#677): refused outside the allowlist without asking, asked
//! once per origin, and a session approval covers exactly its origin.
use super::batch::{started, waits, want};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event};
use crate::id::{AgentId, CallId, RequestId};
use crate::site::{Site, Verdict};
use crate::standings::{Reach, Standings};
use crate::tool::Kind;
use writfold_core::native::approval::{Mode, Standing};

const MAIN: AgentId = AgentId::MAIN;

fn lists(operator: &[&str], project: Option<&[&str]>) -> Standings {
    let own = |list: &[&str]| list.iter().map(|o| (*o).to_owned()).collect();
    Standings {
        web_operator: own(operator),
        web_project: project.map(own),
        ..Standings::default().says(&[(Reach::Web, Standing::Ask)])
    }
}

fn engine(standings: Standings) -> Engine {
    started().with_standings(standings)
}

/// The main agent asks to fetch `url`; the site passes it.
fn fetch(engine: &mut Engine, url: &str) -> Vec<Command> {
    let all = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![want("web", Kind::Web, url)],
    });
    let mut out = Vec::new();
    for (agent, site, consult, call) in waits(&all) {
        assert_eq!(site, Site::PreTool);
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
    out
}

/// The call came back: the next step can begin.
fn finish(engine: &mut Engine, call: u64) {
    let back = engine.step(Event::ToolReturned {
        call: CallId(call),
        outcome: super::batch::ok("page"),
    });
    for (agent, site, consult, call) in waits(&back) {
        engine.step(super::children::pass(agent, site, consult, call));
    }
}

fn asked(commands: &[Command]) -> usize {
    (commands.iter())
        .filter(|c| matches!(c, Command::Ask { .. }))
        .count()
}

fn dispatched(commands: &[Command]) -> Vec<CallId> {
    (commands.iter())
        .filter_map(|c| match c {
            Command::Dispatch { permit } => Some(permit.call().id),
            _ => None,
        })
        .collect()
}

fn refused(commands: &[Command]) -> String {
    (commands.iter())
        .filter_map(|c| match c {
            Command::Show(crate::event::View::Refused { reason, .. }) => Some(reason.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_web_call_is_a_web_reach_and_a_network_effect() {
    let call = crate::tool::Call {
        id: CallId(1),
        agent: MAIN,
        tool: "web".into(),
        kind: Kind::Web,
        subject: "https://example.org/a".into(),
        args: String::new(),
        net: false,
        shows: Vec::new(),
        commit: None,
    };
    let wants = crate::engine::tests::declared::of(&call);
    assert_eq!(crate::standings::reaches_in(&wants.must), [Reach::Web]);
    assert_eq!(
        crate::engine::effect::of(&call),
        writfold_core::native::grants::Effect::Network
    );
}

#[test]
fn a_bad_url_and_an_origin_the_project_leaves_out_are_refused_without_asking() {
    for (standings, url) in [
        (
            lists(&["https://example.org"], Some(&["https://elsewhere.org"])),
            "https://example.org/a",
        ),
        (lists(&[], Some(&[])), "https://other.org/a"),
        (
            lists(&["https://example.org"], None),
            "https://user:pw@example.org/",
        ),
        (lists(&["https://example.org"], None), "file:///etc/passwd"),
    ] {
        let mut engine = engine(standings);
        let out = fetch(&mut engine, url);
        assert_eq!(asked(&out), 0, "{url}: asked");
        assert!(dispatched(&out).is_empty(), "{url}: ran");
        assert!(
            !refused(&out).is_empty(),
            "{url}: no refusal shown: {out:?}"
        );
    }
}

/// #1339: nobody spoke about an origin on no list, so it is asked about;
/// `web = "held"` alone holds no origin. A listed one is held.
#[test]
fn an_origin_on_no_list_is_asked_about_and_a_listed_one_is_held() {
    let held = |operator: &[&str]| Standings {
        web_operator: operator.iter().map(|o| (*o).to_owned()).collect(),
        ..Standings::default().says(&[(Reach::Web, Standing::Held)])
    };
    for operator in [&[][..], &["https://example.org"]] {
        let mut engine = engine(held(operator));
        let out = fetch(&mut engine, "https://other.org/a");
        assert_eq!(asked(&out), 1, "{out:?}");
        assert!(dispatched(&out).is_empty());
    }
    let mut engine = engine(held(&["https://example.org"]));
    let out = fetch(&mut engine, "https://example.org/a");
    assert_eq!((asked(&out), dispatched(&out).len()), (0, 1), "{out:?}");
}

/// Open asks nothing: a public origin is fetched, and an address of this
/// machine only when it is listed, with the lines that list it.
#[test]
fn open_fetches_a_public_origin_and_a_local_one_only_when_listed() {
    let fetched = |operator: &[&str], url: &str| {
        let mut engine = engine(lists(operator, None));
        engine.mode = Some(Mode::Open);
        let out = fetch(&mut engine, url);
        assert_eq!(asked(&out), 0, "{url}");
        let next = out.iter().find_map(|command| match command {
            Command::Show(crate::event::View::Refused { fix, .. }) => fix.clone(),
            _ => None,
        });
        (dispatched(&out).len(), next.unwrap_or_default())
    };
    assert_eq!(fetched(&[], "https://example.org/a").0, 1);
    let listed = ["http://127.0.0.1:8000"];
    assert_eq!(fetched(&listed, "http://127.0.0.1:8000/a").0, 1);
    let next = "write the two lines `[web]` and `allow = [\"http://127.0.0.1:8000\"]` in your ~/.config/writfold/harness.toml (a new file starts with `schema = \"writfold-harness/1\"`)";
    assert_eq!(
        fetched(&[], "http://127.0.0.1:8000/a"),
        (0, next.to_owned())
    );
}

#[test]
fn a_listed_origin_asks_and_a_session_answer_holds_exactly_that_origin() {
    let mut engine = engine(lists(
        &["https://example.org", "https://docs.example.org"],
        None,
    ));
    let first = fetch(&mut engine, "https://example.org/a");
    assert_eq!(asked(&first), 1);
    let digest = engine
        .asks
        .first()
        .map(|open| engine.digest.of(&open.call))
        .unwrap_or_default();
    let out = engine.step(Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Session,
        words: 2,
        said: None,
        folders: false,
        digest,
    });
    assert_eq!(dispatched(&out).len(), 1, "the answer lets it run");
    // The same origin, another page: held. A listed neighbour: asks.
    finish(&mut engine, 1);
    let again = fetch(&mut engine, "https://example.org/b?q=1");
    assert_eq!(asked(&again), 0, "the origin is held");
    assert_eq!(dispatched(&again).len(), 1, "{again:?}");
    finish(&mut engine, 2);
    let neighbour = fetch(&mut engine, "https://docs.example.org/a");
    assert_eq!(asked(&neighbour), 1, "a different origin asks again");
}

#[test]
fn an_operator_who_holds_web_is_not_asked_and_one_who_turns_it_off_refuses() {
    let mut held =
        engine(lists(&["https://example.org"], None).says(&[(Reach::Web, Standing::Held)]));
    let out = fetch(&mut held, "https://example.org/a");
    assert_eq!((asked(&out), dispatched(&out).len()), (0, 1));
    let mut off =
        engine(lists(&["https://example.org"], None).says(&[(Reach::Web, Standing::Off)]));
    let out = fetch(&mut off, "https://example.org/a");
    assert!(dispatched(&out).is_empty());
    assert!(refused(&out).contains("turns off"), "{out:?}");
}
