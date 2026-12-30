use super::*;
use writfold_harness::standings::{ScopeKind, StatementTable};

fn scopes(text: &str, table: StatementTable, kind: ScopeKind) -> Result<Vec<String>, String> {
    let declared = super::super::parse(text)?;
    Ok(declared
        .statements
        .iter()
        .filter(|b| b.table == table && b.in_tree.is_none())
        .flat_map(|b| b.scopes.iter())
        .filter(|s| s.kind == kind)
        .filter_map(|s| s.target.clone())
        .collect())
}

fn kept_in(text: &str, tree: &str) -> Result<Vec<(ScopeKind, String)>, String> {
    let declared = super::super::parse(text)?;
    Ok(declared
        .statements
        .iter()
        .filter(|b| {
            b.table == StatementTable::Hold
                && b.in_tree.as_ref().map(|(t, _)| t.as_str()) == Some(tree)
        })
        .flat_map(|b| b.scopes.iter())
        .filter_map(|s| Some((s.kind, s.target.clone()?)))
        .collect())
}

/// Files the reader takes, with what a hand may write around `[hold]`.
fn files() -> Vec<String> {
    let head = "schema = \"writfold-harness/1\"\n";
    let bodies = [
        "",
        "# mine\n",
        "[ask]\nscopes = [\"network\"]\n",
        "[hold]\n",
        "[hold]\nscopes = []\n",
        "[hold]\n# who may help\nscopes = [\n  # none yet\n]\n",
        "[hold]\nscopes = [\"model:a\"]\n",
        "[hold]\nscopes = [\n  \"model:a\", # cheap\n  \"model:b\",\n]\n\n[screen]\n",
    ];
    let mut all = Vec::new();
    for body in bodies {
        let file = format!("{head}{body}");
        all.push(file.replace('\n', "\r\n"));
        all.push(file.trim_end().to_owned());
        all.push(file);
    }
    all
}

#[test]
fn allowing_and_then_disallowing_round_trips_through_the_one_reader() -> Result<(), String> {
    for file in files() {
        let with = allow(&file, "added", true)?;
        let said = scopes(&with, StatementTable::Hold, ScopeKind::Model)?;
        assert!(said.iter().any(|one| one == "added"), "{with}");
        let back = allow(&with, "added", false)?;
        let after = scopes(&back, StatementTable::Hold, ScopeKind::Model)?;
        assert!(!after.iter().any(|one| one == "added"), "{back}");
    }
    Ok(())
}

#[test]
fn a_file_it_cannot_read_is_not_touched() {
    for file in ["schema = 1", "[hold]\nscopes = [", "what"] {
        assert!(allow(file, "a", true).is_err(), "{file}");
    }
    let file = "schema = \"writfold-harness/1\"\n";
    assert!(allow(file, "a b", true).is_err());
    assert!(allow(file, "a\"]", true).is_err());
}

#[test]
fn a_kept_origin_joins_hold_scopes_and_round_trips() -> Result<(), String> {
    let schema = "schema = \"writfold-harness/1\"\n";
    let has = |text: &str| scopes(text, StatementTable::Hold, ScopeKind::Web);
    let new = keep_web(schema, "https://docs.rs")?;
    assert_eq!(has(&new)?, ["https://docs.rs"]);
    assert_eq!(keep_web(&new, "https://docs.rs")?, new);
    let held = format!("{schema}[hold]\n# mine\nscopes = [\"web:https://a.example\"]\n[screen]\n");
    let out = keep_web(&held, "https://b.example")?;
    assert_eq!(has(&out)?, ["https://b.example", "https://a.example"]);
    let empty = format!("{schema}[hold]\nscopes = []\n");
    assert_eq!(
        has(&keep_web(&empty, "https://c.example")?)?,
        ["https://c.example"]
    );
    assert!(keep_web(schema, "https://a\"b").is_err());
    assert!(keep_web("nonsense", "https://c.example").is_err());
    Ok(())
}

#[test]
fn keep_and_forget_folder_writes_and_removes_tree_scoped_hold_and_round_trips() -> Result<(), String>
{
    let schema = "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"network\"]\n";
    let with_read = keep_folder(schema, "/work/app", "/ref/docs", false)?;
    assert_eq!(
        kept_in(&with_read, "/work/app")?,
        [(ScopeKind::Read, "/ref/docs".to_owned())]
    );
    // Global `[hold]` was promoted to `[[hold]]` so TOML stays valid and keeps `network`.
    let declared = super::super::parse(&with_read)?;
    assert!(
        declared
            .statements
            .iter()
            .any(|b| b.in_tree.is_none() && b.scopes.iter().any(|s| s.kind == ScopeKind::Network))
    );

    let with_work = keep_folder(&with_read, "/work/app", "/work/other", true)?;
    assert_eq!(
        kept_in(&with_work, "/work/app")?,
        [
            (ScopeKind::Work, "/work/other".to_owned()),
            (ScopeKind::Read, "/ref/docs".to_owned()),
        ]
    );
    // Duplicate keep is a no-op.
    assert_eq!(
        keep_folder(&with_work, "/work/app", "/ref/docs", false)?,
        with_work
    );

    // Forget removes the entry and round-trips cleanly.
    let after_forget = forget_folder(&with_work, "/work/app", "/ref/docs", false)?;
    assert_eq!(
        kept_in(&after_forget, "/work/app")?,
        [(ScopeKind::Work, "/work/other".to_owned())]
    );
    Ok(())
}
