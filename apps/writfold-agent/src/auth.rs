//! Signing in (RFC 2026-12-19-harness-login): where a request's key comes
//! from. The environment's key first, then the credential `/login` stored;
//! a ChatGPT sign-in is renewed when it is about to expire. A provider is a
//! row of [`crate::providers`] and one adapter; there is one row, OpenAI.
//! A secret is a `Secret` everywhere here: it prints as nothing.
use crate::provider::Secret;
use credential::Credential;
use flow::Known;
use oauth::Config;
use std::path::PathBuf;
use std::sync::Arc;
use store::Store;

pub mod b64;
pub mod browser;
pub mod callback;
pub mod check;
pub mod cli;
pub mod credential;
pub mod decide;
pub mod flow;
pub mod jwt;
pub mod oauth;
pub mod store;

#[cfg(test)]
pub(crate) mod tests;

pub use crate::providers::{OPENAI, PROVIDERS, Provider, USAGE};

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

    /// The same file and environment, for another row of the table: what it
    /// signs in or out touches no other row's credential.
    pub fn of(&self, provider: Provider) -> Self {
        Source {
            provider,
            ..self.clone()
        }
    }

    /// The environment's value of `name`, when it is set to something.
    pub fn var(&self, name: &str) -> Option<String> {
        (self.env)(name)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    }

    /// Where requests go: the address the operator's environment names, else
    /// the stored credential's pinned place/endpoint (when no environment key
    /// overrides it), else the row's own.
    pub fn base(&self) -> String {
        if let Some(named) = self.var(self.provider.base_var) {
            return named;
        }
        if self.env_key().is_none()
            && let Some(pinned) = self.stored().and_then(|c| c.base().map(str::to_owned))
        {
            return pinned;
        }
        self.provider.base.to_owned()
    }

    /// Whether the active credential is a plan-backed API key (e.g. Z.ai GLM
    /// Coding Plan). Always false when an environment key overrides it.
    pub fn is_plan_key(&self) -> bool {
        self.env_key().is_none()
            && self.store.as_ref().is_some_and(|store| {
                matches!(
                    store.load(self.provider.id),
                    Ok(Some(Credential::ApiKey { plan: true, .. }))
                )
            })
    }

    /// The credential file's place, as the operator is told it.
    pub fn file_path(&self) -> Option<String> {
        self.store.as_ref().map(Store::shown)
    }

    /// What is stored for the row, if it can be read.
    pub fn stored(&self) -> Option<Credential> {
        self.store.as_ref()?.load(self.provider.id).ok().flatten()
    }

    /// What the last check of the stored sign-in came to.
    pub fn checked(&self) -> Option<store::Check> {
        self.store.as_ref()?.check(self.provider.id).ok().flatten()
    }

    /// Keep what a check came to.
    pub fn keep_check(&self, check: Option<store::Check>) -> Result<(), String> {
        self.file()?.set_check(self.provider.id, check)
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

    /// The issuer a ChatGPT sign-in goes to.
    pub fn oauth(&self) -> Result<Config, String> {
        let row = self
            .provider
            .oauth
            .ok_or("this provider has no ChatGPT sign-in")?;
        let issuer = (self.env)(row.issuer_var)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| row.issuer.to_owned());
        let config = Config { issuer };
        config.check()?;
        Ok(config)
    }

    /// What this installation already is to the issuer.
    pub fn known(&self) -> Result<Known, String> {
        let file = self.file()?;
        Ok(Known {
            host: file.host()?,
            client: file.client(self.provider.id)?,
        })
    }

    /// Whether requests use the operator's ChatGPT plan: no key in the
    /// environment, and a ChatGPT sign-in stored.
    /// Requests carry an API key: the environment's, or a stored one.
    pub fn keyed(&self) -> bool {
        self.env_key().is_some()
            || self.store.as_ref().is_some_and(|store| {
                matches!(
                    store.load(self.provider.id),
                    Ok(Some(Credential::ApiKey { .. }))
                )
            })
    }

    /// No key in the environment and nothing stored. A file that cannot be
    /// read says so itself, so it does not count.
    pub fn signed_out(&self) -> bool {
        let stored = self.store.as_ref().map(|s| s.load(self.provider.id));
        self.env_key().is_none() && matches!(stored, None | Some(Ok(None)))
    }

    pub fn plan(&self) -> bool {
        self.env_key().is_none()
            && self.store.as_ref().is_some_and(|store| {
                matches!(
                    store.load(self.provider.id),
                    Ok(Some(Credential::Chatgpt { .. }))
                )
            })
    }

    fn file(&self) -> Result<&Store, String> {
        let store = self
            .store
            .as_ref()
            .ok_or("no place for the credential: set HOME or XDG_CONFIG_HOME")?;
        store.outside(self.project.as_deref())?;
        Ok(store)
    }

    /// The address of the signed-in ChatGPT account, to set beside Codex's
    /// (#1115). No log or journal gets it.
    pub fn address(&self) -> Option<String> {
        match self.store.as_ref()?.load(self.provider.id).ok()?? {
            Credential::ApiKey { .. } => None,
            Credential::Chatgpt { client, .. } => client.label,
        }
    }

    /// What tells one account from another: the key, or the issuer's name
    /// for the signed-in account, which a renewed token keeps. It is never
    /// written down, only digested with what it made (#912).
    pub fn account(&self) -> Option<String> {
        if let Some(key) = self.env_key() {
            return Some(key);
        }
        match self.store.as_ref()?.load(self.provider.id).ok()?? {
            Credential::ApiKey { key, .. } => Some(key.reveal().to_owned()),
            Credential::Chatgpt { client, .. } => Some(client.subject),
        }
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
            (decide::Pick::Refresh, ..) => self.renew(),
            _ => Err(format!(
                "{} is not set and no one is signed in; run `writfold login` or type /login",
                self.provider.env
            )),
        }
    }

    /// Renew the stored sign-in, one session at a time: a session that
    /// waited finds the credential the other one stored, and uses it.
    fn renew(&self) -> Result<Secret, String> {
        let (config, store, id) = (self.oauth()?, self.file()?, self.provider.id);
        store.locked(|| {
            let again = "sign in again with /login";
            let Some(found) = store.load(id)? else {
                return Err(format!("the sign-in was removed; {again}"));
            };
            let now = (self.clock)();
            if decide::pick(false, found.stored(), now) == decide::Pick::Stored {
                return Ok(found.key().clone());
            }
            match flow::refresh(&config, &found, now) {
                Ok(renewed) => {
                    store.save_held(id, &renewed)?;
                    Ok(renewed.key().clone())
                }
                Err(why) if why.is_final() => {
                    store.remove_held(id)?;
                    // `/login` says so until the operator signs in again.
                    store.set_check_held(id, Some(store::Check::ended(now)))?;
                    Err(format!("the ChatGPT sign-in has ended; {again}"))
                }
                Err(why) => Err(format!(
                    "the ChatGPT sign-in could not be renewed: {}",
                    why.said
                )),
            }
        })
    }

    /// Store a pasted API key.
    pub fn sign_in_key(&self, text: &str) -> Result<(), String> {
        self.sign_in_key_at(text, None, false)
    }

    /// Store a pasted API key pinned to `base` and `plan`.
    pub fn sign_in_key_at(
        &self,
        text: &str,
        base: Option<String>,
        plan: bool,
    ) -> Result<(), String> {
        let key = Secret::new(text.trim().to_owned())?;
        let base = base.filter(|b| !b.is_empty());
        self.file()?
            .save(self.provider.id, &Credential::api_key_at(key, base, plan))
    }

    /// Store a finished ChatGPT sign-in.
    pub fn sign_in(&self, credential: &Credential) -> Result<(), String> {
        self.file()?.save(self.provider.id, credential)
    }

    /// Keep the registration of a sign-in that did not allow plan use.
    pub fn keep_client(&self, client: &credential::Client) -> Result<(), String> {
        self.file()?.save_client(self.provider.id, client)
    }

    /// Remove the stored credential, ending a ChatGPT session at the issuer
    /// first; what was done, in one line, and whether there was one.
    pub fn sign_out(&self) -> Result<(bool, String), String> {
        let Some(store) = &self.store else {
            return Ok((false, "no stored credential to remove".into()));
        };
        let ended = match store.load(self.provider.id) {
            Ok(Some(Credential::Chatgpt {
                refresh: Some(token),
                client,
                ..
            })) => Some(
                self.oauth()
                    .and_then(|config| config.revoke(token.reveal(), &client.id)),
            ),
            _ => None,
        };
        let had = store.remove(self.provider.id)?;
        Ok((
            had,
            match (had, ended) {
                (false, _) => "no stored credential to remove".to_owned(),
                (true, Some(Err(why))) => format!(
                    "signed out here, but ChatGPT did not confirm it ({why}); you can disconnect Writfold at {USAGE}"
                ),
                (true, _) => "signed out: the stored credential is removed".to_owned(),
            },
        ))
    }

    /// Forget this installation's registration, so the next sign-in may be
    /// another account.
    pub fn forget(&self) -> Result<bool, String> {
        match &self.store {
            Some(store) => store.forget(self.provider.id),
            None => Ok(false),
        }
    }

    /// One line for `/status`: who, how, until when. Never a secret.
    pub fn status(&self) -> String {
        self.status_with(true)
    }

    /// Same as [`Self::status`]; when `show_account` is false (`[screen] account = false`,
    /// #921), a ChatGPT account address is omitted and shown as `signed in` only.
    pub fn status_with(&self, show_account: bool) -> String {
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
            Some(Credential::ApiKey { plan: true, .. }) => {
                let plan_name = self
                    .provider
                    .sign_ins
                    .iter()
                    .find(|way| way.plan_key)
                    .map_or("plan", |way| way.name);
                format!("{name}: signed in with a stored {plan_name} key")
            }
            Some(Credential::ApiKey { base: Some(at), .. })
                if self.provider.sign_ins.iter().any(|w| w.places.len() > 1) =>
            {
                let host = at
                    .split_once("://")
                    .map_or(at.as_str(), |(_, rest)| rest)
                    .split('/')
                    .next()
                    .unwrap_or(at.as_str());
                format!("{name}: signed in with a stored API key ({host})")
            }
            Some(Credential::ApiKey { .. }) => format!("{name}: signed in with a stored API key"),
            Some(Credential::Chatgpt { client, .. }) => {
                if !show_account {
                    return format!("{name}: signed in");
                }
                format!(
                    "{name}: Using ChatGPT plan as {} · see and limit its use at {USAGE}",
                    client.label.as_deref().unwrap_or("your account")
                )
            }
        }
    }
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
