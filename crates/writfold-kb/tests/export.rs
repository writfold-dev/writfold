//! `kb export` (#330): the vocabulary as RDFS and SHACL Core, the records
//! as a data graph and the manifest of what is carried, set out and left
//! over. Held here: the output on the fixture of #329's vocabulary is the
//! golden one (`WRITFOLD_KB_BLESS=1` rewrites it); two runs are
//! byte-equal; a construct the reader refuses, a record that does not
//! read and a construct the profile does not name each make the export
//! partial (exit 2) and are never carried; lifecycle changes, gates,
//! invariants, citations and the query surface are set out; a null is
//! never written as absence; `--base` mints every name.
mod support;

use serde_json::Value;
use std::path::{Path, PathBuf};
use support::{TestResult, git};
use writfold_kb::export::{Part, profile};
use writfold_kb::{Request, Verb};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A KB in a fresh Git repository: the fixture's base vocabulary, then
/// `files` (path, text) over it, committed.
struct Kb(PathBuf);

impl Drop for Kb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) -> TestResult {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        match entry.file_type()?.is_dir() {
            true => copy(&entry.path(), &target)?,
            false => drop(std::fs::copy(entry.path(), target)?),
        }
    }
    Ok(())
}

fn kb(name: &str, files: &[(&str, &str)]) -> TestResult<Kb> {
    let at = std::env::temp_dir().join(format!("writfold-export-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&at);
    let base = root().join("fixtures/vocabulary-interop/base/vocabulary");
    copy(&base, &at.join(".writfold/vocabulary"))?;
    std::fs::create_dir_all(at.join("inventory/assets"))?;
    for (path, text) in files {
        let full = at.join(path);
        std::fs::create_dir_all(full.parent().ok_or("no parent")?)?;
        std::fs::write(full, text)?;
    }
    git(&at, &["init", "-q"])?;
    git(&at, &["add", "-A"])?;
    git(&at, &["commit", "-q", "-m", "kb"])?;
    Ok(Kb(at))
}

fn export(kb: &Kb, part: Part, base: &str) -> TestResult<(String, u8)> {
    let request = Request {
        verb: Verb::Export {
            part,
            base: base.to_owned(),
        },
        kb: Some(kb.0.clone()),
        cwd: kb.0.clone(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(1_790_000_000),
        probe: writfold_kb::write::no_probe,
    };
    let output = writfold_kb::run(&request)?;
    Ok((output.text, output.exit))
}

const URN: &str = "urn:writfold:";

/// The trailer: the last line, a comment.
fn trailer(text: &str) -> &str {
    text.lines().last().unwrap_or_default()
}

/// The triples, without the comment lines.
fn triples(text: &str) -> String {
    let lines = text.lines().filter(|l| !l.starts_with('#'));
    lines.map(|l| format!("{l}\n")).collect()
}

fn manifest(kb: &Kb) -> TestResult<(Value, u8)> {
    let (text, exit) = export(kb, Part::Manifest, URN)?;
    let body: Value = serde_json::from_str(&text)?;
    Ok((body["export"].clone(), exit))
}

fn golden(name: &str, actual: &str) -> TestResult {
    let file = root().join("crates/writfold-kb/tests/golden").join(name);
    if std::env::var_os("WRITFOLD_KB_BLESS").is_some() {
        std::fs::write(&file, actual)?;
        return Ok(());
    }
    let expected = std::fs::read_to_string(&file).map_err(|e| format!("{name}: {e}"))?;
    if expected != actual {
        return Err(
            format!("golden {name} differs\n--- expected\n{expected}--- actual\n{actual}").into(),
        );
    }
    Ok(())
}

const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\n\
    states = [\"planned\", \"active\", \"retired\"]\nedges = [\"planned -> active\"]\n\
    past = [\"active -> retired\"]\nfinal = [\"retired\"]\n\n[needs]\n\"planned -> active\" = [\"gate:review\"]\n\n\
    [invariants]\nnever = [\"retired -> active\"]\n";

const SERVICE: &str = "schema = \"writfold-asset-kind/1\"\nkind = \"service\"\n\
    description = \"A deployed process with an API\"\nis_a = \"workload\"\nlifecycle = \"svc\"\n\
    required = [\"locator\"]\n\n[field.locator]\ntype = \"string\"\n\n[field.tier]\ntype = \"integer\"\n\
    enum = [1, 2, 3]\n\n[field.public]\ntype = \"boolean\"\n";

const LEDGER: &str = "{\"id\": \"ledger\", \"kind\": \"postgres-database\", \"owner\": \"x\", \"pg_version\": 15, \"aliases\": [\"db\"]}";

fn estate(name: &str) -> TestResult<Kb> {
    kb(
        name,
        &[
            (".writfold/vocabulary/lifecycles/svc.toml", LIFE),
            (".writfold/vocabulary/kinds/service.toml", SERVICE),
            (
                "inventory/assets/api.json",
                "{\"id\": \"api\", \"kind\": \"service\", \"owner\": \"x\", \"locator\": \"https://api.example\", \"lifecycle\": \"active\", \"tier\": 2, \"public\": null, \"note\": \"say \\\"hi\\\"\"}",
            ),
            (
                "inventory/assets/payments.json",
                "{\"id\": \"payments\", \"kind\": \"org/team\"}",
            ),
            (
                "inventory/assets/platform.json",
                "{\"id\": \"platform\", \"kind\": \"org/team\"}",
            ),
            ("inventory/assets/ledger.json", LEDGER),
            (
                "inventory/relationships/owned-by__api__payments.json",
                "{\"type\": \"owned-by\", \"from\": \"api\", \"to\": \"payments\", \"evidence\": [\"runbook.md\"]}",
            ),
            (
                "inventory/relationships/owned-by__api__payments__observed.json",
                "{\"type\": \"owned-by\", \"from\": \"api\", \"to\": \"payments\", \"status\": \"observed\"}",
            ),
            (
                "inventory/relationships/owned-by__api__platform.json",
                "{\"type\": \"owned-by\", \"from\": \"api\", \"to\": \"platform\", \"status\": \"closed\"}",
            ),
            (
                "inventory/relationships/owned-by__ledger__platform.json",
                "{\"type\": \"owned-by\", \"from\": \"ledger\", \"to\": \"platform\"}",
            ),
            (
                "inventory/relationships/depends-on__api__ledger.json",
                "{\"type\": \"depends-on\", \"from\": \"api\", \"to\": \"ledger\"}",
            ),
        ],
    )
}

#[test]
fn the_estate_exports_its_golden_graphs_whole() -> TestResult {
    let kb = estate("golden")?;
    let (shapes, exit) = export(&kb, Part::Shapes, URN)?;
    assert_eq!(exit, 0, "{shapes}");
    let last = trailer(&shapes);
    assert!(last.starts_with("# coverage=complete"), "{last}");
    assert!(last.contains(" export=whole carried="), "{last}");
    assert!(last.contains(" left=0 identity="), "{last}");
    golden("export-shapes.nt", &triples(&shapes))?;
    let (graph, exit) = export(&kb, Part::Graph, URN)?;
    assert_eq!(exit, 0, "{graph}");
    golden("export-graph.nt", &triples(&graph))?;
    let (document, exit) = manifest(&kb)?;
    assert_eq!(exit, 0);
    assert_eq!(document["schema"], profile::SCHEMA);
    assert_eq!(document["export"], "whole");
    golden(
        "export-manifest.json",
        &format!("{}\n", serde_json::to_string_pretty(&document)?),
    )
}

#[test]
fn two_runs_are_byte_equal() -> TestResult {
    let kb = estate("twice")?;
    for part in [Part::Shapes, Part::Graph, Part::Manifest] {
        let _warm = export(&kb, part, URN)?;
        assert_eq!(export(&kb, part, URN)?, export(&kb, part, URN)?);
    }
    Ok(())
}

#[test]
fn the_derived_edge_counts_distinct_live_ends_and_is_traced() -> TestResult {
    let kb = estate("edges")?;
    let (graph, _) = export(&kb, Part::Graph, URN)?;
    let edge = "<urn:writfold:asset:api> <urn:writfold:relation:owned-by> ";
    let edges: Vec<&str> = graph.lines().filter(|l| l.starts_with(edge)).collect();
    assert_eq!(
        edges,
        [format!("{edge}<urn:writfold:asset:payments> .")],
        "{graph}"
    );
    let traced = |id: &str| {
        let at = format!("<urn:writfold:rel:{id}> <urn:writfold:record:edge> _:");
        graph.lines().any(|l| l.starts_with(&at))
    };
    assert!(traced("owned-by__api__payments") && traced("owned-by__api__payments__observed"));
    assert!(
        !traced("owned-by__api__platform"),
        "a closed link derives no edge"
    );
    let null = "<urn:writfold:asset:api> <urn:writfold:field:public> \"null\"^^<http://www.w3.org/1999/02/22-rdf-syntax-ns#JSON> .";
    assert!(
        graph.contains(null),
        "a null is never written as absence\n{graph}"
    );
    Ok(())
}

#[test]
fn lifecycle_changes_gates_invariants_citations_and_queries_are_set_out() -> TestResult {
    let kb = estate("set-out")?;
    let (document, _) = manifest(&kb)?;
    let rules: Vec<&str> = (document["set_out"].as_array().ok_or("set_out")?.iter())
        .filter_map(|e| e["rule"].as_str())
        .collect();
    for rule in [
        "lifecycle-changes",
        "gated-edges",
        "invariants",
        "citations",
        "query-surface",
    ] {
        assert!(rules.contains(&rule), "{rule} in {rules:?}");
    }
    Ok(())
}

#[test]
fn a_key_the_reader_refuses_leaves_the_kind_over_and_is_never_shaped() -> TestResult {
    let pattern = SERVICE.replace(
        "[field.locator]\ntype = \"string\"\n",
        "[field.locator]\ntype = \"string\"\npattern = \"^https://\"\n",
    );
    let kb = kb(
        "refused",
        &[
            (".writfold/vocabulary/kinds/service.toml", &pattern),
            (".writfold/vocabulary/lifecycles/svc.toml", LIFE),
        ],
    )?;
    let (shapes, exit) = export(&kb, Part::Shapes, URN)?;
    assert_eq!(exit, 2, "{shapes}");
    assert!(trailer(&shapes).contains(" export=partial "), "{shapes}");
    assert!(
        shapes.contains("# note: left over: kind:service kind: did not read (key.unknown)"),
        "{shapes}"
    );
    assert!(!shapes.contains("<urn:writfold:kind:service>"), "{shapes}");
    assert!(!shapes.contains("pattern"), "{shapes}");
    Ok(())
}

/// Removing the remainder from the account (a file that did not read
/// counted as carried, or not counted) makes this pass `whole`: it fails.
#[test]
fn a_record_that_does_not_read_makes_the_export_partial() -> TestResult {
    let kb = kb(
        "unread",
        &[("inventory/assets/api.json", "{\"id\": \"api\", \"kind\":")],
    )?;
    let (graph, exit) = export(&kb, Part::Graph, URN)?;
    assert_eq!(exit, 2, "{graph}");
    assert!(trailer(&graph).contains(" export=partial "), "{graph}");
    let (document, exit) = manifest(&kb)?;
    assert_eq!((document["export"].as_str(), exit), (Some("partial"), 2));
    let left = document["left"].as_array().ok_or("left")?;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["entity"], "file:inventory/assets/api.json");
    Ok(())
}

#[test]
fn a_construct_the_profile_does_not_name_is_left_over() -> TestResult {
    let kb = estate("profile")?;
    let v = writfold_kb::vocab::load(&kb.0).ok_or("no vocabulary")?;
    let names = writfold_kb::export::names::Names::new(URN);
    let mut graph = writfold_kb::export::nt::Graph::default();
    let mut entries = Vec::new();
    writfold_kb::export::shapes::project(&v, (&names, &mut graph), &mut entries);
    assert!(profile::tally(&profile::PROFILE, &mut entries).whole);
    for row in profile::PROFILE {
        let fewer: Vec<profile::Row> = profile::PROFILE
            .into_iter()
            .filter(|r| r.0 != row.0)
            .collect();
        let met = entries.iter().any(|e| e.construct == row.0);
        assert_eq!(
            !profile::tally(&fewer, &mut entries).whole,
            met,
            "row {}",
            row.0
        );
    }
    Ok(())
}

#[test]
fn the_base_mints_every_name() -> TestResult {
    let kb = estate("base")?;
    let base = "https://example.org/estate#";
    for part in [Part::Shapes, Part::Graph] {
        let (text, _) = export(&kb, part, base)?;
        assert!(!triples(&text).contains("urn:writfold:"), "{text}");
        assert!(text.contains("<https://example.org/estate#kind:"), "{text}");
    }
    Ok(())
}
