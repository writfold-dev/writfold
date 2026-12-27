//! The one table of providers (#1119, RFC
//! 2026-12-23-models-from-several-providers): what each provider and model
//! is. There is one row, OpenAI. Every request's credential is put on by
//! [`key`], and nowhere else.

pub mod key;
pub mod models;
#[cfg(test)]
pub mod unoffered;
pub mod wire;

#[cfg(test)]
mod tests;

use writfold_harness::names;

/// The providers' ids, as names are read among them.
pub fn ids() -> Vec<String> {
    PROVIDERS.iter().map(|row| row.id.to_owned()).collect()
}

// The session's provider is the one row there is: the functions below read a
// bare name as its.

/// The id a request names: the second part of the name shown (#1118).
pub fn wire(name: &str) -> String {
    names::read(name, &ids(), OPENAI.id).1
}

/// The name in full.
pub fn full(name: &str) -> String {
    names::full(name, &ids(), OPENAI.id)
}

/// The name as a screen shows it.
pub fn short(name: &str) -> String {
    names::short(name, &ids(), OPENAI.id)
}

/// How a provider can be signed in to.
#[derive(Clone, Copy, Debug)]
pub struct OauthRow {
    pub issuer: &'static str,
    pub issuer_var: &'static str,
}

/// One provider: data, and nothing the engine sees.
#[derive(Clone, Copy, Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    /// The environment variable that holds its API key.
    pub env: &'static str,
    /// Where its requests go, without a trailing slash. Its origin is the
    /// only one a sign-in of this row is sent to (`key`).
    pub base: &'static str,
    /// The environment variable by which the operator names another
    /// address (a gateway). No file can.
    pub base_var: &'static str,
    pub oauth: Option<OauthRow>,
    /// The form of its requests and streams.
    pub wire: wire::Wire,
}

pub const OPENAI: Provider = Provider {
    id: "openai",
    name: "OpenAI",
    env: "OPENAI_API_KEY",
    base: "https://api.openai.com/v1",
    base_var: "OPENAI_BASE_URL",
    oauth: Some(OauthRow {
        issuer: "https://auth.openai.com",
        issuer_var: "WRITFOLD_OPENAI_OAUTH_ISSUER",
    }),
    wire: wire::Wire::Responses,
};

/// The providers `/login` lists.
pub const PROVIDERS: &[Provider] = &[OPENAI];

/// Where the operator sees and limits what an app may use of their plan.
pub const USAGE: &str = "https://chatgpt.com/settings/usage";
