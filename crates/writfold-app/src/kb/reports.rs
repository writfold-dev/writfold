//! `report draft` and `reports list|show|drop|sent`: parsing only; the drafts
//! and their redaction live in `writfold-kb`.
use super::args::Common;
use super::proposals::SESSION_ENV;
use super::writes::{get, need, switch};
use std::path::{Path, PathBuf};
use writfold_kb::Verb;
use writfold_kb::report::{Draft, ReportVerb, secret_values, sign_in_values};

/// The flags `report` and `reports` accept.
pub const FLAGS: &[&str] = &[
    "about", "title", "expected", "got", "repro", "model", "harness", "source", "session",
    "posted", "ref",
];

const USAGE: &str = "usage: report draft --about A --kind bug|refusal|friction|docs --title T --expected E --got G [--repro R] | reports [list] | reports show ID [--posted] | reports drop ID | reports sent ID --ref URL";

/// The login name and the home folder, which a draft must not hold.
pub fn who() -> (Option<String>, Option<String>) {
    let read = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    (read("USER"), read("HOME"))
}

/// What this machine holds that is secret: the environment's secret names and
/// the harness's stored sign-in.
pub fn secrets(home: Option<&str>) -> Vec<String> {
    let vars = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
    let mut all = secret_values(vars);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| home.map(|h| Path::new(h).join(".config")));
    let file = config.map(|dir| dir.join("writfold").join("auth.json"));
    if let Some(text) = file.and_then(|f| std::fs::read_to_string(f).ok()) {
        all.extend(sign_in_values(&text));
    }
    all
}

fn draft(common: &Common) -> Result<Draft, String> {
    let kind = match common.kinds.as_slice() {
        [kind] => kind.clone(),
        _ => return Err("report draft needs one --kind".into()),
    };
    let must = |key: &str| need(common, "report draft", key);
    let (login, home) = who();
    Ok(Draft {
        about: must("about")?,
        kind,
        title: must("title")?,
        expected: must("expected")?,
        got: must("got")?,
        repro: get(common, "repro"),
        model: get(common, "model"),
        harness: get(common, "harness"),
        source: get(common, "source"),
        session: get(common, "session").or_else(|| std::env::var(SESSION_ENV).ok()),
        login,
        secrets: secrets(home.as_deref()),
        home,
    })
}

/// Refuses the flags this form does not take.
fn only(common: &Common, takes: &[&str]) -> Result<(), String> {
    let given = common.values.keys().chain(common.switches.iter());
    match given.into_iter().find(|f| !takes.contains(&f.as_str())) {
        Some(flag) => Err(format!("--{flag} does not apply here\n{USAGE}")),
        None => Ok(()),
    }
}

pub fn verb(name: &str, common: &Common, positional: &[String]) -> Result<Verb, String> {
    let words: Vec<&str> = positional.iter().map(String::as_str).collect();
    let form = match (name, words.as_slice()) {
        ("report", ["draft"]) => {
            only(common, FLAGS.split_at(9).0)?;
            ReportVerb::Draft(Box::new(draft(common)?))
        }
        ("reports", [] | ["list"]) => {
            only(common, &[])?;
            ReportVerb::List
        }
        ("reports", ["show", id]) => {
            only(common, &["posted"])?;
            ReportVerb::Show {
                id: (*id).to_owned(),
                posted: switch(common, "posted"),
            }
        }
        ("reports", ["drop", id]) => {
            only(common, &[])?;
            ReportVerb::Drop {
                id: (*id).to_owned(),
            }
        }
        ("reports", ["sent", id]) => {
            only(common, &["ref"])?;
            ReportVerb::Sent {
                id: (*id).to_owned(),
                issue: need(common, "reports sent", "ref")?,
            }
        }
        _ => return Err(USAGE.into()),
    };
    Ok(Verb::Report(form))
}
