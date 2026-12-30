//! A catalog row under a vocabulary (#277, law V at the catalog site): a
//! wanted row whose kind, required keys or state word the vocabulary does
//! not admit is a fault of the input. The plan is invalid, `catalog diff`
//! prints no patch at all (not even for the rows that fit) and exits 3;
//! with no vocabulary nothing is judged.
mod own_home;
#[path = "catalog/support.rs"]
mod support;

use support::*;

const KIND_OK: &str = "kind fermenter \"A fermenter\" { }\n";
const KIND_COOLER: &str = "kind cooler \"A cooler\" { }\n";
const LIFE: &str = "lifecycle gear {\n  starts planned\n  planned -> active\n}\n";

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
            (".writfold/vocabulary/fermenter.vocab", KIND_OK),
            (".writfold/vocabulary/cooler.vocab", KIND_COOLER),
            (
                ".writfold/vocabulary/service.vocab",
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
        &[(".writfold/vocabulary/fermenter.vocab", KIND_OK)],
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
        (".writfold/vocabulary/fermenter.vocab", KIND_OK),
        (".writfold/vocabulary/cooler.vocab", KIND_COOLER),
    ];
    let required = "kind fermenter \"A fermenter\" {\n  owner: any\n}\n";
    let k = make(
        "vocab-required",
        &[(".writfold/vocabulary/fermenter.vocab", required), kinds[1]],
    )?;
    let (shown, err, exit) = kb_run(&k.0, &["catalog", "diff", "brewery"])?;
    assert_eq!(exit, 3, "{shown}{err}");
    assert!(
        shown.is_empty() && err.contains("kind fermenter requires owner"),
        "{err}"
    );

    // A state word the row carries, outside the lifecycle the kind names.
    let named = "kind fermenter \"A fermenter\" {\n  lifecycle gear\n}\n";
    let decl = DECL.to_owned() + "lifecycle = \"/state\"\n";
    let input = INPUT.replace("\"label\"", "\"state\":\"dormant\",\"label\"");
    let k = kb(
        "vocab-state",
        &[
            (".writfold/catalogs/brewery.toml", decl.as_str()),
            (".writfold/catalog-inputs/equipment.json", input.as_str()),
            (".writfold/vocabulary/fermenter.vocab", named),
            (".writfold/vocabulary/cooler.vocab", KIND_COOLER),
            (".writfold/vocabulary/gear.vocab", LIFE),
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
