//! Which key a request uses: precedence, stored sign-ins, refresh in
//! place, logout, status, and that no secret is printed anywhere.
use super::fake::{self, MINTED};
use super::{TestResult, Tmp};
use crate::auth::credential::Credential;
use crate::auth::credential::tests::{SENTINEL, chatgpt, secret};
use crate::auth::store::Store;
use crate::auth::{OPENAI, Source};
use std::sync::Arc;

fn now() -> u64 {
    1_000
}

fn source(tmp: &Tmp, vars: Vec<(&'static str, String)>) -> Source {
    let env = Arc::new(move |name: &str| {
        vars.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    });
    let store = Store::at(tmp.path().join("auth.json"));
    Source::with(
        OPENAI,
        Some(store),
        env,
        now,
        Some(tmp.path().join("project")),
    )
}

#[test]
fn the_environment_key_wins_and_the_stored_file_is_not_even_read() -> TestResult {
    let tmp = Tmp::new("env")?;
    std::fs::write(tmp.path().join("auth.json"), "not even json").map_err(|e| e.to_string())?;
    let src = source(&tmp, vec![("OPENAI_API_KEY", "sk-ENV".into())]);
    assert_eq!(src.resolve()?.reveal(), "sk-ENV");
    let line = src.status();
    assert!(
        line.contains("environment") || line.contains("OPENAI_API_KEY"),
        "{line}"
    );
    Ok(())
}

#[test]
fn without_the_environment_the_stored_key_is_used_and_nothing_says_where_to_sign_in() -> TestResult
{
    let tmp = Tmp::new("stored")?;
    let src = source(&tmp, vec![("OPENAI_API_KEY", "  ".into())]);
    let why = src.resolve().err().ok_or("resolved with nothing")?;
    assert!(
        why.contains("OPENAI_API_KEY is not set") && why.contains("/login"),
        "{why}"
    );
    src.sign_in_key(&format!("  {SENTINEL}\n"))?;
    assert_eq!(src.resolve()?.reveal(), SENTINEL);
    assert_eq!(src.status(), "OpenAI: signed in with a stored API key");
    Ok(())
}

#[test]
fn logout_removes_the_file_and_a_second_one_says_there_was_nothing() -> TestResult {
    let tmp = Tmp::new("out")?;
    let src = source(&tmp, vec![]);
    src.sign_in_key(SENTINEL)?;
    assert!(tmp.path().join("auth.json").exists());
    assert!(src.sign_out()?);
    assert!(!tmp.path().join("auth.json").exists());
    assert!(!src.sign_out()?);
    assert!(src.status().contains("not signed in"));
    Ok(())
}

#[test]
fn a_chatgpt_sign_in_near_its_end_is_refreshed_in_place_and_the_file_is_rewritten() -> TestResult {
    let tmp = Tmp::new("refresh")?;
    let issuer = fake::start(5_000)?;
    let vars = vec![
        ("WRITFOLD_OPENAI_OAUTH_CLIENT_ID", "app_TEST".to_owned()),
        ("WRITFOLD_OPENAI_OAUTH_ISSUER", issuer.base.clone()),
    ];
    let src = source(&tmp, vars);
    let Credential::Chatgpt {
        refresh,
        id_token,
        account,
        ..
    } = chatgpt()?
    else {
        return Err("not a ChatGPT sign-in".into());
    };
    let old = Credential::Chatgpt {
        key: secret("sk-OLD-0123456789")?,
        refresh,
        id_token,
        expires_at: 1_100,
        account,
    };
    src.sign_in(&old)?;
    assert_eq!(
        src.resolve()?.reveal(),
        MINTED,
        "within the skew: renewed first"
    );
    let kept = src.store().ok_or("no store")?.load("openai")?;
    assert!(
        matches!(
            kept,
            Some(Credential::Chatgpt {
                expires_at: 12_200,
                ..
            })
        ),
        "{kept:?}"
    );
    let before = issuer.bodies("/oauth/token").len();
    assert_eq!(src.resolve()?.reveal(), MINTED);
    assert_eq!(
        issuer.bodies("/oauth/token").len(),
        before,
        "far from its end: not renewed again"
    );
    Ok(())
}

#[test]
fn an_expired_sign_in_with_no_refresh_token_is_not_used_and_chatgpt_is_off_without_a_client()
-> TestResult {
    let tmp = Tmp::new("expired")?;
    let src = source(&tmp, vec![]);
    let Credential::Chatgpt {
        key,
        id_token,
        account,
        ..
    } = chatgpt()?
    else {
        return Err("not a ChatGPT sign-in".into());
    };
    src.sign_in(&Credential::Chatgpt {
        key,
        refresh: None,
        id_token,
        expires_at: 10,
        account,
    })?;
    assert!(src.resolve().is_err());
    let off = src.oauth().err().ok_or("on without a client ID")?;
    assert!(off.contains("WRITFOLD_OPENAI_OAUTH_CLIENT_ID"), "{off}");
    let bad = source(
        &tmp,
        vec![
            ("WRITFOLD_OPENAI_OAUTH_CLIENT_ID", "x".into()),
            (
                "WRITFOLD_OPENAI_OAUTH_ISSUER",
                "http://example.invalid".into(),
            ),
        ],
    );
    assert!(bad.oauth().is_err());
    Ok(())
}

#[test]
fn a_secret_is_in_no_status_no_error_and_no_debug_text() -> TestResult {
    let tmp = Tmp::new("redact")?;
    let src = source(&tmp, vec![]);
    let cred = chatgpt()?;
    src.sign_in(&cred)?;
    let mut shown = vec![
        format!("{cred:?}"),
        format!("{:?}", cred.key()),
        src.status(),
    ];
    shown.push(src.resolve().err().unwrap_or_default());
    std::fs::write(
        tmp.path().join("auth.json"),
        format!("{{\"leak\":\"{SENTINEL}\""),
    )
    .map_err(|e| e.to_string())?;
    shown.push(src.resolve().err().unwrap_or_default());
    shown.push(src.status());
    for text in shown {
        assert!(
            !text.contains("SENTINEL") && !text.contains("rt-") && !text.contains("aaa.bbb"),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn a_credential_under_the_project_is_not_written() -> TestResult {
    let tmp = Tmp::new("project")?;
    let env = Arc::new(|_: &str| None);
    let inside = Store::at(tmp.path().join("project").join("auth.json"));
    let src = Source::with(
        OPENAI,
        Some(inside),
        env,
        now,
        Some(tmp.path().join("project")),
    );
    assert!(src.sign_in_key(SENTINEL).is_err());
    assert!(!tmp.path().join("project").exists());
    Ok(())
}
