//! The sema agrees with the Lean checker on shared cases (#302): each
//! directory of `fixtures/vocabulary-wf/` is a small vocabulary, read
//! whole and judged by the readers and the sema passes; the error codes
//! it earns equal the case's `expected.codes`. `proofs/wf_cases.py` holds
//! the same cases to `Calculus.Ontology.check` (`OntologyCases.lean`) and
//! runs this test, so a sema pass that is removed fails the quality gate.
//! A case marked `lean-only` is one the files cannot say (a name is one
//! file). Tested parity, not a proof about the Rust.
use std::path::{Path, PathBuf};
use writfold_kb::vocab::{load, sema};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn cases() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vocabulary-wf")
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

/// The distinct error codes of one case, sorted: the readers' faults
/// first, then the sema's.
fn codes(case: &Path, scratch: &Path) -> TestResult<Vec<String>> {
    let root = scratch.join(case.file_name().unwrap_or_default());
    let _ = std::fs::remove_dir_all(&root);
    let vocabulary = root.join(".writfold/vocabulary");
    for dir in ["kinds", "relations", "lifecycles"] {
        if case.join(dir).is_dir() {
            copy(&case.join(dir), &vocabulary.join(dir))?;
        }
    }
    std::fs::create_dir_all(&vocabulary)?;
    let Some(v) = load(&root) else {
        return Ok(Vec::new());
    };
    let mut report = v.report();
    report.extend(sema::of_vocabulary(&v));
    let mut out: Vec<String> = (report.diagnostics.iter())
        .filter(|d| d.is_error())
        .map(|d| d.code.to_owned())
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

#[test]
fn each_case_earns_the_codes_it_expects() -> TestResult {
    let scratch = std::env::temp_dir().join(format!("writfold-wf-cases-{}", std::process::id()));
    let mut names: Vec<PathBuf> = std::fs::read_dir(cases())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    names.sort();
    assert!(names.len() >= 25, "only {} cases", names.len());
    let mut wrong = Vec::new();
    for case in &names {
        let expected = std::fs::read_to_string(case.join("expected.codes"))?;
        if expected.starts_with("lean-only:") {
            continue;
        }
        let want: Vec<String> = expected.lines().map(str::to_owned).collect();
        let got = codes(case, &scratch)?;
        if got != want {
            wrong.push(format!(
                "{}: expected {want:?}, got {got:?}",
                case.display()
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}
