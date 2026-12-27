//! The `writfold kb` command line as a clap command (#55), built from the
//! verbs' own flag tables so the parser, the per-verb help and the
//! did-you-mean suggestions cannot drift apart. clap only splits the line;
//! which flags apply to a verb and what they mean stays in [`super::args`]
//! and the verb modules. Tested, not proved: no decision is made here.
use super::args::Common;
use super::{investigation, observe, proposals, taught, writes};
use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::PathBuf;
use writfold_kb::shell::Tail;

/// Every verb, as `kb help` lists them (`hook` is dispatched earlier).
pub const VERBS: &[&str] = &[
    "brief",
    "context",
    "why",
    "status",
    "find",
    "impact",
    "path",
    "uses",
    "timeline",
    "stale",
    "repos",
    "index",
    "check",
    "export",
    "init",
    "policy",
    "vocab",
    "lint",
    "agent",
    "runs",
    "delta",
    "resume",
    "guard",
    "checkpoint",
    "record",
    "cite",
    "observe",
    "checker",
    "propose",
    "proposals",
    "report",
    "reports",
    "gate",
    "deliver",
    "plan",
    "handoff",
    "catalog",
];

/// Flags every verb takes.
const SHARED: [&str; 5] = ["kb", "budget-tokens", "cursor", "json", "color"];

/// The flags that are typed fields of [`Common`] rather than write values.
const FIELDS: [&str; 15] = [
    "all",
    "depth",
    "offline",
    "cached",
    "record",
    "kind",
    "field",
    "step",
    "project",
    "signatures",
    "direction",
    "include",
    "missing",
    "need-blobs",
    "limit",
];

/// Switches among [`FIELDS`] (the rest take a value).
const FIELD_SWITCHES: [&str; 6] = [
    "all",
    "offline",
    "cached",
    "record",
    "missing",
    "need-blobs",
];

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Switch,
    Value,
    Repeat,
}

/// How `flag` is written on `verb`'s line.
fn shape(verb: &str, flag: &str) -> Shape {
    // `gate run --record ID` takes a value; elsewhere `--record` is a switch.
    let switch = (FIELD_SWITCHES.contains(&flag) && !(verb == "gate" && flag == "record"))
        || flag == "json"
        || flag == "again"
        || writes::SWITCHES.contains(&flag)
        || proposals::SWITCHES.contains(&flag)
        // `record|propose investigation --signatures a,b` takes a value.
        || (flag == "signatures" && !matches!(verb, "record" | "propose"));
    match () {
        () if switch => Shape::Switch,
        () if matches!(flag, "field" | "step") => Shape::Repeat,
        () if super::checkpoint::REPEATS.contains(&flag) => Shape::Repeat,
        () => Shape::Value,
    }
}

/// Every flag any verb takes, once each.
fn every_flag() -> Vec<&'static str> {
    let mut all: Vec<&'static str> = SHARED.iter().chain(FIELDS.iter()).copied().collect();
    let tables: [&[&'static str]; 6] = [
        &writes::VALUES,
        &writes::SWITCHES,
        &observe::VALUES,
        &investigation::VALUES,
        &proposals::VALUES,
        &proposals::SWITCHES,
    ];
    for flag in tables.into_iter().flatten().chain(["again"].iter()) {
        if !all.contains(flag) {
            all.push(flag);
        }
    }
    all
}

/// The flags `verb`'s help shows: the shared ones and those it accepts.
fn shown(verb: &str, flag: &str) -> bool {
    SHARED.contains(&flag)
        || super::args::allowed(verb).contains(&flag)
        || writes::allowed(verb).contains(&flag)
}

fn flag(verb: &str, name: &'static str) -> Arg {
    let arg = Arg::new(name).long(name).hide(!shown(verb, name));
    let arg = match shape(verb, name) {
        Shape::Switch => arg.action(ArgAction::SetTrue),
        Shape::Value => arg
            .action(ArgAction::Set)
            .allow_hyphen_values(true)
            .value_name(upper(name)),
        Shape::Repeat => {
            (arg.action(ArgAction::Append).allow_hyphen_values(true)).value_name(upper(name))
        }
    };
    match name {
        "field" => arg.value_name("KEY:TYPE=VALUE").help(
            "record asset only: a declared integer, boolean or string (repeat for distinct keys)",
        ),
        "kb" => arg.help("the KB root (else $WRITFOLD_KB, else found from here)"),
        "budget-tokens" => arg.help("cut the answer to about this many tokens"),
        "cursor" => arg.help("continue a cut answer from its cursor"),
        "json" => arg.help("one JSON object instead of rows"),
        "color" => (arg.value_parser(["auto", "always", "never"]))
            .help("colour diagnostics (auto: on a terminal, unless NO_COLOR)"),
        _ => arg,
    }
}

/// `budget-tokens` as `BUDGET_TOKENS`, for the help's value names.
fn upper(name: &str) -> String {
    name.to_uppercase().replace('-', "_")
}

fn verb_command(verb: &'static str) -> Command {
    let mut command = Command::new(verb)
        .about(taught::section(verb))
        .disable_help_subcommand(true)
        .arg(
            Arg::new("args")
                .num_args(0..)
                .action(ArgAction::Append)
                .value_name("ARG"),
        )
        // `--at COMMIT` (#43): which verbs take it is [`super::args`]'s.
        .arg(
            Arg::new("at")
                .long("at")
                .hide(verb != "plan" && !super::args::AT_VERBS.contains(&verb))
                .value_name("COMMIT")
                .help("answer from the KB as it was at this commit"),
        );
    for name in every_flag() {
        command = command.arg(flag(verb, name));
    }
    command
}

/// `record|propose <kind>` alone, for its help (#85): the shared flags,
/// the kind's own options and, for `propose`, its scope and store.
pub fn kind_command(verb: &str, kind: &str) -> Command {
    let own = super::kinds::options(kind).unwrap_or_default();
    let mut command = Command::new(format!("{verb} {kind}"))
        .bin_name(format!("writfold kb {verb} {kind}"))
        .about(if verb == "record" {
            taught::entries(verb, Some(kind)).join("\n")
        } else {
            taught::section(verb)
        });
    for name in every_flag() {
        let keep = SHARED.contains(&name)
            || (own.contains(&name) && (name != "field" || verb == "record"))
            || (verb == "propose" && super::kinds::PROPOSE_ONLY.contains(&name));
        command = command.arg(flag(verb, name).hide(!keep));
    }
    command
}

/// The whole `writfold kb` command.
pub fn command() -> Command {
    Command::new("kb")
        .bin_name("writfold kb")
        .disable_help_subcommand(true)
        .disable_version_flag(true)
        .subcommand_required(true)
        .override_help(super::USAGE)
        .subcommands(VERBS.iter().map(|v| verb_command(v)))
}

/// The words after `kb` split as `kb` splits them, for a guard rule to
/// compare ([`writfold_kb::shell::read_by`]): the verb and its positionals.
/// Only the named verb's grammar is built, and no verb is.
pub fn tail(words: &[String]) -> Tail {
    let first = |at: usize| words.get(at).map(String::as_str);
    match (first(0), first(1)) {
        (Some("help" | "--help" | "-h"), _) => return Tail::Help,
        // Read before clap ([`super::main_styled`]).
        (Some("hook" | "export" | "flow"), _)
        | (Some("guard"), Some("check" | "record" | "selftest")) => {
            return Tail::Split(words.to_vec());
        }
        _ => {}
    }
    let Some(verb) = first(0).and_then(|w| VERBS.iter().find(|v| **v == w)) else {
        return Tail::Unread;
    };
    let line = std::iter::once("kb").chain(words.iter().map(String::as_str));
    let command = Command::new("kb")
        .disable_help_subcommand(true)
        .disable_version_flag(true)
        .subcommand(verb_command(verb));
    let matches = match command.try_get_matches_from(line) {
        Ok(matches) => matches,
        Err(error) => {
            return match error.kind() {
                clap::error::ErrorKind::DisplayHelp => Tail::Help,
                _ => Tail::Unread,
            };
        }
    };
    let split = matches.subcommand().and_then(|(_, m)| common(verb, m).ok());
    split.map_or(Tail::Unread, |(_, positional)| {
        Tail::Split(
            std::iter::once((*verb).to_owned())
                .chain(positional)
                .collect(),
        )
    })
}

/// `verb`'s flags and positionals from clap's matches into [`Common`],
/// with the same messages for bad numbers as before.
pub fn common(verb: &str, m: &ArgMatches) -> Result<(Common, Vec<String>), String> {
    let mut c = Common {
        at: m.get_one::<String>("at").cloned(),
        ..Common::default()
    };
    for name in every_flag() {
        match shape(verb, name) {
            Shape::Switch if m.get_flag(name) => switch(&mut c, name),
            Shape::Switch => {}
            Shape::Value | Shape::Repeat => {
                for value in m.get_many::<String>(name).into_iter().flatten() {
                    value_of(&mut c, name, value.clone())?;
                }
            }
        }
    }
    let positional = m.get_many::<String>("args").into_iter().flatten().cloned();
    Ok((c, positional.collect()))
}

fn switch(c: &mut Common, name: &str) {
    match name {
        "json" => c.json = true,
        "all" => c.all = true,
        "offline" => c.offline = true,
        "cached" => c.cached = true,
        "record" => c.record = true,
        "missing" => c.missing = true,
        "need-blobs" => c.need_blobs = true,
        "signatures" => c.signatures = true,
        other => c.switches.push(other.to_owned()),
    }
}

fn value_of(c: &mut Common, name: &str, value: String) -> Result<(), String> {
    let number = |low, high| super::args::number(&format!("--{name}"), &value, low, high);
    match name {
        "kb" => c.kb = Some(PathBuf::from(value)),
        "budget-tokens" => c.budget = Some(number(1, writfold_kb::MAX_BUDGET)?),
        "depth" => c.depth = Some(number(1, 8)?),
        "limit" => c.limit = Some(number(1, 50)?),
        "cursor" => c.cursor = Some(value),
        "color" => c.color = Some(value),
        "kind" => {
            c.kinds = (value.split(','))
                .map(|k| k.trim().to_owned())
                .filter(|k| !k.is_empty())
                .collect();
        }
        "field" => c.asset_fields.push(value),
        "step" => c.steps.push(value),
        "project" => c.project = Some(value),
        "direction" => c.direction = Some(value),
        "include" => c.include = Some(value),
        other => super::checkpoint::put(&mut c.values, other, value),
    }
    Ok(())
}

/// Whether `flag` takes a value on `verb`'s line (for tests and help).
pub fn takes_value(verb: &str, flag: &str) -> bool {
    shape(verb, flag) != Shape::Switch
}
