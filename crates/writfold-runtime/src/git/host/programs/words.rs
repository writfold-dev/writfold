//! The words of a configured command line that name a file which would run.
//! This reads the forms Git's own tools write; it is no shell.

/// How a word is looked up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum How {
    /// A command: a bare name is found on `PATH` alone, never beside it.
    Command,
    /// A file that a command reads, or a word written as a file's name.
    File,
}

const SHELLS: [&str; 4] = ["sh", "bash", "dash", "zsh"];
/// What runs the command that follows its options.
const BEFORE: [&str; 3] = ["env", "exec", "nice"];
const INTERPRETERS: [&str; 5] = ["python", "python3", "perl", "ruby", "node"];

/// The words of `value` to look for.
pub(super) fn may_run(value: &str) -> Vec<(String, How)> {
    let mut out = Vec::new();
    line(value, &mut out);
    out
}

fn line(value: &str, out: &mut Vec<(String, How)>) {
    for words in segments(value) {
        command(&words, out);
    }
}

/// The commands of a line, each its words with the quotes taken off.
fn segments(value: &str) -> Vec<Vec<String>> {
    let (mut all, mut words) = (Vec::new(), Vec::new());
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None | Some('"'), '\\') => word.get_or_insert_default().extend(chars.next()),
            (None, ';' | '|' | '&' | '(' | ')' | '\n') => {
                words.extend(word.take());
                all.push(std::mem::take(&mut words));
            }
            (None, _) if c.is_whitespace() || c == '<' || c == '>' => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    all.push(words);
    all
}

/// The parts of `word` that are written as a file's name.
fn paths(word: &str, out: &mut Vec<(String, How)>) {
    let named = (word.split('=')).filter(|part| part.contains(['/', '.']));
    out.extend(named.map(|part| (part.to_owned(), How::File)));
}

/// Whether `word` sets a variable for the command after it.
fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn command(words: &[String], out: &mut Vec<(String, How)>) {
    let start = words.iter().take_while(|word| assigns(word)).count();
    let (before, words) = words.split_at(start);
    before.iter().for_each(|word| paths(word, out));
    let Some((program, rest)) = words.split_first() else {
        return;
    };
    out.push((program.clone(), How::Command));
    let name = program.rsplit('/').next().unwrap_or(program);
    if BEFORE.contains(&name) {
        // Its options, and a number one of them takes.
        let skipped = (rest.iter())
            .take_while(|word| word.starts_with('-') || word.parse::<i32>().is_ok())
            .count();
        command(rest.get(skipped..).unwrap_or_default(), out);
    } else if SHELLS.contains(&name) {
        operands(rest, Some('c'), out);
    } else if INTERPRETERS.contains(&name) || name == "." {
        operands(rest, None, out);
    } else {
        rest.iter().for_each(|word| paths(word, out));
    }
}

/// What a shell or an interpreter is given: the file it reads is its first
/// word that is no option. `shell` names the option after which a command
/// line stands.
fn operands(words: &[String], shell: Option<char>, out: &mut Vec<(String, How)>) {
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let Some(option) = word.strip_prefix('-') else {
            out.push((word.clone(), How::File));
            break;
        };
        match shell {
            Some(letter) if !option.starts_with('-') && option.contains(letter) => {
                if let Some(text) = words.next() {
                    line(text, out);
                }
                break;
            }
            // A module's name, which is no file's.
            None if option == "m" => {
                words.next();
                break;
            }
            None if option == "c" || option == "e" => {
                for text in words.next().into_iter().flat_map(|code| segments(code)) {
                    text.iter().for_each(|word| paths(word, out));
                }
                break;
            }
            None if ["I", "W", "X", "r"].contains(&option) => {
                words.next().into_iter().for_each(|one| paths(one, out));
            }
            _ => paths(word, out),
        }
    }
    words.for_each(|word| paths(word, out));
}
