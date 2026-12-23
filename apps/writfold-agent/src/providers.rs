//! The one table of providers (#1119, RFC
//! 2026-12-23-models-from-several-providers): what each provider and model
//! is. There is one row, OpenAI. Every request's credential is put on by
//! [`key`], and nowhere else.

pub mod key;
pub mod models;

#[cfg(test)]
mod tests;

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
};

/// The providers `/login` lists.
pub const PROVIDERS: &[Provider] = &[OPENAI];

/// Where the operator sees and limits what an app may use of their plan.
pub const USAGE: &str = "https://chatgpt.com/settings/usage";
