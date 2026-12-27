//! A `writfold kb` line split as the program splits it, for a guard rule.
use super::cli::{VERBS, common, verb_command};
use clap::Command;
use writfold_kb::shell::Tail;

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
