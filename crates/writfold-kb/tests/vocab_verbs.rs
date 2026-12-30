//! `kb vocab`, `kb vocab check`, the `check vocabulary` row, the `vocab`
//! key of `--json` and the opt-in (#276): a KB with no vocabulary file
//! reads as it did, byte for byte.
mod support;

use support::vocab::{LIFE, link, put, put_asset, put_kind, put_relation, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::verbs::find::Filter;

fn vocab(check: bool) -> Verb {
    Verb::Vocab { check, rule: None }
}

/// Every kind the fixture uses, declared: the fixture then conforms.
fn declare_all(w: &World) -> TestResult {
    for kind in ["service", "store", "deployment", "dashboard"] {
        put_kind(w, kind, "")?;
    }
    Ok(())
}

fn trailer(text: &str) -> &str {
    text.lines().last().unwrap_or_default()
}

#[test]
fn no_vocabulary_is_unknown_and_never_conforms() -> TestResult {
    let w = world(&[])?;
    for check in [false, true] {
        let (text, exit) = verb(&w, vocab(check))?;
        assert_eq!(exit, 2, "{text}");
        assert!(
            trailer(&text).contains("answer=unknown reason=no-vocabulary"),
            "{text}"
        );
        assert!(!text.contains("vocabulary=conforms"), "{text}");
    }
    // A directory with no `.toml` in it declares nothing either.
    std::fs::create_dir_all(w.kb.join(".writfold/vocabulary/kinds"))?;
    let (text, exit) = verb(&w, vocab(true))?;
    assert_eq!(exit, 2, "{text}");
    assert!(trailer(&text).contains("reason=no-vocabulary"), "{text}");
    Ok(())
}

#[test]
fn conforms_is_said_only_of_judged_records_that_all_fit() -> TestResult {
    let w = world(&[])?;
    declare_all(&w)?;
    let (text, exit) = verb(&w, vocab(true))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        trailer(&text).contains("vocabulary=conforms judged=5 fits=5 misfit=0 untyped=0 free=4"),
        "{text}"
    );
    // One misfit and the KB does not conform.
    put_asset(&w, "tide-2", "gadget", "active")?;
    let (text, exit) = verb(&w, vocab(true))?;
    assert_eq!(exit, 2, "{text}");
    assert!(trailer(&text).contains("vocabulary=misfit"), "{text}");
    assert!(
        text.contains("asset tide-2 [active]") && text.contains("!vocab=misfit"),
        "{text}"
    );
    Ok(())
}

#[test]
fn an_untyped_record_is_never_conforming() -> TestResult {
    let w = world(&[])?;
    declare_all(&w)?;
    put_asset(&w, "nameless", "", "active")?;
    let (text, exit) = verb(&w, vocab(true))?;
    assert_eq!(exit, 2, "{text}");
    assert!(trailer(&text).contains("vocabulary=unknown"), "{text}");
    assert!(trailer(&text).contains("untyped=1"), "{text}");
    Ok(())
}

#[test]
fn nothing_judged_is_not_conforming() -> TestResult {
    let w = world(&[])?;
    // Only a lifecycle is declared: every place is free.
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    let (text, exit) = verb(&w, vocab(true))?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        trailer(&text).contains("vocabulary=unknown judged=0"),
        "{text}"
    );
    assert!(trailer(&text).contains("free=9"), "{text}");
    Ok(())
}

#[test]
fn a_definition_that_does_not_read_is_exit_3_naming_the_file() -> TestResult {
    let w = world(&[])?;
    declare_all(&w)?;
    put(&w, ".writfold/vocabulary/kinds/odd.toml", "kind = \n")?;
    let (text, exit) = verb(&w, vocab(true))?;
    assert_eq!(exit, 3, "{text}");
    assert!(
        text.contains("kind-odd [invalid]") && text.contains("kind-odd.vocab"),
        "{text}"
    );
    Ok(())
}

#[test]
fn the_listing_counts_instances_and_has_an_identity() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "required = [\"owner\"]\n")?;
    put_relation(&w, "hosts", "from = [\"service\"]\n")?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    link(&w, "hosts", "harbor-api", "harbor-db")?;
    let (text, exit) = verb(&w, vocab(false))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("kind service [declared] A service assets=2 required=owner @.writfold/vocabulary/kind-service.vocab:1"), "{text}");
    assert!(
        text.contains("relation hosts [declared] The hosts service -> any links=1"),
        "{text}"
    );
    assert!(
        text.contains("relation depends-on [built-in] any -> any links=2"),
        "{text}"
    );
    assert!(
        text.contains("lifecycle svc [declared] 3 states, 2 changes, final: retired"),
        "{text}"
    );
    assert!(
        trailer(&text).contains("lifecycles=1 kinds=1+6 relations=1+10 identity="),
        "{text}"
    );
    // Editing a declaration moves the identity.
    let before = identity(&text);
    put_kind(&w, "service", "required = [\"owner\", \"locator\"]\n")?;
    let (after, _) = verb(&w, vocab(false))?;
    assert_ne!(before, identity(&after));
    Ok(())
}

fn identity(text: &str) -> String {
    let at = text.find("identity=").map_or(0, |i| i + 9);
    text[at..].chars().take(12).collect()
}

#[test]
fn the_vocabulary_joins_the_policy_identity_only_when_declared() -> TestResult {
    let w = world(&["research-policy"])?;
    let (plain, _) = verb(&w, Verb::Policy(writfold_kb::PolicyVerb::Show))?;
    assert!(plain.contains("identity=sha256:"), "{plain}");
    // Directories with no file keep the identity it had.
    std::fs::create_dir_all(w.kb.join(".writfold/vocabulary/kinds"))?;
    let (empty, _) = verb(&w, Verb::Policy(writfold_kb::PolicyVerb::Show))?;
    assert_eq!(policy_identity(&plain), policy_identity(&empty));
    put_kind(&w, "service", "")?;
    let (declared, _) = verb(&w, Verb::Policy(writfold_kb::PolicyVerb::Show))?;
    assert_ne!(policy_identity(&plain), policy_identity(&declared));
    // And it moves with the declaration.
    put_kind(&w, "service", "required = [\"owner\"]\n")?;
    let (moved, _) = verb(&w, Verb::Policy(writfold_kb::PolicyVerb::Show))?;
    assert_ne!(policy_identity(&declared), policy_identity(&moved));
    Ok(())
}

fn policy_identity(text: &str) -> &str {
    let at = text.find("identity=").map_or(0, |i| i + 9);
    text[at..].split(' ').next().unwrap_or_default()
}

#[test]
fn check_has_a_vocabulary_row_only_where_one_is_declared() -> TestResult {
    let w = world(&[])?;
    let (plain, _) = verb(&w, Verb::Check { scope: None })?;
    assert!(!plain.contains("check vocabulary"), "{plain}");
    declare_all(&w)?;
    let (text, _) = verb(&w, Verb::Check { scope: None })?;
    assert!(text.contains("check vocabulary [clean]"), "{text}");
    put_asset(&w, "gadget-1", "gadget", "active")?;
    let (text, _) = verb(&w, Verb::Check { scope: None })?;
    assert!(text.contains("check vocabulary [attention]"), "{text}");
    assert!(text.contains("next: writfold kb vocab check"), "{text}");
    Ok(())
}

#[test]
fn json_rows_carry_the_vocab_key() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    let mut request = w.request(Verb::Context {
        target: "quay-worker".into(),
        depth: 1,
    });
    request.json = true;
    let (text, _) = w.run(&request)?;
    let body: serde_json::Value = serde_json::from_str(&text)?;
    let row = body["rows"].get(0).ok_or("no row")?;
    let key = &row["vocab"][0];
    assert_eq!(key["fit"], "misfit");
    assert_eq!(key["place"], "kind");
    assert_eq!(key["word"], "deployment");
    assert_eq!(key["path"], ".writfold/vocabulary/kinds");
    // A record that fits has no key.
    let mut fits = w.request(Verb::Context {
        target: "harbor-api".into(),
        depth: 1,
    });
    fits.json = true;
    let (text, _) = w.run(&fits)?;
    let body: serde_json::Value = serde_json::from_str(&text)?;
    assert!(body["rows"][0].get("vocab").is_none());
    Ok(())
}

/// The verbs the issue names, over a KB.
fn reads(w: &World) -> TestResult<Vec<(String, u8)>> {
    let find = Verb::Find {
        text: "harbor".into(),
        filter: Filter::default(),
        signatures: false,
    };
    let impact = Verb::Impact {
        target: "harbor-api".into(),
        depth: 2,
        direction: writfold_kb::verbs::impact::Direction::Both,
        inferred: false,
        manifest: None,
    };
    let verbs = vec![
        find,
        Verb::Context {
            target: "harbor-api".into(),
            depth: 2,
        },
        Verb::Context {
            target: "quay-worker".into(),
            depth: 2,
        },
        Verb::Brief {
            project: None,
            all: true,
        },
        impact,
        Verb::Uses {
            target: "harbor-api".into(),
        },
        Verb::Status {
            target: "harbor-api".into(),
        },
        Verb::Check { scope: None },
        Verb::Policy(writfold_kb::PolicyVerb::Show),
    ];
    verbs.into_iter().map(|v| verb(w, v)).collect()
}

#[test]
fn without_a_vocabulary_every_read_is_byte_identical() -> TestResult {
    let (a, b) = (world(&[])?, world(&[])?);
    // `b` has the directories and no file in them: nothing is declared.
    for dir in ["kinds", "relations", "lifecycles"] {
        std::fs::create_dir_all(b.kb.join(".writfold/vocabulary").join(dir))?;
    }
    let (first, second) = (reads(&a)?, reads(&b)?);
    assert_eq!(first.len(), second.len());
    for (x, y) in first.iter().zip(&second) {
        assert_eq!(x, y);
        assert!(
            !x.0.contains("vocab=misfit")
                && !x.0.contains("vocab=untyped")
                && !x.0.contains("vocab:"),
            "{}",
            x.0
        );
    }
    Ok(())
}

#[test]
fn a_declared_vocabulary_adds_flags_and_no_row() -> TestResult {
    let (plain, declared) = (world(&[])?, world(&[])?);
    put_kind(&declared, "service", "")?;
    let rows = |w: &World| -> TestResult<Vec<String>> {
        let (text, _) = verb(
            w,
            Verb::Context {
                target: "harbor-api".into(),
                depth: 2,
            },
        )?;
        Ok(text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("  vocab:"))
            .map(|l| l.split(" !vocab=").next().unwrap_or(l).to_owned())
            .collect())
    };
    assert_eq!(rows(&plain)?, rows(&declared)?);
    Ok(())
}
