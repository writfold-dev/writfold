//! The credential file: its mode, its writes, and where it may be.
use super::{TestResult, Tmp};
use crate::auth::credential::Credential;
use crate::auth::credential::tests::{SENTINEL, chatgpt, secret};
use crate::auth::store::{Store, standard_path};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn key() -> Result<Credential, String> {
    Ok(Credential::ApiKey {
        key: secret(SENTINEL)?,
    })
}

fn mode(path: &std::path::Path) -> Result<u32, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    Ok(meta.permissions().mode() & 0o777)
}

#[test]
fn the_file_is_private_in_a_private_directory_and_leaves_no_temporary_behind() -> TestResult {
    let tmp = Tmp::new("mode")?;
    let store = Store::at(tmp.path().join("cfg").join("writfold").join("auth.json"));
    store.save("openai", &key()?)?;
    assert_eq!(mode(store.path())?, 0o600);
    assert_eq!(mode(store.path().parent().ok_or("no dir")?)?, 0o700);
    let mut names: Vec<_> = std::fs::read_dir(store.path().parent().ok_or("no dir")?)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.file_name())
        .collect();
    names.sort();
    assert_eq!(names, [".auth.lock", "auth.json"], "no temporary is left");
    store.save("openai", &chatgpt(1_234, Some("rt-SENTINEL"))?)?;
    assert_eq!(mode(store.path())?, 0o600, "a rewrite stays private");
    assert_eq!(store.load("openai")?.map(|c| c.mode()), Some("chatgpt"));
    Ok(())
}

#[test]
fn a_file_others_can_read_is_refused_and_the_error_says_how_to_mend_it() -> TestResult {
    let tmp = Tmp::new("wide")?;
    let store = Store::at(tmp.path().join("auth.json"));
    store.save("openai", &key()?)?;
    std::fs::set_permissions(store.path(), std::fs::Permissions::from_mode(0o644))
        .map_err(|e| e.to_string())?;
    let why = store.load("openai").err().ok_or("it was read")?;
    assert!(
        why.contains("chmod 600") && !why.contains(SENTINEL),
        "{why}"
    );
    Ok(())
}

#[test]
fn a_provider_is_one_entry_saving_keeps_the_others_and_removing_the_last_removes_the_file()
-> TestResult {
    let tmp = Tmp::new("keyed")?;
    let store = Store::at(tmp.path().join("auth.json"));
    store.save("openai", &key()?)?;
    store.save("other", &chatgpt(1_234, Some("rt-SENTINEL"))?)?;
    assert_eq!(store.load("openai")?.map(|c| c.mode()), Some("api_key"));
    assert_eq!(store.load("other")?.map(|c| c.mode()), Some("chatgpt"));
    assert!(store.remove("openai")?);
    assert!(store.load("openai")?.is_none() && store.path().exists());
    assert!(!store.remove("openai")?);
    assert!(store.remove("other")?);
    assert!(
        store.client("other")?.is_some(),
        "signing out unregistered it"
    );
    assert!(store.forget("other")?);
    assert!(
        !store.path().exists(),
        "the last entry takes the file with it"
    );
    Ok(())
}

#[test]
fn the_file_is_never_inside_a_project_or_under_git_and_the_standard_place_is_xdg() -> TestResult {
    let inside = Store::at(PathBuf::from("/work/proj/.config/auth.json"));
    assert!(inside.outside(Some(&PathBuf::from("/work/proj"))).is_err());
    assert!(
        Store::at(PathBuf::from("/work/proj/.git/x/auth.json"))
            .outside(None)
            .is_err()
    );
    assert!(inside.outside(Some(&PathBuf::from("/elsewhere"))).is_ok());
    let some = |p: &str| Some(PathBuf::from(p));
    assert_eq!(
        standard_path(some("/x"), some("/h")),
        some("/x/writfold/auth.json")
    );
    assert_eq!(
        standard_path(None, some("/h")),
        some("/h/.config/writfold/auth.json")
    );
    assert_eq!(
        standard_path(some("rel"), some("/h")),
        some("/h/.config/writfold/auth.json")
    );
    assert_eq!(standard_path(None, None), None);
    Ok(())
}
