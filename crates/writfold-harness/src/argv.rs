//! One plain argv (#547): a command that is only words. Such a command is
//! run without a shell, so a session approval's prefix is matched against
//! the words that run. Anything the shell would read as more (quoting,
//! expansion, redirection, a pipe, a list, a glob, a comment, a newline, an
//! assignment or a word only a shell knows) is not one, runs through
//! `sh -c` and can be approved once only. The parser is tested, not
//! proved: a string it accepts splits into the same words under `sh`.

/// Words a shell treats as syntax or as its own built-ins when first: a
/// program of that name is not what the shell would run.
const SHELL_FIRST: [&str; 40] = [
    ".", ":", "[", "alias", "bg", "break", "case", "cd", "command", "continue", "do", "done",
    "elif", "else", "esac", "eval", "exec", "exit", "export", "fc", "fg", "fi", "for", "function",
    "if", "in", "jobs", "readonly", "return", "select", "set", "shift", "source", "then", "time",
    "trap", "umask", "unset", "until", "while",
];

/// The words of `command`, or none when it is not one plain argv.
pub fn words(command: &str) -> Option<Vec<String>> {
    let plain = |c: char| !c.is_control() && !"|&;<>()$`\\\"'*?[]{}~#!".contains(c);
    if !command.chars().all(|c| plain(c) || c == ' ') {
        return None;
    }
    let words: Vec<String> = command.split(' ').map(str::to_owned).collect();
    if words.iter().any(String::is_empty) {
        return None;
    }
    let first = words.first()?;
    // `NAME=value cmd` sets a variable in a shell; direct execution would
    // look for a program of that name.
    if first.contains('=') || SHELL_FIRST.contains(&first.as_str()) {
        return None;
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn plain_words_are_words_and_anything_more_is_not() {
        assert_eq!(
            words("git push origin main"),
            Some(
                ["git", "push", "origin", "main"]
                    .map(str::to_owned)
                    .to_vec()
            )
        );
        for more in [
            "ls | wc",
            "a && b",
            "echo $HOME",
            "echo \"x\"",
            "echo 'x'",
            "ls *.rs",
            "cat < f",
            "echo a; echo b",
            "echo `x`",
            "a  b",
            " a",
            "a ",
            "echo a\nb",
            "echo ~",
            "echo #c",
            "FOO=bar make",
            "cd src",
            "exit 3",
            "if x",
            "time make",
            ". env",
            "! x",
            "echo a\\b",
            "echo {a,b}",
            "echo [a]",
            "echo (a)",
            "echo a>b",
            "",
        ] {
            assert_eq!(words(more), None, "{more:?}");
        }
    }
}
