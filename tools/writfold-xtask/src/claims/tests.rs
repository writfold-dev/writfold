use super::*;

const MUTANTS: &str = "MUTANTS = (\n    Mutant(\"named\", \"a.rs\", \"x\", \"y\"),\n    \
     Mutant('forgotten', \"a.rs\", \"Mutant(\\\"quoted\\\"\", \"y\"),\n)\n\
     # Mutant(\"in-a-comment\")\nSPARE = (Mutant(\"outside\", \"a.rs\"),)\n";
const CALCULUS: &str = "CORE_MUTANTS = (\n    CoreMutant(\"core\", \"a.lean\"),\n)\n\
     fixture = \"    CoreMutant('a-fixture', 'w')\"\nCoreMutant(\n\"split\")\n";
const TOML: &str = "[[mutant]]\nname = \"forgotten\"\n\n[[claim]]\nfunction = \"f\"\n\
     mutants = [\n  \"named\", # \"not-this\"\n]\n";

fn said(exempt: &[(&str, &str)]) -> Result<Vec<String>, String> {
    let kernel = entries(MUTANTS, "Mutant", "MUTANTS = (");
    let core = entries(CALCULUS, "CoreMutant", "CORE_MUTANTS = (");
    let found = findings(&kernel, &core, &claimed(TOML)?, exempt);
    Ok((found.iter())
        .filter_map(|one| one["message"].as_str().map(str::to_owned))
        .collect())
}

/// A declared mutant is not a claimed one, and an entry outside its list is
/// named whatever the claims say. Quoted and commented text is no entry.
#[test]
fn a_mutant_no_stage_runs_is_named() -> Result<(), String> {
    let found = said(&[])?;
    let names = |name: &str| found.iter().filter(|one| one.contains(name)).count();
    let counts = [names("forgotten"), names("outside"), found.len()];
    if counts != [1, 1, 2] {
        return Err(format!("{found:?}"));
    }
    Ok(())
}

#[test]
fn an_exception_is_listed_and_a_stale_one_is_refused() -> Result<(), String> {
    let excused = said(&[("forgotten", "a reason")])?;
    let stale = said(&[("named", "claimed by now"), ("gone", "no such mutant")])?;
    let refused = stale.iter().filter(|one| one.starts_with("EXEMPT")).count();
    if excused.iter().any(|one| one.contains("forgotten")) || refused != 2 {
        return Err(format!("{excused:?} {stale:?}"));
    }
    Ok(())
}

/// The repository itself has no such mutant.
#[test]
fn every_mutant_of_this_tree_is_run() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    check(&root, &mut found)?;
    if found.is_empty() {
        Ok(())
    } else {
        Err(format!("{found:?}"))
    }
}
