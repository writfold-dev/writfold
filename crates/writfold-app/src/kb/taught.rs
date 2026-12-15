//! What a usage error teaches (#396): the verb's own usage lines from the
//! overview, after the message, so the flags are one read away instead of
//! one more call. Text only; argument parsing and these words are tested.
use super::cli::VERBS;
use super::usage::USAGE;

/// The lines of [`USAGE`] that describe `verb`: each entry starting with
/// it, with its continuation lines.
pub(super) fn section(verb: &str) -> String {
    let mut out = Vec::new();
    let mut inside = false;
    for line in USAGE.lines() {
        let entry = line.strip_prefix("  ").filter(|l| !l.starts_with(' '));
        match entry {
            Some(text) => inside = text.split([' ', '|']).next() == Some(verb),
            None if !line.starts_with("   ") => inside = false,
            None => {}
        }
        if inside {
            out.push(line);
        }
    }
    out.join("\n")
}

/// The pointer kept when no verb is known (a missing or unknown verb).
pub const POINTER: &str = "(see: writfold kb help, or writfold kb <verb> --help)";

/// The verb the line names: its first word that is a verb.
fn verb(args: &[String]) -> Option<&str> {
    args.iter().map(String::as_str).find(|a| VERBS.contains(a))
}

/// The overview's entries for `verb`, each with its continuation lines;
/// only those of the sub-verb `sub` when some entry names it
/// (`gate cover …`, not every `gate` entry).
pub(super) fn entries(verb: &str, sub: Option<&str>) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for line in section(verb).lines() {
        let starts = line.strip_prefix("  ").is_some_and(|t| !t.starts_with(' '));
        match all.last_mut() {
            Some(last) if !starts => {
                last.push('\n');
                last.push_str(line);
            }
            Some(_) | None => all.push(line.to_owned()),
        }
    }
    let names = |entry: &String, sub: &str| {
        let mut words = entry.trim_start().split([' ', '|']);
        words.next();
        words.next() == Some(sub)
    };
    match sub.filter(|s| all.iter().any(|e| names(e, s))) {
        Some(s) => all.into_iter().filter(|e| names(e, s)).collect(),
        None => all,
    }
}

/// The lines after a usage error's message: the verb's usage as `next:`,
/// or the pointer when the line names no verb.
pub fn after(args: &[String]) -> String {
    let Some(verb) = verb(args) else {
        return format!("{POINTER}\n");
    };
    let at = args.iter().position(|a| a == verb).unwrap_or_default();
    let sub = args.get(at + 1).map(String::as_str);
    let found = entries(verb, sub);
    if found.is_empty() {
        return format!("{POINTER}\n");
    }
    format!(
        "next: writfold kb {verb} as its usage says (writfold kb {verb} --help for every flag):\n{}\n",
        found.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::{POINTER, after};

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn a_known_verb_prints_its_own_usage_lines() {
        let text = after(&args("find --bogus"));
        assert!(text.starts_with("next: writfold kb find as its usage says"));
        assert!(text.contains("\n  find <text> [--kind K[,K]]"), "{text}");
        assert!(text.contains("\n  find --where EXPR"), "{text}");
        assert!(!text.contains("brief"), "{text}");
    }

    #[test]
    fn a_sub_verb_narrows_to_its_entries() {
        let text = after(&args("gate cover review"));
        assert!(text.contains("gate cover <id> <item> supported"), "{text}");
        assert!(text.contains("gate cover <id> --from FILE"), "{text}");
        assert!(!text.contains("gate run"), "{text}");
        let all = after(&args("gate bogus"));
        assert!(
            all.contains("gate run") && all.contains("gate lines"),
            "{all}"
        );
    }

    #[test]
    fn no_known_verb_keeps_the_pointer() {
        assert_eq!(after(&args("fnd x")), format!("{POINTER}\n"));
        assert_eq!(after(&[]), format!("{POINTER}\n"));
    }
}
