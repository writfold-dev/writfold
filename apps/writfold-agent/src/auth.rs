//! Signing in (RFC 2026-12-19-harness-login): where a request's key comes
//! from. The environment's key first, then the credential `/login` stored;
//! a ChatGPT sign-in is renewed when it is about to expire. A provider is a
//! row of data ([`Provider`]) and one adapter; there is one row, OpenAI.
//! A secret is a `Secret` everywhere here: it prints as nothing.
use crate::provider::Secret;
use credential::Credential;
use oauth::Config;
use std::path::PathBuf;
use std::sync::Arc;
use store::Store;

pub mod b64;
pub mod browser;
pub mod callback;
pub mod cli;
pub mod credential;
pub mod decide;
pub mod flow;
pub mod jwt;
pub mod oauth;
pub mod store;

#[cfg(test)]
mod tests;

/// How a provider can be signed in to.
#[derive(Clone, Copy, Debug)]
pub struct OauthRow {
    pub issuer: &'static str,
    pub issuer_var: &'static str,
    pub client_var: &'static str,
}

/// One provider: data, and nothing the engine sees.
#[derive(Clone, Copy, Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    /// The environment variable that holds its API key.
    pub env: &'static str,
    pub oauth: Option<OauthRow>,
}

pub const OPENAI: Provider = Provider {
    id: "openai",
    name: "OpenAI",
    env: "OPENAI_API_KEY",
    oauth: Some(OauthRow {
        issuer: "https://auth.openai.com",
        issuer_var: "WRITFOLD_OPENAI_OAUTH_ISSUER",
        client_var: "WRITFOLD_OPENAI_OAUTH_CLIENT_ID",
    }),
};

/// The providers `/login` lists.
pub const PROVIDERS: &[Provider] = &[OPENAI];

const OFF: &str = "ChatGPT sign-in is off: Writfold has no OAuth client ID of its own; set \
                   WRITFOLD_OPENAI_OAUTH_CLIENT_ID (docs/rfcs/2026-12-19-harness-login.md)";

type Env = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Where a provider's key comes from, asked at every request.
#[derive(Clone)]
pub struct Source {
    provider: Provider,
    store: Option<Store>,
    env: Env,
    clock: fn() -> u64,
    project: Option<PathBuf>,
}

impl Source {
    /// The process's environment and the standard file; `project` is where
    /// the session works, which the file must not be under.
    pub fn standard(provider: Provider, project: Option<PathBuf>) -> Self {
        Source::with(
            provider,
            Store::standard(),
            Arc::new(|n| std::env::var(n).ok()),
            now,
            project,
        )
    }

    pub fn with(
        provider: Provider,
        store: Option<Store>,
        env: Env,
        clock: fn() -> u64,
        project: Option<PathBuf>,
    ) -> Self {
        Source {
            provider,
            store,
            env,
            clock,
            project,
        }
    }

    pub fn provider(&self) -> &Provider {
        &self.provider
    }

    #[cfg(test)]
    pub fn store(&self) -> Option<&Store> {
        self.store.as_ref()
    }

    fn env_key(&self) -> Option<String> {
        (self.env)(self.provider.env)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    }

    /// The OAuth settings, or why ChatGPT sign-in is off.
    pub fn oauth(&self) -> Result<Config, String> {
        let row = self
            .provider
            .oauth
            .ok_or("this provider has no ChatGPT sign-in")?;
        let var = |name| {
            (self.env)(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let client_id = var(row.client_var).ok_or_else(|| OFF.to_owned())?;
        let issuer = var(row.issuer_var).unwrap_or_else(|| row.issuer.to_owned());
        let config = Config { issuer, client_id };
        config.check()?;
        Ok(config)
    }

    fn file(&self) -> Result<&Store, String> {
        let store = self
            .store
            .as_ref()
            .ok_or("no place for the credential: set HOME or XDG_CONFIG_HOME")?;
        store.outside(self.project.as_deref())?;
        Ok(store)
    }

    /// The key for the next request, renewing a sign-in that is about to end.
    pub fn resolve(&self) -> Result<Secret, String> {
        let env = self.env_key();
        let stored = match (&env, &self.store) {
            (None, Some(store)) => store.load(self.provider.id)?,
            _ => None,
        };
        let known = stored
            .as_ref()
            .map_or(decide::Stored::Nothing, Credential::stored);
        let now = (self.clock)();
        match (decide::pick(env.is_some(), known, now), env, stored) {
            (decide::Pick::Env, Some(text), _) => Secret::new(text),
            (decide::Pick::Stored, _, Some(found)) => Ok(found.key().clone()),
            (decide::Pick::Refresh, _, Some(found)) => {
                let renewed = flow::refresh(&self.oauth()?, &found, now)
                    .map_err(|why| format!("{why}; sign in again with /login"))?;
                self.file()?.save(self.provider.id, &renewed)?;
                Ok(renewed.key().clone())
            }
            _ => Err(format!(
                "{} is not set and no one is signed in; run `writfold-agent login` or type /login",
                self.provider.env
            )),
        }
    }

    /// Store a pasted API key.
    pub fn sign_in_key(&self, text: &str) -> Result<(), String> {
        let key = Secret::new(text.trim().to_owned())?;
        self.file()?
            .save(self.provider.id, &Credential::ApiKey { key })
    }

    /// Store a finished ChatGPT sign-in.
    pub fn sign_in(&self, credential: &Credential) -> Result<(), String> {
        self.file()?.save(self.provider.id, credential)
    }

    /// Remove the stored credential; whether there was one.
    pub fn sign_out(&self) -> Result<bool, String> {
        match &self.store {
            Some(store) => store.remove(self.provider.id),
            None => Ok(false),
        }
    }

    /// One line for `/status`: who, how, until when. Never a secret.
    pub fn status(&self) -> String {
        let name = self.provider.name;
        if self.env_key().is_some() {
            return format!(
                "{name}: signed in with the API key from {} (a stored sign-in is not used while it is set)",
                self.provider.env
            );
        }
        let stored = match self.store.as_ref().map(|s| s.load(self.provider.id)) {
            Some(Ok(found)) => found,
            Some(Err(why)) => return format!("{name}: {why}"),
            None => None,
        };
        match stored {
            None => format!("{name}: not signed in; type /login"),
            Some(Credential::ApiKey { .. }) => format!("{name}: signed in with a stored API key"),
            Some(Credential::Chatgpt {
                expires_at,
                account,
                ..
            }) => format!(
                "{name}: signed in with ChatGPT as {}; {}",
                account.as_deref().unwrap_or("an account"),
                until(expires_at, (self.clock)())
            ),
        }
    }
}

/// How long until `at`, in words.
pub fn until(at: u64, now: u64) -> String {
    if now >= at {
        return "the sign-in has expired and is renewed at the next request".to_owned();
    }
    let left = at - now;
    let (n, unit) = match left {
        0..=119 => (left, "s"),
        120..=7199 => (left / 60, " min"),
        7200..=172_799 => (left / 3600, " h"),
        _ => (left / 86_400, " days"),
    };
    format!("expires in {n}{unit}")
}

/// Text the operator typed that must not be shown: a key, as it travels
/// from the input thread to the file. `Debug` prints nothing of it.
#[derive(Clone, Eq, PartialEq)]
pub struct Hidden(String);

impl std::fmt::Debug for Hidden {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Hidden(..)")
    }
}

impl Hidden {
    pub fn new(text: String) -> Self {
        Hidden(text)
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }
}
