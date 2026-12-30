//! A cover row whose cited file is not here (#239): the item stays
//! `stale`, flagged `!dangling`, and says `cited file is not here`, never
//! `moved`; `kb lint` names the row (`ref.absent`) and `kb check`'s
//! definitions row is not clean; with the file back the row reads as
//! before.
mod checklist;
mod support;

use checklist::{REVIEW, RUN, UNIT, cover, item, put, status};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::checklist::Outcome;
use writfold_kb::write::Write;
use writfold_kb::write::observe::Observe;

const PROBE: &str =
    "schema = \"writfold-source/1\"\nkind = \"probe\"\nfreshness = \"ttl\"\ndefault_ttl = \"1d\"\n";

fn set_up() -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    put(&w.kb.join(".writfold/gates/review.toml"), REVIEW)?;
    put(&w.kb.join(".writfold/sources/probe.toml"), PROBE)?;
    Ok(w)
}

fn look(w: &World) -> TestResult<String> {
    let o = Observe {
        source: "probe".into(),
        locator: "p99".into(),
        status: "ok".into(),
        run: Some(RUN.into()),
        ..Observe::default()
    };
    let out = writfold_kb::run(&w.request(Verb::Write(Write::Observe(o))))?;
    Ok((out.text.lines())
        .find_map(|l| l.split("recorded ").nth(1))
        .and_then(|rest| rest.split(' ').next())
        .ok_or("no path")?
        .to_owned())
}

fn lint(w: &World) -> String {
    let mut request = w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    });
    request.json = true;
    match writfold_kb::run(&request) {
        Ok(out) => out.text,
        Err(e) => e.to_string(),
    }
}

#[test]
fn an_absent_cited_file_is_not_here_never_moved() -> TestResult {
    let w = set_up()?;
    let path = look(&w)?;
    cover(&w, "errors", Outcome::Supported, &[&path])?;
    let (text, _) = status(&w)?;
    assert_eq!(item(&text, "errors"), "supported", "{text}");
    let file = w.kb.join(&path);
    let bytes = std::fs::read(&file)?;
    std::fs::remove_file(&file)?;
    let (text, _) = status(&w)?;
    assert_eq!(item(&text, "errors"), "stale", "{text}");
    assert!(
        text.contains(&format!("cited file is not here: {path} (recorded"))
            && text.contains("!dangling"),
        "{text}"
    );
    assert!(!text.contains("moved"), "{text}");
    assert!(text.contains(" dangling=1"), "{text}");
    assert!(
        text.contains("gate review [stale]") || text.contains("gate review [open]"),
        "{text}"
    );
    let refused = match cover(&w, "record", Outcome::Supported, &[&path]) {
        Ok(out) => format!("not refused: {}", out.text),
        Err(e) => e.to_string(),
    };
    assert!(refused.contains("is not grounded (not-here)"), "{refused}");
    let found = lint(&w);
    assert!(
        found.contains("ref.absent") && found.contains(&path),
        "{found}"
    );
    let checked = writfold_kb::run(&w.request(Verb::Check { scope: None }));
    let checked = match checked {
        Ok(out) => out.text,
        Err(e) => e.to_string(),
    };
    assert!(!checked.contains("check definitions [clean]"), "{checked}");
    // Another clone that has the file reads the row as before.
    std::fs::write(&file, bytes)?;
    let (text, _) = status(&w)?;
    assert_eq!(item(&text, "errors"), "supported", "{text}");
    assert!(!lint(&w).contains("ref.absent"));
    Ok(())
}
