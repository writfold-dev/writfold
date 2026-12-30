//! Lifecycle invariants a team declares (#297, `Calculus.Invariant`): the
//! `[invariants]` table is read into forms, each fault of it is reported
//! where it is written, and `kb lint` and `kb vocab check` judge each
//! invariant over the written changes: each form holds and is broken (a
//! broken one prints its path), a state the lifecycle lacks is
//! `ref.undefined`, and a lifecycle that did not read gives no verdict
//! (`WRITFOLD_KB_BLESS=1` rewrites the goldens). The verdicts are
//! `writfold_core::invariant`'s; tested here is the reading and the
//! printing.
mod support;

use std::path::Path;
use support::vocab::put;
use support::{TestResult, World, world};
use writfold_core::diag::{Report, Style, render};
use writfold_kb::Verb;
use writfold_kb::vocab::decl_invariants::Form;
use writfold_kb::vocab::decl_life;

const HEAD: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"active\", \"deprecated\", \"retired\", \"archived\"]\nedges = [\"active -> deprecated\", \"deprecated -> retired\", \"retired -> archived\"]\nfinal = [\"archived\"]\n";

fn life(invariants: &str) -> String {
    format!("{HEAD}\n[invariants]\n{invariants}")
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

fn lint(w: &World) -> TestResult<Report> {
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    };
    let output = writfold_kb::run(&w.request(verb))?;
    Ok(output.shown.unwrap_or_default())
}

fn lines(report: &Report) -> Vec<String> {
    report
        .diagnostics
        .iter()
        .map(|d| {
            let at = d.at.map_or(0, |a| a.line);
            format!("{}:{at} {} {}", d.file, d.code, d.message)
        })
        .collect()
}

#[test]
fn the_table_is_read_into_forms() -> TestResult {
    let text = life(
        "never = [\"retired -> active\"]\nreaches_final = [\"*\", \"active\"]\nthrough = [\"active -> retired via deprecated\"]\n",
    );
    let l = decl_life::lifecycle(&text, "svc", "svc.toml").map_err(|r| format!("{r:?}"))?;
    let forms: Vec<&Form> = l.invariants.iter().map(|i| &i.form).collect();
    assert_eq!(
        forms,
        [
            &Form::Never("retired".into(), "active".into()),
            &Form::ReachesFinal(None),
            &Form::ReachesFinal(Some("active".into())),
            &Form::Through("active".into(), "retired".into(), "deprecated".into()),
        ]
    );
    assert_eq!(
        forms[3].shown(),
        "through \"active -> retired\" via \"deprecated\""
    );
    let spans: Vec<u32> = l.invariants.iter().map(|i| i.span.start).collect();
    assert!(spans.windows(2).all(|w| w[0] < w[1]), "file order");
    let none = decl_life::lifecycle(HEAD, "svc", "svc.toml").map_err(|r| format!("{r:?}"))?;
    assert!(none.invariants.is_empty());
    Ok(())
}

#[test]
fn each_fault_of_the_table_is_reported_where_it_is_written() -> TestResult {
    let faults: [(&str, String); 11] = [
        ("unknown form", life("sometimes = [\"a -> b\"]\n")),
        ("not an edge", life("never = [\"retired\"]\n")),
        ("not a state", life("never = [\"re tired -> active\"]\n")),
        ("same state", life("never = [\"active -> active\"]\n")),
        (
            "twice",
            life("never = [\"retired -> active\", \"retired->active\"]\n"),
        ),
        ("not an array", life("never = \"retired -> active\"\n")),
        (
            "through without via",
            life("through = [\"active -> retired\"]\n"),
        ),
        (
            "through with a word too many",
            life("through = [\"a -> b via c d\"]\n"),
        ),
        (
            "reaches_final not a state",
            life("reaches_final = [\"two words\"]\n"),
        ),
        (
            "table of the wrong shape",
            format!("{HEAD}\n[invariants.never]\n"),
        ),
        ("unknown table", format!("{HEAD}\n[invariant]\n")),
    ];
    let mut out = String::new();
    for (name, text) in &faults {
        let Err(report) = decl_life::lifecycle(text, "svc", "lifecycles/svc.toml") else {
            return Err(format!("{name}: the fault was not reported").into());
        };
        out.push_str(&format!(
            "== {name}\n{}\n",
            render(&report, &Style::plain())
        ));
    }
    golden("vocab-invariants-faults.txt", &out)
}

fn world_with(files: &[(&str, String)]) -> TestResult<World> {
    let w = world(&[])?;
    for (name, text) in files {
        put(
            &w,
            &format!(".writfold/vocabulary/lifecycles/{name}.toml"),
            text,
        )?;
    }
    Ok(w)
}

#[test]
fn an_invariant_that_holds_says_nothing() -> TestResult {
    let holds = life(
        "never = [\"retired -> active\", \"archived -> retired\"]\nreaches_final = [\"*\"]\nthrough = [\"active -> archived via retired\", \"active -> retired via deprecated\"]\n",
    );
    let w = world_with(&[("svc", holds)])?;
    let found = lines(&lint(&w)?);
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}

#[test]
fn each_form_that_is_broken_prints_its_witness() -> TestResult {
    let text = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"active\", \"deprecated\", \"retired\", \"archived\", \"stuck\"]\nedges = [\"active -> deprecated\", \"deprecated -> retired\", \"retired -> archived\", \"retired -> active\", \"active -> stuck\"]\nfinal = [\"archived\"]\n\n[invariants]\nnever = [\"retired -> active\", \"archived -> active\"]\nreaches_final = [\"*\"]\nthrough = [\"active -> archived via deprecated\", \"active -> archived via stuck\"]\n";
    let w = world_with(&[("svc", text.to_owned())])?;
    let report = lint(&w)?;
    let found = lines(&report);
    let at = ".writfold/vocabulary/lifecycles/svc.toml";
    for want in [
        format!("{at}:8 value.conflict retired -> active breaks never \"retired -> active\""),
        format!(
            "{at}:10 value.conflict active -> deprecated -> retired -> archived breaks through \"active -> archived\" via \"stuck\""
        ),
    ] {
        assert!(found.contains(&want), "{want}\n{}", found.join("\n"));
    }
    assert!(
        found.iter().any(|f| f.contains(
            "reaches_final \"*\" is broken: no final state can be reached from \"stuck\""
        )),
        "{found:?}"
    );
    assert_eq!(found.len(), 4, "the holding forms say nothing: {found:?}");
    golden(
        "vocab-invariants-broken.txt",
        &render(&report, &Style::plain()),
    )
}

#[test]
fn a_state_the_lifecycle_lacks_is_undefined_and_gets_no_verdict() -> TestResult {
    let text =
        life("never = [\"retired -> activ\"]\nthrough = [\"active -> retired via nowhere\"]\n");
    let w = world_with(&[("svc", text)])?;
    let report = lint(&w)?;
    let found = lines(&report);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().all(|f| f.contains("ref.undefined")),
        "{found:?}"
    );
    golden(
        "vocab-invariants-undefined.txt",
        &render(&report, &Style::plain()),
    )
}

#[test]
fn a_lifecycle_that_did_not_read_gives_no_verdict() -> TestResult {
    // The invariant would be broken, and the file has a fault of its own.
    let text = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"a\", \"b\"]\nedges = [\"a -> c\", \"a -> b\"]\n\n[invariants]\nnever = [\"a -> b\"]\n";
    let w = world_with(&[("svc", text.to_owned())])?;
    let found = lines(&lint(&w)?);
    assert!(
        found.iter().any(|f| f.contains("ref.undefined")),
        "{found:?}"
    );
    assert!(!found.iter().any(|f| f.contains("breaks")), "{found:?}");
    Ok(())
}

#[test]
fn kb_vocab_check_runs_the_invariants() -> TestResult {
    let text = life("never = [\"active -> retired\"]\n");
    let w = world_with(&[("svc", text)])?;
    let output = writfold_kb::run(&w.request(Verb::Vocab { check: true }))?;
    let report = output.report.ok_or("no report")?;
    let found = lines(&report);
    assert!(
        found
            .iter()
            .any(|f| f
                .contains("active -> deprecated -> retired breaks never \"active -> retired\"")),
        "{found:?}"
    );
    Ok(())
}
