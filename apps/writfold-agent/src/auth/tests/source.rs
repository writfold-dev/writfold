//! Which key a request uses: precedence, stored sign-ins, refresh in
//! place, logout, status, and that no secret is printed anywhere.
use super::fake::{self, REFRESH, REVOKE, TOKEN};
use super::{TestResult, Tmp};
use crate::auth::credential::Credential;
use crate::auth::credential::tests::{SENTINEL, chatgpt};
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
fn status_with_account_hidden_omits_chatgpt_address() -> TestResult {
    let tmp = Tmp::new("hide-account")?;
    let src = source(&tmp, vec![]);
    src.sign_in(&chatgpt(2_000, None)?)?;
    assert!(src.status_with(true).contains("Using ChatGPT plan as "));
    assert_eq!(src.status_with(false), "OpenAI: signed in");
    Ok(())
}

#[test]
fn logout_removes_the_file_and_a_second_one_says_there_was_nothing() -> TestResult {
    let tmp = Tmp::new("out")?;
    let src = source(&tmp, vec![]);
    src.sign_in_key(SENTINEL)?;
    assert!(tmp.path().join("auth.json").exists());
    assert!(src.sign_out()?.0);
    assert!(!tmp.path().join("auth.json").exists());
    assert!(!src.sign_out()?.0);
    assert!(src.status().contains("not signed in"));
    Ok(())
}

fn at_issuer(tmp: &Tmp, issuer: &fake::Issuer) -> Source {
    source(
        tmp,
        vec![("WRITFOLD_OPENAI_OAUTH_ISSUER", issuer.base.clone())],
    )
}

#[test]
fn a_chatgpt_sign_in_near_its_end_is_renewed_once_and_its_replacement_kept() -> TestResult {
    let tmp = Tmp::new("refresh")?;
    let issuer = fake::start()?;
    let src = at_issuer(&tmp, &issuer);
    src.sign_in(&chatgpt(1_100, Some(REFRESH))?)?;
    assert!(src.plan());
    assert_eq!(src.resolve()?.reveal(), "at-1", "within the skew");
    let kept = src.store().ok_or("no store")?.load("openai")?;
    let Some(Credential::Chatgpt {
        refresh,
        expires_at,
        ..
    }) = kept
    else {
        return Err("the sign-in is gone".into());
    };
    assert_eq!(refresh.as_ref().map(|r| r.reveal()), Some("rt-1"));
    assert_eq!(expires_at, 1_000 + 3600);
    assert_eq!(src.resolve()?.reveal(), "at-1");
    assert_eq!(issuer.bodies(TOKEN).len(), 1, "far from its end");
    let sent = &issuer.bodies(TOKEN)[0];
    assert!(sent.contains("client_id=oaiapp_TEST") && !sent.contains("scope="));
    Ok(())
}

#[test]
fn two_sessions_never_spend_one_refresh_token_twice() -> TestResult {
    let tmp = Tmp::new("race")?;
    let issuer = fake::start()?;
    issuer.say(|says| says.slow = std::time::Duration::from_millis(150));
    let src = at_issuer(&tmp, &issuer);
    src.sign_in(&chatgpt(1_100, Some(REFRESH))?)?;
    let all: Vec<_> = (0..4)
        .map(|_| {
            let one = at_issuer(&tmp, &issuer);
            std::thread::spawn(move || one.resolve().map(|key| key.reveal().to_owned()))
        })
        .collect();
    for one in all {
        let got = one
            .join()
            .map_err(|why| crate::live::panic_text(&*why).to_owned())?;
        assert_eq!(got.as_deref(), Ok("at-1"));
    }
    assert_eq!(issuer.bodies(TOKEN).len(), 1);
    Ok(())
}

#[test]
fn a_finished_sign_in_is_removed_and_a_passing_failure_keeps_it() -> TestResult {
    let tmp = Tmp::new("ended")?;
    let issuer = fake::start()?;
    let src = at_issuer(&tmp, &issuer);
    src.sign_in(&chatgpt(1_100, Some(REFRESH))?)?;
    issuer.say(|says| says.refuse = Some("server_error"));
    assert!(src.resolve().is_err());
    assert!(src.plan(), "a passing failure removed the sign-in");
    issuer.say(|says| says.refuse = Some("refresh_token_expired"));
    let why = src.resolve().err().ok_or("resolved")?;
    assert!(why.contains("has ended") && why.contains("/login"), "{why}");
    assert!(!src.plan());
    assert!(src.known()?.client.is_some(), "the registration went too");
    Ok(())
}

#[test]
fn signing_out_ends_the_session_there_and_keeps_the_registration_until_told() -> TestResult {
    let tmp = Tmp::new("revoke")?;
    let issuer = fake::start()?;
    let src = at_issuer(&tmp, &issuer);
    let host = src.known()?.host;
    src.sign_in(&chatgpt(9_000, Some(REFRESH))?)?;
    let (had, said) = src.sign_out()?;
    assert!(had && said.contains("signed out"), "{said}");
    let sent = issuer.bodies(REVOKE);
    assert!(sent.len() == 1 && sent[0].contains(&format!("token={REFRESH}")));
    let known = src.known()?;
    assert_eq!(
        (known.host.as_str(), known.client.is_some()),
        (host.as_str(), true)
    );
    let text = std::fs::read_to_string(tmp.path().join("auth.json")).map_err(|e| e.to_string())?;
    assert!(!text.contains(SENTINEL) && !text.contains("rt-"), "{text}");
    assert!(src.forget()? && src.known()?.client.is_none());
    // An issuer that cannot be reached: signed out here, and said so.
    drop(issuer);
    let away = source(
        &tmp,
        vec![("WRITFOLD_OPENAI_OAUTH_ISSUER", "http://127.0.0.1:1".into())],
    );
    away.sign_in(&chatgpt(9_000, Some(REFRESH))?)?;
    let (had, said) = away.sign_out()?;
    assert!(had && said.contains("did not confirm"), "{said}");
    assert!(!away.plan());
    Ok(())
}

#[test]
fn an_expired_sign_in_with_no_refresh_token_is_not_used_and_an_issuer_must_be_https() -> TestResult
{
    let tmp = Tmp::new("expired")?;
    let src = source(&tmp, vec![]);
    src.sign_in(&chatgpt(10, None)?)?;
    assert!(src.resolve().is_err());
    assert!(src.oauth().is_ok(), "ChatGPT needs nothing set");
    let bad = source(
        &tmp,
        vec![(
            "WRITFOLD_OPENAI_OAUTH_ISSUER",
            "http://example.invalid".into(),
        )],
    );
    assert!(bad.oauth().is_err());
    Ok(())
}

#[test]
fn a_secret_is_in_no_status_no_error_and_no_debug_text() -> TestResult {
    let tmp = Tmp::new("redact")?;
    let src = source(
        &tmp,
        vec![("WRITFOLD_OPENAI_OAUTH_ISSUER", "http://127.0.0.1:1".into())],
    );
    let cred = chatgpt(1_234, Some("rt-SENTINEL"))?;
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
