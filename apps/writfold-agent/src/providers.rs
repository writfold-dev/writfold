//! The one table of providers (#1119, #1122, #1123, RFC
//! 2026-12-23-models-from-several-providers): what each provider and model
//! is. Every request's credential is put on by [`key`], and nowhere else.

pub mod key;
pub mod models;
pub mod reported;

#[cfg(test)]
mod tests;

use writfold_harness::names;

/// Which wire protocol a provider's model requests speak.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Wire {
    /// OpenAI Responses API (`POST {base}/responses`).
    Responses,
    /// OpenAI-compatible Chat Completions streaming API (`POST {base}/chat/completions`).
    Chat,
}

impl Wire {
    /// Endpoint path suffix appended to the provider's base URL.
    pub const fn path(self) -> &'static str {
        match self {
            Wire::Responses => "/responses",
            Wire::Chat => "/chat/completions",
        }
    }
}

/// The providers' ids, as names are read among them.
pub fn ids() -> Vec<String> {
    PROVIDERS.iter().map(|row| row.id.to_owned()).collect()
}

/// Look up a provider row by its id (`openai`, `kimi`, `zai`).
pub fn by_id(id: &str) -> Option<Provider> {
    PROVIDERS
        .iter()
        .find(|row| row.id.eq_ignore_ascii_case(id))
        .copied()
}

/// Resolve the provider for an optional `--model` flag and a model name (`provider/id` or bare).
pub fn for_model(provider_flag: Option<&str>, model_id: &str) -> Provider {
    if let Some(row) = provider_flag.and_then(by_id) {
        return row;
    }
    if let Some((prefix, _)) = model_id.split_once('/')
        && let Some(row) = by_id(prefix)
    {
        return row;
    }
    OPENAI
}

/// The id a request names: the second part of the name shown (#1118).
pub fn wire(name: &str) -> String {
    names::read(name, &ids(), OPENAI.id).1
}

/// The name in full, reading a bare name against the default provider (`openai`).
pub fn full(name: &str) -> String {
    names::full(name, &ids(), OPENAI.id)
}

/// The name as a screen shows it, reading a bare name against `openai`.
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
    /// Whether this pasted-key sign-in represents a subscription plan (e.g. GLM Coding Plan).
    pub plan_key: bool,
}

/// One provider: data, and nothing the engine sees.
#[derive(Clone, Copy, Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    /// Wire protocol spoken by this provider's model requests.
    pub wire: Wire,
    /// Whether reasoning output from this provider is sent back to it on the next turn.
    /// Reasoning is NEVER sent to another provider.
    pub keeps: bool,
    /// The environment variable that holds its API key.
    pub env: &'static str,
    /// Where its requests go, without a trailing slash. Its origin is the
    /// only one a sign-in of this row is sent to (`key`), unless a place was chosen.
    pub base: &'static str,
    /// The environment variable by which the operator names another
    /// address (a gateway). No file can.
    pub base_var: &'static str,
    pub oauth: Option<OauthRow>,
    /// Where the operator sees their usage and limits.
    pub usage_page: &'static str,
    /// The ways in that work, the first offered first.
    pub sign_ins: &'static [SignIn],
    /// The error codes under which a 401 says a key lacks a permission, not
    /// that it is wrong: `/login` then asks whether to keep it.
    pub scope_codes: &'static [&'static str],
}

/// Where the operator sees and limits what an app may use of their ChatGPT plan.
pub const USAGE: &str = "https://chatgpt.com/settings/usage";

/// Kimi Code Console address.
pub const KIMI_CONSOLE: &str = "https://www.kimi.ai/code/console";

/// Kimi Code endpoints: outside China (default) and China.
pub const KIMI_BASE_OUTSIDE: &str = "https://api.kimi.ai/coding/v1";
pub const KIMI_BASE_CHINA: &str = "https://api.kimi.com/coding/v1";

/// Z.ai endpoints: pay-as-you-go and GLM Coding Plan (not interchangeable).
pub const ZAI_BASE_PAYG: &str = "https://api.z.ai/api/paas/v4";
pub const ZAI_BASE_PLAN: &str = "https://api.z.ai/api/coding/paas/v4";
pub const ZAI_KEY_GUIDE: &str = "https://docs.z.ai/devpack/notice/api-key-management";
pub const ZAI_PLAN_KEYS: &str = "https://z.ai/manage-apikey/apikey-list";
pub const ZAI_USAGE_POLICY: &str = "https://docs.z.ai/devpack/usage-policy";

pub const OPENAI: Provider = Provider {
    id: "openai",
    name: "OpenAI",
    wire: Wire::Responses,
    keeps: true,
    env: "OPENAI_API_KEY",
    base: "https://api.openai.com/v1",
    base_var: "OPENAI_BASE_URL",
    oauth: Some(OauthRow {
        issuer: "https://auth.openai.com",
        issuer_var: "WRITFOLD_OPENAI_OAUTH_ISSUER",
    }),
    usage_page: USAGE,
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
            plan_key: false,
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
            plan_key: false,
        },
    ],
    // `missing_scope` is what restricted keys are reported to get. It is not
    // documented: https://developers.openai.com/api/docs/guides/error-codes
    // (read 23 December 2026) lists a key without the endpoint's permissions
    // under 401 and names no code.
    scope_codes: &["missing_scope"],
};

pub const KIMI: Provider = Provider {
    id: "kimi",
    name: "Kimi Code",
    wire: Wire::Chat,
    keeps: true,
    env: "KIMI_API_KEY",
    base: KIMI_BASE_OUTSIDE,
    base_var: "KIMI_BASE_URL",
    oauth: None,
    usage_page: KIMI_CONSOLE,
    sign_ins: &[SignIn {
        kind: Kind::Key,
        name: "key",
        label: "Paste an API key",
        note: "a key from the Kimi Code Console",
        page: Some(KIMI_CONSOLE),
        places: &[
            (KIMI_BASE_OUTSIDE, "outside China"),
            (KIMI_BASE_CHINA, "China"),
        ],
        notice: None,
        said: Some("Writfold says it is Writfold in every request. Kimi's rules ask for that."),
        plan_key: false,
    }],
    scope_codes: &[],
};

pub const ZAI: Provider = Provider {
    id: "zai",
    name: "Z.ai (GLM)",
    wire: Wire::Chat,
    keeps: false,
    env: "ZAI_API_KEY",
    base: ZAI_BASE_PAYG,
    base_var: "ZAI_BASE_URL",
    oauth: None,
    usage_page: ZAI_KEY_GUIDE,
    sign_ins: &[
        SignIn {
            kind: Kind::Key,
            name: "API key",
            label: "Paste an API key",
            note: "pay as you go",
            page: Some(ZAI_KEY_GUIDE),
            places: &[(ZAI_BASE_PAYG, "pay as you go")],
            notice: None,
            said: Some(
                "Pay-as-you-go keys use api.z.ai/api/paas/v4 and are not interchangeable with GLM Coding Plan keys.",
            ),
            plan_key: false,
        },
        SignIn {
            kind: Kind::Key,
            name: "GLM Coding Plan",
            label: "Paste a GLM Coding Plan key",
            note: "a note comes first",
            page: Some(ZAI_PLAN_KEYS),
            places: &[(ZAI_BASE_PLAN, "GLM Coding Plan")],
            notice: Some(Notice {
                lines: &[
                    "Z.ai limits the Coding Plan to the tools it lists. Writfold is not on that list, and Z.ai says use in other tools may restrict the plan's benefits.",
                    "It is your account and your decision.",
                ],
                page: ZAI_USAGE_POLICY,
                instead: Some(0),
            }),
            said: Some(
                "Writfold says it is Writfold in every request and never names itself as a listed tool.",
            ),
            plan_key: true,
        },
    ],
    scope_codes: &[],
};

/// Ensure a Z.ai GLM Coding Plan key is never sent to the pay-as-you-go
/// endpoint, nor a pay-as-you-go key to the coding plan endpoint (#1123).
pub fn check_zai_base(base: &str, plan_key: bool) -> Result<(), String> {
    let trimmed = base.trim_end_matches('/');
    if plan_key && trimmed == ZAI_BASE_PAYG {
        return Err(
            "a GLM Coding Plan key cannot be sent to the pay-as-you-go address: nothing was sent"
                .to_owned(),
        );
    }
    if !plan_key && trimmed == ZAI_BASE_PLAN {
        return Err(
            "a pay-as-you-go key cannot be sent to the GLM Coding Plan address: nothing was sent"
                .to_owned(),
        );
    }
    Ok(())
}

/// The providers `/login` lists.
pub const PROVIDERS: &[Provider] = &[OPENAI, KIMI, ZAI];
