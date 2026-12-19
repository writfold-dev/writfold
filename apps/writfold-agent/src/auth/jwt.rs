//! The claims of an id token, read without checking its signature: the
//! token came from the issuer's own TLS answer and is only read for a
//! display name and an expiry, never trusted for access.
use super::b64;
use serde_json::Value;

pub fn claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    serde_json::from_slice(&b64::decode(payload)?).ok()
}

/// The expiry, seconds since the epoch.
pub fn expiry(claims: &Value) -> Option<u64> {
    claims.get("exp")?.as_u64()
}

/// The account's label: its email, else its subject.
pub fn account(claims: &Value) -> Option<String> {
    let text = |name: &str| claims.get(name)?.as_str().map(str::to_owned);
    text("email").or_else(|| text("sub"))
}

#[cfg(test)]
pub fn token(claims: &Value) -> String {
    format!(
        "{}.{}.sig",
        b64::encode(b"{\"alg\":\"none\"}"),
        b64::encode(claims.to_string().as_bytes())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_expiry_and_the_account_are_read_and_a_bad_token_reads_as_nothing() {
        let value = token(&json!({"exp": 99, "email": "a@example.invalid"}));
        let read = claims(&value);
        assert_eq!(read.as_ref().and_then(expiry), Some(99));
        assert_eq!(
            read.as_ref().and_then(account).as_deref(),
            Some("a@example.invalid")
        );
        assert!(claims("nope").is_none() && claims("a.!!.c").is_none());
    }
}
