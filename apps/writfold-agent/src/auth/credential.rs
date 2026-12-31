//! What is stored: a key (optionally pinned to a place/endpoint and marked as
//! a plan key), or a ChatGPT sign-in and what renews it. Every secret is a
//! [`Secret`]; `Debug` prints the mode and nothing else.
use crate::provider::Secret;
use serde_json::{Map, Value, json};

/// This installation's registration with the issuer. It outlives a sign-out,
/// so the next sign-in is the same app to the operator and to the issuer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Client {
    /// The client ID the issuer gave it.
    pub id: String,
    /// The account it belongs to, as the issuer names it.
    pub subject: String,
    /// The account's label, for the operator.
    pub label: Option<String>,
    /// The operator allowed it to use the ChatGPT plan.
    pub plan: bool,
}

#[derive(Clone)]
pub enum Credential {
    ApiKey {
        key: Secret,
        /// The chosen base address when a provider has multiple places or
        /// non-interchangeable endpoints (Kimi outside China vs China; Z.ai
        /// pay-as-you-go vs GLM Coding Plan).
        base: Option<String>,
        /// True for a plan-backed API key (e.g. Z.ai GLM Coding Plan).
        plan: bool,
    },
    Chatgpt {
        /// What a request sends; good until `expires_at`.
        access: Secret,
        refresh: Option<Secret>,
        expires_at: u64,
        client: Client,
    },
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "Credential({})", self.mode())
    }
}

fn bad() -> String {
    "the credential file is not one this version can read; run `writfold logout`, then sign in again".to_owned()
}

impl Client {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "subject": self.subject, "label": self.label, "plan": self.plan})
    }

    pub fn from_json(value: &Value) -> Result<Self, String> {
        let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
        Ok(Client {
            id: text("id").ok_or_else(bad)?,
            subject: text("subject").ok_or_else(bad)?,
            label: text("label"),
            plan: value.get("plan").and_then(Value::as_bool) == Some(true),
        })
    }
}

impl Credential {
    /// A plain API key credential with no pinned place and `plan = false`.
    #[cfg(test)]
    pub fn api_key(key: Secret) -> Self {
        Credential::ApiKey {
            key,
            base: None,
            plan: false,
        }
    }

    /// An API key credential pinned to a chosen base address and plan flag.
    pub fn api_key_at(key: Secret, base: Option<String>, plan: bool) -> Self {
        Credential::ApiKey { key, base, plan }
    }

    /// The mode's name, as the journal and `status` say it.
    pub fn mode(&self) -> &'static str {
        match self {
            Credential::ApiKey { .. } => "api_key",
            Credential::Chatgpt { .. } => "chatgpt",
        }
    }

    /// What a request sends.
    pub fn key(&self) -> &Secret {
        match self {
            Credential::ApiKey { key, .. } => key,
            Credential::Chatgpt { access, .. } => access,
        }
    }

    /// The pinned base URL, if this key was stored for a specific place/endpoint.
    pub fn base(&self) -> Option<&str> {
        match self {
            Credential::ApiKey { base, .. } => base.as_deref(),
            Credential::Chatgpt { .. } => None,
        }
    }

    /// Whether this credential is a plan-backed API key (e.g. GLM Coding Plan).
    pub fn is_plan_key(&self) -> bool {
        matches!(self, Credential::ApiKey { plan: true, .. })
    }

    /// The provider's entry in the file.
    pub fn to_json(&self) -> Value {
        match self {
            Credential::ApiKey { key, base, plan } => {
                let mut map = Map::new();
                map.insert("mode".to_owned(), json!("api_key"));
                map.insert("api_key".to_owned(), json!(key.reveal()));
                if let Some(base) = base {
                    map.insert("base".to_owned(), json!(base));
                }
                if *plan {
                    map.insert("plan".to_owned(), json!(true));
                }
                Value::Object(map)
            }
            Credential::Chatgpt {
                access,
                refresh,
                expires_at,
                client,
            } => json!({"mode": "chatgpt", "access_token": access.reveal(),
                "refresh_token": refresh.as_ref().map(Secret::reveal),
                "expires_at": expires_at, "client": client.to_json()}),
        }
    }

    /// Read a provider's entry. The error never repeats it.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let secret = |name: &str| -> Option<Secret> {
            Secret::new(value.get(name)?.as_str()?.to_owned()).ok()
        };
        match value.get("mode").and_then(Value::as_str) {
            Some("api_key") => Ok(Credential::ApiKey {
                key: secret("api_key").ok_or_else(bad)?,
                base: value.get("base").and_then(Value::as_str).map(str::to_owned),
                plan: value.get("plan").and_then(Value::as_bool) == Some(true),
            }),
            Some("chatgpt") => Ok(Credential::Chatgpt {
                access: secret("access_token").ok_or_else(bad)?,
                refresh: secret("refresh_token"),
                expires_at: value
                    .get("expires_at")
                    .and_then(Value::as_u64)
                    .ok_or_else(bad)?,
                client: Client::from_json(value.get("client").ok_or_else(bad)?)?,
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

    /// A ChatGPT sign-in that lasts until `expires_at`.
    pub fn chatgpt(expires_at: u64, refresh: Option<&str>) -> Result<Credential, String> {
        Ok(Credential::Chatgpt {
            access: secret(SENTINEL)?,
            refresh: refresh.map(secret).transpose()?,
            expires_at,
            client: Client {
                id: "oaiapp_TEST".into(),
                subject: "user-1".into(),
                label: Some("me@example.invalid".into()),
                plan: true,
            },
        })
    }

    #[test]
    fn a_credential_round_trips_and_debug_prints_the_mode_only() -> TestResult {
        let first = chatgpt(1234, Some("rt-SENTINEL"))?;
        assert_eq!(
            Credential::from_json(&first.to_json())?.to_json(),
            first.to_json()
        );
        assert_eq!(format!("{first:?}"), "Credential(chatgpt)");
        let key = Credential::api_key(first.key().clone());
        assert_eq!(format!("{key:?}"), "Credential(api_key)");
        let pinned = Credential::api_key_at(
            first.key().clone(),
            Some("https://api.z.ai/api/coding/paas/v4".into()),
            true,
        );
        let round = Credential::from_json(&pinned.to_json())?;
        assert_eq!(round.base(), Some("https://api.z.ai/api/coding/paas/v4"));
        assert!(round.is_plan_key());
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
