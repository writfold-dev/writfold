//! `kb lint` over the vocabulary files (#276): the references between
//! them, a name that is not the file's, an edge out of a final state, and
//! a directory that cannot be listed.
mod support;

use support::vocab::{LIFE, kind, put, put_kind, put_relation};
use support::{TestResult, World, world};
use writfold_kb::Verb;

fn lint(w: &World) -> TestResult<(Vec<(String, String)>, u8)> {
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    };
    let output = writfold_kb::run(&w.request(verb))?;
    let report = output.shown.unwrap_or_default();
    let found = report
        .diagnostics
        .iter()
        .map(|d| (d.code.to_owned(), d.message.clone()))
        .collect();
    Ok((found, output.exit))
}

#[test]
fn the_references_between_vocabulary_files_are_checked() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "lifecycle = \"svc\"\n")?;
    put_relation(
        &w,
        "hosts",
        "from = [\"cluster\"]\nto = [\"service\"]\nlifecycle = \"nope\"\n",
    )?;
    let (found, exit) = lint(&w)?;
    assert_eq!(exit, 2, "{found:?}");
    let said: Vec<&str> = found
        .iter()
        .filter(|(c, _)| c == "ref.undefined")
        .map(|(_, m)| m.as_str())
        .collect();
    for want in [
        "lifecycle \"svc\" is not defined",
        "lifecycle \"nope\" is not defined",
        "kind \"cluster\" is not defined",
    ] {
        assert!(said.contains(&want), "{want}: {said:?}");
    }
    // Define them, and the files are clean.
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    put(
        &w,
        ".writfold/vocabulary/lifecycles/nope.toml",
        &LIFE.replace("svc", "nope"),
    )?;
    put_kind(&w, "cluster", "")?;
    let (found, exit) = lint(&w)?;
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(exit, 0);
    Ok(())
}

#[test]
fn an_edge_out_of_a_final_state_and_a_misnamed_file_are_refused() -> TestResult {
    let w = world(&[])?;
    support::vocab::put_raw(
        &w,
        ".writfold/vocabulary/svc.vocab",
        "lifecycle svc {\n  starts planned\n  planned -> active\n  retired -> active\n  final retired\n}\n",
    )?;
    let (found, exit) = lint(&w)?;
    assert_eq!(exit, 2, "{found:?}");
    let codes: Vec<&str> = found.iter().map(|(c, _)| c.as_str()).collect();
    assert!(codes.contains(&"value.conflict"), "{found:?}");
    // Legacy TOML file.name check still holds on the TOML kind reader directly.
    let err = writfold_kb::vocab::decl::kind(
        &kind("other", ""),
        "service",
        ".writfold/vocabulary/kinds/service.toml",
    )
    .err()
    .ok_or("expected file.name")?;
    assert!(err.diagnostics.iter().any(|d| d.code == "file.name"));
    Ok(())
}

#[test]
fn a_directory_that_cannot_be_listed_is_not_read_whole() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    fn fails(_: &std::path::Path) -> std::io::Result<Vec<std::io::Result<String>>> {
        Err(std::io::Error::other("injected"))
    }
    let found = writfold_kb::vocab::load::load_with(&w.kb, fails).ok_or("nothing declared")?;
    // Nothing was read, so nothing can be said to be absent: the place is
    // not whole, and a word in it is untyped, never free.
    assert!(!found.kinds.whole());
    assert!(!found.kinds.found());
    assert!(found.kinds.unlisted.is_some());
    assert_eq!(found.problems().len(), 1);
    Ok(())
}
