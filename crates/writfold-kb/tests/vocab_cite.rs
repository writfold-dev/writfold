//! `kind=vocab` citations (#306, #307): `cite make --kind vocab`, the
//! graph target, the five verdicts of `kb stale`, the diagnostics of
//! `kb lint --records`, and `uses` and `context` of a reference.
mod support;

use support::vocab::{kind, put, relation, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::stale::checker::verb::CheckerVerb;

const SVC: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"deprecated\", \"retired\"]\nedges = [\"planned -> active\", \"active -> deprecated\", \"deprecated -> retired\"]\nfinal = [\"retired\"]\n\n[needs]\n\"deprecated -> retired\" = [\"gate:decommission\"]\n";
const DOC: &str = "ktlo/2026/hbr-20-vocab.md";

fn declare(w: &World) -> TestResult {
    put(w, ".writfold/vocabulary/lifecycles/svc.toml", SVC)?;
    let fields = "lifecycle = \"svc\"\n\n[field.latency_budget_ms]\ntype = \"integer\"\n";
    put(
        w,
        ".writfold/vocabulary/kinds/service.toml",
        &kind("service", fields),
    )?;
    put(
        w,
        ".writfold/vocabulary/kinds/infra/queue.toml",
        &kind("queue", ""),
    )?;
    put(
        w,
        ".writfold/vocabulary/relations/guards.toml",
        &relation("guards", ""),
    )
}

fn make(w: &World, id: &str) -> TestResult<String> {
    let (text, ok) = made(w, id)?;
    assert!(ok, "{text}");
    let start = text.find('\u{27e6}').ok_or("no token")?;
    let end = text.find('\u{27e7}').ok_or("no token end")? + '\u{27e7}'.len_utf8();
    Ok(text[start..end].to_owned())
}

/// The answer's text (or the refusal's), and whether it was an answer.
fn made(w: &World, id: &str) -> TestResult<(String, bool)> {
    let verb_ = Verb::Checker(CheckerVerb::Make {
        kind: "vocab".into(),
        fields: vec![("id".into(), id.into())],
    });
    match w.run(&w.request(verb_)) {
        Ok((text, _)) => Ok((text, true)),
        Err(e) => Ok((e.to_string(), false)),
    }
}

fn note(w: &World, tokens: &[String]) -> TestResult {
    let body = tokens.join("\nand ");
    put(
        w,
        DOC,
        &format!("---\nticket: HBR-20\n---\nWe rely on {body}.\n"),
    )
}

fn stale(w: &World) -> TestResult<(String, u8)> {
    let verb_ = Verb::Stale {
        scope: Some(DOC.into()),
        offline: false,
        cached: false,
    };
    verb(w, verb_)
}

fn rows(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("cite ")).collect()
}

#[test]
fn a_citation_reads_each_verdict_as_the_vocabulary_moves() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    let edge = make(&w, "lifecycle:svc#edge:deprecated->retired")?;
    assert!(edge.contains("def=") && edge.contains("seen="), "{edge}");
    note(
        &w,
        &[
            edge,
            make(&w, "kind:service")?,
            make(&w, "relation:guards")?,
        ],
    )?;
    let (text, _) = stale(&w)?;
    assert_eq!(rows(&text).len(), 0, "{text}");
    // The edge loses its [needs] line: its whole entry is unchanged, the
    // part moved.
    let lighter = SVC.replace("\"deprecated -> retired\" = [\"gate:decommission\"]\n", "");
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", &lighter)?;
    let (text, _) = stale(&w)?;
    let found = rows(&text);
    assert_eq!(found.len(), 1, "{text}");
    assert!(
        found[0].contains("lifecycle:svc#edge:deprecated->retired"),
        "{text}"
    );
    assert!(
        found[0].contains("[changed]") || found[0].contains("!changed"),
        "{text}"
    );
    // The relation is renamed with the same body: renamed, naming where.
    std::fs::rename(
        w.kb.join(".writfold/vocabulary/rel-guards.vocab"),
        w.kb.join(".writfold/vocabulary/rel-kept-by.vocab"),
    )?;
    let held = relation("kept-by", "");
    put(&w, ".writfold/vocabulary/relations/kept-by.toml", &held)?;
    let (text, _) = stale(&w)?;
    assert!(text.contains("renamed→kept-by"), "{text}");
    // The edge is deleted: gone.
    let none = lighter.replace("\"deprecated -> retired\"", "\"deprecated -> planned\"");
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", &none)?;
    let (text, _) = stale(&w)?;
    assert!(text.contains("!gone"), "{text}");
    assert!(text.contains("has no edge"), "{text}");
    Ok(())
}

#[test]
fn a_file_that_does_not_read_is_never_gone() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    note(
        &w,
        &[make(&w, "kind:service")?, make(&w, "kind:infra/queue")?],
    )?;
    std::fs::remove_file(w.kb.join(".writfold/vocabulary/kind-service.vocab"))?;
    put(
        &w,
        ".writfold/vocabulary/kinds/broken.toml",
        "schema = \"nope\"\n",
    )?;
    let (text, _) = stale(&w)?;
    assert!(!text.contains("!gone"), "{text}");
    assert!(text.contains("!unverifiable"), "{text}");
    // Read whole again, the name is gone.
    std::fs::remove_file(w.kb.join(".writfold/vocabulary/kind-broken.vocab"))?;
    put(
        &w,
        ".writfold/vocabulary/kinds/other.toml",
        &kind("other", ""),
    )?;
    let (text, _) = stale(&w)?;
    assert!(text.contains("!gone"), "{text}");
    // The declaration itself unread: unverifiable, not changed.
    put(
        &w,
        ".writfold/vocabulary/kinds/service.toml",
        "schema = \"nope\"\n",
    )?;
    let (text, _) = stale(&w)?;
    assert!(text.contains("did not read"), "{text}");
    Ok(())
}

#[test]
fn a_namespaced_name_is_pinned_by_its_qualified_name() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    let token = make(&w, "kind:infra/queue")?;
    assert!(token.contains("id=kind:infra/queue"), "{token}");
    note(&w, &[token])?;
    let (text, _) = stale(&w)?;
    assert_eq!(rows(&text).len(), 0, "{text}");
    let moved = kind("queue", "").replace("A queue", "A work queue");
    put(&w, ".writfold/vocabulary/kinds/infra/queue.toml", &moved)?;
    let (text, _) = stale(&w)?;
    assert!(text.contains("!changed"), "{text}");
    Ok(())
}

#[test]
fn a_part_digest_ignores_the_rest_of_the_declaration() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    let field = make(&w, "kind:service#field:latency_budget_ms")?;
    note(&w, &[field])?;
    let words = "lifecycle = \"svc\"\n\n[field.latency_budget_ms]\ntype = \"integer\"\n";
    put(
        &w,
        ".writfold/vocabulary/kinds/service.toml",
        &kind("service", words).replace("A service", "The service"),
    )?;
    let (text, _) = stale(&w)?;
    assert_eq!(rows(&text).len(), 0, "{text}");
    Ok(())
}

#[test]
fn cite_make_refuses_what_it_cannot_pin() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    let (text, ok) = made(&w, "kind:servce")?;
    assert!(!ok, "{text}");
    assert!(
        text.contains("kind \"servce\" is not declared; did you mean `kind:service`?"),
        "{text}"
    );
    let (text, ok) = made(&w, "lifecycle:svc#state:gone")?;
    assert!(!ok, "{text}");
    assert!(
        text.contains("its states are: planned, active, deprecated, retired"),
        "{text}"
    );
    let (text, ok) = made(&w, "service")?;
    assert!(!ok && text.contains("not a vocabulary reference"), "{text}");
    Ok(())
}

fn lint(w: &World) -> TestResult<String> {
    let verb_ = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: true,
        rename: None,
    };
    let output = writfold_kb::run(&w.request(verb_))?;
    let report = output.shown.unwrap_or_default();
    Ok(writfold_sources::diag::render::render(
        &report,
        &writfold_sources::diag::render::Style::plain(),
    ))
}

#[test]
fn lint_reports_what_never_resolved_at_its_position() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    let body = "---\nticket: HBR-20\n---\nSee ⟦cite kind=vocab id=kind:sevice def=3f9c1a2b77e01c22⟧.\n\
                And ⟦cite kind=vocab id=lifecycle:svc#edge:active->retire def=3f9c1a2b77e01c22⟧.\n\
                And ⟦cite kind=vocab id=service def=3f9c1a2b77e01c22⟧.\n\
                And ⟦cite kind=vocab id=kind:service def=zz⟧ and ⟦cite kind=vocab id=kind:service⟧.\n";
    put(&w, DOC, body)?;
    let text = lint(&w)?;
    assert!(
        text.contains("error[ref.undefined]: kind \"sevice\" is not declared"),
        "{text}"
    );
    assert!(text.contains(&format!("{DOC}:4:25")), "{text}");
    assert!(
        text.contains("= help: did you mean `kind:service`?"),
        "{text}"
    );
    assert!(
        text.contains("lifecycle svc has no edge \"active -> retire\""),
        "{text}"
    );
    assert!(
        text.contains(
            "its edges are active -> deprecated, deprecated -> retired, planned -> active"
        ),
        "{text}"
    );
    assert!(
        text.contains("error[value.form]: `id` is not a vocabulary reference"),
        "{text}"
    );
    assert!(
        text.contains("id=<kind|relation|lifecycle>:<name>"),
        "{text}"
    );
    assert!(
        text.contains("`def` is not 16 hexadecimal digits"),
        "{text}"
    );
    assert_eq!(text.matches("error[").count(), 5, "{text}");
    Ok(())
}

#[test]
fn lint_does_not_call_a_name_undeclared_when_a_file_did_not_read() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    put(
        &w,
        ".writfold/vocabulary/kinds/broken.toml",
        "schema = \"nope\"\n",
    )?;
    let body =
        "---\nticket: HBR-20\n---\nSee ⟦cite kind=vocab id=kind:sevice def=3f9c1a2b77e01c22⟧.\n";
    put(&w, DOC, body)?;
    let text = lint(&w)?;
    assert!(!text.contains("ref.undefined"), "{text}");
    Ok(())
}

#[test]
fn uses_and_context_answer_over_a_reference() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    note(
        &w,
        &[
            make(&w, "kind:service")?,
            make(&w, "kind:service#field:latency_budget_ms")?,
        ],
    )?;
    let (text, exit) = verb(
        &w,
        Verb::Uses {
            target: "kind:service".into(),
        },
    )?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("HBR-20") && text.contains("cites: kind:service"),
        "{text}"
    );
    let (text, _) = verb(
        &w,
        Verb::Uses {
            target: "kind:service#field:latency_budget_ms".into(),
        },
    )?;
    assert_eq!(text.matches("cites: ").count(), 1, "{text}");
    put(
        &w,
        ".writfold/vocabulary/lifecycles/svc.toml",
        &SVC.replace("retired\"]\nedges", "retired\", \"x\"]\nedges"),
    )?;
    let (text, exit) = verb(
        &w,
        Verb::Uses {
            target: "kind:service".into(),
        },
    )?;
    assert_eq!(exit, 0, "{text}");
    let (text, exit) = verb(
        &w,
        Verb::Context {
            target: "kind:service".into(),
            depth: 1,
        },
    )?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("latency_budget_ms: integer (from service)"),
        "{text}"
    );
    assert!(text.contains("lifecycle: svc (from service)"), "{text}");
    assert!(text.contains("2 citation(s)"), "{text}");
    Ok(())
}

#[test]
fn uses_of_an_undeclared_reference_is_unknown_as_any_target_is() -> TestResult {
    let w = world(&[])?;
    let (text, exit) = verb(
        &w,
        Verb::Uses {
            target: "kind:nothing".into(),
        },
    )?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("answer=unknown reason=unresolved-id"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_declared_relation_named_like_a_link_type_is_never_the_built_in() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    let path = ".writfold/vocabulary/relations/owned-by.toml";
    let extra = "from = [\"service\"]\nto = [\"queue\"]\n";
    put(&w, path, &relation("owned-by", extra))?;
    let token = make(&w, "relation:owned-by")?;
    note(&w, &[token])?;
    let (text, _) = stale(&w)?;
    assert_eq!(rows(&text).len(), 0, "{text}");
    std::fs::remove_file(w.kb.join(".writfold/vocabulary/rel-owned-by.vocab"))?;
    let (text, _) = stale(&w)?;
    assert!(text.contains("!gone"), "{text}");
    assert!(!text.contains("!changed"), "{text}");
    Ok(())
}

#[test]
fn a_part_of_a_renamed_declaration_reads_renamed() -> TestResult {
    let w = world(&[])?;
    declare(&w)?;
    let state = make(&w, "lifecycle:svc#state:deprecated")?;
    let edge = make(&w, "lifecycle:svc#edge:deprecated->retired")?;
    note(&w, &[state, edge])?;
    std::fs::remove_file(w.kb.join(".writfold/vocabulary/life-svc.vocab"))?;
    let body = SVC.replace("lifecycle = \"svc\"", "lifecycle = \"svc2\"");
    put(&w, ".writfold/vocabulary/lifecycles/svc2.toml", &body)?;
    let (text, _) = stale(&w)?;
    assert_eq!(text.matches("renamed→svc2").count(), 2, "{text}");
    Ok(())
}
