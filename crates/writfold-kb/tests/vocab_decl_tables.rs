//! The vocabulary readers' new keys (#290, with #283 to #285): `is_a`,
//! `[field.<key>]`, `each_from` and `[needs]` are read into the
//! declarations, and each fault in them is reported at its place
//! (`WRITFOLD_KB_BLESS=1` rewrites the golden).
use std::path::Path;
use writfold_kb::vocab::{Allowed, EachFrom, FieldType, decl, decl_life};
use writfold_sources::diag::{Style, render};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const KIND: &str = "schema = \"writfold-asset-kind/1\"\nkind = \"service\"\ndescription = \"A process\"\nis_a = \"workload\"\nrequired = [\"owner\"]\n\n[field.latency_budget_ms]\ntype = \"integer\"\nminimum = 0\nmaximum = 5000\n\n[field.criticality]\ntype = \"string\"\nenum = [\"low\", \"medium\", \"high\"]\n";
const RELATION: &str = "schema = \"writfold-relation/1\"\nrelation = \"hosts\"\ndescription = \"Runs on\"\nfrom = [\"cluster\"]\nto = [\"service\"]\neach_from = \"at-most-one\"\n";
const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"active\", \"deprecated\", \"retired\"]\nedges = [\"active -> deprecated\"]\npast = [\"deprecated -> retired\"]\nfinal = [\"retired\"]\n\n[needs]\n\"deprecated -> retired\" = [\"gate:decommission\"]\n";

#[test]
fn the_new_keys_are_read_into_the_declarations() -> TestResult {
    let k = decl::kind(KIND, "service", "kinds/service.toml").map_err(|r| format!("{r:?}"))?;
    assert_eq!(k.is_a.first().map(|p| p.value.as_str()), Some("workload"));
    let keys: Vec<&str> = k.fields.iter().map(|f| f.key.value.as_str()).collect();
    assert_eq!(keys, ["latency_budget_ms", "criticality"]);
    let (latency, level) = (&k.fields[0], &k.fields[1]);
    assert_eq!(latency.ty.value, FieldType::Integer);
    assert_eq!(latency.minimum.as_ref().map(|n| n.value), Some(0));
    assert_eq!(latency.maximum.as_ref().map(|n| n.value), Some(5000));
    assert!(latency.allowed.is_none());
    let allowed: Vec<&Allowed> = level.allowed.iter().flatten().map(|a| &a.value).collect();
    assert_eq!(allowed.len(), 3);
    assert_eq!(allowed[0], &Allowed::Text("low".into()));
    let r =
        decl::relation(RELATION, "hosts", "relations/hosts.toml").map_err(|r| format!("{r:?}"))?;
    assert_eq!(r.each_from.map(|e| e.value), Some(EachFrom::AtMostOne));
    let l =
        decl_life::lifecycle(LIFE, "svc", "lifecycles/svc.toml").map_err(|r| format!("{r:?}"))?;
    assert_eq!(l.needs.len(), 1);
    assert_eq!(
        l.needs[0].edge,
        ("deprecated".to_owned(), "retired".to_owned())
    );
    assert_eq!(l.needs[0].gates, ["gate:decommission"]);
    assert_eq!(l.edges_at.len(), 1);
    assert_eq!(l.states_at.len(), 3);
    Ok(())
}

/// The faults of `format`, `nullable` (#939), `items` and `to` (#940).
fn formed_faults() -> Vec<(&'static str, &'static str, String)> {
    let k = |from: &str, to: &str| KIND.replace(from, to);
    vec![
        (
            "kind: a list of lists",
            "kind",
            k("minimum = 0", "items = \"list\""),
        ),
        ("kind: empty to", "kind", k("minimum = 0", "to = []")),
        (
            "kind: a list without items",
            "kind",
            k("type = \"integer\"", "type = \"list\""),
        ),
        (
            "kind: unknown format",
            "kind",
            k("minimum = 0", "format = \"dates\""),
        ),
        (
            "kind: nullable that is not a boolean",
            "kind",
            k("minimum = 0", "nullable = \"true\""),
        ),
    ]
}

/// The faults of `pairs` (#941).
fn paired_faults() -> Vec<(&'static str, &'static str, String)> {
    let ends = "from = [\"cluster\"]\nto = [\"service\"]\n";
    let p = |pairs: &str| RELATION.replace(ends, &format!("pairs = {pairs}\n"));
    vec![
        (
            "relation: pairs beside from and to",
            "relation",
            RELATION.replace("each_from", "pairs = [\"cluster -> service\"]\neach_from"),
        ),
        ("relation: empty pairs", "relation", p("[]")),
        (
            "relation: a pair that is not two kind names",
            "relation",
            p("[\"cluster\", \"cluster -> Service\"]"),
        ),
        (
            "relation: a pair twice",
            "relation",
            p("[\"cluster -> service\", \"cluster->service\"]"),
        ),
    ]
}

fn faults() -> Vec<(&'static str, &'static str, String)> {
    let k = |from: &str, to: &str| KIND.replace(from, to);
    let l = |from: &str, to: &str| LIFE.replace(from, to);
    vec![
        (
            "kind: unknown table",
            "kind",
            k("[field.criticality]", "[fields.criticality]"),
        ),
        (
            "kind: field without a key",
            "kind",
            k("[field.criticality]", "[field]"),
        ),
        (
            "kind: field key that is not a key",
            "kind",
            k("[field.criticality]", "[field.\"a b\"]"),
        ),
        (
            "kind: field without a type",
            "kind",
            k("type = \"string\"\n", ""),
        ),
        (
            "kind: unknown field key",
            "kind",
            k("minimum = 0", "minimun = 0"),
        ),
        (
            "kind: bound that is not an integer",
            "kind",
            k("minimum = 0", "minimum = \"0\""),
        ),
        (
            "kind: empty enum",
            "kind",
            k("[\"low\", \"medium\", \"high\"]", "[]"),
        ),
        ("kind: enum value twice", "kind", k("\"medium\"", "\"low\"")),
        (
            "kind: is_a that is not a slug",
            "kind",
            k("\"workload\"", "\"Work Load\""),
        ),
        (
            "relation: a table",
            "relation",
            format!("{RELATION}\n[field.x]\n"),
        ),
        (
            "lifecycle: needs key that is not an edge form",
            "life",
            l("\n\"deprecated -> retired\" =", "\n\"retired\" ="),
        ),
        (
            "lifecycle: needs value that is not an array",
            "life",
            l("[\"gate:decommission\"]", "\"gate:decommission\""),
        ),
        (
            "lifecycle: needs edge twice",
            "life",
            l("[needs]\n", "[needs]\n\"deprecated->retired\" = []\n"),
        ),
        (
            "lifecycle: sub-table of needs",
            "life",
            l("[needs]", "[needs.deprecated]"),
        ),
    ]
}

#[test]
fn each_fault_of_the_new_keys_is_reported_at_its_place() -> TestResult {
    let mut out = String::new();
    for (title, which, text) in faults()
        .into_iter()
        .chain(formed_faults())
        .chain(paired_faults())
    {
        let found = match which {
            "kind" => decl::kind(&text, "service", "kinds/service.toml").err(),
            "relation" => decl::relation(&text, "hosts", "relations/hosts.toml").err(),
            _ => decl_life::lifecycle(&text, "svc", "lifecycles/svc.toml").err(),
        };
        let report = found.ok_or_else(|| format!("{title}: accepted"))?;
        out.push_str(&format!(
            "=== {title}\n{}\n",
            render(&report, &Style::plain())
        ));
    }
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/vocab-decl-faults.txt");
    if std::env::var_os("WRITFOLD_KB_BLESS").is_some() {
        std::fs::write(&file, &out)?;
        return Ok(());
    }
    let expected = std::fs::read_to_string(&file)?;
    assert_eq!(expected, out, "golden vocab-decl-faults.txt differs");
    Ok(())
}

#[test]
fn an_unknown_field_key_lists_every_key_a_field_takes() -> TestResult {
    // #338: the note listed the keys not yet written, so it left out `type`.
    let text = KIND.replace("minimum = 0\n", "pattern = \"x\"\n");
    let report = match decl::kind(&text, "service", "kinds/service.toml") {
        Ok(_) => return Err("an unknown key read".into()),
        Err(report) => report,
    };
    let notes: Vec<&String> = report.diagnostics.iter().flat_map(|d| &d.notes).collect();
    let all = writfold_sources::diag::suggest::listed(&writfold_kb::vocab::decl_field::KEYS);
    let want = format!("the keys a field takes are {}", all.ok_or("no list")?);
    assert!(notes.iter().any(|n| **n == want), "{notes:?}");
    assert!(want.contains("type"), "{want}");
    Ok(())
}
