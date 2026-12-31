//! What `/login` knows of each provider, from the table and the credential
//! file: the row of the list and the ways to sign in. It reads no secret
//! into anything that is shown but a key's last four characters.
use crate::auth::{PROVIDERS, Source, credential::Credential};
pub use crate::providers::Kind;
use crate::providers::SignIn;
use writfold_harness_view::login::{Provider as Row, State};

/// What a provider says of a sign-in before it is taken.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notice {
    pub lines: Vec<String>,
    pub page: String,
    /// The way offered in this one's place.
    pub instead: Option<usize>,
}

/// One way to sign in to a provider.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Way {
    pub kind: Kind,
    /// The step's name in the breadcrumb.
    pub name: String,
    pub label: String,
    pub note: String,
    /// Where a key is made.
    pub page: Option<String>,
    /// The addresses a key may belong to, each with what says which; the
    /// first where there is no choice.
    pub places: Vec<(String, String)>,
    pub notice: Option<Notice>,
    /// What else is said under the masked row.
    pub said: Option<String>,
    /// True for a plan-backed pasted key (e.g. GLM Coding Plan).
    pub plan_key: bool,
}

/// Where a provider's sign-in comes from now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Held {
    Nothing,
    /// The environment's key: the variable.
    Environment(String),
    Plan,
    Key,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Card {
    pub id: String,
    pub row: Row,
    pub ways: Vec<Way>,
    pub held: Held,
    /// The session's model is on this provider.
    pub here: bool,
    /// The file a sign-in is kept in, as the operator is told it.
    pub file: String,
}

/// The host and port an address names, as the operator is told it.
pub fn host(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest).to_owned()
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `23 Dec 14:02`, `zone` seconds east of UTC.
pub fn when(at: u64, zone: i64) -> String {
    let local = i64::try_from(at).unwrap_or(0).saturating_add(zone).max(0);
    let date = writfold_kb::time::date(local);
    let mut parts = date.split('-').skip(1);
    let month = parts.next().and_then(|text| text.parse::<usize>().ok());
    let day = parts.next().and_then(|text| text.parse::<u32>().ok());
    let month = month.and_then(|month| MONTHS.get(month.checked_sub(1)?));
    let of_day = local.rem_euclid(86_400);
    let (hour, minute) = (of_day.div_euclid(3_600), of_day.rem_euclid(3_600));
    format!(
        "{} {} {hour:02}:{:02}",
        day.unwrap_or(1),
        month.unwrap_or(&"Jan"),
        minute.div_euclid(60)
    )
}

/// The row's ways in. A way with no places of its own goes to the row's
/// address, or the one the operator's environment names.
fn ways(source: &Source) -> Vec<Way> {
    let owned = |text: &str| text.to_owned();
    let env_base = source.var(source.provider().base_var);
    let way = |way: &SignIn| Way {
        kind: way.kind,
        name: owned(way.name),
        label: owned(way.label),
        note: owned(way.note),
        page: way.page.map(owned),
        places: match (way.places, &env_base) {
            (_, Some(override_base)) => vec![(override_base.clone(), String::new())],
            ([], None) => vec![(source.base(), String::new())],
            (places, None) => (places.iter())
                .map(|(base, which)| (owned(base), owned(which)))
                .collect(),
        },
        notice: way.notice.map(|notice| Notice {
            lines: notice.lines.iter().map(|line| owned(line)).collect(),
            page: owned(notice.page),
            instead: notice.instead,
        }),
        said: way.said.map(owned),
        plan_key: way.plan_key,
    };
    source.provider().sign_ins.iter().map(way).collect()
}

/// The last four characters of a key, which tell one from another.
fn tail(key: &str) -> String {
    let count = key.chars().count();
    let tail: String = key.chars().skip(count.saturating_sub(4)).collect();
    // A short key would be shown whole.
    match count {
        0..=11 => "…".to_owned(),
        _ => format!("…{tail}"),
    }
}

fn detail_lines(
    held: &Held,
    ended: bool,
    ways: &[Way],
    check: Option<crate::auth::store::Check>,
    (here, zone): (bool, i64),
) -> Vec<String> {
    let browser = ways.iter().find(|way| way.kind == Kind::Browser);
    let plan_way = ways.iter().find(|way| way.plan_key);
    let count = check.and_then(|check| check.models);
    let mut detail = Vec::new();
    match held {
        Held::Nothing if ended => {
            let at = check.map_or_else(String::new, |check| when(check.at, zone));
            detail.push(format!("it ran out on {at}, and could not be renewed"));
            detail.push("enter signs in again".to_owned());
        }
        Held::Nothing => {
            let line = if let Some(way) = browser {
                format!("your {}, or an API key", way.name)
            } else if let Some(plan) = plan_way {
                format!("an API key, pay as you go, or a {} key", plan.name)
            } else if let Some(first) = ways.first() {
                first.note.clone()
            } else {
                "an API key".to_owned()
            };
            detail.push(line);
        }
        Held::Environment(_) => {
            detail.push("set by the environment: unset it there to sign out".to_owned());
            detail.extend(count.map(|count| format!("{count} models")));
        }
        Held::Plan | Held::Key => {
            detail.extend(count.map(|count| format!("{count} models")));
            detail.push(match check.filter(|check| check.models.is_some()) {
                Some(check) => format!("checked {}", when(check.at, zone)),
                None => "not checked".to_owned(),
            });
        }
    }
    if here && *held != Held::Nothing {
        detail.push("the session's model is here".to_owned());
    }
    detail
}

/// The card of one provider, as `source` reads it now.
pub fn card(source: &Source, here: bool, zone: i64) -> Card {
    let provider = source.provider();
    let ways = ways(source);
    let (stored, check) = (source.stored(), source.checked());
    let env = source.var(provider.env).is_some();
    let browser = ways.iter().find(|way| way.kind == Kind::Browser);
    let plan_way = ways.iter().find(|way| way.plan_key);
    let (held, kind, whose) = match &stored {
        _ if env => (
            Held::Environment(provider.env.to_owned()),
            "API key".to_owned(),
            provider.env.to_owned(),
        ),
        Some(Credential::ApiKey {
            key, plan: true, ..
        }) => (
            Held::Key,
            plan_way.map_or_else(|| "plan key".to_owned(), |way| way.name.clone()),
            tail(key.reveal()),
        ),
        Some(Credential::ApiKey { key, .. }) => {
            (Held::Key, "API key".to_owned(), tail(key.reveal()))
        }
        Some(Credential::Chatgpt { client, .. }) => (
            Held::Plan,
            browser.map_or_else(String::new, |way| way.name.clone()),
            client.label.clone().unwrap_or_default(),
        ),
        None => (Held::Nothing, String::new(), String::new()),
    };
    let ended = held == Held::Nothing && check.is_some_and(|check| check.ended);
    let state = match held {
        Held::Environment(_) => State::Environment,
        Held::Plan | Held::Key => State::SignedIn,
        Held::Nothing if ended => State::Ended,
        Held::Nothing => State::NotSignedIn,
    };
    let detail = detail_lines(&held, ended, &ways, check, (here, zone));
    Card {
        id: provider.id.to_owned(),
        row: Row {
            name: provider.name.to_owned(),
            state,
            kind,
            whose,
            detail,
            left: None,
        },
        ways,
        held,
        here,
        file: source.file_path().unwrap_or_default(),
    }
}

/// The list: a card for each row of the table.
pub fn cards(source: &Source, here: &str, zone: i64) -> Vec<Card> {
    (PROVIDERS.iter())
        .map(|row| card(&source.of(*row), row.id == here, zone))
        .collect()
}
