//! `writfold kb` arguments into one typed request.
use super::{cli, verbs, writes};
use std::collections::BTreeMap;
use std::path::PathBuf;
use writfold_kb::{DEFAULT_BUDGET, Request, Verb};

/// Every flag, parsed once; `verbs` checks which apply.
#[derive(Default)]
pub struct Common {
    pub kb: Option<PathBuf>,
    pub budget: Option<usize>,
    pub cursor: Option<String>,
    pub json: bool,
    pub depth: Option<usize>,
    pub all: bool,
    pub offline: bool,
    pub cached: bool,
    pub record: bool,
    pub kinds: Vec<String>,
    /// One raw `--field` argument per occurrence, in order, never joined.
    pub asset_fields: Vec<String>,
    /// One path per `--step`, including repeats, in the order supplied.
    pub steps: Vec<String>,
    pub project: Option<String>,
    pub signatures: bool,
    pub direction: Option<String>,
    pub include: Option<String>,
    pub missing: bool,
    /// `repos --need-blobs` (#215).
    pub need_blobs: bool,
    pub limit: Option<usize>,
    /// `--color auto|always|never`: how diagnostics are drawn.
    pub color: Option<String>,
    /// `--at COMMIT` on a verb of [`AT_VERBS`] (#43).
    pub at: Option<String>,
    /// The write verbs' value flags (`--note`, `--title` …) and switches.
    pub values: BTreeMap<String, String>,
    pub switches: Vec<String>,
}

/// `value` as an integer from `low` to `high`, or the message for `flag`.
pub(crate) fn number(flag: &str, value: &str, low: usize, high: usize) -> Result<usize, String> {
    match value.parse::<usize>() {
        Ok(n) if (low..=high).contains(&n) => Ok(n),
        _ => Err(format!("{flag} must be an integer from {low} to {high}")),
    }
}

/// The read verbs that answer `--at COMMIT` from the KB as it was then.
pub const AT_VERBS: [&str; 8] = [
    "brief", "context", "why", "find", "status", "impact", "path", "uses",
];

/// The write verbs that accept `--allow-secret-shape` (#1824).
pub const SECRET_SHAPE_VERBS: [&str; 11] = [
    "checkpoint",
    "record",
    "status",
    "cite",
    "gate",
    "deliver",
    "plan",
    "observe",
    "propose",
    "proposals",
    "stale",
];

/// The flags each verb accepts beyond the shared ones.
pub(crate) fn allowed(verb: &str) -> &'static [&'static str] {
    match verb {
        "brief" | "deliver" => &["all"],
        "context" => &["depth"],
        "plan" => &["step"],
        "stale" => &["offline", "cached", "record"],
        "repos" => &["missing", "need-blobs"],
        "find" => &["kind", "project", "signatures", "limit"],
        "cite" | "report" => &["kind"],
        "impact" => &["depth", "direction", "include"],
        "path" => &["depth", "direction"],
        "record" => &["project", "kind", "field"],
        "runs" | "checkpoint" | "propose" | "status" | "handoff" | "export" => &["project"],
        _ => &[],
    }
}

fn check_flags(verb: &str, common: &Common) -> Result<(), String> {
    let allowed = allowed(verb);
    for (flag, set) in [
        ("all", common.all),
        ("depth", common.depth.is_some()),
        ("offline", common.offline),
        ("cached", common.cached),
        ("record", common.record),
        ("field", !common.asset_fields.is_empty()),
        ("step", !common.steps.is_empty()),
        ("kind", !common.kinds.is_empty()),
        ("project", common.project.is_some()),
        ("signatures", common.signatures),
        ("direction", common.direction.is_some()),
        ("include", common.include.is_some()),
        ("missing", common.missing),
        ("need-blobs", common.need_blobs),
        ("limit", common.limit.is_some()),
    ] {
        if set && !allowed.contains(&flag) {
            return Err(format!("--{flag} does not apply to {verb}"));
        }
    }
    let extra = writes::allowed(verb);
    for flag in common.values.keys().chain(common.switches.iter()) {
        if flag == "allow-secret-shape" && SECRET_SHAPE_VERBS.contains(&verb) {
            continue;
        }
        if !extra.contains(&flag.as_str()) {
            return Err(format!("--{flag} does not apply to {verb}"));
        }
    }
    Ok(())
}

/// What the line asks for: a request, or text clap rendered (help on
/// stdout, exit 0; a usage error on stderr, exit 1).
pub enum Parsed {
    Request(Box<Request>),
    Help(clap::builder::StyledStr),
    Usage(String),
    Refused(clap::Error),
}

/// Parse `writfold kb <args>`: clap splits the line into flags and
/// positionals ([`cli`]); the verb modules build the typed request.
pub fn parse(args: &[String], cwd: PathBuf) -> Parsed {
    let line = std::iter::once("kb".to_owned()).chain(args.iter().cloned());
    let matches = match cli::command().try_get_matches_from(line) {
        Ok(matches) => matches,
        Err(error) => {
            return match error.kind() {
                clap::error::ErrorKind::DisplayHelp => Parsed::Help(error.render()),
                _ => Parsed::Refused(error),
            };
        }
    };
    let Some((verb, sub)) = matches.subcommand() else {
        return Parsed::Usage("missing verb".into());
    };
    match request(verb, sub, cwd) {
        Ok(request) => Parsed::Request(Box::new(request)),
        Err(message) => Parsed::Usage(message),
    }
}

fn request(verb: &str, sub: &clap::ArgMatches, cwd: PathBuf) -> Result<Request, String> {
    // Validate the raw name before the shared --kind CSV parser drops empty segments.
    if verb == "record"
        && sub.contains_id("field")
        && let Some(kind) = sub.get_one::<String>("kind")
    {
        writfold_kb::write::asset::check_field_kind(kind).map_err(|e| e.to_string())?;
    }
    let (common, positional) = cli::common(verb, sub)?;
    check_flags(verb, &common)?;
    if common.cached && common.offline {
        return Err("stale takes --offline or --cached, not both".into());
    }
    if common.record && (common.offline || common.cached) {
        return Err("--record needs the checkers to be asked; it cannot be combined with --offline or --cached".into());
    }
    let mut built: Verb = verbs::verb(verb, &common, &positional, &cwd)?;
    if let Some(commit) = common.at.clone() {
        if !AT_VERBS.contains(&verb) && verb != "plan" {
            let verbs = AT_VERBS.join(", ");
            return Err(format!(
                "--at applies to {verbs}; not to {verb}. plan compare requires --at."
            ));
        }
        if !as_of(&built) {
            if verb == "plan" {
                return Err("--at applies only to plan compare".into());
            }
            return Err("--at does not apply to find --where or find --each".into());
        }
        built = Verb::At {
            commit,
            verb: Box::new(built),
        };
    }
    let mut contain = writfold_kb::gate::contain::Contain::default();
    if common.switches.iter().any(|s| s == "allow-secret-shape") {
        contain.allow_secret_shape = writfold_kb::workspace::SecretBypass::OperatorTyped;
    }
    Ok(Request {
        verb: built,
        kb: common.kb,
        cwd,
        budget: common.budget.unwrap_or(DEFAULT_BUDGET),
        cursor: common.cursor,
        json: common.json,
        now: None,
        probe: writfold_kb::write::no_probe,
        contain,
    })
}

/// Whether `verb` reads only the KB's files, so an answer as of a commit
/// means something: `find --where` and `find --each` are not (yet) among
/// them.
fn as_of(verb: &Verb) -> bool {
    match verb {
        Verb::Narrowed { verb, .. } => as_of(verb),
        Verb::Plan(writfold_kb::plan::PlanVerb::Compare(_))
        | Verb::Brief { .. }
        | Verb::Context { .. }
        | Verb::Why { .. }
        | Verb::Find { .. }
        | Verb::Status { .. }
        | Verb::Impact { .. }
        | Verb::Path { .. }
        | Verb::Uses { .. } => true,
        _ => false,
    }
}

/// The verb `args` parse to, or the refusal's message (module tests).
#[cfg(test)]
pub fn verb_of(args: &[String]) -> Result<Verb, String> {
    match parse(args, PathBuf::from("/")) {
        Parsed::Request(request) => Ok(request.verb),
        Parsed::Usage(message) => Err(message),
        Parsed::Refused(error) => Err(error.to_string()),
        Parsed::Help(_) => Err("help".into()),
    }
}

#[cfg(test)]
#[path = "args_tests.rs"]
mod tests;
