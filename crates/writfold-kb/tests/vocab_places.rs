//! Each place of a record against a vocabulary (#276, law V): a word is
//! free where nothing is declared, fits or is a misfit where something
//! is, and is untyped where it cannot be told. A definition that did not
//! read never frees a place and never makes a misfit.
mod support;

use support::vocab::{LIFE, context, link, put, put_asset, put_kind, put_relation, row_of};
use support::{TestResult, world};

/// The row of `id` and its `vocab:` lines as `context` prints them.
fn lines(w: &support::World, id: &str) -> TestResult<Vec<String>> {
    let (text, _) = context(w, id)?;
    Ok(row_of(&text, id).into_iter().map(str::to_owned).collect())
}

/// The vocabulary flag of a record's row: `free`, `misfit` or `untyped`
/// (a fit and a free place print nothing).
fn flag(w: &support::World, id: &str) -> TestResult<&'static str> {
    let first = lines(w, id)?.into_iter().next().ok_or("no row")?;
    Ok(
        match (
            first.contains("!vocab=misfit"),
            first.contains("!vocab=untyped"),
        ) {
            (true, _) => "misfit",
            (_, true) => "untyped",
            _ => "clear",
        },
    )
}

fn why(w: &support::World, id: &str) -> TestResult<String> {
    Ok(lines(w, id)?.get(1).cloned().unwrap_or_default())
}

#[test]
fn a_kind_is_free_fits_misfit_or_untyped() -> TestResult {
    let w = world(&[])?;
    // Nothing under kinds/: every kind is free.
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    assert_eq!(flag(&w, "harbor-api")?, "clear");
    assert_eq!(flag(&w, "quay-worker")?, "clear");
    // One file under kinds/ closes the place.
    put_kind(&w, "service", "")?;
    put_kind(&w, "store", "")?;
    assert_eq!(flag(&w, "harbor-api")?, "clear");
    assert_eq!(flag(&w, "quay-worker")?, "misfit");
    let said = why(&w, "quay-worker")?;
    assert!(
        said.contains("kind \"deployment\" is not declared (service, store)"),
        "{said}"
    );
    assert!(said.ends_with("@.writfold/vocabulary/kinds"), "{said}");
    // An asset with no kind cannot be told.
    put_asset(&w, "nameless", "", "active")?;
    assert_eq!(flag(&w, "nameless")?, "untyped");
    assert!(why(&w, "nameless")?.contains("has no kind"));
    Ok(())
}

#[test]
fn a_definition_that_did_not_read_never_frees_or_condemns() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    put(&w, ".writfold/vocabulary/kinds/store.toml", "kind = \n")?;
    // A broken `.vocab` file drops `whole` across kinds and relations alike
    // (law U: it may declare a counted relation), so no asset is called clear.
    assert_eq!(flag(&w, "harbor-api")?, "untyped");
    assert_eq!(flag(&w, "harbor-db")?, "untyped");
    assert_eq!(flag(&w, "quay-worker")?, "untyped");
    let said = why(&w, "quay-worker")?;
    assert!(said.contains("a kind definition did not read"), "{said}");
    Ok(())
}

#[test]
fn a_required_key_is_present_or_the_asset_is_a_misfit() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "required = [\"owner\", \"locator\"]\n")?;
    put_kind(&w, "store", "")?;
    put_kind(&w, "deployment", "")?;
    put_kind(&w, "dashboard", "")?;
    assert_eq!(flag(&w, "harbor-api")?, "clear");
    // lantern-ui has an owner and no locator.
    assert_eq!(flag(&w, "lantern-ui")?, "misfit");
    let said = why(&w, "lantern-ui")?;
    assert!(said.contains("kind service requires locator"), "{said}");
    assert!(said.contains("kind-service.vocab:"), "{said}");
    Ok(())
}

#[test]
fn a_relation_type_is_judged_once_a_relation_is_declared() -> TestResult {
    let w = world(&[])?;
    link(&w, "owns-contract", "harbor-api", "harbor-db")?;
    let id = "rel:owns-contract__harbor-api__harbor-db";
    assert_eq!(flag(&w, id)?, "clear");
    put_relation(&w, "hosts", "")?;
    // The ten built-in types stay listed; the one nobody declared is not.
    assert_eq!(
        flag(&w, "rel:monitors__tide-dashboard__harbor-api")?,
        "clear"
    );
    assert_eq!(flag(&w, id)?, "misfit");
    assert!(why(&w, id)?.contains("type \"owns-contract\" is not declared (hosts;"));
    put_relation(&w, "owns-contract", "")?;
    assert_eq!(flag(&w, id)?, "clear");
    put(
        &w,
        ".writfold/vocabulary/relations/broken.toml",
        "relation\n",
    )?;
    link(&w, "owns-more", "harbor-api", "harbor-db")?;
    assert_eq!(flag(&w, "rel:owns-more__harbor-api__harbor-db")?, "untyped");
    Ok(())
}

#[test]
fn the_kind_at_each_end_is_judged_and_named() -> TestResult {
    let w = world(&[])?;
    put_relation(&w, "hosts", "from = [\"service\"]\nto = [\"store\"]\n")?;
    link(&w, "hosts", "harbor-api", "harbor-db")?;
    link(&w, "hosts", "harbor-db", "harbor-api")?;
    link(&w, "hosts", "harbor-api", "team-quay")?;
    link(&w, "hosts", "harbor-api", "kindless")?;
    put_asset(&w, "kindless", "", "active")?;
    assert_eq!(flag(&w, "rel:hosts__harbor-api__harbor-db")?, "clear");
    assert_eq!(flag(&w, "rel:hosts__harbor-db__harbor-api")?, "misfit");
    let said = why(&w, "rel:hosts__harbor-db__harbor-api")?;
    assert!(
        said.contains("from harbor-db is a store; the relation takes from = service"),
        "{said}"
    );
    assert!(said.ends_with("rel-hosts.vocab:1"), "{said}");
    // An end that is not an asset here, or has no kind: untyped, named.
    assert_eq!(flag(&w, "rel:hosts__harbor-api__team-quay")?, "untyped");
    assert!(
        why(&w, "rel:hosts__harbor-api__team-quay")?
            .contains("to team-quay is not an asset in this KB, so its kind cannot be told")
    );
    assert_eq!(flag(&w, "rel:hosts__harbor-api__kindless")?, "untyped");
    assert!(why(&w, "rel:hosts__harbor-api__kindless")?.contains("to kindless has no kind"));
    Ok(())
}

#[test]
fn a_record_is_a_misfit_when_one_place_is_among_places_that_fit() -> TestResult {
    let w = world(&[])?;
    // The kind fits and the required key is missing: the record is the
    // worst of its places, not its first.
    put_kind(&w, "store", "required = [\"tier\"]\n")?;
    put_kind(&w, "service", "")?;
    put_kind(&w, "deployment", "")?;
    put_kind(&w, "dashboard", "")?;
    assert_eq!(flag(&w, "harbor-db")?, "misfit");
    assert_eq!(flag(&w, "harbor-api")?, "clear");
    Ok(())
}

#[test]
fn a_state_word_is_judged_against_the_lifecycle_a_kind_names() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "lifecycle = \"svc\"\n")?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    put_asset(&w, "ok-svc", "service", "planned")?;
    put_asset(&w, "odd-svc", "service", "deprecated")?;
    assert_eq!(flag(&w, "ok-svc")?, "clear");
    // `deprecated` is a built-in state word and not one of this lifecycle's.
    let first = lines(&w, "odd-svc")?.remove(0);
    assert!(
        first.contains("!vocab=unknown") && first.contains("!vocab=misfit"),
        "{first}"
    );
    assert!(
        why(&w, "odd-svc")?.contains("not a state of lifecycle svc (planned, active, retired)")
    );
    // A lifecycle that has no file cannot be told: untyped, never unknown.
    put_kind(&w, "ghost", "lifecycle = \"missing\"\n")?;
    put_asset(&w, "spooky", "ghost", "active")?;
    assert_eq!(flag(&w, "spooky")?, "untyped");
    assert!(!lines(&w, "spooky")?.remove(0).contains("vocab=unknown"));
    Ok(())
}

#[test]
fn a_kind_with_no_lifecycle_keeps_the_built_in_states() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    put_asset(&w, "odd", "service", "sunsetting")?;
    let first = lines(&w, "odd")?.remove(0);
    assert!(
        first.contains("!vocab=unknown") && !first.contains("!vocab=misfit"),
        "{first}"
    );
    Ok(())
}
