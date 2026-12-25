//! The words of a configured command line that name a file which would run.
//! This reads the forms Git's own tools write; it is no shell.

/// How a word is looked up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum How {
    /// A command: a bare name is found on `PATH` alone, never beside it.
    Command,
    /// A file that a command reads, or a word written as a file's name.
    File,
    /// What it names is only known once it runs.
    Unread,
}

const SHELLS: [&str; 4] = ["sh", "bash", "dash", "zsh"];
/// What runs the command that follows its options.
const BEFORE: [&str; 3] = ["env", "exec", "nice"];
const INTERPRETERS: [&str; 3] = ["perl", "ruby", "node"];

/// The words of a command line to look for, and what was seen on the way.
#[derive(Default)]
pub(super) struct Read {
    pub words: Vec<(String, How)>,
    /// A Python runs a module or a text, with neither `-I` nor `-P`.
    pub unsafe_python: bool,
}

/// Read `value`.
pub(super) fn may_run(value: &str) -> Read {
    let mut out = Read::default();
    out.line(value);
    out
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

/// Whether `word` sets a variable for the command after it.
fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn is_python(name: &str) -> bool {
    name.strip_prefix("python")
        .is_some_and(|version| version.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// `word` with a leading `$HOME`, `${HOME}` or `~` as the folder it is.
fn expanded(word: &str) -> String {
    let home = std::env::var("HOME").ok();
    let rest = ["$HOME", "${HOME}", "~"]
        .iter()
        .filter_map(|name| word.strip_prefix(name))
        .find(|rest| rest.is_empty() || rest.starts_with('/'));
    match (home, rest) {
        (Some(home), Some(rest)) => format!("{home}{rest}"),
        _ => word.to_owned(),
    }
}

impl Read {
    fn line(&mut self, value: &str) {
        for words in segments(value) {
            self.command(&words);
        }
    }

    fn push(&mut self, word: &str, how: How) {
        self.words.push((expanded(word), how));
    }

    /// The program itself, or the file a shell or an interpreter reads:
    /// where that word is only known when it runs, it cannot be read.
    fn run(&mut self, word: &str, how: How) {
        let word = expanded(word);
        let how = match word.contains(['$', '`']) {
            true => How::Unread,
            false => how,
        };
        self.words.push((word, how));
    }

    /// The parts of `word` that are written as a file's name.
    fn paths(&mut self, word: &str) {
        for part in word.split('=').filter(|part| part.contains(['/', '.'])) {
            self.push(part, How::File);
        }
    }

    fn command(&mut self, words: &[String]) {
        // What a shell reads before a command.
        let keywords = ["{", "}", "!", "if", "then", "else", "do", "while"];
        let skipped = words
            .iter()
            .take_while(|word| keywords.contains(&word.as_str()))
            .count();
        let words = words.get(skipped..).unwrap_or_default();
        let start = words.iter().take_while(|word| assigns(word)).count();
        let (before, words) = words.split_at(start);
        before.iter().for_each(|word| self.paths(word));
        let Some((program, rest)) = words.split_first() else {
            return;
        };
        self.run(program, How::Command);
        let name = program.rsplit('/').next().unwrap_or(program);
        if BEFORE.contains(&name) {
            self.before(name, rest);
        } else if SHELLS.contains(&name) {
            self.shell(rest);
        } else if is_python(name) {
            self.python(rest);
        } else if INTERPRETERS.contains(&name) || name == "." || name == "source" {
            self.interpreter(rest);
        } else {
            rest.iter().for_each(|word| self.paths(word));
        }
    }

    /// `env`, `exec` and `nice`: their options, then a command.
    fn before(&mut self, name: &str, mut rest: &[String]) {
        let takes_value: &[&str] = match name {
            "env" => &["-u", "--unset", "-C", "--chdir", "-S", "--split-string"],
            "exec" => &["-a"],
            _ => &["-n"],
        };
        let mut folder = None;
        while let Some((word, after)) = rest.split_first() {
            if !word.starts_with('-') && word.parse::<i32>().is_err() {
                break;
            }
            rest = after;
            if takes_value.contains(&word.as_str())
                && let Some((value, after)) = rest.split_first()
            {
                rest = after;
                match word.as_str() {
                    "-C" | "--chdir" => folder = Some(value.trim_end_matches('/')),
                    "-S" | "--split-string" => self.line(value),
                    _ => {}
                }
            }
        }
        let from = self.words.len();
        self.command(rest);
        // What is named from the folder it changes to is named from there.
        if let Some(folder) = folder {
            let moved: Vec<_> = (self.words.iter().skip(from))
                .filter(|(word, how)| *how != How::Unread && !word.starts_with('/'))
                .map(|(word, _)| (format!("{folder}/{word}"), How::File))
                .collect();
            self.words.extend(moved);
        }
    }

    /// A shell's options, then a command line after `-c`, else a script.
    fn shell(&mut self, rest: &[String]) {
        let mut words = rest.iter();
        let mut command = false;
        while let Some(word) = words.next() {
            if let Some(option) = word.strip_prefix(['-', '+']) {
                if option.starts_with('-') {
                    self.paths(word);
                    continue;
                }
                command |= option.contains('c');
                // `-o pipefail`, `-O extglob`: a name, no file.
                if option.ends_with(['o', 'O']) {
                    words.next();
                }
                continue;
            }
            match command {
                true => self.line(word),
                false => self.run(word, How::File),
            }
            break;
        }
        words.for_each(|word| self.paths(word));
    }

    /// A Python's options, which may be written as one.
    fn python(&mut self, rest: &[String]) {
        let mut words = rest.iter();
        let (mut apart, mut runs) = (false, false);
        while let Some(word) = words.next() {
            let Some(option) = word.strip_prefix('-') else {
                self.run(word, How::File);
                break;
            };
            if option.starts_with('-') {
                self.paths(word);
                continue;
            }
            // The letters before the one that takes the rest.
            let taking = option.find(['m', 'c', 'W', 'X']);
            let flags = taking.map_or(option, |at| option.get(..at).unwrap_or(option));
            apart |= flags.contains(['I', 'P']);
            let Some(at) = taking else {
                continue;
            };
            let letter = option.get(at..=at).unwrap_or_default();
            let joined = option.get(at + 1..).filter(|value| !value.is_empty());
            let value = joined.or_else(|| words.next().map(String::as_str));
            match letter {
                // A module's name is no file's.
                "m" => runs = true,
                "c" => {
                    runs = true;
                    for part in value.into_iter().flat_map(segments).flatten() {
                        self.paths(&part);
                    }
                }
                _ => {
                    value.into_iter().for_each(|value| self.paths(value));
                    continue;
                }
            }
            break;
        }
        words.for_each(|word| self.paths(word));
        self.unsafe_python |= runs && !apart;
    }

    /// The file it reads is its first word that is no option.
    fn interpreter(&mut self, rest: &[String]) {
        let mut words = rest.iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "-e" => {
                    for part in words.next().into_iter().flat_map(|code| segments(code)) {
                        part.iter().for_each(|word| self.paths(word));
                    }
                    break;
                }
                "-I" | "-r" => words.next().into_iter().for_each(|one| self.paths(one)),
                option if option.starts_with('-') => self.paths(option),
                file => {
                    self.run(file, How::File);
                    break;
                }
            }
        }
        words.for_each(|word| self.paths(word));
    }
}
