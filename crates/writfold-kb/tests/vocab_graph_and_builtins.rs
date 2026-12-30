//! Multi-parent `is_a` graph calculus (#1814) and built-in kinds with
//! narrowing-only extensions (#1763): diamond inheritance, parent-order
//! independence, `field_meet`, `one_lifecycle`, `kinds_acyclic`, `is_is_reach`,
//! `[built-in]` listing, and `extension_valid`.
mod support;

use serde_json::Value;
use support::vocab::{LIFE, context, put, put_kind, verb};
use support::{TestResult, World, world};
use writfold_core::guard::Fact;
use writfold_kb::Verb;
use writfold_kb::vocab::{load, normal, print, sema};

fn asset(w: &World, id: &str, kind: &str, more: &str) -> TestResult {
    let text = format!(
        "{{\"id\": \"{id}\", \"kind\": \"{kind}\", \"name\": \"{id}\", \"owner\": \"team-quay\"{more}}}\n"
    );
    put(w, &format!("inventory/assets/{id}.json"), &text)
}

fn lint(w: &World) -> TestResult<(writfold_sources::diag::Report, u8)> {
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    };
    let out = writfold_kb::run(&w.request(verb))?;
    Ok((out.shown.unwrap_or_default(), out.exit))
}

fn find_where(w: &World, expr: &str) -> TestResult<(Value, u8)> {
    let mut req = w.request(Verb::FindWhere {
        expr: expr.into(),
        want: None,
    });
    req.json = true;
    req.budget = writfold_kb::MAX_BUDGET;
    let (text, exit) = w.run(&req)?;
    Ok((serde_json::from_str(&text)?, exit))
}

#[test]
fn diamond_inheritance_is_order_independent_and_uses_narrower_field() -> TestResult {
    let setup = |parents: &str| -> TestResult<(World, Value, String)> {
        let w = world(&[])?;
        put_kind(
            &w,
            "base",
            "required = [\"owner\"]\n\n[field.retries]\ntype = \"integer\"\nminimum = 0\nmaximum = 20\n",
        )?;
        put_kind(
            &w,
            "workload",
            "is_a = \"base\"\n\n[field.retries]\ntype = \"integer\"\nminimum = 0\nmaximum = 10\n",
        )?;
        put_kind(&w, "audited", "is_a = \"base\"\n")?;
        put_kind(&w, "service", &format!("is_a = {parents}\n"))?;
        let v = load(&w.kb).ok_or("no vocab")?;
        assert_eq!(sema::well_formed(&v), Fact::Met);
        let doc = normal::document(&v);
        let page = print::page(&v);
        Ok((w, doc, page))
    };

    let (w1, doc1, page1) = setup("[\"workload\", \"audited\"]")?;
    let (_w2, doc2, page2) = setup("[\"audited\", \"workload\"]")?;

    let svc1 = doc1["kinds"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|k| k["name"] == "service")
        .ok_or("no service")?;
    let svc2 = doc2["kinds"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|k| k["name"] == "service")
        .ok_or("no service")?;

    // Order-independent digest, ancestors, and formatted page (`parents_any_order`).
    assert_eq!(svc1["def"], svc2["def"]);
    assert_eq!(svc1["is_a"], serde_json::json!(["audited", "workload"]));
    assert_eq!(
        svc1["ancestors"],
        serde_json::json!(["audited", "workload", "base"])
    );
    assert_eq!(svc1["ancestors"], svc2["ancestors"]);
    assert_eq!(page1, page2);

    // Ancestor `base`'s required field is listed once in normal form (diamond deduplicated).
    let owner_reqs: Vec<_> = svc1["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["key"] == "owner")
        .collect();
    assert_eq!(owner_reqs.len(), 1, "{owner_reqs:?}");

    // Narrower field (0..10) governs; `is:` reaches every ancestor.
    asset(&w1, "svc-ok", "service", ", \"retries\": 5")?;
    asset(&w1, "svc-hi", "service", ", \"retries\": 12")?;
    let (ok_ctx, _) = context(&w1, "svc-ok")?;
    assert!(!ok_ctx.contains("!vocab=misfit"), "{ok_ctx}");
    let (hi_ctx, _) = context(&w1, "svc-hi")?;
    assert!(hi_ctx.contains("!vocab=misfit"), "{hi_ctx}");

    for ancestor in ["base", "workload", "audited"] {
        let (body, exit) = find_where(&w1, &format!("is:{ancestor}"))?;
        assert_eq!(exit, 0, "{ancestor}: {body}");
        let ids: Vec<&str> = body["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["id"].as_str())
            .collect();
        assert!(ids.contains(&"svc-ok"), "{ancestor}: {ids:?}");
    }
    Ok(())
}

#[test]
fn conflicting_parent_ranges_refused_until_kind_states_meet() -> TestResult {
    let w = world(&[])?;
    put_kind(
        &w,
        "left",
        "[field.retries]\ntype = \"integer\"\nminimum = 0\nmaximum = 10\n",
    )?;
    put_kind(
        &w,
        "right",
        "[field.retries]\ntype = \"integer\"\nminimum = 5\nmaximum = 20\n",
    )?;
    put_kind(&w, "service", "is_a = [\"left\", \"right\"]\n")?;

    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Unmet);
    let (report, exit) = lint(&w)?;
    assert_eq!(exit, 2);
    let d = report
        .diagnostics
        .iter()
        .find(|d| d.code == "value.conflict" && d.message.contains("retries"))
        .ok_or("expected field_meet conflict")?;
    let notes = d.notes.join("\n");
    assert!(notes.contains("kind-left.vocab line"), "{notes}");
    assert!(notes.contains("kind-right.vocab line"), "{notes}");

    // Stating the meet 5..10 on `service` resolves the conflict.
    put_kind(
        &w,
        "service",
        "is_a = [\"left\", \"right\"]\n\n[field.retries]\ntype = \"integer\"\nminimum = 5\nmaximum = 10\n",
    )?;
    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Met);
    let (report, exit) = lint(&w)?;
    assert_eq!(exit, 0, "{report:?}");
    Ok(())
}

#[test]
fn one_lifecycle_allows_shared_and_refuses_distinct_in_either_order() -> TestResult {
    let w = world(&[])?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    let other = LIFE.replace("\"svc\"", "\"other\"");
    put(&w, ".writfold/vocabulary/lifecycles/other.toml", &other)?;

    // Two parents naming the SAME lifecycle -> valid, and normal form records both.
    put_kind(&w, "p1", "lifecycle = \"svc\"\n")?;
    put_kind(&w, "p2", "lifecycle = \"svc\"\n")?;
    put_kind(&w, "joined", "is_a = [\"p1\", \"p2\"]\n")?;
    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Met);
    let doc = normal::document(&v);
    let joined = doc["kinds"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|k| k["name"] == "joined")
        .ok_or("no joined")?;
    assert_eq!(joined["lifecycle"]["name"], "svc");
    assert_eq!(
        joined["lifecycle"]["stated_by"],
        serde_json::json!(["p1", "p2"])
    );

    // Two parents naming DIFFERENT lifecycles -> refused in either order.
    put_kind(&w, "p2", "lifecycle = \"other\"\n")?;
    for order in ["[\"p2\", \"p1\"]", "[\"p1\", \"p2\"]"] {
        put_kind(&w, "joined", &format!("is_a = {order}\n"))?;
        let v = load(&w.kb).ok_or("no vocab")?;
        assert_eq!(sema::well_formed(&v), Fact::Unmet, "{order}");
        let (report, exit) = lint(&w)?;
        assert_eq!(exit, 2, "{order}");
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == "value.conflict" && d.message.contains("conflicting lifecycles")),
            "{order}: {:?}",
            report.diagnostics
        );
    }
    Ok(())
}

#[test]
fn multi_parent_cycle_and_unread_kind_file() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "base", "")?;
    put_kind(&w, "a", "is_a = [\"base\", \"b\"]\n")?;
    put_kind(&w, "b", "is_a = \"a\"\n")?;
    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Unmet);
    let (report, exit) = lint(&w)?;
    assert_eq!(exit, 2);
    assert!(
        report.diagnostics.iter().any(|d| d.code == "ref.cycle"),
        "{:?}",
        report.diagnostics
    );

    // Break the cycle, add an unread kind file -> `!is:base` is unknown naming the file.
    put_kind(&w, "b", "")?;
    put_kind(&w, "a", "is_a = \"base\"\n")?;
    put(&w, ".writfold/vocabulary/kinds/broken.toml", "kind = \n")?;
    asset(&w, "asset-b", "b", "")?;
    asset(&w, "asset-a", "a", "")?;

    let (neg, exit) = find_where(&w, "!is:base")?;
    assert_eq!(exit, 2);
    assert!(
        neg["trailer"]["counts"]["undecided"].as_u64().unwrap_or(0) >= 1,
        "{neg}"
    );
    assert!(
        neg["notes"].to_string().contains("kind-broken.vocab"),
        "{neg}"
    );

    // Positive match via a read path still succeeds (`is_is_reach`).
    let (pos, _) = find_where(&w, "is:base")?;
    let ids: Vec<&str> = pos["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["id"].as_str())
        .collect();
    assert!(ids.contains(&"asset-a"), "{ids:?}");
    Ok(())
}

#[test]
fn builtin_kinds_listed_and_valid_extension_keeps_answers() -> TestResult {
    let w = world(&[])?;
    for kind in ["service", "store", "deployment", "dashboard"] {
        put_kind(&w, kind, "")?;
    }
    let (why_before, _) = verb(
        &w,
        Verb::Why {
            text: "harbor-api".into(),
            sections: Vec::new(),
        },
    )?;
    let (status_before, _) = verb(
        &w,
        Verb::Status {
            target: "harbor-api".into(),
        },
    )?;
    let (text, exit) = verb(
        &w,
        Verb::Vocab {
            check: false,
            rule: None,
        },
    )?;
    assert_eq!(exit, 0, "{text}");
    for kind in [
        "correction",
        "decision",
        "investigation",
        "runbook",
        "signature",
        "ticket",
    ] {
        assert!(text.contains(&format!("kind {kind} [built-in]")), "{text}");
    }
    assert!(
        text.contains("kind decision [built-in]")
            && text.contains("states=draft,proposed,accepted"),
        "{text}"
    );
    put_kind(
        &w,
        "decision",
        "[field.review_tier]\ntype = \"string\"\n\n[field.status]\ntype = \"string\"\nenum = [\"draft\", \"proposed\", \"accepted\"]\n",
    )?;
    let (report, exit) = lint(&w)?;
    assert_eq!(exit, 0, "{report:?}");
    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Met);
    let body_of = |text: &str| -> String {
        text.lines()
            .filter(|l| !l.starts_with("# "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (why_after, _) = verb(
        &w,
        Verb::Why {
            text: "harbor-api".into(),
            sections: Vec::new(),
        },
    )?;
    let (status_after, _) = verb(
        &w,
        Verb::Status {
            target: "harbor-api".into(),
        },
    )?;
    assert_eq!(body_of(&why_before), body_of(&why_after));
    assert_eq!(body_of(&status_before), body_of(&status_after));
    Ok(())
}

#[test]
fn invalid_builtin_extensions_are_refused() -> TestResult {
    let w = world(&[])?;

    // Retyping `status` to integer is refused at its line.
    put_kind(&w, "decision", "[field.status]\ntype = \"integer\"\n")?;
    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Unmet);
    let (report, exit) = lint(&w)?;
    assert_eq!(exit, 2);
    assert!(
        report.diagnostics.iter().any(|d| {
            d.code == "value.conflict"
                && d.message.contains("status")
                && d.message.contains("built-in kind \"decision\"")
        }),
        "{:?}",
        report.diagnostics
    );

    // Widening `status` enum with a bogus word is refused.
    put_kind(
        &w,
        "decision",
        "[field.status]\ntype = \"string\"\nenum = [\"draft\", \"bogus\"]\n",
    )?;
    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Unmet);
    let (report, exit) = lint(&w)?;
    assert_eq!(exit, 2);
    assert!(
        report.diagnostics.iter().any(|d| {
            d.code == "value.conflict" && d.message.contains("widens the built-in `enum`")
        }),
        "{:?}",
        report.diagnostics
    );

    // Replacing built-in lifecycle is refused.
    put(
        &w,
        ".writfold/vocabulary/lifecycles/custom.toml",
        &LIFE.replace("\"svc\"", "\"custom\""),
    )?;
    put_kind(&w, "decision", "lifecycle = \"custom\"\n")?;
    let v = load(&w.kb).ok_or("no vocab")?;
    assert_eq!(sema::well_formed(&v), Fact::Unmet);
    let (report, exit) = lint(&w)?;
    assert_eq!(exit, 2);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| { d.code == "value.conflict" && d.message.contains("built-in lifecycle") }),
        "{:?}",
        report.diagnostics
    );
    Ok(())
}
