//! The `web` call (#677): refused outside the allowlist without asking, asked
//! once per origin, and a session approval covers exactly its origin.
use super::batch::{started, waits, want};
use super::lent::{boxed, judged, without_network};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event};
use crate::id::{AgentId, CallId, RequestId};
use crate::site::{Site, Verdict};
use crate::standings::{Reach, Standings};
use crate::tool::Kind;
use crate::wants::{Act, At};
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
        crate::engine::effect::of(&call, Some(&wants)),
        writfold_core::native::authority::Act::Fetch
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

/// Open asks nothing: an origin the call names is fetched, listed or not,
/// also an address of this machine.
#[test]
fn open_holds_whatever_origin_the_call_names() {
    for url in ["https://example.org/a", "http://127.0.0.1:8000/a"] {
        let mut engine = engine(lists(&[], None));
        engine.mode = Some(Mode::Open);
        let out = fetch(&mut engine, url);
        assert_eq!((asked(&out), dispatched(&out).len()), (0, 1), "{url}");
    }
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

/// #1353 / #1439: a child without the network whose `askable` names `network`
/// gets a one-call question for `web` (same as a command that needs the
/// network), and that lent box never offers to keep a site for the session.
#[test]
fn a_child_without_the_web_gets_no_box_to_keep_a_site_from() {
    let mut eng = engine(lists(&[], None));
    let child = without_network(&mut eng, MAIN, 1, true);
    let out = judged(
        &mut eng,
        child,
        want("web", Kind::Web, "https://example.org/a"),
    );
    assert!(
        boxed(&out).is_some(),
        "askable child was not asked: {out:?}"
    );
    if let Some((detail, has_argv)) = boxed(&out) {
        assert!(
            detail.offered.is_empty() && !has_argv,
            "{detail:?} {has_argv}"
        );
        assert!(
            detail
                .once
                .iter()
                .any(|row| row.contains("was started without the network")),
            "{detail:?}"
        );
    }
    assert!(!super::modes::ran(&out), "{out:?}");
    // Without `network` in `askable`, it is refused with no box.
    let mut eng = engine(lists(&[], None));
    let unasked = without_network(&mut eng, MAIN, 1, false);
    let out = judged(
        &mut eng,
        unasked,
        want("web", Kind::Web, "https://example.org/a"),
    );
    assert!(boxed(&out).is_none() && !super::modes::ran(&out), "{out:?}");
    assert!(refused(&out).contains("holds no network grant"), "{out:?}");
}

/// The main agent asks to fetch `url`, which its tool placed as guarded: an
/// address of this machine or of a private network (#1355).
fn guarded(engine: &mut Engine, url: &str) -> Vec<Command> {
    let mut asks = want("web", Kind::Web, url);
    let origin = crate::web::origin_of(url).unwrap_or_default();
    let fetch = crate::wants::Want::new(Act::Fetch, At::Guarded, vec![origin]);
    asks.wants = Some(Ok(Box::new(crate::wants::Wants::must(vec![fetch]))));
    judged(engine, MAIN, asks)
}

/// The words a yes for the session would be held for, after a yes for the
/// session is given to the box of `out`.
fn yes_for_the_session(engine: &mut Engine, out: &[Command]) -> Option<Vec<String>> {
    let offered = out.iter().find_map(|command| match command {
        Command::Show(crate::event::View::Asked { argv, .. }) => argv.clone(),
        _ => None,
    });
    let open = engine.asks.first()?;
    let (request, digest) = (open.request, engine.digest.of(&open.call));
    engine.step(Event::OperatorAnswer {
        request,
        answer: Answer::Session,
        words: 2,
        said: None,
        folders: false,
        digest,
    });
    offered
}

/// An address written as one is asked about once a session; anything else
/// that reaches this machine or a private network is asked every time.
#[test]
fn a_session_yes_covers_a_written_address_and_nothing_that_only_resolves_there() {
    for (url, lasts) in [
        ("http://127.0.0.1:8000/a", true),
        ("http://localhost:3000/a", true),
        ("http://intra.example/a", false),
        ("http://169.254.169.254/latest", false),
    ] {
        let mut engine = engine(lists(&[], None));
        let first = guarded(&mut engine, url);
        assert_eq!(asked(&first), 1, "{url}");
        let offered = yes_for_the_session(&mut engine, &first);
        assert_eq!(offered.is_some(), lasts, "{url}: {offered:?}");
        finish(&mut engine, 1);
        let again = guarded(&mut engine, url);
        assert_eq!(asked(&again), usize::from(!lasts), "{url}");
    }
}

/// A yes for a site given while it was public covers no later call that
/// reaches a private address through it.
#[test]
fn a_session_yes_for_a_public_site_does_not_follow_it_to_a_private_address() {
    let mut engine = engine(lists(&[], None));
    let first = fetch(&mut engine, "https://example.org/a");
    assert!(yes_for_the_session(&mut engine, &first).is_some());
    finish(&mut engine, 1);
    assert_eq!(asked(&guarded(&mut engine, "https://example.org/b")), 1);
}

/// With nobody to ask, the refusal names the line for the operator's file.
#[test]
fn a_refusal_with_nobody_to_ask_says_what_would_hold_the_address() {
    for (url, says) in [
        (
            "http://127.0.0.1:8000/a",
            "`scopes = [\\\"web:http://127.0.0.1:8000\\\"]`",
        ),
        (
            "http://host.docker.internal:3000/a",
            "no list covers this name; for a server of your own, write its address itself",
        ),
        (
            "http://169.254.169.254/latest",
            "none: no list covers this address",
        ),
    ] {
        let mut engine = engine(lists(&[], None)).without_operator();
        let out = guarded(&mut engine, url);
        assert_eq!(asked(&out), 0, "{url}");
        assert!(format!("{out:?}").contains(says), "{url}: {out:?}");
    }
}

/// The box of a name that is asked every time says what would hold the
/// server; the box of an address that nothing holds does not.
#[test]
fn the_box_of_a_name_says_to_write_the_address() {
    for (url, says) in [
        ("http://host.docker.internal:3000/a", true),
        ("http://169.254.169.254/latest", false),
    ] {
        let mut engine = engine(lists(&[], None));
        let out = format!("{:?}", guarded(&mut engine, url));
        assert!(out.contains("asked every time"), "{url}: {out}");
        assert_eq!(
            out.contains("write its address itself"),
            says,
            "{url}: {out}"
        );
    }
}

/// The box of a name lists what it resolved to, which the yes is for.
#[test]
fn the_box_of_a_name_lists_the_addresses_a_yes_reaches() {
    let mut engine = engine(lists(&[], None));
    let mut asks = want("web", Kind::Web, "http://intra.example/a");
    let name = ["http://intra.example", "10.0.0.7", "fd00::7"].map(str::to_owned);
    let fetch = crate::wants::Want::new(Act::Fetch, At::Guarded, name.to_vec());
    asks.wants = Some(Ok(Box::new(crate::wants::Wants::must(vec![fetch]))));
    let out = format!("{:?}", judged(&mut engine, MAIN, asks));
    assert!(
        out.contains("a yes reaches these addresses only: 10.0.0.7, fd00::7"),
        "{out}"
    );
}
