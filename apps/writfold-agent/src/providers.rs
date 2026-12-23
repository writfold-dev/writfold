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

/// How a way in signs in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// In the browser, at the row's issuer.
    Browser,
    /// A pasted key.
    Key,
}

/// What a provider says of a sign-in, shown before it is taken.
#[derive(Clone, Copy, Debug)]
pub struct Notice {
    pub lines: &'static [&'static str],
    pub page: &'static str,
    /// The way offered in this one's place.
    pub instead: Option<usize>,
}

/// One way to sign in to a provider, as `/login` offers it.
#[derive(Clone, Copy, Debug)]
pub struct SignIn {
    pub kind: Kind,
    /// Its name in the breadcrumb and in the row of the list.
    pub name: &'static str,
    /// The words of its button, and those beside them.
    pub label: &'static str,
    pub note: &'static str,
    /// Where a key is made.
    pub page: Option<&'static str>,
    /// The addresses an account may be at, each with what says which; none
    /// where the row's `base` is the only one. A request goes to one of them
    /// only if [`key::Held::of`] is given it.
    pub places: &'static [(&'static str, &'static str)],
    pub notice: Option<Notice>,
    /// What else is said where the key is typed.
    pub said: Option<&'static str>,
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
    /// The ways in that work, the first offered first.
    pub sign_ins: &'static [SignIn],
    /// The error codes under which a 401 says a key lacks a permission, not
    /// that it is wrong: `/login` then asks whether to keep it.
    pub scope_codes: &'static [&'static str],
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
    sign_ins: &[
        SignIn {
            kind: Kind::Browser,
            name: "ChatGPT plan",
            label: "Continue with ChatGPT",
            note: "your plan · opens your browser",
            page: None,
            places: &[],
            notice: None,
            said: None,
        },
        SignIn {
            kind: Kind::Key,
            name: "key",
            label: "Paste an API key",
            note: "pay as you go",
            page: Some("https://platform.openai.com/api-keys"),
            places: &[],
            notice: None,
            said: None,
        },
    ],
    // `missing_scope` is what restricted keys are reported to get. It is not
    // documented: https://developers.openai.com/api/docs/guides/error-codes
    // (read 23 December 2026) lists a key without the endpoint's permissions
    // under 401 and names no code.
    scope_codes: &["missing_scope"],
    wire: wire::Wire::Responses,
};

/// The providers `/login` lists.
pub const PROVIDERS: &[Provider] = &[OPENAI];

/// Where the operator sees and limits what an app may use of their plan.
pub const USAGE: &str = "https://chatgpt.com/settings/usage";
