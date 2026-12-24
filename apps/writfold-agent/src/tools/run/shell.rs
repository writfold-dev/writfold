//! What to add when a contained line failed because it was written for
//! another shell or home (#1312): `sh` reads it, not Bash, and `~` is an
//! empty scratch folder. A note is added only where the output shows it.

const BASH: &str = "note: the line was read by `sh`, not Bash, which has no `{a,b}`, `[[ ]]` or arrays; write it for `sh`, or use `bash -c` where Bash is installed\n";
const HOME: &str = "note: inside the sandbox `~` and `$HOME` are an empty scratch folder at /tmp; name the folder by its full path\n";

/// Words of `sh`'s own that say it met something of Bash's.
const SAID: [&str; 5] = [
    "Syntax error:",
    "Bad substitution",
    "[[: not found",
    "source: not found",
    "function: not found",
];

/// The notes for a line `sh` read and failed, whose result is `output`.
pub(super) fn notes(line: &str, output: &str) -> String {
    let mut out = String::new();
    let own = |said: &str| {
        (said.starts_with("/bin/sh: ") || said.starts_with("sh: "))
            && SAID.iter().any(|words| said.contains(words))
    };
    // A brace list Bash would have expanded, met again as it was written.
    let unexpanded = (line.split_whitespace())
        .filter(|word| braced(word))
        .any(|word| output.contains(word));
    if unexpanded || output.lines().any(own) {
        out.push('\n');
        out.push_str(BASH);
    }
    let home = (line.split([' ', '\t', '\n', '=', ';', '&', '|', '(']))
        .any(|word| word == "~" || word.starts_with("~/"))
        || line.contains("$HOME")
        || line.contains("${HOME}");
    if home && output.contains("/tmp/") {
        out.push('\n');
        out.push_str(HOME);
    }
    out
}

/// Whether `word` holds `{a,b}`: `${x}` and `{}` are not one.
fn braced(word: &str) -> bool {
    word.match_indices('{').any(|(at, _)| {
        let before = word.get(..at).unwrap_or_default();
        let inside = word.get(at..).and_then(|rest| rest.split_once('}'));
        !before.ends_with('$') && inside.is_some_and(|(list, _)| list.contains(','))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_added_only_where_the_output_shows_the_reason() {
        let bash = [
            (
                "ls ../{one,two}",
                "ls: cannot access '../{one,two}': No such file\n",
            ),
            ("[[ -f a ]] && cat a", "/bin/sh: 1: [[: not found\n"),
            ("x=(a b)", "/bin/sh: 1: Syntax error: \"(\" unexpected\n"),
        ];
        for (line, output) in bash {
            assert_eq!(notes(line, output), format!("\n{BASH}"), "{line}");
        }
        let home = [
            ("ls ~/.cache/tool", "ls: cannot access '/tmp/.cache/tool'\n"),
            ("cat \"$HOME/x\"", "cat: /tmp/x: No such file\n"),
        ];
        for (line, output) in home {
            assert_eq!(notes(line, output), format!("\n{HOME}"), "{line}");
        }
        for (line, output) in [
            ("cargo test", "error: Syntax error: in a test\n"),
            ("echo ${a},{}; false", "1,{}\n"),
            ("ls /tmp/none", "ls: cannot access '/tmp/none'\n"),
            ("git log HEAD~/x", "fatal: /tmp/x\n"),
            ("ls ~/x", "ls: cannot access '/h/x'\n"),
        ] {
            assert_eq!(notes(line, output), "", "{line}");
        }
    }
}
