//! A catalog row under a vocabulary (#277, law V at the catalog site): a
//! wanted row whose kind, required keys or state word the vocabulary does
//! not admit is a fault of the input. The plan is invalid, `catalog diff`
//! prints no patch at all (not even for the rows that fit) and exits 3;
//! with no vocabulary nothing is judged.
mod own_home;
#[path = "catalog/support.rs"]
mod support;

use support::*;

const KIND_OK: &str =
    "schema = \"writfold-asset-kind/1\"\nkind = \"fermenter\"\ndescription = \"A fermenter\"\n";
const KIND_COOLER: &str =
    "schema = \"writfold-asset-kind/1\"\nkind = \"cooler\"\ndescription = \"A cooler\"\n";
const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"gear\"\nstates = [\"planned\", \"active\"]\nedges = [\"planned -> active\"]\n";

fn with(files: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    let mut all: Vec<(&'static str, String)> =
        base().iter().map(|(p, t)| (*p, (*t).to_owned())).collect();
    all.extend(files.iter().map(|(p, t)| (*p, (*t).to_owned())));
    all
}

fn make(name: &str, files: &[(&'static str, &str)]) -> Result<Kb> {
    let owned = with(files);
    let refs: Vec<(&str, &str)> = owned.iter().map(|(p, t)| (*p, t.as_str())).collect();
    kb(name, &refs)
}

#[test]
fn rows_that_fit_the_vocabulary_make_a_patch() -> Result {
    let k = make(
        "vocab-fits",
        &[
            (".writfold/vocabulary/kinds/fermenter.toml", KIND_OK),
            (".writfold/vocabulary/kinds/cooler.toml", KIND_COOLER),
            (
                ".writfold/vocabulary/kinds/service.toml",
                &KIND_OK.replace("fermenter", "service"),
            ),
        ],
    )?;
    let (shown, err, exit) = kb_run(&k.0, &["catalog", "diff", "brewery"])?;
    assert_eq!(exit, 0, "{err}");
    assert!(
        shown.contains("+++ b/inventory/assets/mix-station.json"),
        "{shown}"
    );
    assert!(
        shown.contains("+++ b/inventory/assets/chiller.json"),
        "{shown}"
    );
    Ok(())
}

#[test]
fn an_undeclared_kind_prints_no_patch_at_all() -> Result {
    let k = make(
        "vocab-kind",
        &[(".writfold/vocabulary/kinds/fermenter.toml", KIND_OK)],
    )?;
    let (shown, err, exit) = kb_run(&k.0, &["catalog", "diff", "brewery"])?;
    assert_eq!(exit, 3, "{shown}{err}");
    assert!(
        shown.is_empty(),
        "no patch, not even for the row that fits: {shown}"
    );
    assert!(
        err.contains(
            "chiller does not fit the vocabulary: kind \"cooler\" is not declared (fermenter)"
        ),
        "{err}"
    );
    let (shown, err, exit) = kb_run(&k.0, &["catalog", "check"])?;
    assert_eq!(exit, 3, "{shown}{err}");
    assert!(
        shown.contains("invalid") && shown.contains("chiller does not fit the vocabulary"),
        "{shown}{err}"
    );
    // With no vocabulary the same catalog is as it was.
    let plain = make("vocab-none", &[])?;
    assert_eq!(kb_run(&plain.0, &["catalog", "diff", "brewery"])?.2, 0);
    Ok(())
}

#[test]
fn a_missing_required_key_and_a_state_outside_the_list_do_the_same() -> Result {
    let kinds = [
        (".writfold/vocabulary/kinds/fermenter.toml", KIND_OK),
        (".writfold/vocabulary/kinds/cooler.toml", KIND_COOLER),
    ];
    let required = KIND_OK.to_owned() + "required = [\"owner\"]\n";
    let k = make(
        "vocab-required",
        &[
            (".writfold/vocabulary/kinds/fermenter.toml", &required),
            kinds[1],
        ],
    )?;
    let (shown, err, exit) = kb_run(&k.0, &["catalog", "diff", "brewery"])?;
    assert_eq!(exit, 3, "{shown}{err}");
    assert!(
        shown.is_empty() && err.contains("kind fermenter requires owner"),
        "{err}"
    );

    // A state word the row carries, outside the lifecycle the kind names.
    let named = KIND_OK.to_owned() + "lifecycle = \"gear\"\n";
    let decl = DECL.to_owned() + "lifecycle = \"/state\"\n";
    let input = INPUT.replace("\"label\"", "\"state\":\"dormant\",\"label\"");
    let k = kb(
        "vocab-state",
        &[
            (".writfold/catalogs/brewery.toml", decl.as_str()),
            (".writfold/catalog-inputs/equipment.json", input.as_str()),
            (".writfold/vocabulary/kinds/fermenter.toml", named.as_str()),
            (".writfold/vocabulary/kinds/cooler.toml", KIND_COOLER),
            (".writfold/vocabulary/lifecycles/gear.toml", LIFE),
        ],
    )?;
    let (shown, err, exit) = kb_run(&k.0, &["catalog", "diff", "brewery"])?;
    assert_eq!(exit, 3, "{shown}{err}");
    assert!(
        shown.is_empty() && err.contains("state \"dormant\" is not a state of lifecycle gear"),
        "{err}"
    );
    Ok(())
}
