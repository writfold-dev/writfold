//! What every kind of call gets in every mode, under every kind of word
//! (#1348): the engine's judgement, then the tool's own admission, printed
//! and held against `tests/golden/authority_table.txt`. The diff of that
//! file is the review of a change to who decides. No command is started and
//! nothing is fetched. `WRITFOLD_BLESS=1 cargo test -p writfold-agent
//! authority_table` prints it anew.
mod admission;
mod judged;
mod rows;
mod screen;

use std::fmt::Write as _;
use writfold_core::native::approval::Mode;

type TestResult = Result<(), String>;

const MODES: [(Mode, &str); 4] = [
    (Mode::Confirm, "confirm"),
    (Mode::Auto, "auto"),
    (Mode::Flow, "flow"),
    (Mode::Open, "open"),
];

/// What is said of the call, by whom.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Said {
    Nothing,
    Held,
    Ask,
    Off,
    ProjectNo,
    NetworkOff,
    Child,
    Writer,
    NoOperator,
    RuleDeny,
    RuleAsk,
    RuleOwed,
    ChangeOff,
    FoldersOff,
    PublishOff,
    EveryRight,
    NoNetwork,
    OutsideOff,
    NamesNetwork,
}

const SAID: [(Said, &str); 12] = [
    (Said::Nothing, "nothing said"),
    (Said::Held, "operator held"),
    (Said::Ask, "operator ask"),
    (Said::Off, "operator off"),
    (Said::ProjectNo, "project no"),
    (Said::NetworkOff, "network off"),
    (Said::Child, "a child"),
    (Said::Writer, "writing child"),
    (Said::NoOperator, "no operator"),
    (Said::RuleDeny, "rule denies"),
    (Said::RuleAsk, "rule asks"),
    (Said::RuleOwed, "owed, refused"),
];

/// What a command or a gate could get around: asked of those rows only.
const OF_COMMANDS: [(Said, &str); 7] = [
    (Said::ChangeOff, "change off"),
    (Said::FoldersOff, "folders off"),
    (Said::PublishOff, "publish off"),
    (Said::EveryRight, "child, all"),
    (Said::NoNetwork, "child, no net"),
    (Said::NamesNetwork, "no net, names it"),
    (Said::OutsideOff, "outside off"),
];

const GOLDEN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/golden/authority_table.txt"
);

/// A resolver that knows one name, of a private address: the table is one on
/// every machine.
fn fixed_names() -> crate::tools::web::address::Resolve {
    std::sync::Arc::new(|netloc: &str| match netloc {
        "intra.example:443" => Ok(vec![std::net::SocketAddr::from(([10, 0, 0, 7], 443))]),
        _ => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
    })
}

fn printed() -> Result<String, String> {
    let place = admission::Place::new()?;
    let mut out = String::from(
        "What each call gets: the engine's judgement, then the tool's admission;\n\
         after `yes:`, what it runs as once the operator allowed it once.\n\
         `effects` is what the call does, by its tool: act, place, target.\n\
         `$T` is the work tree, `$B` a folder beyond it, `$H` the home folder.\n",
    );
    for row in rows::rows(&place) {
        writeln!(out, "\n== {}", row.name).map_err(|why| why.to_string())?;
        // What the call does, as its tool says it (#1350).
        if let Some(effects) = place.effects(&row) {
            writeln!(out, "effects        | {effects}").map_err(|why| why.to_string())?;
        }
        let commands =
            matches!(row.wanted.tool.as_str(), "run") || row.wanted.subject.starts_with("gate ");
        let more = if commands { &OF_COMMANDS[..] } else { &[] };
        for &(said, words) in SAID.iter().chain(more) {
            write!(out, "{words:14}").map_err(|why| why.to_string())?;
            for (mode, name) in MODES {
                let cell = judged::cell(&place, &row, (said, mode))?;
                write!(out, " | {name}: {}", place.plain(&cell)).map_err(|why| why.to_string())?;
            }
            out.push('\n');
        }
    }
    kept(&place, &mut out)?;
    Ok(out)
}

/// The yeses a mode keeps (#1297): what the same call gets after a yes for
/// the session, from the session's own agent, or in the two child rows from
/// a child.
fn kept(place: &admission::Place, out: &mut String) -> Result<(), String> {
    let calls = rows::rows(place);
    for name in [
        "run with network",
        "commit",
        "web, an origin on no list",
        "web, an address of this machine on no list",
        "web, a listed name of a private address",
        "web, a listed link-local address",
    ] {
        let row = calls.iter().find(|row| row.name == name).ok_or(name)?;
        writeln!(out, "\n== {name}, again after a yes for the session")
            .map_err(|why| why.to_string())?;
        for &(said, words) in &SAID {
            write!(out, "{words:14}").map_err(|why| why.to_string())?;
            for (mode, mode_name) in MODES {
                let cell = judged::again(place, row, (said, mode))?;
                write!(out, " | {mode_name}: {cell}").map_err(|why| why.to_string())?;
            }
            out.push('\n');
        }
    }
    Ok(())
}

#[test]
fn every_cell_is_as_the_golden_table_has_it() -> TestResult {
    let now = printed()?;
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        return std::fs::write(GOLDEN, now).map_err(|why| why.to_string());
    }
    let kept = std::fs::read_to_string(GOLDEN).map_err(|why| format!("{GOLDEN}: {why}"))?;
    let differs: Vec<(&str, &str)> = (kept.lines().zip(now.lines()))
        .filter(|(kept, now)| kept != now)
        .take(5)
        .collect();
    assert!(
        kept == now,
        "the table changed; review it and print it anew with WRITFOLD_BLESS=1: {differs:#?}"
    );
    Ok(())
}

#[test]
fn every_tool_of_the_registry_has_a_row() -> TestResult {
    let place = admission::Place::new()?;
    let rows = rows::rows(&place);
    let registry = include_str!("tools.rs");
    let tools = registry.lines().filter_map(|line| {
        let (name, rest) = line.trim().strip_prefix('"')?.split_once('"')?;
        rest.starts_with(" => Some(&self.").then_some(name)
    });
    let mut seen = 0;
    for tool in tools {
        assert!(
            rows.iter().any(|row| row.wanted.tool == tool),
            "the tool `{tool}` has no row in the authority table"
        );
        seen += 1;
    }
    assert!(seen >= 12, "the registry was not read: {seen}");
    Ok(())
}
