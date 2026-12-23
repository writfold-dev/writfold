//! What OpenAI's Codex CLI answered about a ChatGPT plan (#1114): every part
//! is as it was stated, and a part that was not stated is absent.
use std::fmt;
use writfold_harness::event::Window;

/// The version of Codex whose schema the reader was written against.
pub const READ_AGAINST: &str = "codex-cli 0.174.0";

/// The address of the account Codex is signed in to. It is for comparing and
/// for the screen: no log or journal gets it, so it does not print itself.
#[derive(Clone, Eq, PartialEq)]
pub struct Account(pub String);

impl fmt::Debug for Account {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Account(..)")
    }
}

/// The saved resets of the limit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Saved {
    /// How many there are, above zero.
    pub count: u64,
    /// When the first of the available ones expires, if that was stated.
    pub first_expires: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Credits {
    Unlimited,
    /// The balance in Codex's own words.
    Balance(String),
}

/// What Codex stated.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Asked {
    /// The plan's name as Codex wrote it.
    pub plan: Option<String>,
    pub account: Option<Account>,
    /// The windows of the main limit.
    pub windows: Vec<Window>,
    /// Each further limit's windows, under its name.
    pub more: Vec<(String, Window)>,
    pub saved: Option<Saved>,
    pub credits: Option<Credits>,
}

/// What asking came to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Answer {
    Stated(Box<Asked>),
    NotInstalled,
    SignedOut,
    /// It ran and did not say: its version, if it gave one, and why.
    Silent {
        version: Option<String>,
        why: String,
    },
}

impl Answer {
    /// What to say in place of the numbers; none when there are numbers.
    pub fn words(&self) -> Option<String> {
        match self {
            Answer::Stated(_) => None,
            Answer::NotInstalled => Some(
                "OpenAI's Codex CLI knows what is left on a ChatGPT plan, and it is not installed."
                    .to_owned(),
            ),
            Answer::SignedOut => {
                Some("Codex is installed and not signed in. Run: codex login".to_owned())
            }
            Answer::Silent { version, why } => {
                let which = (version.as_ref())
                    .map(|version| format!(" (codex-cli {})", crate::decide::escape(version)))
                    .unwrap_or_default();
                Some(format!(
                    "Codex did not say{which}: {}",
                    crate::decide::escape(why)
                ))
            }
        }
    }
}
