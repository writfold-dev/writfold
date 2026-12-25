//! Lines a session starts with about its repository.
use super::Where;

/// Git's stored data is refreshed at a session's start when a copy or a
/// restore made it stale, so that no command there reads every file
/// (#1475). The line says so.
pub(crate) fn refreshed(at: &Where) -> Option<String> {
    use writfold_runtime::git::stale::{Refreshed, refresh_stale};
    let said = match refresh_stale(&[&at.cwd, &at.kb]) {
        Refreshed::Nothing => return None,
        Refreshed::Done => {
            "refreshed Git's index: after a copy or a restore it made every status read all files"
        }
        Refreshed::Left => {
            "Git's index takes more than two seconds to look at or refresh and is left to finish; a Git write meanwhile can find it locked"
        }
    };
    Some(said.to_owned())
}

/// The one line a session starts with when a repository's own configuration
/// names programs (#1440): the keys, never what they hold.
pub(super) fn programs_line(keys: std::collections::BTreeSet<String>) -> Option<String> {
    let more = keys.len().saturating_sub(8);
    let mut said: Vec<String> = keys.iter().take(8).map(|key| quoted(key)).collect();
    if said.is_empty() {
        return None;
    }
    if more > 0 {
        said.push(format!("and {more} more"));
    }
    Some(format!(
        "the repository's Git configuration names programs, under: {}; next: look at them with `git config --local --list` if you did not put them there",
        said.join(", ")
    ))
}

/// A key as the repository wrote it, on one row and no longer than a row
/// holds: what draws as nothing is named, as where a command is asked about.
fn quoted(key: &str) -> String {
    use writfold_harness_view::inert::{Rule, written};
    let named = written(Rule::Whole, key);
    let mut short: String = named.chars().take(60).collect();
    if short.len() < named.len() {
        short.push('…');
    }
    format!("\"{short}\"")
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_line_names_keys_and_is_silent_for_none() {
        let keys = |n: u32| (0..n).map(|i| format!("filter.f{i}.clean")).collect();
        assert_eq!(super::programs_line(keys(0)), None);
        let said = super::programs_line(keys(10)).unwrap_or_default();
        assert!(said.contains("under: \"filter.f0.clean\", "), "{said}");
        assert!(
            said.contains("\"filter.f7.clean\", and 2 more; next:"),
            "{said}"
        );
    }

    #[test]
    fn a_key_of_the_line_is_quoted_named_and_cut() {
        let keys = [
            "filter.a\u{200b}\u{1b}[2J.clean".to_owned(),
            "x".repeat(200),
        ];
        let line = super::programs_line(keys.into()).unwrap_or_default();
        let named = "\"filter.a\\u{200b}\\x1b[2J.clean\"";
        assert!(line.contains(named), "{line}");
        let cut = format!("\"{}…\"", "x".repeat(60));
        assert!(line.contains(&cut), "{line}");
    }
}
