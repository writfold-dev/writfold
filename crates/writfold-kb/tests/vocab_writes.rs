//! `record link` and `record asset` under a vocabulary (#277, law V at its
//! write sites): a record that fits (or that nothing declares) is written;
//! a misfit and one that cannot be told are refused with exit 3 and
//! nothing is written; with no vocabulary every write is as it was.
mod support;

use support::vocab::{LIFE, put, put_asset, put_kind, put_relation};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::asset::Asset;
use writfold_kb::write::record::Link;

fn link(ty: &str, from: &str, to: &str, status: Option<&str>) -> Write {
    Write::Link(Link {
        rel: ty.into(),
        from: from.into(),
        to: to.into(),
        status: status.map(str::to_owned),
        ..Link::default()
    })
}

fn asset(id: &str, kind: &str) -> Asset {
    Asset {
        id: id.into(),
        kind: kind.into(),
        name: "A new one".into(),
        ..Asset::default()
    }
}

fn write(w: &World, write: Write) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Write(write)))
}

/// The refusal text of a write that must be refused with exit 3.
fn refused(w: &World, write: Write) -> TestResult<String> {
    match writfold_kb::run(&w.request(Verb::Write(write))) {
        Err(error) if error.exit_code() == 3 => Ok(error.to_string()),
        Err(error) => Err(format!("expected exit 3, got {error}").into()),
        Ok(output) => Err(format!("expected a refusal, got\n{}", output.text).into()),
    }
}

fn usage(w: &World, write: Write) -> TestResult<String> {
    match writfold_kb::run(&w.request(Verb::Write(write))) {
        Err(error) if error.exit_code() == 1 => Ok(error.to_string()),
        Err(error) => Err(format!("expected a usage error, got {error}").into()),
        Ok(output) => Err(format!("expected a usage error, got\n{}", output.text).into()),
    }
}

fn exists(w: &World, path: &str) -> bool {
    w.kb.join(path).exists()
}

const HOSTS: &str = "from = [\"service\"]\nto = [\"store\"]\n";

fn declare_hosts(w: &World) -> TestResult {
    for kind in ["service", "store", "deployment", "dashboard"] {
        put_kind(w, kind, "")?;
    }
    put_relation(w, "hosts", HOSTS)
}

#[test]
fn with_no_vocabulary_link_is_as_it_was() -> TestResult {
    let w = world(&[])?;
    let said = usage(&w, link("hosts", "harbor-api", "harbor-db", None))?;
    assert!(
        said.starts_with("type must be one of alerts-on, consumes"),
        "{said}"
    );
    let said = usage(
        &w,
        link("consumes", "harbor-api", "harbor-db", Some("planned")),
    )?;
    assert!(
        said.contains("--status must be one of confirmed, disputed, explicit, inferred, retired"),
        "{said}"
    );
    // Kinds declared and no relation: the type list is still the ten.
    put_kind(&w, "service", "")?;
    let said = usage(&w, link("hosts", "harbor-api", "harbor-db", None))?;
    assert!(
        said.starts_with("type must be one of alerts-on, consumes"),
        "{said}"
    );
    Ok(())
}

#[test]
fn a_declared_type_is_written_when_both_ends_fit() -> TestResult {
    let w = world(&[])?;
    declare_hosts(&w)?;
    let (text, exit) = write(&w, link("hosts", "harbor-api", "harbor-db", None))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("rel:hosts__harbor-api__harbor-db"), "{text}");
    // The file is the one a hand-written relationship is: the keys and
    // layout of the built-in types, nothing more.
    let file = std::fs::read_to_string(
        w.kb.join("inventory/relationships/hosts__harbor-api__harbor-db.json"),
    )?;
    assert_eq!(
        file,
        "{\n  \"schema_version\": 1,\n  \"id\": \"hosts__harbor-api__harbor-db\",\n  \"type\": \"hosts\",\n  \"from\": \"harbor-api\",\n  \"to\": \"harbor-db\",\n  \"status\": \"explicit\",\n  \"evidence\": [],\n  \"applicability\": \"\"\n}\n"
    );
    // A built-in type with no declaration of its own is as before.
    let (_, exit) = write(&w, link("depends-on", "harbor-db", "harbor-api", None))?;
    assert_eq!(exit, 0);
    Ok(())
}

#[test]
fn an_end_of_the_wrong_kind_is_refused_and_nothing_is_written() -> TestResult {
    let w = world(&[])?;
    declare_hosts(&w)?;
    let said = refused(&w, link("hosts", "harbor-db", "harbor-api", None))?;
    assert_eq!(
        said,
        "refused: hosts takes from = service, and harbor-db is a store (.writfold/vocabulary/rel-hosts.vocab:1)"
    );
    let said = refused(&w, link("hosts", "harbor-api", "lantern-ui", None))?;
    assert!(
        said.contains("hosts takes to = store, and lantern-ui is a service")
            && said.ends_with("rel-hosts.vocab:1)"),
        "{said}"
    );
    assert!(!exists(
        &w,
        "inventory/relationships/hosts__harbor-db__harbor-api.json"
    ));
    assert!(!exists(
        &w,
        "inventory/relationships/hosts__harbor-api__lantern-ui.json"
    ));
    Ok(())
}

#[test]
fn an_end_with_no_kind_cannot_be_told_and_is_refused() -> TestResult {
    let w = world(&[])?;
    declare_hosts(&w)?;
    put_asset(&w, "nameless", "", "active")?;
    let said = refused(&w, link("hosts", "harbor-api", "nameless", None))?;
    assert!(
        said.contains("to nameless has no kind, so its kind cannot be told")
            && said.ends_with("rel-hosts.vocab:1)"),
        "{said}"
    );
    assert!(!exists(
        &w,
        "inventory/relationships/hosts__harbor-api__nameless.json"
    ));
    Ok(())
}

#[test]
fn a_relation_that_did_not_read_is_untyped_not_free() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    put(
        &w,
        ".writfold/vocabulary/relations/hosts.toml",
        "relation = \n",
    )?;
    let said = refused(&w, link("hosts", "harbor-api", "harbor-db", None))?;
    assert!(said.contains("cannot be told"), "{said}");
    assert!(!exists(
        &w,
        "inventory/relationships/hosts__harbor-api__harbor-db.json"
    ));
    Ok(())
}

#[test]
fn a_relations_lifecycle_gives_the_status_words() -> TestResult {
    let w = world(&[])?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    put_relation(&w, "hosts", &format!("{HOSTS}lifecycle = \"svc\"\n"))?;
    for kind in ["service", "store"] {
        put_kind(&w, kind, "")?;
    }
    let said = usage(
        &w,
        link("hosts", "harbor-api", "harbor-db", Some("explicit")),
    )?;
    assert!(
        said.contains("--status must be one of planned, active, retired"),
        "{said}"
    );
    let (text, exit) = write(&w, link("hosts", "harbor-api", "harbor-db", None))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("[planned]"),
        "the first state is the default: {text}"
    );
    let (_, exit) = write(&w, link("hosts", "lantern-ui", "harbor-db", Some("active")))?;
    assert_eq!(exit, 0);
    Ok(())
}

#[test]
fn record_asset_writes_any_kind_without_a_vocabulary() -> TestResult {
    let w = world(&[])?;
    let new = Asset {
        owner: Some("team-quay".into()),
        projects: vec!["harbor".into()],
        aliases: vec!["gad".into()],
        locator: Some("https://example.invalid/acme/gadget.git".into()),
        notes: Some("Made by hand.".into()),
        ..asset("gadget-1", "gadget")
    };
    let (text, exit) = write(&w, Write::Asset(new))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("asset gadget-1 [active] A new one"), "{text}");
    let file = std::fs::read_to_string(w.kb.join("inventory/assets/gadget-1.json"))?;
    assert_eq!(
        file,
        "{\n  \"id\": \"gadget-1\",\n  \"kind\": \"gadget\",\n  \"name\": \"A new one\",\n  \"aliases\": [\n    \"gad\"\n  ],\n  \"owner\": \"team-quay\",\n  \"lifecycle\": \"active\",\n  \"projects\": [\n    \"harbor\"\n  ],\n  \"schema_version\": 1,\n  \"locator\": \"https://example.invalid/acme/gadget.git\",\n  \"notes\": \"Made by hand.\"\n}\n"
    );
    // The KB reads it back clean: the index equals a rebuild.
    let (verify, exit) = w.run(&w.request(Verb::IndexVerify))?;
    assert_eq!(exit, 0, "{verify}");
    // An existing ID, and an ID that is an alias, are conflicts.
    let again = refused(&w, Write::Asset(asset("gadget-1", "gadget")))?;
    assert!(again.contains("already exists"), "{again}");
    let alias = refused(&w, Write::Asset(asset("hapi", "gadget")))?;
    assert!(alias.contains("already a name of harbor-api"), "{alias}");
    Ok(())
}

#[test]
fn record_asset_is_judged_against_the_vocabulary() -> TestResult {
    let w = world(&[])?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    put_kind(
        &w,
        "service",
        "lifecycle = \"svc\"\nrequired = [\"owner\"]\n",
    )?;
    put_kind(&w, "store", "")?;
    let said = refused(&w, Write::Asset(asset("tide-2", "dashboard")))?;
    assert_eq!(
        said,
        "refused: kind \"dashboard\" is not declared (service, store); add .writfold/vocabulary/kinds/dashboard.toml or use a declared kind"
    );
    // A required key that is missing.
    let said = refused(&w, Write::Asset(asset("svc-1", "service")))?;
    assert!(said.contains("kind service requires owner"), "{said}");
    let with_owner = Asset {
        owner: Some("team-quay".into()),
        ..asset("svc-1", "service")
    };
    // The first state of the lifecycle when none is given.
    let (text, exit) = write(&w, Write::Asset(with_owner.clone()))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("asset svc-1 [planned]"), "{text}");
    // A state outside the list.
    let wrong = Asset {
        lifecycle: Some("dormant".into()),
        ..Asset {
            id: "svc-2".into(),
            ..with_owner.clone()
        }
    };
    let said = refused(&w, Write::Asset(wrong))?;
    assert!(
        said.contains(
            "state \"dormant\" is not a state of lifecycle svc (planned, active, retired)"
        ),
        "{said}"
    );
    let right = Asset {
        lifecycle: Some("active".into()),
        ..Asset {
            id: "svc-2".into(),
            ..with_owner
        }
    };
    assert_eq!(write(&w, Write::Asset(right))?.1, 0);
    assert!(!exists(&w, "inventory/assets/tide-2.json"));
    assert!(!exists(&w, "inventory/assets/svc-3.json"));
    // A kind whose lifecycle file did not read cannot be told.
    put(
        &w,
        ".writfold/vocabulary/lifecycles/svc.toml",
        "lifecycle = \n",
    )?;
    let said = refused(
        &w,
        Write::Asset(Asset {
            id: "svc-4".into(),
            owner: Some("x".into()),
            ..asset("svc-4", "service")
        }),
    )?;
    assert!(said.contains("its lifecycle did not read"), "{said}");
    Ok(())
}

#[test]
fn asset_fields_keep_exact_names_and_every_occurrence_before_admission() -> TestResult {
    let w = world(&[])?;
    let mut new = Asset {
        fields: vec!["size:integer=2".parse()?, "Size:string=  2,=  ".parse()?],
        ..asset("disk", "storage")
    };
    let attempt = |a: &Asset| Write::Asset(a.clone());
    let said = refused(&w, attempt(&new))?;
    assert!(said.contains("no vocabulary"), "{said}");
    put_kind(
        &w,
        "storage",
        "[field.size]\ntype = \"integer\"\nenum = [0, 2]\n[field.Size]\ntype = \"string\"\n",
    )?;
    let path = "inventory/assets/disk.json";
    for (last, expected) in [
        ("size:string=2", "duplicate key size"),
        ("SIZE:string=two", "undeclared key SIZE"),
        ("owner:string=me", "protected key owner"),
    ] {
        let mut other = new.clone();
        other.fields.push(last.parse()?);
        let said = refused(&w, Write::Asset(other))?;
        assert!(said.contains(expected), "{said}");
        assert!(!exists(&w, path));
    }
    let malformed = Asset {
        kind: "storage ".into(),
        ..new.clone()
    };
    assert!(usage(&w, Write::Asset(malformed))?.contains("--kind"));
    new.fields = vec!["size:integer=1".parse()?];
    let said = refused(&w, attempt(&new))?;
    assert!(
        said.contains("one of 0, 2") && said.contains("kind-storage.vocab:"),
        "{said}"
    );
    assert!(!exists(&w, path));
    new.fields = vec!["size:integer=0".parse()?, "Size:string=  2,=  ".parse()?];
    assert_eq!(write(&w, Write::Asset(new))?.1, 0);
    let text = std::fs::read_to_string(w.kb.join(path))?;
    assert!(
        text.ends_with("  \"Size\": \"  2,=  \",\n  \"size\": 0\n}\n"),
        "{text}"
    );
    Ok(())
}

#[test]
fn asset_field_diagnostics_follow_the_loaded_path_not_a_rebuilt_kind_name() -> TestResult {
    let w = world(&[])?;
    // The root and zone namespace share a short name. Only the latter
    // contributes; its file name differs from the kind name it declares.
    let path = ".writfold/vocabulary/zone/custom-base.vocab";
    support::vocab::put_raw(
        &w,
        ".writfold/vocabulary/root-base.vocab",
        "kind base \"Root\" {\n  count?: int 10..5\n}\n",
    )?;
    support::vocab::put_raw(&w, path, "kind base \"Zone\" {\n  count?: int 10..5\n}\n")?;
    support::vocab::put_raw(
        &w,
        ".writfold/vocabulary/switch.vocab",
        "kind switch is zone/base \"Switch\" { }\n",
    )?;
    let new = Write::Asset(Asset {
        fields: vec!["count:integer=3".parse()?],
        ..asset("test-switch", "switch")
    });
    let said = refused(&w, new.clone())?;
    assert!(
        said.contains(&format!("{path}:2:")) && said.contains("count"),
        "{said}"
    );
    assert!(!exists(&w, "inventory/assets/test-switch.json"));
    support::vocab::put_raw(&w, path, "kind base \"Zone\" {\n  count?: int 0..5\n}\n")?;
    assert_eq!(write(&w, new)?.1, 0);
    Ok(())
}
