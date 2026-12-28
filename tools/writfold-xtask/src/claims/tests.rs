use super::*;

const CALCULUS: &str = "CORE_MUTANTS = (\n    CoreMutant(\"core\", \"a.lean\"),\n)\n\
     fixture = \"    CoreMutant('a-fixture', 'w')\"\n\
     # CoreMutant(\"in-a-comment\")\n\
     SPARE = (CoreMutant(\"outside\", \"a.lean\"),)\n";

#[test]
fn a_core_mutant_outside_the_list_is_named() {
    let core = entries(CALCULUS, "CoreMutant", "CORE_MUTANTS = (");
    let found = findings(&core);
    let messages: Vec<&str> = found
        .iter()
        .filter_map(|one| one["message"].as_str())
        .collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("outside"), "{messages:?}");
}

/// The repository itself has no unlisted core mutant.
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
