//! Subkinds, typed fields and namespaces (#283, #298) as a record meets
//! them: a record of a subkind is judged against its ancestors too, a
//! relation's end takes a subkind, a field's value has its declared
//! shape, a chain that does not read is untyped and never a misfit, and a
//! name is qualified or resolves in its own namespace, then the root.
mod support;

use support::vocab::{LIFE, context, put, put_kind, put_relation, row_of, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::record::Link;

fn lines(w: &World, id: &str) -> TestResult<Vec<String>> {
    let (text, _) = context(w, id)?;
    Ok(row_of(&text, id).into_iter().map(str::to_owned).collect())
}

/// `clear`, `misfit` or `untyped`, from the row's flags.
fn flag(w: &World, id: &str) -> TestResult<&'static str> {
    let first = lines(w, id)?.into_iter().next().ok_or("no row")?;
    Ok(if first.contains("!vocab=misfit") {
        "misfit"
    } else if first.contains("!vocab=untyped") {
        "untyped"
    } else {
        "clear"
    })
}

fn why(w: &World, id: &str) -> TestResult<String> {
    Ok(lines(w, id)?.get(1).cloned().unwrap_or_default())
}

/// An asset of `kind` with the given JSON members after its own.
fn asset(w: &World, id: &str, kind: &str, more: &str) -> TestResult {
    let text = format!(
        "{{\"id\": \"{id}\", \"kind\": \"{kind}\", \"name\": \"{id}\", \"owner\": \"team-quay\"{more}}}\n"
    );
    put(w, &format!("inventory/assets/{id}.json"), &text)
}

fn field(key: &str, body: &str) -> String {
    format!("\n[field.{key}]\n{body}")
}

#[test]
fn a_subkind_is_judged_against_its_ancestors() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "workload", "required = [\"locator\"]\n")?;
    put_kind(
        &w,
        "service",
        "is_a = \"workload\"\nrequired = [\"owner\"]\n",
    )?;
    asset(&w, "s-bare", "service", "")?;
    asset(&w, "s-full", "service", ", \"locator\": \"git:x\"")?;
    assert_eq!(flag(&w, "s-bare")?, "misfit");
    let said = why(&w, "s-bare")?;
    assert!(
        said.contains("kind service requires locator, from kind workload"),
        "{said}"
    );
    assert_eq!(flag(&w, "s-full")?, "clear");
    Ok(())
}

#[test]
fn a_relation_end_takes_a_subkind() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "workload", "")?;
    put_kind(&w, "service", "is_a = \"workload\"\n")?;
    put_kind(&w, "store", "")?;
    put_relation(&w, "runs", "from = [\"workload\"]\n")?;
    support::vocab::link(&w, "runs", "harbor-api", "harbor-db")?;
    support::vocab::link(&w, "runs", "harbor-db", "harbor-api")?;
    assert_eq!(flag(&w, "rel:runs__harbor-api__harbor-db")?, "clear");
    assert_eq!(flag(&w, "rel:runs__harbor-db__harbor-api")?, "misfit");
    Ok(())
}

#[test]
fn a_subkind_takes_the_lifecycle_of_its_parent() -> TestResult {
    let w = world(&[])?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    put_kind(&w, "workload", "lifecycle = \"svc\"\n")?;
    put_kind(&w, "service", "is_a = \"workload\"\n")?;
    let with = |id: &str, state: &str| {
        let more = format!(", \"lifecycle\": \"{state}\"");
        asset(&w, id, "service", &more)
    };
    with("s-ok", "active")?;
    with("s-bad", "bogus")?;
    assert_eq!(flag(&w, "s-ok")?, "clear");
    assert_eq!(flag(&w, "s-bad")?, "misfit");
    Ok(())
}

#[test]
fn naming_another_lifecycle_than_the_parent_is_a_conflict() -> TestResult {
    let w = world(&[])?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    let other = LIFE.replace("\"svc\"", "\"other\"");
    put(&w, ".writfold/vocabulary/lifecycles/other.toml", &other)?;
    put_kind(&w, "workload", "lifecycle = \"svc\"\n")?;
    put_kind(
        &w,
        "service",
        "is_a = \"workload\"\nlifecycle = \"other\"\n",
    )?;
    let request = w.request(Verb::Vocab {
        check: true,
        rule: None,
    });
    let report = writfold_kb::run(&request)?.report.ok_or("no report")?;
    let found: Vec<&str> = (report.diagnostics.iter())
        .filter(|d| d.code == "value.conflict")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("above it names"), "{found:?}");
    Ok(())
}

#[test]
fn a_chain_that_does_not_read_is_untyped_never_a_misfit() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "ring-a", "is_a = \"ring-b\"\n")?;
    put_kind(&w, "ring-b", "is_a = \"ring-a\"\n")?;
    put_kind(&w, "orphan", "is_a = \"ghost\"\n")?;
    asset(&w, "in-loop", "ring-a", "")?;
    asset(&w, "no-parent", "orphan", "")?;
    assert_eq!(flag(&w, "in-loop")?, "untyped");
    assert_eq!(flag(&w, "no-parent")?, "untyped");
    put(&w, ".writfold/vocabulary/kinds/broken.toml", "kind = \n")?;
    put_kind(&w, "child", "is_a = \"broken\"\n")?;
    asset(&w, "under-broken", "child", "")?;
    assert_eq!(flag(&w, "under-broken")?, "untyped");
    let said = why(&w, "under-broken")?;
    assert!(said.contains("`is_a` chain does not read"), "{said}");
    Ok(())
}

const FIELDS: [(&str, &str); 3] = [
    ("size", "type = \"integer\"\nminimum = 1\nmaximum = 10\n"),
    ("tier", "type = \"string\"\nenum = [\"gold\", \"silver\"]\n"),
    ("live", "type = \"boolean\"\n"),
];

fn sized(w: &World) -> TestResult {
    let body: String = FIELDS.iter().map(|(k, b)| field(k, b)).collect();
    put_kind(w, "sized", &format!("required = [\"live\"]\n{body}"))
}

#[test]
fn a_field_value_has_the_shape_its_table_declares() -> TestResult {
    let w = world(&[])?;
    sized(&w)?;
    let cases = [
        (
            "ok",
            ", \"live\": true, \"size\": 5, \"tier\": \"gold\"",
            "clear",
        ),
        ("edge", ", \"live\": false, \"size\": 10", "clear"),
        ("high", ", \"live\": true, \"size\": 11", "misfit"),
        ("low", ", \"live\": true, \"size\": 0", "misfit"),
        ("text-int", ", \"live\": true, \"size\": \"5\"", "misfit"),
        ("float", ", \"live\": true, \"size\": 1.5", "misfit"),
        (
            "huge",
            ", \"live\": true, \"size\": 99999999999999999999",
            "misfit",
        ),
        ("null", ", \"live\": true, \"size\": null", "misfit"),
        ("enum", ", \"live\": true, \"tier\": \"bronze\"", "misfit"),
        ("not-bool", ", \"live\": \"yes\"", "misfit"),
        ("absent", ", \"tier\": \"gold\"", "misfit"),
    ];
    for (id, more, want) in cases {
        asset(&w, id, "sized", more)?;
        assert_eq!(flag(&w, id)?, want, "{id}");
    }
    let said = why(&w, "high")?;
    assert!(
        said.contains(
            "field \"size\" of kind sized takes an integer from 1 to 10, and this asset has 11"
        ),
        "{said}"
    );
    // The place cites the field's table in the kind file.
    assert!(said.contains("kind-sized.vocab"), "{said}");
    // `false` is a value for a required key a field declares.
    assert_eq!(flag(&w, "edge")?, "clear");
    // A key nobody asked for is not judged, and a missing one is `required`'s.
    assert!(why(&w, "absent")?.contains("requires live"));
    Ok(())
}

#[test]
fn an_ancestors_fields_bind_a_subkind() -> TestResult {
    let w = world(&[])?;
    sized(&w)?;
    put_kind(&w, "big", "is_a = \"sized\"\n")?;
    asset(&w, "big-ok", "big", ", \"live\": true, \"size\": 3")?;
    asset(&w, "big-bad", "big", ", \"live\": true, \"size\": 30")?;
    assert_eq!(flag(&w, "big-ok")?, "clear");
    assert_eq!(flag(&w, "big-bad")?, "misfit");
    Ok(())
}

#[test]
fn a_qualified_kind_is_a_record_s_kind_and_a_short_one_resolves_in_the_root() -> TestResult {
    let w = world(&[])?;
    put(
        &w,
        ".writfold/vocabulary/kinds/infra/db.toml",
        &support::vocab::kind("db", "required = [\"locator\"]\n"),
    )?;
    put_kind(&w, "service", "")?;
    asset(&w, "q-ok", "infra/db", ", \"locator\": \"x\"")?;
    asset(&w, "q-bare", "infra/db", "")?;
    asset(&w, "short", "db", "")?;
    assert_eq!(flag(&w, "q-ok")?, "clear");
    assert_eq!(flag(&w, "q-bare")?, "misfit");
    // The root holds no `db`: a record's short name never reaches `infra`.
    assert_eq!(flag(&w, "short")?, "misfit");
    let said = why(&w, "short")?;
    assert!(said.contains("(infra/db, service)"), "{said}");
    Ok(())
}

#[test]
fn a_short_reference_prefers_its_own_namespace_then_the_root() -> TestResult {
    let w = world(&[])?;
    let at = |p: &str, name: &str, extra: &str| {
        let text = support::vocab::kind(name, extra);
        put(&w, &format!(".writfold/vocabulary/kinds/{p}.toml"), &text)
    };
    at("base", "base", "required = [\"locator\"]\n")?;
    at("infra/base", "base", "required = [\"owner\"]\n")?;
    at("infra/db", "db", "is_a = \"base\"\n")?;
    at("top", "top", "is_a = \"infra/base\"\n")?;
    at("plain", "plain", "is_a = \"base\"\n")?;
    // `db` in `infra` reads the `base` beside it (owner), not the root's.
    asset(&w, "own", "infra/db", "")?;
    assert_eq!(flag(&w, "own")?, "clear");
    // A kind at the root reaches into `infra` only qualified.
    asset(&w, "qual", "top", "")?;
    assert_eq!(flag(&w, "qual")?, "clear");
    // `plain` at the root reads the root's `base` (locator).
    asset(&w, "root", "plain", "")?;
    assert_eq!(flag(&w, "root")?, "misfit");
    // A relation in a namespace lists a kind of its own namespace by its
    // short name.
    put(
        &w,
        ".writfold/vocabulary/relations/infra/uses.toml",
        &support::vocab::relation("uses", "from = [\"db\"]\n"),
    )?;
    let link = |id: &str| {
        let l = Link {
            rel: "infra/uses".into(),
            from: id.into(),
            to: "harbor-db".into(),
            ..Link::default()
        };
        verb(&w, Verb::Write(Write::Link(l)))
    };
    link("own")?;
    assert!(
        w.kb.join("inventory/relationships/infra%2Fuses__own__harbor-db.json")
            .exists()
    );
    let said = lines(&w, "rel:infra%2Fuses__own__harbor-db")?.join("\n");
    assert_eq!(
        flag(&w, "rel:infra%2Fuses__own__harbor-db")?,
        "clear",
        "{said}"
    );
    Ok(())
}

#[test]
fn lint_reads_namespaces_and_offers_qualified_names() -> TestResult {
    let w = world(&[])?;
    put(
        &w,
        ".writfold/vocabulary/kinds/infra/service.toml",
        &support::vocab::kind("service", ""),
    )?;
    put_kind(&w, "child", "is_a = \"servce\"\n")?;
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    };
    let report = writfold_kb::run(&w.request(verb))?
        .shown
        .ok_or("no report")?;
    let found: Vec<&str> = (report.diagnostics.iter())
        .filter(|d| d.code == "ref.undefined")
        .filter_map(|d| d.help.as_deref())
        .collect();
    assert!(
        found.iter().any(|h| h.contains("`infra/service`")),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn a_kb_without_subdirectories_reads_as_it_always_did() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    put_relation(&w, "hosts", "")?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    let found = writfold_kb::vocab::load(&w.kb).ok_or("nothing read")?;
    // Identity lines: schema, the bare stem and the file's digest.
    let lines = found.lines();
    let names: Vec<Vec<&str>> = lines.iter().map(|l| l.split('\t').collect()).collect();
    let stems: Vec<(&str, &str)> = names.iter().map(|n| (n[0], n[1])).collect();
    assert_eq!(
        stems,
        [
            ("writfold-asset-kind/1", "service"),
            ("writfold-lifecycle/1", "svc"),
            ("writfold-relation/1", "hosts"),
        ]
    );
    assert!(found.kinds.files.iter().all(|f| f.ns.is_empty()));
    // Nested, the same file gains its namespace in its identity.
    put(
        &w,
        ".writfold/vocabulary/kinds/infra/store.toml",
        &support::vocab::kind("store", ""),
    )?;
    let nested = writfold_kb::vocab::load(&w.kb).ok_or("nothing read")?;
    assert!(
        nested
            .lines()
            .iter()
            .any(|l| l.starts_with("writfold-asset-kind/1\tinfra/store\t"))
    );
    assert_ne!(found.identity(), nested.identity());
    Ok(())
}

#[test]
fn kb_vocab_lists_namespaced_names_and_inherited_sources() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "workload", "required = [\"locator\"]\n")?;
    put(
        &w,
        ".writfold/vocabulary/kinds/infra/service.toml",
        &support::vocab::kind("service", "is_a = \"workload\"\n"),
    )?;
    let (text, _) = verb(
        &w,
        Verb::Vocab {
            check: false,
            rule: None,
        },
    )?;
    let row = text
        .lines()
        .find(|l| l.contains("infra/service"))
        .ok_or("no row for infra/service")?;
    assert!(row.contains("is_a=workload"), "{row}");
    assert!(row.contains("required[workload]=locator"), "{row}");
    Ok(())
}
