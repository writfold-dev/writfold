//! Guardrails over the ontology (#317, #318) run as published in
//! `docs/guide/recipes/guardrail-gate.sh`, over the files
//! `kb init --example vocabulary` writes: a query with an expectation is a
//! gate; a violated one fails and its receipt goes stale when the inventory
//! moves; an unread file makes `none` unknown; `@record` binds a query to
//! one record, so a pass for another record is not a pass; and `kb lint`
//! reads the queries and the gates a lifecycle needs.
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Each section of the recipe and a line it must hold.
const CASES: [(&str, &str); 13] = [
    ("a guardrail that holds", "expect=holds"),
    (
        "a guardrail that holds",
        "[satisfied] mechanical pass exit=0",
    ),
    ("a guardrail that is violated", "expect=violated"),
    (
        "a guardrail that is violated",
        "[failed] mechanical fail exit=2",
    ),
    (
        "the inventory edited after a pass",
        "[stale] mechanical pass exit=0",
    ),
    (
        "an expectation of something",
        "kind \"queue\" is not declared",
    ),
    ("a file that did not read", "expect=unknown"),
    (
        "a query bound to a record",
        "decommission [fail] mechanical fail exit=2 record=harbor-db@",
    ),
    ("a query bound to a record", "`@record` needs a record"),
    (
        "a pass for another record",
        "decommission [pass] mechanical pass exit=0 record=harbor-api@",
    ),
    (
        "a query naming a kind nobody declared",
        "error[ref.undefined]: the query of gate `typo` is refused",
    ),
    (
        "a lifecycle edge that needs gates",
        "warning[policy.unbound-subject]: gate `hosted` never sees the record",
    ),
    (
        "a lifecycle edge that needs gates",
        "did you mean `decommission`?",
    ),
];

#[test]
fn a_query_with_an_expectation_is_a_gate_and_at_record_binds_it_to_a_record() -> Result {
    let dir = std::env::temp_dir().join(format!("writfold-guardrail-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.with_extension("bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/guardrail-gate.sh"))
        .arg(&dir)
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&bin);
    assert!(out.status.success(), "{text}");
    let section = |title: &str| -> String {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
            .to_owned()
    };
    for (title, want) in CASES {
        let s = section(title);
        assert!(s.contains(want), "{title}: want {want:?}\n{s}");
    }
    assert!(!section("a guardrail that is violated").contains("[satisfied]"));
    assert!(!section("a file that did not read").contains("expect=holds"));
    // The pass for harbor-api leaves harbor-db's failure standing.
    assert!(
        section("a pass for another record")
            .contains("decommission [fail] mechanical fail exit=2 record=harbor-db@")
    );
    Ok(())
}
