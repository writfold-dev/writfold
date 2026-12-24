//! `writfold kb gate run|status|verify|lines|attest|waive|withdraw|cover|set-aside`:
//! arguments only; the gate logic is in `writfold_kb::gate`.
use super::args::Common;
use super::writes::get;
use std::path::PathBuf;
use writfold_kb::Verb;
use writfold_kb::gate::checklist::{Batch, Cover, Outcome, Rows};
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};

pub const USAGE: &str = "usage: gate run <id> [--run ID] [--repo DIR] [--record ID] [--base REV] [--about NAME=VALUE]… | gate attest <id> --statement TEXT --by WHO | gate waive <id> --reason TEXT --by WHO [--about NAME=VALUE]… | gate withdraw <id> --about NAME=VALUE… --reason TEXT --by WHO | gate cover <id> <item> supported REF… [--note TEXT] | gate cover <id> <item> unsupported|not-applicable --reason TEXT | gate cover <id> <item> none-found OBS… --reason TEXT | gate cover <id> --from FILE|- (JSON lines; each with --by WHO) | gate status [--run ID] [--repo DIR] [--about NAME=VALUE]… | gate verify <receipt> [--repo DIR] [--about NAME=FILE]… | gate lines [--run ID] [--repo DIR] [--about NAME=VALUE]… | gate set-aside FILE… --reason TEXT --by WHO [--run ID]";

/// The flags a gate verb accepts.
pub const FLAGS: &[&str] = &[
    "run",
    "repo",
    "base",
    "statement",
    "reason",
    "by",
    "note",
    "from",
    "record",
];

/// `--record` and `--base` go with `gate run <id>` only.
fn only_on_run(common: &Common, positional: &[String]) -> Result<(), String> {
    let on_run = matches!(positional, [sub, _] if sub == "run");
    match ["record", "base"].iter().find(|f| get(common, f).is_some()) {
        Some(flag) if !on_run => Err(format!("--{flag} belongs to gate run <id>")),
        _ => Ok(()),
    }
}

/// `gate run <id>` with its flags.
fn run_verb(common: &Common, id: &str, run: Option<String>, repo: Option<PathBuf>) -> GateVerb {
    GateVerb::Run {
        id: id.to_owned(),
        run,
        repo,
        record: get(common, "record"),
        base: get(common, "base"),
        about: common.about.clone(),
    }
}

/// The gate verb, or why the arguments do not name one.
pub fn verb(common: &Common, positional: &[String]) -> Result<Verb, String> {
    only_on_run(common, positional)?;
    let sub = positional.first().map_or("", String::as_str);
    if !common.about.is_empty() && matches!(sub, "attest" | "cover" | "set-aside") {
        return Err("--about belongs to gate run|status|lines|verify|waive|withdraw".into());
    }
    let run = get(common, "run");
    let repo = get(common, "repo").map(PathBuf::from);
    let verb = match positional {
        [sub, id] if sub == "run" => run_verb(common, id, run, repo),
        _ if get(common, "from").is_some() => return batch(common, positional, run, repo),
        [sub, _, _, _, ..] if sub == "cover" && get(common, "statement").is_some() => {
            return Err("gate cover takes --reason or references, not --statement".into());
        }
        [sub, id, item, outcome, references @ ..] if sub == "cover" => GateVerb::Cover(Cover {
            gate: id.clone(),
            item: item.clone(),
            outcome: Outcome::parse(outcome).ok_or(
                "gate cover <id> <item> takes supported, unsupported, not-applicable or none-found",
            )?,
            references: references.to_vec(),
            reason: get(common, "reason"),
            note: get(common, "note"),
            by: get(common, "by").ok_or("gate cover needs --by WHO")?,
            run,
            repo,
        }),
        _ if get(common, "note").is_some() => {
            return Err("--note belongs to gate cover".into());
        }
        [sub, files @ ..] if sub == "set-aside" => {
            if repo.is_some() || get(common, "statement").is_some() {
                return Err("gate set-aside takes FILE… --reason TEXT --by WHO [--run ID]".into());
            }
            GateVerb::SetAside(writfold_kb::gate::set_aside_verb::SetAsideArgs {
                files: files.to_vec(),
                reason: get(common, "reason").ok_or("gate set-aside needs --reason")?,
                by: get(common, "by").ok_or("gate set-aside needs --by WHO")?,
                run,
            })
        }
        [sub, id] if matches!(sub.as_str(), "attest" | "waive" | "withdraw") => {
            statement(common, (sub, id), run, repo)?
        }
        _ if get(common, "statement").is_some()
            || get(common, "reason").is_some()
            || get(common, "by").is_some() =>
        {
            return Err("--statement, --reason and --by belong to gate attest|waive|cover".into());
        }
        [sub] if sub == "status" => GateVerb::Status {
            run,
            repo,
            about: common.about.clone(),
        },
        [sub] if sub == "lines" => GateVerb::Lines {
            run,
            repo,
            about: common.about.clone(),
        },
        [sub, receipt] if sub == "verify" => {
            if run.is_some() {
                return Err("gate verify takes the receipt, not --run".into());
            }
            GateVerb::Verify {
                receipt: receipt.clone(),
                repo,
                about: common.about.clone(),
            }
        }
        _ => return Err(USAGE.into()),
    };
    Ok(Verb::Gate(verb))
}

/// `gate attest|waive|withdraw <id>`: one statement in the run.
fn statement(
    common: &Common,
    (sub, id): (&str, &str),
    run: Option<String>,
    repo: Option<PathBuf>,
) -> Result<GateVerb, String> {
    let (kind, flag, other) = match sub {
        "attest" => (Kind::Attested, "statement", "reason"),
        "waive" => (Kind::Waived, "reason", "statement"),
        _ => (Kind::Withdrawn, "reason", "statement"),
    };
    if get(common, other).is_some() {
        return Err(format!("gate {sub} takes --{flag}, not --{other}"));
    }
    Ok(GateVerb::Say(Say {
        kind,
        id: id.to_owned(),
        text: get(common, flag).ok_or(format!("gate {sub} needs --{flag}"))?,
        by: get(common, "by").ok_or(format!("gate {sub} needs --by WHO"))?,
        run,
        repo,
        about: common.about.clone(),
    }))
}

/// `gate cover <id> --from FILE|- --by WHO`: the rows come from the input,
/// so the per-row flags do not apply.
fn batch(
    common: &Common,
    positional: &[String],
    run: Option<String>,
    repo: Option<PathBuf>,
) -> Result<Verb, String> {
    let [sub, id] = positional else {
        return Err("--from belongs to gate cover <id> (rows as JSON lines)".into());
    };
    if sub != "cover" {
        return Err("--from belongs to gate cover <id> (rows as JSON lines)".into());
    }
    if get(common, "statement").is_some() {
        return Err("gate cover takes --reason or references, not --statement".into());
    }
    if let Some(flag) = ["reason", "note"]
        .into_iter()
        .find(|f| get(common, f).is_some())
    {
        return Err(format!(
            "gate cover --from takes --{flag} per row in the input, not as a flag"
        ));
    }
    let from = get(common, "from").unwrap_or_default();
    Ok(Verb::Gate(GateVerb::CoverBatch(Batch {
        gate: id.clone(),
        from: match from.as_str() {
            "-" => Rows::Stdin,
            path => Rows::File(PathBuf::from(path)),
        },
        by: get(common, "by").ok_or("gate cover needs --by WHO")?,
        run,
        repo,
    })))
}

#[cfg(test)]
mod tests;
