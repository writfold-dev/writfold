//! The id token of a sign-in: its signature is checked against the issuer's
//! published keys, then its issuer, audience, expiry and nonce, before
//! anything in it is believed (OpenID Connect Core 3.1.3.7).
use super::b64;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde_json::Value;

/// How far the two clocks may be apart, in seconds.
const LEEWAY: u64 = 120;

/// What the token must say.
pub struct Want<'a> {
    pub issuer: &'a str,
    pub client: &'a str,
    pub nonce: &'a str,
    pub now: u64,
}

/// Whose sign-in it is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Who {
    /// The issuer's identifier of the account.
    pub subject: String,
    /// A label for the operator: the email when there is one.
    pub label: Option<String>,
}

fn json(part: &str) -> Option<Value> {
    serde_json::from_slice(&b64::decode(part)?).ok()
}

/// Whether one of the issuer's keys signed `signed`. A key is used only
/// for RS256, and only the one the token names when it names one.
fn signed_by(keys: &Value, id: Option<&str>, signed: &str, signature: &[u8]) -> bool {
    let list = keys.get("keys").and_then(Value::as_array);
    list.into_iter().flatten().any(|key| {
        let text = |name: &str| key.get(name).and_then(Value::as_str);
        if text("kty") != Some("RSA") || (id.is_some() && text("kid") != id) {
            return false;
        }
        let part = |name: &str| text(name).and_then(b64::decode);
        let (Some(n), Some(e)) = (part("n"), part("e")) else {
            return false;
        };
        RsaPublicKeyComponents { n, e }
            .verify(&RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), signature)
            .is_ok()
    })
}

/// Read the token, or say which check it fails. The error never repeats it.
pub fn verify(token: &str, keys: &Value, want: &Want<'_>) -> Result<Who, String> {
    let bad = |what: &str| format!("the sign-in's identity could not be checked: {what}");
    let (signed, signature) = token.rsplit_once('.').ok_or_else(|| bad("not a token"))?;
    let (head, body) = signed.split_once('.').ok_or_else(|| bad("not a token"))?;
    let head = json(head).ok_or_else(|| bad("not a token"))?;
    if head.get("alg").and_then(Value::as_str) != Some("RS256") {
        return Err(bad("its signature is not RS256"));
    }
    let signature = b64::decode(signature).ok_or_else(|| bad("no signature"))?;
    let id = head.get("kid").and_then(Value::as_str);
    if !signed_by(keys, id, signed, &signature) {
        return Err(bad("its signature is not the issuer's"));
    }
    let claims = json(body).ok_or_else(|| bad("not a token"))?;
    let text = |name: &str| claims.get(name).and_then(Value::as_str);
    if text("iss").map(|iss| iss.trim_end_matches('/')) != Some(want.issuer) {
        return Err(bad("another issuer"));
    }
    let audience = match claims.get("aud") {
        Some(Value::Array(all)) => all.iter().any(|one| one.as_str() == Some(want.client)),
        Some(one) => one.as_str() == Some(want.client),
        None => false,
    };
    if !audience {
        return Err(bad("it is for another client"));
    }
    let expires = claims.get("exp").and_then(Value::as_u64).unwrap_or(0);
    if expires.saturating_add(LEEWAY) <= want.now {
        return Err(bad("it has expired"));
    }
    if text("nonce") != Some(want.nonce) {
        return Err(bad("it is not from this sign-in"));
    }
    let subject = text("sub")
        .filter(|sub| !sub.is_empty())
        .ok_or_else(|| bad("it names no account"))?;
    Ok(Who {
        subject: subject.to_owned(),
        label: text("email").map(str::to_owned),
    })
}

#[cfg(test)]
#[path = "tests/jwt.rs"]
mod tests;
