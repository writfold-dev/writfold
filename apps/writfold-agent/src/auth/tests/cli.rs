//! The shell's `login`, `logout` and `status`, with the key read from stdin.
use super::{TestResult, Tmp};
use crate::auth::cli::run;
use crate::auth::credential::tests::SENTINEL;
use crate::auth::store::Store;
use crate::auth::{OPENAI, Source};
use std::sync::Arc;

fn source(tmp: &Tmp) -> Source {
    let env = Arc::new(|_: &str| None);
    let store = Store::at(tmp.path().join("cfg").join("auth.json"));
    Source::with(
        OPENAI,
        Some(store),
        env,
        || 1_000,
        Some(tmp.path().join("project")),
    )
}

fn go(command: &str, rest: &[&str], source: &Source, stdin: &str) -> Result<String, String> {
    let rest: Vec<String> = rest.iter().map(|word| (*word).to_owned()).collect();
    let mut out = Vec::new();
    run(command, &rest, source, &mut stdin.as_bytes(), &mut out)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

#[test]
fn a_key_from_stdin_signs_in_status_says_so_without_the_key_and_logout_removes_it() -> TestResult {
    let tmp = Tmp::new("cli")?;
    let src = source(&tmp);
    assert!(go("status", &[], &src, "")?.contains("not signed in"));
    let said = go(
        "login",
        &["--api-key-stdin"],
        &src,
        &format!("{SENTINEL}\n"),
    )?;
    assert!(
        said.contains("signed in with an API key") && !said.contains(SENTINEL),
        "{said}"
    );
    assert_eq!(src.resolve()?.reveal(), SENTINEL);
    let status = go("status", &[], &src, "")?;
    assert!(
        status.contains("stored API key") && !status.contains(SENTINEL),
        "{status}"
    );
    assert!(go("logout", &[], &src, "")?.contains("removed"));
    assert!(go("logout", &[], &src, "")?.contains("no stored credential"));
    assert!(src.resolve().is_err());
    Ok(())
}

#[test]
fn a_bad_key_a_bad_method_and_chatgpt_without_a_client_id_are_refused() -> TestResult {
    let tmp = Tmp::new("cli-bad")?;
    let src = source(&tmp);
    let why = go("login", &["--api-key-stdin"], &src, "has a space\n")
        .err()
        .ok_or("accepted")?;
    assert!(!why.contains("has a space"), "{why}");
    assert!(go("login", &["--method", "nope"], &src, "").is_err());
    let off = go("login", &["--method", "chatgpt"], &src, "")
        .err()
        .ok_or("started")?;
    assert!(off.contains("WRITFOLD_OPENAI_OAUTH_CLIENT_ID"), "{off}");
    assert!(
        go("login", &["--api-key-stdin"], &src, "\n").is_err(),
        "an empty key"
    );
    Ok(())
}
