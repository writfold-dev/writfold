//! The passes over a whole vocabulary (#291), run by `kb lint` and
//! `kb vocab check`: a fixture vocabulary with one mistake for each
//! pass and its golden rendering (`WRITFOLD_KB_BLESS=1` rewrites it);
//! warnings do not fail a lint unless `--deny-warnings`; and the
//! checks decide nothing about records.
mod support;

use std::path::Path;
use support::vocab::{LIFE, put};
use support::vocab_mistakes::{files, listed, write};
use support::{TestResult, World, world};
use writfold_core::diag::{Report, Style, render};
use writfold_kb::Verb;

fn lint(w: &World, deny: bool) -> TestResult<(Report, u8)> {
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: deny,
        records: false,
        rename: None,
    };
    let output = writfold_kb::run(&w.request(verb))?;
    Ok((output.shown.unwrap_or_default(), output.exit))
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
    if expected != actual {
        return Err(
            format!("golden {name} differs\n--- expected\n{expected}--- actual\n{actual}").into(),
        );
    }
    Ok(())
}

/// `file:line code` for each diagnostic, in report order.
fn places(report: &Report) -> Vec<String> {
    let at = |d: &writfold_core::diag::Diagnostic| {
        let line = d.at.map_or(0, |a| a.line);
        let sev = if d.is_error() { "error" } else { "warning" };
        format!("{}:{line} {sev} {}", d.file, d.code)
    };
    report.diagnostics.iter().map(at).collect()
}

#[test]
fn each_mistake_is_reported_where_it_was_made() -> TestResult {
    let w = world(&[])?;
    write(&w, &files())?;
    write(&w, &listed())?;
    let (report, exit) = lint(&w, false)?;
    assert_eq!(exit, 2);
    golden("vocab-mistakes.txt", &render(&report, &Style::plain()))?;
    let found = places(&report);
    let v = ".writfold/vocabulary";
    for want in [
        // names
        format!("{v}/kinds/batch.toml:4 error ref.undefined"),
        format!("{v}/kinds/batch.toml:5 error ref.undefined"),
        format!("{v}/relations/hosts.toml:4 error ref.undefined"),
        format!("{v}/kinds/named.toml:2 error file.name"),
        // lifecycles
        format!("{v}/lifecycles/svc.toml:3 warning value.unreachable"),
        format!("{v}/lifecycles/svc.toml:3 warning value.no-exit"),
        format!("{v}/lifecycles/svc.toml:5 warning value.twice"),
        format!("{v}/lifecycles/svc.toml:10 error ref.undefined"),
        format!("{v}/lifecycles/svc.toml:11 error ref.undefined"),
        // subkinds
        format!("{v}/kinds/ring-a.toml:4 error ref.cycle"),
        format!("{v}/kinds/service.toml:9 error value.conflict"),
        format!("{v}/kinds/service.toml:12 error value.conflict"),
        format!("{v}/kinds/bounds.toml:6 error value.conflict"),
        // fields
        format!("{v}/kinds/forms.toml:4 warning value.conflict"),
        format!("{v}/kinds/forms.toml:8 error value.conflict"),
        format!("{v}/kinds/forms.toml:14 error value.conflict"),
        format!("{v}/kinds/later.toml:8 error value.conflict"),
        format!("{v}/kinds/later.toml:9 error value.conflict"),
        format!("{v}/kinds/service.toml:5 warning ref.undefined"),
        format!("{v}/kinds/mismatch.toml:6 error value.conflict"),
        format!("{v}/kinds/mismatch.toml:10 error value.conflict"),
        format!("{v}/kinds/typo.toml:5 error value.unknown"),
        // relations
        format!("{v}/relations/owns.toml:6 error value.unknown"),
    ] {
        assert!(found.contains(&want), "{want}\n{}", found.join("\n"));
    }
    Ok(())
}

#[test]
fn a_loop_is_reported_once_and_names_the_whole_loop() -> TestResult {
    let w = world(&[])?;
    write(&w, &files())?;
    let (report, _) = lint(&w, false)?;
    let loops: Vec<&str> = report
        .diagnostics
        .iter()
        .filter(|d| d.code == "ref.cycle")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(loops, ["`is_a` makes a loop: ring-a -> ring-b -> ring-a"]);
    Ok(())
}

#[test]
fn warnings_fail_a_lint_only_under_deny_warnings() -> TestResult {
    let w = world(&[])?;
    let lonely = LIFE.replace(
        "states = [\"planned\", \"active\", \"retired\"]",
        "states = [\"planned\", \"active\", \"retired\", \"lonely\"]",
    );
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", &lonely)?;
    let (report, exit) = lint(&w, false)?;
    let found = places(&report);
    assert_eq!(report.errors(), 0, "{found:?}");
    assert!(report.warnings() >= 1, "{found:?}");
    assert_eq!(exit, 0, "{found:?}");
    let (_, strict) = lint(&w, true)?;
    assert_eq!(strict, 2);
    Ok(())
}

#[test]
fn vocab_check_shows_the_same_faults_and_decides_nothing_by_them() -> TestResult {
    let w = world(&[])?;
    // Everything that parses: the faults between files, none inside one.
    let parsed: Vec<_> = files()
        .into_iter()
        .filter(|(p, _)| {
            !matches!(
                *p,
                "kinds/named.toml" | "kinds/typo.toml" | "relations/owns.toml"
            )
        })
        .collect();
    write(&w, &parsed)?;
    let request = w.request(Verb::Vocab { check: true });
    let output = writfold_kb::run(&request)?;
    let report = output.report.ok_or("no report")?;
    let found = places(&report);
    assert!(found.iter().any(|f| f.ends_with("ref.cycle")), "{found:?}");
    assert!(
        found.iter().any(|f| f.ends_with("value.no-exit")),
        "{found:?}"
    );
    assert_ne!(output.exit, 3, "faults between files refuse nothing");
    // The same vocabulary with its own faults fixed judges the same records.
    Ok(())
}
