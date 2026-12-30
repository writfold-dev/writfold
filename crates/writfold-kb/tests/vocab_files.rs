//! The three vocabulary readers (#276): the file that is right reads, and
//! each fault is reported once, with its code, at its line.
use writfold_kb::vocab::{decl, decl_life};

const KIND: &str = "schema = \"writfold-asset-kind/1\"\nkind = \"service\"\ndescription = \"A process\"\nlifecycle = \"svc\"\nrequired = [\"owner\", \"locator\"]\n";
const RELATION: &str = "schema = \"writfold-relation/1\"\nrelation = \"hosts\"\ndescription = \"Runs on\"\nfrom = [\"cluster\"]\nto = [\"service\", \"database\"]\n";
const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"retired\"]\nedges = [\"planned -> active\", \"active -> planned\"]\npast = [\"active -> retired\"]\nfinal = [\"retired\"]\n";

type Read = fn(&str, &str, &str) -> Result<(), writfold_sources::diag::Report>;

fn kind(t: &str, s: &str, f: &str) -> Result<(), writfold_sources::diag::Report> {
    decl::kind(t, s, f).map(|_| ())
}
fn relation(t: &str, s: &str, f: &str) -> Result<(), writfold_sources::diag::Report> {
    decl::relation(t, s, f).map(|_| ())
}
fn life(t: &str, s: &str, f: &str) -> Result<(), writfold_sources::diag::Report> {
    decl_life::lifecycle(t, s, f).map(|_| ())
}

/// `(reader, file name, text, code, line)`: one fault each.
type Fault = (Read, &'static str, String, &'static str, u32);

/// Every fault, for the three readers.
fn faults() -> Vec<Fault> {
    let mut all = kind_faults();
    all.extend(relation_faults());
    all.extend(life_faults());
    all
}

fn kind_faults() -> Vec<Fault> {
    let k = |from: &str, to: &str| KIND.replace(from, to);
    vec![
        (
            kind,
            "service",
            k("kind = \"service\"", "kind = \"other\""),
            "file.name",
            2,
        ),
        (
            kind,
            "service",
            k("description = \"A process\"\n", ""),
            "key.missing",
            0,
        ),
        (
            kind,
            "service",
            k("required =", "requires ="),
            "key.unknown",
            5,
        ),
        (
            kind,
            "service",
            k("[\"owner\", \"locator\"]", "[\"owner\", \"owner\"]"),
            "value.twice",
            5,
        ),
        (
            kind,
            "service",
            k("lifecycle = \"svc\"", "lifecycle = 3"),
            "key.type",
            4,
        ),
        (
            kind,
            "service",
            k("\"writfold-asset-kind/1\"", "\"writfold-relation/1\""),
            "value.unknown",
            1,
        ),
    ]
}

fn relation_faults() -> Vec<Fault> {
    let r = |from: &str, to: &str| RELATION.replace(from, to);
    vec![
        (
            relation,
            "hosts",
            r("relation = \"hosts\"", "relation = \"owns\""),
            "file.name",
            2,
        ),
        (relation, "hosts", r("[\"cluster\"]", "[]"), "key.range", 4),
        (
            relation,
            "hosts",
            r("[\"service\", \"database\"]", "[\"service\", \"service\"]"),
            "value.twice",
            5,
        ),
        (relation, "hosts", r("from =", "frm ="), "key.unknown", 4),
    ]
}

fn life_faults() -> Vec<Fault> {
    let l = |from: &str, to: &str| LIFE.replace(from, to);
    vec![
        (
            life,
            "svc",
            l(
                "\"active\", \"retired\"]\nedges",
                "\"active\", \"active\", \"retired\"]\nedges",
            ),
            "value.twice",
            3,
        ),
        (
            life,
            "svc",
            l("\"active -> planned\"", "\"active -> nowhere\""),
            "ref.undefined",
            4,
        ),
        (
            life,
            "svc",
            l("\"active -> planned\"", "\"active -> active\""),
            "value.form",
            4,
        ),
        (
            life,
            "svc",
            l("\"active -> planned\"", "\"active then planned\""),
            "value.form",
            4,
        ),
        (
            life,
            "svc",
            l("\"active -> planned\"", "\"retired -> active\""),
            "value.conflict",
            4,
        ),
        (
            life,
            "svc",
            l("[\"active -> retired\"]", "[\"retired -> planned\"]"),
            "value.conflict",
            5,
        ),
        (
            life,
            "svc",
            l("final = [\"retired\"]", "final = [\"gone\"]"),
            "ref.undefined",
            6,
        ),
        (
            life,
            "svc",
            l(
                "edges = [\"planned -> active\", \"active -> planned\"]\n",
                "",
            ),
            "key.missing",
            0,
        ),
    ]
}

#[test]
fn the_right_file_reads() {
    assert!(kind(KIND, "service", "k.toml").is_ok());
    assert!(relation(RELATION, "hosts", "r.toml").is_ok());
    assert!(life(LIFE, "svc", "l.toml").is_ok());
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn each_fault_is_reported_at_its_line() -> TestResult {
    for (read, stem, text, code, line) in faults() {
        let Err(report) = read(&text, stem, "f.toml") else {
            return Err(format!("{code} at {line} was not reported: {text}").into());
        };
        let found: Vec<(&str, u32)> = report
            .diagnostics
            .iter()
            .map(|d| (d.code, d.at.map_or(0, |a| a.line)))
            .collect();
        assert!(
            found.contains(&(code, line)),
            "wanted {code} at line {line}, found {found:?}: {text}"
        );
    }
    Ok(())
}

#[test]
fn a_declaration_keeps_what_the_file_says() -> TestResult {
    let found =
        decl::kind(KIND, "service", "k.toml").map_err(|e| format!("kind did not read: {e:?}"))?;
    assert_eq!(found.lifecycle.as_deref(), Some("svc"));
    assert_eq!(found.required, ["owner", "locator"]);
    assert_eq!(found.at.line, 2);
    let l = decl_life::lifecycle(LIFE, "svc", "l.toml")
        .map_err(|e| format!("lifecycle did not read: {e:?}"))?;
    assert_eq!(l.edges.len(), 2);
    assert_eq!(l.past, [("active".to_owned(), "retired".to_owned())]);
    assert_eq!(l.finals, ["retired"]);
    Ok(())
}
