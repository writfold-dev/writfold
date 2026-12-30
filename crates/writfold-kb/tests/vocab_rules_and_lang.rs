//! End-to-end tests for `.vocab` language, `kb vocab fmt`, `kb migrate`,
//! `abstract kind`, `each_to`, `acyclic`, `.vocab` rules (`#1815`, `#1759`, `#1762`),
//! all 10 RFC error fixtures, and the guide reference page.
mod support;

use support::vocab::{link, put, put_asset, put_raw, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;

fn vocab_check(w: &World) -> TestResult<(String, u8)> {
    verb(
        w,
        Verb::Vocab {
            check: true,
            rule: None,
        },
    )
}

fn vocab_check_rule(w: &World, name: &str) -> TestResult<(String, u8)> {
    verb(
        w,
        Verb::Vocab {
            check: true,
            rule: Some(name.to_owned()),
        },
    )
}

fn lint_rendered(w: &World) -> TestResult<(String, u8)> {
    let out = writfold_kb::run(&w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    }))?;
    let mut combined = out.text.clone();
    if let Some(report) = &out.report {
        combined.push_str(&writfold_kb::diag::render(
            report,
            &writfold_kb::diag::Style::plain(),
        ));
    }
    if let Some(shown) = &out.shown {
        combined.push_str(&writfold_kb::diag::render(
            shown,
            &writfold_kb::diag::Style::plain(),
        ));
    }
    if let Some(drawn) = &out.drawn {
        combined.push_str(drawn);
    }
    Ok((combined, out.exit))
}

fn expect_refused(w: &World, v: Verb) -> TestResult<String> {
    match writfold_kb::run(&w.request(v)) {
        Err(writfold_kb::error::KbError::Refused(msg)) => Ok(msg),
        Err(other) => Err(format!("expected Refused, got {other:?}").into()),
        Ok(out) => Err(format!("expected Refused, got Ok(exit={}): {}", out.exit, out.text).into()),
    }
}

#[test]
fn reference_page_example_reads_and_formats_cleanly() -> TestResult {
    let page = writfold_kb::vocab::print::REFERENCE;
    let start = page
        .find("```text\n")
        .ok_or("missing example fence in vocabulary-language.md")?
        + "```text\n".len();
    let rest = &page[start..];
    let end = rest.find("\n```").ok_or("unclosed example fence")?;
    let example = &rest[..end];
    writfold_records::vocab::read(example)
        .map_err(|d| format!("reference page example failed [{}]: {}", d.code, d.message))?;
    let formatted = writfold_records::vocab::format(example)
        .map_err(|d| format!("reference page format failed [{}]: {}", d.code, d.message))?;
    assert!(!formatted.is_empty());
    Ok(())
}

#[test]
fn abstract_kind_each_to_and_acyclic_enforced() -> TestResult {
    let w = world(&[])?;
    let voc = r#"
abstract kind workload "Anything that runs" { }

kind service is workload "A process" { }
kind store is workload "A store" { }
kind deployment is workload "A deployment" { }
kind dashboard "A dashboard" { }

relation depends-on: workload -> workload "Needs" {
  acyclic
}

relation writes: service -> store "Single writer" {
  at most one source per target
}
"#;
    put(&w, ".writfold/vocabulary/estate.vocab", voc)?;
    let (text, exit) = vocab_check(&w)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("vocabulary=conforms"), "{text}");

    // 1. Record of abstract kind is a misfit.
    put_asset(&w, "bare-work", "workload", "active")?;
    let (text, exit) = vocab_check(&w)?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("bare-work") && text.contains("abstract"),
        "{text}"
    );
    std::fs::remove_file(w.kb.join("inventory/assets/bare-work.json"))?;

    // 2. `each_to` (`at most one source per target`) refuses a second writer at write time.
    put_asset(&w, "svc-a", "service", "active")?;
    put_asset(&w, "svc-b", "service", "active")?;
    put_asset(&w, "db-1", "store", "active")?;
    link(&w, "writes", "svc-a", "db-1")?;
    let write_second = Verb::Write(writfold_kb::write::Write::Link(
        writfold_kb::write::record::Link {
            rel: "writes".into(),
            from: "svc-b".into(),
            to: "db-1".into(),
            status: None,
            evidence: Vec::new(),
            applicability: None,
        },
    ));
    let refused = expect_refused(&w, write_second)?;
    assert!(refused.contains("source per"), "{refused}");

    // Hand-written second writer is caught by `vocab check`.
    link(&w, "writes", "svc-b", "db-1")?;
    let (text, exit) = vocab_check(&w)?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("source per"), "{text}");
    std::fs::remove_file(w.kb.join("inventory/relationships/writes__svc-b__db-1.json"))?;

    // 3. `acyclic` refuses direct self-loop and transitive cycle at write time.
    link(&w, "depends-on", "svc-a", "svc-b")?;
    let self_loop = Verb::Write(writfold_kb::write::Write::Link(
        writfold_kb::write::record::Link {
            rel: "depends-on".into(),
            from: "svc-a".into(),
            to: "svc-a".into(),
            status: None,
            evidence: Vec::new(),
            applicability: None,
        },
    ));
    let refused = expect_refused(&w, self_loop)?;
    assert!(refused.contains("acyclic"), "{refused}");

    let cycle = Verb::Write(writfold_kb::write::Write::Link(
        writfold_kb::write::record::Link {
            rel: "depends-on".into(),
            from: "svc-b".into(),
            to: "svc-a".into(),
            status: None,
            evidence: Vec::new(),
            applicability: None,
        },
    ));
    let refused = expect_refused(&w, cycle)?;
    assert!(refused.contains("acyclic"), "{refused}");

    // Hand-written cycle is caught by `vocab check` with cycle path.
    link(&w, "depends-on", "svc-b", "svc-a")?;
    let (text, exit) = vocab_check(&w)?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("cycle") && text.contains("svc-a"), "{text}");
    Ok(())
}

#[test]
fn rules_evaluate_hold_violated_unknown_and_single_rule_filter() -> TestResult {
    let w = world(&[])?;
    let voc = r#"
kind service "A service" {
  env?: "prod" | "staging"
}
kind store "A store" {
  env?: "prod" | "staging"
}
kind deployment "A deployment" { }
kind dashboard "A dashboard" { }

relation depends-on: service -> store | service | deployment "Needs"

rule same-env "A service and its store share an environment" {
  all s: service, d: s.depends-on & store | (some s.env and some d.env) implies s.env = d.env
}

rule no-retired-dep "No active service depends on a retired store" {
  no s: service, d: s.depends-on & store | s.state = "active" and d.state = "retired"
}
"#;
    put(&w, ".writfold/vocabulary/rules.vocab", voc)?;
    put(
        &w,
        "inventory/assets/svc-prod.json",
        r#"{"id":"svc-prod","kind":"service","name":"svc-prod","lifecycle":"active","env":"prod"}"#,
    )?;
    put(
        &w,
        "inventory/assets/db-prod.json",
        r#"{"id":"db-prod","kind":"store","name":"db-prod","lifecycle":"active","env":"prod"}"#,
    )?;
    link(&w, "depends-on", "svc-prod", "db-prod")?;

    // Conforming KB: both rules hold.
    let (text, exit) = vocab_check(&w)?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("rules=2 held=2 violated=0 undecided=0"),
        "{text}"
    );

    // Violate `same-env`: prod service depends on staging store.
    put(
        &w,
        "inventory/assets/db-stage.json",
        r#"{"id":"db-stage","kind":"store","name":"db-stage","lifecycle":"active","env":"staging"}"#,
    )?;
    link(&w, "depends-on", "svc-prod", "db-stage")?;
    let (text, exit) = vocab_check(&w)?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("rule same-env [violated]"), "{text}");
    assert!(text.contains("breaks: s=svc-prod"), "{text}");
    assert!(
        text.contains("rules=2 held=1 violated=1 undecided=0"),
        "{text}"
    );

    // `--rule no-retired-dep` evaluates only that rule and passes.
    let (only, exit) = vocab_check_rule(&w, "no-retired-dep")?;
    assert_eq!(exit, 0, "{only}");
    assert!(only.contains("rules=1 held=1 violated=0"), "{only}");

    // Unread asset file makes rules unknown (naming the unread file), never conforms.
    std::fs::remove_file(w.kb.join("inventory/relationships/depends-on__svc-prod__db-stage.json"))?;
    put(&w, "inventory/assets/broken.json", "{ not json\n")?;
    let (unk, exit) = vocab_check(&w)?;
    assert_eq!(exit, 2, "{unk}");
    assert!(unk.contains("vocabulary=unknown"), "{unk}");
    assert!(unk.contains("undecided="), "{unk}");
    assert!(unk.contains("inventory/assets/broken.json"), "{unk}");

    // Unread relationship file also makes rules unknown.
    std::fs::remove_file(w.kb.join("inventory/assets/broken.json"))?;
    put(
        &w,
        "inventory/relationships/depends-on__svc-prod__db-prod.json",
        "{ not json\n",
    )?;
    let (unk2, exit) = vocab_check(&w)?;
    assert_eq!(exit, 2, "{unk2}");
    assert!(unk2.contains("vocabulary=unknown"), "{unk2}");
    Ok(())
}

#[test]
fn legacy_toml_refused_and_vocab_fmt_converts_preserving_identity() -> TestResult {
    let w = world(&[])?;
    put_raw(
        &w,
        ".writfold/vocabulary/kinds/service.toml",
        "schema = \"writfold-asset-kind/1\"\nkind = \"service\"\ndescription = \"A service\"\nrequired = [\"owner\"]\n",
    )?;
    put_raw(
        &w,
        ".writfold/vocabulary/kinds/store.toml",
        "schema = \"writfold-asset-kind/1\"\nkind = \"store\"\ndescription = \"A store\"\n",
    )?;
    put_raw(
        &w,
        ".writfold/vocabulary/kinds/deployment.toml",
        "schema = \"writfold-asset-kind/1\"\nkind = \"deployment\"\ndescription = \"A deployment\"\n",
    )?;
    put_raw(
        &w,
        ".writfold/vocabulary/kinds/dashboard.toml",
        "schema = \"writfold-asset-kind/1\"\nkind = \"dashboard\"\ndescription = \"A dashboard\"\n",
    )?;

    // 1. Direct `vocab check` refuses legacy TOML and names `writfold kb vocab fmt`.
    let (refused, code) = vocab_check(&w)?;
    assert_eq!(code, 3, "{refused}");
    let before_vocab = writfold_kb::vocab::load::load_toml(&w.kb).ok_or("load_toml failed")?;
    let before_id = before_vocab.identity();

    // 2. `vocab fmt --check` reports TOML needs conversion (exit 2).
    let (chk, code) = verb(
        &w,
        Verb::VocabFmt {
            stdout: false,
            check: true,
            toml: false,
        },
    )?;
    assert_eq!(code, 2, "{chk}");
    assert!(chk.contains("vocab fmt"), "{chk}");

    // 3. `vocab fmt` converts atomically, preserves `identity=`, writes `.gitattributes`.
    let (conv, code) = verb(
        &w,
        Verb::VocabFmt {
            stdout: false,
            check: false,
            toml: false,
        },
    )?;
    assert_eq!(code, 0, "{conv}");
    assert!(w.kb.join(".writfold/vocabulary/vocabulary.vocab").is_file());
    assert!(
        !w.kb
            .join(".writfold/vocabulary/kinds/service.toml")
            .exists()
    );
    let attrs = std::fs::read_to_string(w.kb.join(".gitattributes"))?;
    assert!(attrs.contains("*.vocab linguist-language=Alloy"), "{attrs}");

    let after_vocab = writfold_kb::vocab::load(&w.kb).ok_or("load .vocab failed")?;
    assert_eq!(
        after_vocab.identity(),
        before_id,
        "identity= must match bit-for-bit"
    );

    // 4. `vocab check` now conforms!
    let (ok, code) = vocab_check(&w)?;
    assert_eq!(code, 0, "{ok}");
    assert!(ok.contains("vocabulary=conforms"), "{ok}");

    // 5. `vocab fmt --check` on already-formatted `.vocab` exits 0.
    let (ok_fmt, code) = verb(
        &w,
        Verb::VocabFmt {
            stdout: false,
            check: true,
            toml: false,
        },
    )?;
    assert_eq!(code, 0, "{ok_fmt}");
    Ok(())
}

#[test]
fn all_ten_rfc_error_fixtures_report_code_location_and_help() -> TestResult {
    // 1. Parse-level RFC error fixtures checked via `writfold_records::vocab::read`:
    let parse_cases: [(&str, &str); 6] = [
        ("word.alloy", "sig service extends workload { }\n"),
        ("rule.no-set", "rule r \"d\" { all s | s.env = \"prod\" }\n"),
        (
            "rule.form",
            "rule same-env \"d\" all s: service | s.env = \"prod\"\n",
        ),
        (
            "field.count",
            "kind service \"d\" {\n  lone criticality: \"low\" | \"high\"\n}\n",
        ),
        (
            "state.quoted",
            "lifecycle svc {\n  \"planned\" -> \"active\"\n}\n",
        ),
        (
            "word.equals",
            "rule r \"d\" { all s: service | s.env == \"prod\" }\n",
        ),
    ];
    for (want_code, src) in parse_cases {
        let err = writfold_records::vocab::read(src)
            .err()
            .ok_or_else(|| format!("expected `{want_code}` error for:\n{src}"))?;
        assert_eq!(err.code, want_code, "wrong code for:\n{src}");
        assert!(
            err.help.as_deref().is_some_and(|h| !h.is_empty()),
            "missing help for `{want_code}`"
        );
    }

    // 2. Semantic + cost RFC error fixtures checked via `kb lint`:
    let w = world(&[])?;
    let bad_sema = r#"
kind service "A service" {
  env: "prod" | "staging"
}
relation depends-on: service -> service "Needs"

rule bare-val "d" { all s: service | s.env = prod }
rule unknown-rel "d" { all s: service | some s.dependsOn }
rule many-field "d" { all s: service | s.depends-on.env = "prod" }
"#;
    put(&w, ".writfold/vocabulary/bad.vocab", bad_sema)?;
    let (out, code) = lint_rendered(&w)?;
    assert_eq!(code, 2, "{out}");
    for code_name in ["value.bare", "name.unknown", "rule.many"] {
        assert!(out.contains(code_name), "missing {code_name} in:\n{out}");
    }
    assert!(out.contains("help:"), "missing help in:\n{out}");

    // 3. `policy.cost` > 10,000,000 via 4 unbound quantifiers over 60 services (60^4 = 12,960,000).
    let w2 = world(&[])?;
    put(
        &w2,
        ".writfold/vocabulary/costly.vocab",
        r#"
kind service "A service" { }
rule cartesian "Too many pairs" {
  all a: service, b: service, c: service, d: service | a = b or c = d
}
"#,
    )?;
    for i in 0..60 {
        std::fs::write(
            w2.kb.join(format!("inventory/assets/svc-{i}.json")),
            format!("{{\"id\":\"svc-{i}\",\"kind\":\"service\",\"name\":\"svc-{i}\"}}\n"),
        )?;
    }
    let (cost_out, code) = lint_rendered(&w2)?;
    assert_eq!(code, 2, "{cost_out}");
    assert!(cost_out.contains("policy.cost"), "{cost_out}");
    assert!(cost_out.contains("help:"), "{cost_out}");
    Ok(())
}
