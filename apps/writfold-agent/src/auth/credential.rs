//! What is stored: a key and, for a ChatGPT sign-in, what renews it. Every
//! secret is a [`Secret`]; `Debug` prints the mode and nothing else.
use crate::provider::Secret;
use serde_json::{Value, json};

#[derive(Clone)]
pub enum Credential {
    ApiKey {
        key: Secret,
    },
    Chatgpt {
        /// The API key minted from the id token: what a request sends.
        key: Secret,
        refresh: Option<Secret>,
        id_token: Secret,
        expires_at: u64,
        account: Option<String>,
    },
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "Credential({})", self.mode())
    }
}

impl Credential {
    /// The mode's name, as the journal and `status` say it.
    pub fn mode(&self) -> &'static str {
        match self {
            Credential::ApiKey { .. } => "api_key",
            Credential::Chatgpt { .. } => "chatgpt",
        }
    }

    pub fn key(&self) -> &Secret {
        match self {
            Credential::ApiKey { key } | Credential::Chatgpt { key, .. } => key,
        }
    }

    /// The provider's entry in the file.
    pub fn to_json(&self) -> Value {
        match self {
            Credential::ApiKey { key } => {
                json!({"mode": "api_key", "api_key": key.reveal()})
            }
            Credential::Chatgpt {
                key,
                refresh,
                id_token,
                expires_at,
                account,
            } => json!({"mode": "chatgpt", "api_key": key.reveal(),
                "refresh_token": refresh.as_ref().map(Secret::reveal),
                "id_token": id_token.reveal(), "expires_at": expires_at, "account": account}),
        }
    }

    /// Read a provider's entry. The error never repeats it.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let bad = || "the credential file is not one this version can read".to_owned();
        let secret = |name: &str| -> Option<Secret> {
            Secret::new(value.get(name)?.as_str()?.to_owned()).ok()
        };
        let key = secret("api_key").ok_or_else(bad)?;
        match value.get("mode").and_then(Value::as_str) {
            Some("api_key") => Ok(Credential::ApiKey { key }),
            Some("chatgpt") => Ok(Credential::Chatgpt {
                key,
                refresh: secret("refresh_token"),
                id_token: secret("id_token").ok_or_else(bad)?,
                expires_at: value
                    .get("expires_at")
                    .and_then(Value::as_u64)
                    .ok_or_else(bad)?,
                account: value
                    .get("account")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            }),
            _ => Err(bad()),
        }
    }

    /// What the decision needs to know.
    pub fn stored(&self) -> super::decide::Stored {
        match self {
            Credential::ApiKey { .. } => super::decide::Stored::ApiKey,
            Credential::Chatgpt {
                expires_at,
                refresh,
                ..
            } => super::decide::Stored::Chatgpt {
                expires_at: *expires_at,
                refreshable: refresh.is_some(),
            },
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    type TestResult = Result<(), String>;
    pub const SENTINEL: &str = "sk-SENTINEL-credential-0123456789";

    pub fn secret(text: &str) -> Result<Secret, String> {
        Secret::new(text.to_owned())
    }

    pub fn chatgpt() -> Result<Credential, String> {
        Ok(Credential::Chatgpt {
            key: secret(SENTINEL)?,
            refresh: Some(secret("rt-SENTINEL")?),
            id_token: secret("aaa.bbb.ccc")?,
            expires_at: 1234,
            account: Some("me@example.invalid".into()),
        })
    }

    #[test]
    fn a_credential_round_trips_and_debug_prints_the_mode_only() -> TestResult {
        let first = chatgpt()?;
        assert_eq!(
            Credential::from_json(&first.to_json())?.to_json(),
            first.to_json()
        );
        assert_eq!(format!("{first:?}"), "Credential(chatgpt)");
        let key = Credential::ApiKey {
            key: first.key().clone(),
        };
        assert_eq!(format!("{key:?}"), "Credential(api_key)");
        Ok(())
    }

    #[test]
    fn an_entry_that_cannot_be_read_is_refused_without_repeating_it() {
        let bad = json!({"mode": "x", "api_key": "sk-LEAK"});
        for value in [json!({}), json!("sk-LEAK"), bad] {
            let why = Credential::from_json(&value).err().unwrap_or_default();
            assert!(!why.is_empty() && !why.contains("LEAK"), "{why}");
        }
    }
}
