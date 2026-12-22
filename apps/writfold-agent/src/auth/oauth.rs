//! The OAuth requests of "Sign in with ChatGPT" for open-source apps
//! (developers.openai.com/siwc/token-sharing-open-source), over `ureq`: the
//! authorize URL, the code exchange, refresh and revocation. There is no
//! client secret and no client ID to ship: the first sign-in registers this
//! installation and is given its own. An error says the status and the
//! issuer's error code (letters and underscores only), never a body.
use super::{b64, jwt};
use crate::provider::Secret;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;

/// The API the access token is for.
pub const RESOURCE: &str = "https://api.openai.com/v1";
/// The scope that lets requests use the operator's ChatGPT plan.
pub const PLAN: &str = "chatgpt.tokens.use.direct";
const SCOPE: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// The entry point of a first registration; never saved, never exchanged.
const REGISTER: &str = "dynamic_agent_client";
const NAME: &str = "Writfold";

#[derive(Clone, Debug)]
pub struct Config {
    pub issuer: String,
}

/// Why the issuer gave nothing: its code, when it named one, and the line
/// the operator is shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refused {
    pub code: Option<String>,
    pub said: String,
}

impl Refused {
    fn new(said: String) -> Self {
        Refused { code: None, said }
    }

    /// Whether the refresh token itself is finished, so only a new sign-in helps.
    pub fn is_final(&self) -> bool {
        self.code.as_deref().is_some_and(|code| {
            [
                "invalid_grant",
                "invalid_refresh_token",
                "token_expired",
                "refresh_token_expired",
                "refresh_token_invalidated",
                "refresh_token_reused",
            ]
            .contains(&code)
        })
    }
}

impl From<Refused> for String {
    fn from(why: Refused) -> Self {
        why.said
    }
}

/// What the issuer gave for a code or a refresh token.
pub struct Tokens {
    pub access: Secret,
    pub refresh: Option<Secret>,
    pub id_token: Option<Secret>,
    /// Seconds the access token is good for.
    pub lasts: u64,
    pub scopes: Vec<String>,
}

/// The issuer's published addresses, each under the issuer itself.
pub struct Published {
    pub jwks: String,
    pub revoke: String,
}

/// One browser sign-in: fresh values, and the client it is for.
pub struct Attempt {
    pub redirect: String,
    pub verifier: String,
    pub challenge: String,
    pub state: String,
    pub nonce: String,
    /// This installation's identifier: opaque, and never proof of anything.
    pub host: String,
    /// The client issued by an earlier sign-in; none registers one.
    pub client: Option<String>,
    /// The operator declined plan use before: ask again.
    pub consent: bool,
}

/// `n` random bytes from the operating system.
pub fn random(n: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut bytes = vec![0u8; n];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|why| format!("no source of randomness for the sign-in: {why}"))?;
    Ok(bytes)
}

/// A random URL-safe word of `n` bytes.
pub fn word(n: usize) -> Result<String, String> {
    random(n).map(|bytes| b64::encode(&bytes))
}

/// A new identifier for this installation: a random UUID as a URN.
pub fn host_id() -> Result<String, String> {
    let bytes = random(16)?;
    let mut hex: Vec<char> = bytes
        .iter()
        .flat_map(|byte| format!("{byte:02x}").chars().collect::<Vec<_>>())
        .collect();
    // Version 4, variant 1 (RFC 9562).
    if let Some(version) = hex.get_mut(12) {
        *version = '4';
    }
    if let Some(variant) = hex.get_mut(16) {
        *variant = match *variant {
            '0'..='3' => '8',
            '4'..='7' => '9',
            '8'..='b' => 'a',
            _ => 'b',
        };
    }
    let mut out = String::from("urn:uuid:");
    for (at, digit) in hex.into_iter().enumerate() {
        if [8, 12, 16, 20].contains(&at) {
            out.push('-');
        }
        out.push(digit);
    }
    Ok(out)
}

impl Attempt {
    pub fn new(
        redirect: String,
        host: String,
        (client, consent): (Option<String>, bool),
    ) -> Result<Self, String> {
        let verifier = word(32)?;
        Ok(Attempt {
            redirect,
            challenge: b64::encode(&Sha256::digest(verifier.as_bytes())),
            verifier,
            state: word(16)?,
            nonce: word(16)?,
            host,
            client,
            consent,
        })
    }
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

    pub fn authorize_url(&self, attempt: &Attempt) -> String {
        let mut query = vec![
            ("client_id", attempt.client.as_deref().unwrap_or(REGISTER)),
            ("ext_agent_host_id", attempt.host.as_str()),
            ("response_type", "code"),
            ("redirect_uri", attempt.redirect.as_str()),
            ("scope", SCOPE),
            ("resource", RESOURCE),
            ("state", attempt.state.as_str()),
            ("nonce", attempt.nonce.as_str()),
            ("code_challenge_method", "S256"),
            ("code_challenge", attempt.challenge.as_str()),
        ];
        if attempt.client.is_none() {
            query.push(("agent_name_hint", NAME));
        }
        if attempt.consent {
            query.push(("prompt", "consent"));
        }
        let query: Vec<String> = (query.iter())
            .map(|(k, v)| format!("{k}={}", percent(v)))
            .collect();
        format!(
            "{}?{}",
            self.url("/api/accounts/authorize"),
            query.join("&")
        )
    }

    /// Exchange an authorization code, as the client `client`.
    pub fn exchange_code(
        &self,
        code: &str,
        client: &str,
        attempt: &Attempt,
    ) -> Result<Tokens, Refused> {
        self.token(&[
            ("grant_type", "authorization_code"),
            ("client_id", client),
            ("code", code),
            ("code_verifier", &attempt.verifier),
            ("redirect_uri", &attempt.redirect),
            ("resource", RESOURCE),
        ])
    }

    /// Renew with a refresh token. The issuer replaces it.
    pub fn refresh(&self, refresh: &str, client: &str) -> Result<Tokens, Refused> {
        self.token(&[
            ("grant_type", "refresh_token"),
            ("client_id", client),
            ("refresh_token", refresh),
            ("resource", RESOURCE),
        ])
    }

    fn token(&self, fields: &[(&str, &str)]) -> Result<Tokens, Refused> {
        self.check().map_err(Refused::new)?;
        let url = self.url("/api/accounts/oauth/token");
        let reply = agent(30).post(&url).send_form(fields).map_err(failure)?;
        tokens(&read(reply).map_err(Refused::new)?).map_err(Refused::new)
    }

    /// The issuer's published addresses. One that is not under the issuer
    /// is refused: a token is sent nowhere else.
    pub fn published(&self) -> Result<Published, String> {
        self.check()?;
        let found = self.get(&self.url("/.well-known/openid-configuration"))?;
        let under = format!("{}/", self.issuer.trim_end_matches('/'));
        let address = |name: &str| {
            found
                .get(name)
                .and_then(Value::as_str)
                .filter(|url| url.starts_with(&under))
                .map(str::to_owned)
                .ok_or_else(|| format!("the issuer publishes no usable {name}"))
        };
        Ok(Published {
            jwks: address("jwks_uri")?,
            revoke: address("revocation_endpoint")?,
        })
    }

    pub fn get(&self, url: &str) -> Result<Value, String> {
        let reply = agent(30).get(url).call().map_err(failure)?;
        read(reply)
    }

    /// End the renewable session at the issuer.
    pub fn revoke(&self, refresh: &str, client: &str) -> Result<(), String> {
        let at = self.published()?.revoke;
        let fields = [
            ("token", refresh),
            ("token_type_hint", "refresh_token"),
            ("client_id", client),
        ];
        match agent(10).post(&at).send_form(&fields) {
            Ok(_) => Ok(()),
            Err(why) => Err(failure(why).said),
        }
    }
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(crate::AGENT)
        .redirects(0)
        .timeout(Duration::from_secs(seconds))
        .build()
}

fn read(reply: ureq::Response) -> Result<Value, String> {
    use std::io::Read;
    let mut text = String::new();
    reply
        .into_reader()
        .take(1 << 20)
        .read_to_string(&mut text)
        .map_err(|why| format!("the issuer's answer could not be read: {why}"))?;
    serde_json::from_str(&text).map_err(|why| format!("the issuer's answer was not JSON: {why}"))
}

fn failure(why: ureq::Error) -> Refused {
    match why {
        ureq::Error::Status(status, reply) => {
            let code = read(reply)
                .ok()
                .and_then(|body| {
                    let error = body.get("error")?;
                    let code = error.as_str().or_else(|| error.get("code")?.as_str())?;
                    Some(code.to_owned())
                })
                .filter(|code| {
                    code.len() < 60 && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                });
            let said = match &code {
                Some(code) => format!("the issuer refused ({status}, {code})"),
                None => format!("the issuer refused ({status})"),
            };
            Refused { code, said }
        }
        ureq::Error::Transport(why) => Refused::new(format!(
            "the issuer could not be reached ({:?})",
            why.kind()
        )),
    }
}

fn tokens(body: &Value) -> Result<Tokens, String> {
    let secret = |name: &str| {
        let text = body.get(name)?.as_str()?;
        Secret::new(text.to_owned()).ok()
    };
    let scopes = body.get("scope").and_then(Value::as_str).unwrap_or("");
    Ok(Tokens {
        access: secret("access_token").ok_or("the issuer gave no access token")?,
        refresh: secret("refresh_token"),
        id_token: secret("id_token"),
        lasts: body
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(3600),
        scopes: scopes.split_whitespace().map(str::to_owned).collect(),
    })
}

/// Who signed in, from an id token whose signature, issuer, audience,
/// expiry and nonce all hold.
pub fn identity(
    config: &Config,
    token: &Secret,
    (client, nonce, now): (&str, &str, u64),
) -> Result<jwt::Who, String> {
    let keys = config.get(&config.published()?.jwks)?;
    let want = jwt::Want {
        issuer: config.issuer.trim_end_matches('/'),
        client,
        nonce,
        now,
    };
    jwt::verify(token.reveal(), &keys, &want)
}
