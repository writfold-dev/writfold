//! `kb policy --use` (#727): what names each declared thing and which
//! records on this clone name it. Always exit 0; "no record on this
//! clone", never "unused"; a source not read whole gives `unknown`; reads
//! only.
mod support;

use serde_json::Value;
use std::path::Path;
use support::{TestResult, World, world};
use writfold_kb::Verb;

fn put(w: &World, path: &str, text: &str) -> TestResult {
    let at = w.kb.join(path);
    std::fs::create_dir_all(at.parent().ok_or("parent")?)?;
    std::fs::write(at, text)?;
    Ok(())
}

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"saw:skill:rust\", \"gate:unit\"]\naction = \"deny\"\n";
const GATE: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n";
const LONE: &str = "schema = \"writfold-gate/1\"\nid = \"links\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n";

fn skill(id: &str, extra: &str) -> String {
    format!("schema = \"writfold-skill/1\"\nid = \"{id}\"\n{extra}instructions = \"x\"\n")
}

fn fixture() -> TestResult<World> {
    let w = world(&[])?;
    put(&w, ".writfold/guards/r.toml", RULE)?;
    put(&w, ".writfold/gates/unit.toml", GATE)?;
    put(&w, ".writfold/gates/links.toml", LONE)?;
    put(&w, ".writfold/skills/rust.toml", &skill("rust", ""))?;
    put(&w, ".writfold/skills/diagrams.toml", &skill("diagrams", ""))?;
    put(
        &w,
        ".writfold/skills/notes.toml",
        &skill("notes", "called_by = \"person\"\n"),
    )?;
    Ok(w)
}

fn ledger(w: &World, session: &str, text: &str) -> TestResult {
    let at =
        w.kb.join(".git/writfold/sessions")
            .join(format!("{session}.jsonl"));
    std::fs::create_dir_all(at.parent().ok_or("parent")?)?;
    std::fs::write(at, text)?;
    Ok(())
}

const SKILL_LINE: &str = "{\"schema\":\"writfold-session-event/1\",\"at\":\"2026-12-05T10:00:00Z\",\"session\":\"s1\",\"actor\":\"a\",\"actor_type\":\"main\",\"event\":\"post-tool\",\"kind\":\"skill\",\"tool\":\"Skill\",\"subject\":\"rust\",\"path\":null,\"digest\":null,\"via\":\"hook\"}\n";

fn use_json(w: &World) -> TestResult<Value> {
    let mut request = w.request(Verb::Policy(writfold_kb::PolicyVerb::Use));
    request.json = true;
    Ok(serde_json::from_str(&writfold_kb::run(&request)?.text)?)
}

fn row<'a>(answer: &'a Value, kind: &str, id: &str) -> TestResult<&'a Value> {
    let rows = answer["rows"].as_array().ok_or("rows")?;
    rows.iter()
        .find(|r| r["kind"] == kind && r["id"] == id)
        .ok_or_else(|| format!("no row {kind} {id}: {answer}").into())
}

fn text(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Policy(writfold_kb::PolicyVerb::Use)))
}

#[test]
fn a_ledger_line_counts_and_the_rest_say_none_on_this_clone() -> TestResult {
    let w = fixture()?;
    ledger(&w, "s1", SKILL_LINE)?;
    let (out, exit) = text(&w)?;
    assert_eq!(exit, 0, "{out}");
    assert!(out.contains("skill rust"), "{out}");
    let a = use_json(&w)?;
    assert_eq!(row(&a, "skill", "rust")?["record"]["count"], 1, "{a}");
    assert_eq!(
        row(&a, "skill", "rust")?["record"]["last"],
        "2026-12-05T10:00:00Z"
    );
    assert_eq!(row(&a, "skill", "diagrams")?["record"]["count"], 0);
    assert!(out.contains("record=none on this clone"), "{out}");
    assert!(
        out.lines()
            .filter(|l| !l.starts_with('#'))
            .all(|l| !l.contains("unused"))
    );
    Ok(())
}

#[test]
fn what_names_a_definition_and_what_nothing_does() -> TestResult {
    let w = fixture()?;
    let a = use_json(&w)?;
    let rust = row(&a, "skill", "rust")?;
    assert_eq!(rust["named_by"][0]["kind"], "rule", "{a}");
    assert_eq!(rust["named_by"][0]["id"], "r");
    let (out, _) = text(&w)?;
    let line = |id: &str| out.lines().find(|l| l.starts_with(id)).map(str::to_owned);
    assert!(
        line("skill diagrams")
            .ok_or("diagrams")?
            .contains("named-by=none"),
        "{out}"
    );
    assert!(
        line("skill diagrams")
            .ok_or("diagrams")?
            .contains("!unreferenced")
    );
    assert!(
        line("skill notes")
            .ok_or("notes")?
            .contains("named-by=person"),
        "{out}"
    );
    assert_eq!(row(&a, "skill", "notes")?["called_by"], "person");
    assert_eq!(row(&a, "skill", "diagrams")?["called_by"], Value::Null);
    Ok(())
}

#[test]
fn receipts_and_statements_name_a_gate() -> TestResult {
    let w = fixture()?;
    put(
        &w,
        "runs/r1/gates/unit-20261205T100000Z-aaaaaa.json",
        "{\"gate\":\"unit\",\"recorded\":\"2026-12-05T10:00:00Z\"}",
    )?;
    put(
        &w,
        "runs/r1/statements/unit-20261206T100000Z-bbbbbb.json",
        "{\"obligation\":\"unit\",\"recorded\":\"2026-12-06T10:00:00Z\"}",
    )?;
    let a = use_json(&w)?;
    let unit = row(&a, "gate", "unit")?;
    assert_eq!(unit["record"]["count"], 2, "{a}");
    assert_eq!(unit["record"]["last"], "2026-12-06T10:00:00Z");
    assert_eq!(row(&a, "gate", "links")?["record"]["count"], 0);
    Ok(())
}

#[test]
fn a_torn_ledger_gives_unknown_never_none() -> TestResult {
    let w = fixture()?;
    ledger(&w, "s1", &format!("{SKILL_LINE}{{\"schema\":"))?;
    let (out, exit) = text(&w)?;
    assert_eq!(exit, 0);
    let line = out
        .lines()
        .find(|l| l.starts_with("skill diagrams"))
        .ok_or("row")?;
    assert!(
        line.contains("record=unknown: session ledgers not read whole"),
        "{line}"
    );
    // The skill the whole lines name is still counted.
    let rust = out
        .lines()
        .find(|l| l.starts_with("skill rust"))
        .ok_or("row")?;
    assert!(rust.contains("record=1 in 1 session"), "{rust}");
    // A gate no ledger could name is not made unknown by it.
    let gate = out
        .lines()
        .find(|l| l.starts_with("gate links"))
        .ok_or("row")?;
    assert!(gate.contains("record=none on this clone"), "{gate}");
    assert!(out.contains("sources=partial"), "{out}");
    Ok(())
}

#[test]
fn a_rule_is_counted_from_the_guard_log() -> TestResult {
    let w = fixture()?;
    let entry = "{\"schema\":\"writfold-guard-log/1\",\"at\":\"2026-12-07T09:00:00Z\",\"session\":\"s9\",\"kind\":\"matched\",\"rule\":\"r\",\"decided\":\"deny\"}\n";
    let at = w.kb.join(".git/writfold/guard-log.jsonl");
    std::fs::create_dir_all(at.parent().ok_or("parent")?)?;
    std::fs::write(at, entry)?;
    let a = use_json(&w)?;
    assert_eq!(row(&a, "rule", "r")?["record"]["count"], 1, "{a}");
    assert_eq!(row(&a, "rule", "r")?["record"]["sources"][0], "guard log");
    Ok(())
}

fn tree(dir: &Path, out: &mut Vec<(String, u64)>) -> TestResult {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        if e.file_name().to_string_lossy().starts_with("kb-index") {
            continue;
        }
        let m = e.metadata()?;
        match m.is_dir() {
            true => tree(&e.path(), out)?,
            false => out.push((e.path().display().to_string(), m.len())),
        }
    }
    Ok(())
}

#[test]
fn it_writes_nothing_and_the_exit_is_zero_with_no_records_at_all() -> TestResult {
    let w = fixture()?;
    let (mut before, mut after) = (Vec::new(), Vec::new());
    tree(&w.kb, &mut before)?;
    let (out, exit) = text(&w)?;
    tree(&w.kb, &mut after)?;
    before.sort();
    after.sort();
    assert_eq!(before, after);
    assert_eq!(exit, 0, "{out}");
    assert!(out.contains("no record on this clone"), "{out}");
    Ok(())
}

#[test]
fn kb_check_carries_the_use_area_and_never_raises_the_exit() -> TestResult {
    let w = fixture()?;
    let (out, _) = w.run(&w.request(Verb::Check { scope: None }))?;
    let line = out
        .lines()
        .find(|l| l.starts_with("check use"))
        .ok_or_else(|| out.clone())?;
    assert!(line.contains("sources=whole"), "{line}");
    assert!(!line.contains("attention"), "{line}");
    Ok(())
}

/// A golden over a fixture KB with one definition of each state: named and
/// counted, named and not counted, named by a person, named by nothing,
/// counted from a run record, and a rule with no match.
#[test]
fn the_table_over_a_fixture_kb() -> TestResult {
    let w = fixture()?;
    ledger(&w, "s1", SKILL_LINE)?;
    put(
        &w,
        "runs/r1/gates/unit-20261205T100000Z-aaaaaa.json",
        "{\"gate\":\"unit\",\"recorded\":\"2026-12-05T10:00:00Z\"}",
    )?;
    let (text, exit) = text(&w)?;
    let name = "policy-use.txt";
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    let actual = format!("{text}# exit={exit}\n");
    if std::env::var_os("WRITFOLD_KB_BLESS").is_some() {
        std::fs::write(&file, &actual)?;
        return Ok(());
    }
    let expected = std::fs::read_to_string(&file)?;
    assert_eq!(expected, actual);
    Ok(())
}
