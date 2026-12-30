//! `kb vocab --json` prints the normal form (#296): the vocabulary as one
//! derived document. Held here: it follows the JSON Schema on
//! `docs/writfold/vocabulary-grammar.md`; reading what was printed gives
//! the declarations that were loaded (the example vocabulary and every
//! `fixtures/vocabulary-wf/ok-*` case); it is deterministic; a `def`
//! moves when a declaration or one above it moves (a lifecycle's
//! `[invariants]` included, #325); what did not read is
//! listed; and with no vocabulary the answer is unknown. Tested IO.
#[path = "vocab_normal/reader.rs"]
mod reader;
#[path = "vocab_normal/schema.rs"]
mod schema;
mod support;

use serde_json::Value;
use std::path::{Path, PathBuf};
use support::vocab::{put, put_kind};
use support::{TestResult, world};
use writfold_kb::Verb;
use writfold_kb::vocab::{load, normal};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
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

/// A scratch KB root holding `.vocab` files or `kinds`, `relations`,
/// `lifecycles` directories of `from`.
fn scratch(name: &str, from: &Path) -> TestResult<writfold_runtime::testdir::Dir> {
    let at = writfold_runtime::testdir::Dir::new(&format!("normal-{name}"))?;
    let vocabulary = at.join(".writfold/vocabulary");
    std::fs::create_dir_all(&vocabulary)?;
    copy(from, &vocabulary)?;
    Ok(at)
}

fn load_any(at: &Path) -> Option<writfold_kb::vocab::Vocabulary> {
    let voc = at.join(".writfold/vocabulary");
    let has_toml = ["kinds", "relations", "lifecycles"]
        .iter()
        .any(|d| voc.join(d).is_dir());
    if has_toml {
        writfold_kb::vocab::load::load_toml(at)
    } else {
        load(at)
    }
}

fn document_of(at: &Path) -> TestResult<Value> {
    let v = load_any(at).ok_or("no vocabulary")?;
    Ok(normal::document(&v))
}

fn cases() -> TestResult<Vec<(String, PathBuf)>> {
    let mut out = vec![(
        "example".to_owned(),
        root().join("fixtures/kb/vocabulary-example/.writfold/vocabulary"),
    )];
    for entry in std::fs::read_dir(root().join("fixtures/vocabulary-wf"))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if name.starts_with("ok-") {
            out.push((name, path));
        }
    }
    out.sort();
    Ok(out)
}

#[test]
fn each_case_follows_the_schema_and_round_trips() -> TestResult {
    let schema = schema::page_schema()?;
    let cases = cases()?;
    assert!(cases.len() >= 4, "{} cases", cases.len());
    for (name, from) in &cases {
        let at = scratch(name, from)?;
        let v = load_any(&at).ok_or("no vocabulary")?;
        let doc = normal::document(&v);
        let mut faults = Vec::new();
        schema::faults(&schema, &doc, "$", &mut faults);
        assert!(faults.is_empty(), "{name}: {faults:#?}");
        assert_eq!(doc["whole"], true, "{name}");
        assert_eq!(doc["unread"], serde_json::json!([]), "{name}");
        // Through text, as a reader of the printed output sees it.
        let printed: Value = serde_json::from_str(&doc.to_string())?;
        assert_eq!(
            reader::of_json(&printed),
            reader::of_vocabulary(&v),
            "{name}: reading what was printed differs from what was loaded"
        );
        assert_eq!(doc, document_of(&at)?, "{name}: not deterministic");
    }
    Ok(())
}

#[test]
fn the_example_says_what_it_declares() -> TestResult {
    let at = scratch("example-shape", &cases()?[0].1)?;
    let doc = document_of(&at)?;
    let names = |key: &str| -> Vec<String> {
        let list = doc[key].as_array().cloned().unwrap_or_default();
        list.iter()
            .filter_map(|e| e["name"].as_str().map(str::to_owned))
            .collect()
    };
    let declared_kinds: Vec<String> = (doc["kinds"].as_array().into_iter().flatten())
        .filter(|k| k["builtin"] != true)
        .filter_map(|e| e["name"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(declared_kinds, ["cluster", "database", "service"]);
    assert!(names("kinds").contains(&"decision".to_owned()));
    assert_eq!(names("lifecycles"), ["service"]);
    let declared: Vec<&Value> = (doc["relations"].as_array().into_iter().flatten())
        .filter(|r| r["builtin"] == false)
        .collect();
    assert_eq!(declared.len(), 2);
    assert!(names("relations").contains(&"owned-by".to_owned()));
    assert_eq!(doc["identity"].as_str().map(str::len), Some(64));
    let service = (doc["kinds"].as_array().into_iter().flatten())
        .find(|k| k["name"] == "service")
        .ok_or("no service")?;
    assert_eq!(service["lifecycle"]["name"], "service");
    assert_eq!(service["lifecycle"]["from"], "service");
    assert_eq!(service["required"][1]["key"], "locator");
    Ok(())
}

fn tree(at: &Path, files: &[(&str, &str)]) -> TestResult {
    for (path, text) in files {
        let full = at.join(".writfold/vocabulary").join(path);
        std::fs::create_dir_all(full.parent().ok_or("parent")?)?;
        std::fs::write(full, text)?;
    }
    Ok(())
}

fn kind(name: &str, extra: &str) -> String {
    support::vocab::kind(name, extra)
}

#[test]
fn inherited_keys_name_the_kind_and_def_moves_with_the_chain() -> TestResult {
    let at = writfold_runtime::testdir::Dir::new("normal-chain")?;
    let base = kind(
        "thing",
        "required = [\"owner\"]\n[field.size]\ntype = \"integer\"\nminimum = 1\n",
    );
    let sub = kind("part", "is_a = \"thing\"\nrequired = [\"batch\"]\n");
    tree(
        &at,
        &[("kinds/thing.toml", &base), ("kinds/part.toml", &sub)],
    )?;
    let doc = document_of(&at)?;
    let by = |d: &Value, name: &str| -> Value {
        d["kinds"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|k| k["name"] == name)
            .cloned()
            .unwrap_or(Value::Null)
    };
    let part = by(&doc, "part");
    assert_eq!(part["name"], "part");
    assert_eq!(part["ancestors"], serde_json::json!(["thing"]));
    assert_eq!(part["chain"], "whole");
    let keys: Vec<(String, String)> = (part["required"].as_array().into_iter().flatten())
        .map(|r| {
            (
                r["key"].as_str().unwrap_or("").into(),
                r["from"].as_str().unwrap_or("").into(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        [
            ("batch".into(), "part".into()),
            ("owner".into(), "thing".into())
        ]
    );
    assert_eq!(part["fields"][0]["from"], "thing");
    assert_eq!(part["fields"][0]["minimum"], 1);
    // A change in the parent moves the `def` of the child and of the parent.
    let moved = kind(
        "thing",
        "required = [\"owner\", \"site\"]\n[field.size]\ntype = \"integer\"\nminimum = 1\n",
    );
    tree(&at, &[("kinds/thing.toml", &moved)])?;
    let after = document_of(&at)?;
    assert_ne!(by(&after, "part")["def"], part["def"]);
    assert_ne!(by(&after, "thing")["def"], by(&doc, "thing")["def"]);
    assert_ne!(after["identity"], doc["identity"]);
    Ok(())
}

#[test]
fn invariants_are_listed_and_move_the_lifecycle_def_only() -> TestResult {
    let at = writfold_runtime::testdir::Dir::new("normal-inv")?;
    let life = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\n\
                states = [\"draft\", \"live\", \"gone\"]\n\
                edges = [\"draft -> live\", \"live -> gone\"]\nfinal = [\"gone\"]\n";
    tree(&at, &[("lifecycles/svc.toml", life)])?;
    let before = document_of(&at)?;
    assert_eq!(before["lifecycles"][0]["invariants"], serde_json::json!([]));
    let table = "\n[invariants]\nthrough = [\"draft -> gone via live\"]\n\
                 reaches_final = [\"*\"]\nnever = [\"live -> draft\"]\n";
    tree(&at, &[("lifecycles/svc.toml", &format!("{life}{table}"))])?;
    let after = document_of(&at)?;
    let svc = &after["lifecycles"][0];
    assert_eq!(
        svc["invariants"],
        serde_json::json!([
            {"form": "never", "from": "live", "to": "draft", "via": null},
            {"form": "reaches_final", "from": "*", "to": null, "via": null},
            {"form": "through", "from": "draft", "to": "gone", "via": "live"}
        ])
    );
    assert_ne!(svc["def"], before["lifecycles"][0]["def"]);
    assert_eq!(svc["edges"], before["lifecycles"][0]["edges"]);
    let mut faults = Vec::new();
    schema::faults(&schema::page_schema()?, &after, "$", &mut faults);
    assert!(faults.is_empty(), "{faults:#?}");
    Ok(())
}

#[test]
fn what_did_not_read_is_listed_and_the_document_is_not_whole() -> TestResult {
    let at = writfold_runtime::testdir::Dir::new("normal-unread")?;
    let lost = kind("lost", "is_a = \"nowhere\"\n");
    tree(
        &at,
        &[
            ("kinds/fine.toml", &kind("fine", "")),
            (
                "kinds/broken.toml",
                "schema = \"writfold-asset-kind/1\"\nkind = \n",
            ),
            ("kinds/lost.toml", &lost),
        ],
    )?;
    let doc = document_of(&at)?;
    assert_eq!(doc["whole"], false);
    let unread = doc["unread"].as_array().cloned().unwrap_or_default();
    assert_eq!(unread.len(), 1, "{unread:?}");
    assert_eq!(unread[0]["path"], ".writfold/vocabulary/kinds/broken.toml");
    let lost = (doc["kinds"].as_array().into_iter().flatten())
        .find(|k| k["name"] == "lost")
        .ok_or("lost is not listed")?;
    assert_eq!(lost["chain"], "unread");
    assert_eq!(lost["ancestors"], Value::Null);
    let mut faults = Vec::new();
    schema::faults(&schema::page_schema()?, &doc, "$", &mut faults);
    assert!(faults.is_empty(), "{faults:#?}");
    // A loop of parents is a cycle, not an unread parent.
    tree(
        &at,
        &[
            ("kinds/a.toml", &kind("a", "is_a = \"b\"\n")),
            ("kinds/b.toml", &kind("b", "is_a = \"a\"\n")),
        ],
    )?;
    let doc = document_of(&at)?;
    let a = (doc["kinds"].as_array().into_iter().flatten())
        .find(|k| k["name"] == "a")
        .ok_or("a is not listed")?;
    assert_eq!(a["chain"], "cycle");
    Ok(())
}

#[test]
fn the_verb_adds_the_document_to_json_only() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    put(
        &w,
        ".writfold/vocabulary/kinds/store.toml",
        &kind("store", "is_a = \"service\"\n"),
    )?;
    let mut request = w.request(Verb::Vocab {
        check: false,
        rule: None,
    });
    let (text, _) = w.run(&request)?;
    assert!(!text.contains("writfold-vocabulary/1"), "{text}");
    request.json = true;
    let (text, exit) = w.run(&request)?;
    assert_eq!(exit, 0, "{text}");
    let body: Value = serde_json::from_str(&text)?;
    assert_eq!(body["vocabulary"]["schema"], "writfold-vocabulary/1");
    let v = load(&w.kb).ok_or("no vocabulary")?;
    assert_eq!(body["vocabulary"], normal::document(&v));
    assert_eq!(body["rows"][0]["kind"], "kind");
    // `vocab check` adds nothing.
    let mut check = w.request(Verb::Vocab {
        check: true,
        rule: None,
    });
    check.json = true;
    let (text, _) = w.run(&check)?;
    assert!(
        serde_json::from_str::<Value>(&text)?
            .get("vocabulary")
            .is_none()
    );
    Ok(())
}

fn golden(name: &str, actual: &str) -> TestResult {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("WRITFOLD_KB_BLESS").is_some() {
        std::fs::write(&file, actual)?;
        return Ok(());
    }
    let expected = std::fs::read_to_string(&file).map_err(|e| format!("{name}: {e}"))?;
    assert_eq!(expected, actual, "golden {name} differs");
    Ok(())
}

#[test]
fn goldens_of_the_example_and_of_no_vocabulary() -> TestResult {
    let at = scratch("golden", &cases()?[0].1)?;
    let doc = document_of(&at)?;
    golden(
        "vocab-normal-example.json",
        &format!("{}\n", serde_json::to_string_pretty(&doc)?),
    )?;
    let w = world(&[])?;
    let mut request = w.request(Verb::Vocab {
        check: false,
        rule: None,
    });
    request.json = true;
    let (text, exit) = w.run(&request)?;
    assert_eq!(exit, 2, "{text}");
    let body: Value = serde_json::from_str(&text)?;
    assert_eq!(body["trailer"]["answer"], "unknown");
    assert_eq!(body["trailer"]["reason"], "no-vocabulary");
    assert!(body.get("vocabulary").is_none(), "{text}");
    golden("vocab-normal-none.json", &text)?;
    Ok(())
}

/// `format` and `nullable` are written only where they are declared, so a
/// vocabulary without them keeps every `def` and its identity (#939).
#[test]
fn a_vocabulary_without_format_or_nullable_keeps_its_digests() -> TestResult {
    let at = writfold_runtime::testdir::Dir::new("normal-unformed")?;
    let field = "[field.size]\ntype = \"string\"\n";
    let plain = kind("thing", field);
    tree(&at, &[("kinds/thing.toml", &plain)])?;
    let before = document_of(&at)?;
    assert_eq!(before["identity"].as_str().map(str::len), Some(64));
    let thing = |d: &Value| -> Value {
        d["kinds"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|k| k["name"] == "thing")
            .cloned()
            .unwrap_or(Value::Null)
    };
    let off = kind("thing", &format!("{field}nullable = false\n"));
    tree(&at, &[("kinds/thing.toml", &off)])?;
    assert_eq!(thing(&document_of(&at)?)["def"], thing(&before)["def"]);
    assert_eq!(document_of(&at)?["identity"], before["identity"]);
    for (line, key) in [
        ("nullable = true", "nullable"),
        ("format = \"date\"", "format"),
    ] {
        let on = kind("thing", &format!("{field}{line}\n"));
        tree(&at, &[("kinds/thing.toml", &on)])?;
        let after = document_of(&at)?;
        assert!(thing(&after)["fields"][0].get(key).is_some(), "{key}");
        assert_ne!(thing(&after)["def"], thing(&before)["def"], "{key}");
    }
    assert!(thing(&before)["fields"][0].get("format").is_none());
    Ok(())
}
