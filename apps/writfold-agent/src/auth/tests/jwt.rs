//! What an id token must be before anything in it is believed.
use super::*;
use crate::auth::tests::fake::{keys, sign};
use serde_json::json;

const WANT: Want<'static> = Want {
    issuer: "https://issuer.invalid",
    client: "oaiapp_1",
    nonce: "n-1",
    now: 1_000,
};

fn claims() -> Value {
    json!({"iss": "https://issuer.invalid", "aud": "oaiapp_1", "exp": 2_000, "nonce": "n-1",
           "sub": "user-1", "email": "me@example.invalid"})
}

#[test]
fn a_signed_token_for_this_sign_in_says_who() -> Result<(), String> {
    let head = json!({"alg": "RS256", "kid": "test"});
    let who = verify(&sign(&claims(), &head)?, &keys()?, &WANT)?;
    assert_eq!(who.subject, "user-1");
    assert_eq!(who.label.as_deref(), Some("me@example.invalid"));
    let mut many = claims();
    many["aud"] = json!(["x", "oaiapp_1"]);
    assert!(verify(&sign(&many, &head)?, &keys()?, &WANT).is_ok());
    Ok(())
}

#[test]
fn every_check_refuses_alone_and_no_refusal_repeats_the_token() -> Result<(), String> {
    let head = json!({"alg": "RS256", "kid": "test"});
    for (field, value, why) in [
        ("iss", json!("https://evil.invalid"), "another issuer"),
        ("aud", json!("oaiapp_2"), "another client"),
        ("exp", json!(880), "expired"),
        ("nonce", json!("n-2"), "not from this sign-in"),
        ("sub", json!(""), "no account"),
    ] {
        let mut changed = claims();
        changed[field] = value;
        let token = sign(&changed, &head)?;
        let said = verify(&token, &keys()?, &WANT).err().unwrap_or_default();
        assert!(said.contains(why), "{field}: {said}");
        assert!(!said.contains(&token), "{said}");
    }
    Ok(())
}

#[test]
fn a_signature_that_is_not_the_issuers_is_refused() -> Result<(), String> {
    let good = sign(&claims(), &json!({"alg": "RS256", "kid": "test"}))?;
    let parts: Vec<&str> = good.split('.').collect();
    let mut other = claims();
    other["sub"] = json!("admin");
    let forged = format!(
        "{}.{}.{}",
        parts[0],
        b64::encode(other.to_string().as_bytes()),
        parts[2]
    );
    let unsigned = format!("{}.{}.", b64::encode(br#"{"alg":"none"}"#), parts[1]);
    let unknown = sign(&claims(), &json!({"alg": "RS256", "kid": "gone"}))?;
    let hmac = sign(&claims(), &json!({"alg": "HS256", "kid": "test"}))?;
    for token in [
        forged.as_str(),
        &unsigned,
        &unknown,
        &hmac,
        "a.b.c",
        "",
        "nope",
    ] {
        assert!(verify(token, &keys()?, &WANT).is_err(), "{token}");
    }
    assert!(verify(&good, &json!({}), &WANT).is_err(), "no keys");
    Ok(())
}
