//! The OAuth requests, over `ureq`: the authorize URL, the code exchange,
//! the exchange of an id token for an API key, and refresh. Each is one
//! form POST to `{issuer}/oauth/token`. An error says the status and the
//! issuer's error code (letters and underscores only), never a body.
use super::{b64, jwt};
use crate::provider::Secret;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;

const SCOPE: &str = "openid profile email offline_access";

#[derive(Clone, Debug)]
pub struct Config {
    pub issuer: String,
    pub client_id: String,
}

/// What the issuer gave for a code or a refresh token.
pub struct Tokens {
    pub id_token: Secret,
    pub refresh: Option<Secret>,
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

/// `n` random bytes from the operating system.
pub fn random(n: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut bytes = vec![0u8; n];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .ok()
        .ok_or_else(|| "no source of randomness for the sign-in".to_owned())?;
    Ok(bytes)
}

impl Pkce {
    pub fn new() -> Result<Self, String> {
        let verifier = b64::encode(&random(32)?);
        let challenge = b64::encode(&Sha256::digest(verifier.as_bytes()));
        Ok(Pkce {
            verifier,
            challenge,
        })
    }
}

/// A random state, 128 bits.
pub fn state() -> Result<String, String> {
    random(16).map(|bytes| b64::encode(&bytes))
}

pub fn percent(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

impl Config {
    /// The issuer is `https`, or `http` on this machine (tests).
    pub fn check(&self) -> Result<(), String> {
        let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"];
        if self.issuer.starts_with("https://") || local.iter().any(|p| self.issuer.starts_with(p)) {
            Ok(())
        } else {
            Err("the OAuth issuer must be https (http only for this machine)".into())
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.issuer.trim_end_matches('/'))
    }

    pub fn authorize_url(&self, redirect: &str, pkce: &Pkce, state: &str) -> String {
        let query = [
            ("response_type", "code"),
            ("client_id", self.client_id.as_str()),
            ("redirect_uri", redirect),
            ("scope", SCOPE),
            ("code_challenge", pkce.challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", state),
            ("id_token_add_organizations", "true"),
            ("originator", "writfold"),
        ];
        let query: Vec<String> = (query.iter())
            .map(|(k, v)| format!("{k}={}", percent(v)))
            .collect();
        format!("{}?{}", self.url("/oauth/authorize"), query.join("&"))
    }

    /// Exchange an authorization code.
    pub fn exchange_code(
        &self,
        code: &str,
        redirect: &str,
        verifier: &str,
    ) -> Result<Tokens, String> {
        let body = self.token(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect),
            ("client_id", &self.client_id),
            ("code_verifier", verifier),
        ])?;
        tokens(&body)
    }

    /// Renew with a refresh token.
    pub fn refresh(&self, refresh: &str) -> Result<Tokens, String> {
        let body = self.token(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("client_id", &self.client_id),
        ])?;
        tokens(&body)
    }

    /// An API key for the account the id token names.
    pub fn mint_key(&self, id_token: &str) -> Result<Secret, String> {
        let body = self
            .token(&[
                (
                    "grant_type",
                    "urn:ietf:params:oauth:grant-type:token-exchange",
                ),
                ("client_id", &self.client_id),
                ("requested_token", "openai-api-key"),
                ("subject_token", id_token),
                (
                    "subject_token_type",
                    "urn:ietf:params:oauth:token-type:id_token",
                ),
            ])
            .map_err(|why| format!("{why}; this account may have no API access, use an API key"))?;
        let key = body.get("access_token").and_then(Value::as_str);
        key.ok_or_else(|| "the issuer gave no API key".to_owned())
            .and_then(|key| Secret::new(key.to_owned()))
    }

    fn token(&self, fields: &[(&str, &str)]) -> Result<Value, String> {
        self.check()?;
        let url = self.url("/oauth/token");
        match agent().post(&url).send_form(fields) {
            Ok(reply) => read(reply),
            Err(why) => Err(failure(why)),
        }
    }

    /// A JSON POST (the device flow's two calls): the status and the body.
    pub fn post_json(&self, path: &str, body: &Value) -> Result<(u16, Value), String> {
        self.check()?;
        let sent = agent()
            .post(&self.url(path))
            .set("Content-Type", "application/json")
            .send_string(&body.to_string());
        match sent {
            Ok(reply) => {
                let status = reply.status();
                read(reply).map(|value| (status, value))
            }
            Err(ureq::Error::Status(status, _)) => Ok((status, Value::Null)),
            Err(why) => Err(failure(why)),
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(30))
        .build()
}

fn read(reply: ureq::Response) -> Result<Value, String> {
    use std::io::Read;
    let mut text = String::new();
    reply
        .into_reader()
        .take(1 << 20)
        .read_to_string(&mut text)
        .ok()
        .ok_or_else(|| "the issuer's answer could not be read".to_owned())?;
    serde_json::from_str(&text)
        .ok()
        .ok_or_else(|| "the issuer's answer was not JSON".to_owned())
}

fn failure(why: ureq::Error) -> String {
    match why {
        ureq::Error::Status(status, reply) => {
            let code = read(reply)
                .ok()
                .and_then(|body| body.get("error")?.as_str().map(str::to_owned))
                .filter(|code| {
                    code.len() < 40 && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                });
            match code {
                Some(code) => format!("the issuer refused ({status}, {code})"),
                None => format!("the issuer refused ({status})"),
            }
        }
        ureq::Error::Transport(_) => "the issuer could not be reached".to_owned(),
    }
}

fn tokens(body: &Value) -> Result<Tokens, String> {
    let secret = |name: &str| {
        let text = body.get(name)?.as_str()?;
        Secret::new(text.to_owned()).ok()
    };
    let id_token = secret("id_token").ok_or_else(|| "the issuer gave no id token".to_owned())?;
    Ok(Tokens {
        id_token,
        refresh: secret("refresh_token"),
    })
}

/// When an id token expires, and whose it is.
pub fn identity(id_token: &Secret, now: u64) -> (u64, Option<String>) {
    let claims = jwt::claims(id_token.reveal());
    let expires = claims.as_ref().and_then(jwt::expiry);
    (
        expires.unwrap_or(now + 3600),
        claims.as_ref().and_then(jwt::account),
    )
}
