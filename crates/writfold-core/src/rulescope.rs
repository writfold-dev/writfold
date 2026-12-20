//! A rule's scope, told or doubted (#397, RFC
//! 2026-12-04-rule-scope-words-and-patterns): the words a `commands`
//! rule's `command_has` and `command_lacks` list, and a trailing `*` in a
//! tool name of a guarding list.
//!
//! [`any_listed`] says whether some word of a command is a listed word,
//! exactly or (`valued`) followed by `=` and a value; [`word_fact`] makes
//! that an answer under `Calculus.hasWord`: a witness is enough, and "none
//! of these" needs every word read (`account::search`). [`in_word_scope`]
//! asks `guard::applies` with the two answers, so a word that could not
//! be read keeps the rule (`Calculus.word_doubt_keeps_rule`), and a rule
//! without the keys judges what it judged. [`pattern_takes`] compares a
//! tool name with a name or a prefix pattern; a name without `*` decides
//! as `==` did.
//!
//! Splitting a command into words, which words hold an expansion, and
//! joining a redirection written apart from its target are the reader's
//! (tested). In the Charon `start_from` list;
//! `proofs/Writfold/RuleScope.lean` proves every function for every input.
pub mod kind;

use crate::account::search;
use crate::guard::{Fact, applies};
use alloc::vec::Vec;

/// Whether `word` begins with the first `upto` bytes of `head` (`upto`
/// at most the length of `head`).
pub fn begins(head: &[u8], upto: usize, word: &[u8]) -> bool {
    if upto > head.len() || upto > word.len() {
        return false;
    }
    let mut i = 0;
    while i < upto {
        if head[i] != word[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether a listed word names `word`. With `valued` false, exactly: the
/// word is the listed word, or the listed entry written with its own value
/// (`--draft=true` names `--draft=true` and nothing else). With `valued`
/// true, the word is the listed word followed by `=` and a value
/// (`--draft=false` for `--draft`): a word whose meaning the listing does
/// not tell (RFC 2026-12-19-opaque-members-and-valued-words).
pub fn word_names(listed: &[u8], word: &[u8], valued: bool) -> bool {
    if !begins(listed, listed.len(), word) {
        return false;
    }
    if valued {
        word.len() > listed.len() && word[listed.len()] == b'='
    } else {
        word.len() == listed.len()
    }
}

/// Whether some listed word names `word` (see [`word_names`]).
pub fn listed_names(listed: &[Vec<u8>], word: &[u8], valued: bool) -> bool {
    let mut i = 0;
    while i < listed.len() {
        if word_names(&listed[i], word, valued) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether some listed word names some of `words` (see [`word_names`]).
pub fn any_listed(listed: &[Vec<u8>], words: &[Vec<u8>], valued: bool) -> bool {
    let mut i = 0;
    while i < words.len() {
        if listed_names(listed, &words[i], valued) {
            return true;
        }
        i += 1;
    }
    false
}

/// What a listed key says of a command whose read words are `words`: met
/// when some word is a listed word exactly; otherwise unknown when some word
/// is a listed word followed by `=` and a value (a valued word is a doubt,
/// never a miss: `--draft=false` is not told apart from `--draft`);
/// otherwise unmet only when every word was read (`all_read`), else
/// unknown.
pub fn word_fact(listed: &[Vec<u8>], words: &[Vec<u8>], all_read: bool) -> Fact {
    if any_listed(listed, words, false) {
        Fact::Met
    } else if any_listed(listed, words, true) {
        Fact::Unknown
    } else {
        search(all_read, false)
    }
}

/// Whether a rule with these `command_has` and `command_lacks` words
/// judges a command whose read words are `words`. An empty list is an
/// absent key: `command_has` then includes, `command_lacks` excludes
/// nothing.
pub fn in_word_scope(
    has: &[Vec<u8>],
    lacks: &[Vec<u8>],
    words: &[Vec<u8>],
    all_read: bool,
) -> bool {
    let included = if has.is_empty() {
        Fact::Met
    } else {
        word_fact(has, words, all_read)
    };
    let excluded = if lacks.is_empty() {
        Fact::Unmet
    } else {
        word_fact(lacks, words, all_read)
    };
    applies(included, excluded)
}

/// Whether a tool-name pattern takes a tool's name: the pattern is the
/// name, or it ends in `*` and the name begins with the rest. (`tool`,
/// not `name`: Lean reserves the word.)
pub fn pattern_takes(pattern: &[u8], tool: &[u8]) -> bool {
    let n = pattern.len();
    if n > 0 && pattern[n - 1] == b'*' {
        begins(pattern, n - 1, tool)
    } else {
        n == tool.len() && begins(pattern, n, tool)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn w(all: &[&str]) -> Vec<Vec<u8>> {
        all.iter().map(|s| s.as_bytes().to_vec()).collect()
    }

    #[test]
    fn a_listed_word_names_a_word_exactly_and_a_valued_one_is_a_doubt() {
        assert!(word_names(b"--force", b"--force", false));
        assert!(!word_names(b"--force", b"--force=now", false));
        assert!(word_names(b"--force", b"--force=now", true));
        assert!(!word_names(b"--force", b"--force", true));
        assert!(!word_names(b"--force", b"--force-with-lease", false));
        assert!(!word_names(b"--force", b"--force-with-lease", true));
        assert!(!word_names(b"--force", b"--forc", true));
        assert!(!word_names(b"-f", b"-fu", false));
        assert!(word_names(b"--draft=true", b"--draft=true", false));
        assert!(!word_names(b"--draft=true", b"--draft=false", true));
        let listed = w(&["--force", "-f"]);
        assert!(any_listed(&listed, &w(&["origin", "-f"]), false));
        assert!(!any_listed(&listed, &w(&["origin", "main"]), false));
        assert!(!any_listed(&w(&[]), &w(&["-f"]), false));
    }

    #[test]
    fn a_word_that_did_not_read_is_a_doubt_never_an_absence() {
        let listed = w(&["--force"]);
        assert_eq!(word_fact(&listed, &w(&["--force"]), false), Fact::Met);
        assert_eq!(word_fact(&listed, &w(&["origin"]), true), Fact::Unmet);
        assert_eq!(word_fact(&listed, &w(&["origin"]), false), Fact::Unknown);
        let valued = w(&["--force=now"]);
        assert_eq!(word_fact(&listed, &valued, true), Fact::Unknown);
        assert_eq!(
            word_fact(&listed, &w(&["--force=now", "--force"]), true),
            Fact::Met
        );
        assert_eq!(word_fact(&w(&["--force=now"]), &valued, true), Fact::Met);
    }

    #[test]
    fn the_scope_keeps_a_rule_on_a_doubt() {
        let (has, lacks, none) = (w(&["--force"]), w(&["--dry-run"]), vec![]);
        assert!(in_word_scope(&none, &none, &w(&["x"]), true));
        assert!(!in_word_scope(&has, &none, &w(&["origin"]), true));
        assert!(in_word_scope(&has, &none, &w(&["origin"]), false));
        assert!(in_word_scope(&none, &lacks, &w(&["origin"]), false));
        assert!(!in_word_scope(&none, &lacks, &w(&["--dry-run"]), false));
        assert!(!in_word_scope(
            &has,
            &lacks,
            &w(&["--force", "--dry-run"]),
            true
        ));
    }

    #[test]
    fn a_trailing_star_takes_a_prefix_and_nothing_else_changes() {
        assert!(pattern_takes(b"mcp__forge__*", b"mcp__forge__post"));
        assert!(pattern_takes(b"mcp__forge__*", b"mcp__forge__"));
        assert!(!pattern_takes(b"mcp__forge__*", b"mcp__forgery"));
        assert!(pattern_takes(b"*", b"Edit"));
        assert!(pattern_takes(b"Edit", b"Edit"));
        assert!(!pattern_takes(b"Edit", b"Edits"));
        assert!(!pattern_takes(b"Edit", b"Edi"));
        assert!(!pattern_takes(b"", b"Edit"));
        assert!(pattern_takes(b"", b""));
        assert!(!begins(b"ab", 3, b"abc"));
    }
}
