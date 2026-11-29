//! Whether a gate's `argv` is a program invocation (#228): `argv` is
//! executed directly, never by a shell, so a shell operator handed to the
//! program as an argument (`["true", "&&", "cargo", "test"]` runs `true`
//! and records a pass for a check that never ran) or a shell word as the
//! program (`!`, `if`) names no check. [`direct`] decides it and is
//! translated and proved (`proofs/Writfold/Direct.lean`, linked to
//! `Calculus.Tri.all`); [`reserved`] is the word table, tested.

/// What an `argv` is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direct {
    /// A program and its arguments.
    Program,
    /// The first element is a shell word, not a program.
    ShellWord,
    /// The element at this index is the first `&&` or `||`.
    Operator(usize),
}

/// Whether `word` is `&&` or `||`. `;`, `|`, `&` and redirections are
/// text a program can be given (`cut -d | -f1`, `find … -exec ls {} ;`).
pub fn operator(word: &[u8]) -> bool {
    word.len() == 2
        && ((word[0] == b'&' && word[1] == b'&') || (word[0] == b'|' && word[1] == b'|'))
}

/// What `argv` is, given whether its first element is a shell word
/// ([`reserved`]): a shell word first is [`Direct::ShellWord`]; else the
/// first `&&` or `||` is the witness; else a program.
pub fn direct(first_reserved: bool, argv: &[alloc::vec::Vec<u8>]) -> Direct {
    if first_reserved {
        return Direct::ShellWord;
    }
    let mut i = 0;
    while i < argv.len() {
        if operator(&argv[i]) {
            return Direct::Operator(i);
        }
        i += 1;
    }
    Direct::Program
}

/// The shell's reserved and grouping words: as a program, each fails to
/// start or means something only a shell gives it. `time` is not here: it
/// is also a program (`/usr/bin/time`).
pub const RESERVED: [&str; 20] = [
    "if", "then", "else", "elif", "do", "while", "until", "!", "{", "}", "fi", "done", "for",
    "case", "esac", "in", "function", "select", "[[", "]]",
];

/// Whether `word` is one of [`RESERVED`].
pub fn reserved(word: &[u8]) -> bool {
    RESERVED.iter().any(|r| r.as_bytes() == word)
}

#[cfg(test)]
mod tests {
    use super::{Direct, RESERVED, direct, reserved};
    use alloc::vec::Vec;

    fn argv(words: &[&str]) -> Vec<Vec<u8>> {
        words.iter().map(|w| w.as_bytes().to_vec()).collect()
    }

    fn judge(words: &[&str]) -> Direct {
        let a = argv(words);
        direct(a.first().is_some_and(|w| reserved(w)), &a)
    }

    #[test]
    fn operators_and_shell_words_are_refused_text_is_not() {
        assert_eq!(judge(&["true", "&&", "cargo", "test"]), Direct::Operator(1));
        assert_eq!(judge(&["a", "||", "b"]), Direct::Operator(1));
        assert_eq!(judge(&["echo", "ok", "&&", "false"]), Direct::Operator(2));
        assert_eq!(
            judge(&["!", "grep", "-rq", "TODO", "src"]),
            Direct::ShellWord
        );
        assert_eq!(judge(&["if", "true"]), Direct::ShellWord);
        for ok in [
            &["cut", "-d", "|", "-f1"][..],
            &["find", ".", "-exec", "ls", "{}", ";"],
            &["time", "make"],
            &["sh", "-c", "a && b"],
            &["[", "-f", "x", "]"],
            &["test", "-d", "src"],
            &["make", "&"],
            &[],
        ] {
            assert_eq!(judge(ok), Direct::Program, "{ok:?}");
        }
        // A reserved word later in argv is an argument, not a refusal.
        assert_eq!(judge(&["echo", "if"]), Direct::Program);
    }

    /// The guard reader's keywords are this table's opening words plus
    /// `time` (`command/invoke.rs`); the two lists may not drift.
    #[test]
    fn the_guard_keywords_open_this_table() {
        let keywords = super::super::invoke::KEYWORDS;
        let opening: Vec<&str> = keywords.iter().copied().filter(|k| *k != "time").collect();
        assert_eq!(opening, RESERVED[..opening.len()]);
        assert!(keywords.contains(&"time") && !RESERVED.contains(&"time"));
    }
}
