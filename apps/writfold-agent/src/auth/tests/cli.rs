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
fn a_bad_key_a_bad_method_and_an_empty_key_are_refused() -> TestResult {
    let tmp = Tmp::new("cli-bad")?;
    let src = source(&tmp);
    let why = go("login", &["--api-key-stdin"], &src, "has a space\n")
        .err()
        .ok_or("accepted")?;
    assert!(!why.contains("has a space"), "{why}");
    assert!(go("login", &["--method", "nope"], &src, "").is_err());
    assert!(
        go("login", &["--api-key-stdin"], &src, "\n").is_err(),
        "an empty key"
    );
    Ok(())
}

#[test]
fn status_lists_every_provider_and_keys_are_never_arguments() -> TestResult {
    let tmp = Tmp::new("cli-multi")?;
    let src = source(&tmp);
    let status = go("status", &[], &src, "")?;
    assert!(status.contains("OpenAI:"), "{status}");
    assert!(status.contains("Kimi Code:"), "{status}");
    assert!(status.contains("Z.ai (GLM):"), "{status}");

    // A key passed as a positional or flag argument is refused without echoing it!
    for bad in [
        &["sk-SECRET-ARG-123456"][..],
        &["--api-key", "sk-SECRET-ARG-123456"][..],
        &["kimi", "sk-SECRET-ARG-123456"][..],
    ] {
        let why = go("login", bad, &src, "").err().ok_or("accepted key arg")?;
        assert!(
            !why.contains("sk-SECRET-ARG-123456"),
            "leaked secret: {why}"
        );
        assert!(why.contains("never passed as an argument"), "{why}");
    }
    Ok(())
}

#[test]
fn kimi_cli_pins_chosen_place_and_logout_removes_only_kimi() -> TestResult {
    let tmp = Tmp::new("cli-kimi")?;
    let src = source(&tmp);
    go(
        "login",
        &["openai", "--api-key-stdin"],
        &src,
        "sk-openai-1234567890\n",
    )?;
    let said = go(
        "login",
        &["kimi", "--place", "china", "--api-key-stdin"],
        &src,
        "sk-kimi-china-1234567890\n",
    )?;
    assert!(
        said.contains("api.kimi.com") && !said.contains("sk-kimi-china"),
        "{said}"
    );
    let kimi_src = src.of(crate::providers::KIMI);
    assert_eq!(kimi_src.base(), crate::providers::KIMI_BASE_CHINA);
    let status = go("status", &[], &src, "")?;
    assert!(
        status.contains("Kimi Code: signed in with a stored API key (api.kimi.com)"),
        "{status}"
    );
    assert!(
        status.contains("OpenAI: signed in with a stored API key"),
        "{status}"
    );

    go("logout", &["kimi"], &src, "")?;
    assert!(kimi_src.stored().is_none());
    assert!(
        src.of(OPENAI).stored().is_some(),
        "openai must remain signed in"
    );
    Ok(())
}

#[test]
fn zai_cli_plan_requires_policy_flag_and_separates_payg_and_plan_endpoints() -> TestResult {
    let tmp = Tmp::new("cli-zai")?;
    let src = source(&tmp);
    let zai_src = src.of(crate::providers::ZAI);

    // Plan without --i-have-read-the-plan-rule prints notice and stores NOTHING.
    let mut out = Vec::new();
    let rest: Vec<String> = ["zai", "--method", "plan", "--api-key-stdin"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let res = run(
        "login",
        &rest,
        &src,
        &mut "sk-zai-plan-123456\n".as_bytes(),
        &mut out,
    );
    assert!(res.is_err(), "plan login without flag must fail");
    let printed = String::from_utf8_lossy(&out);
    assert!(
        printed.contains(crate::providers::ZAI_USAGE_POLICY),
        "{printed}"
    );
    assert!(
        zai_src.stored().is_none(),
        "nothing must be stored without flag"
    );

    // Plan WITH --i-have-read-the-plan-rule stores plan key at coding endpoint.
    let ok_plan = go(
        "login",
        &[
            "zai",
            "--method",
            "plan",
            "--i-have-read-the-plan-rule",
            "--api-key-stdin",
        ],
        &src,
        "sk-zai-plan-1234567890\n",
    )?;
    assert!(ok_plan.contains("GLM Coding Plan"), "{ok_plan}");
    assert_eq!(zai_src.base(), crate::providers::ZAI_BASE_PLAN);
    assert!(zai_src.is_plan_key());

    // Pay-as-you-go stores at payg endpoint with plan=false.
    let ok_payg = go(
        "login",
        &["zai", "--method", "key", "--api-key-stdin"],
        &src,
        "sk-zai-payg-1234567890\n",
    )?;
    assert!(ok_payg.contains("API key"), "{ok_payg}");
    assert_eq!(zai_src.base(), crate::providers::ZAI_BASE_PAYG);
    assert!(!zai_src.is_plan_key());
    Ok(())
}
