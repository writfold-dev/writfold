//! A Git configuration file, read as Git reads it (#1674). This module is the
//! one reader of that text: every question about a clone's remotes, its user,
//! its work tree or its partial state is asked of [`read`], and nothing else
//! splits such a file (quality rule `git-config-read`). No Git is started:
//! these questions are asked at session start, in the guard hook and before
//! the sandbox is built, where a call costs a process or the file is not yet
//! one Git may be started on.
//!
//! [`read`] follows no include: [`Config::includes`] names them, and a caller
//! that must follow them decides which.
use std::path::{Path, PathBuf};

/// A section as Git names it: the section in lower case, the subsection as
/// written between quotes, or in lower case after a dot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub sub: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// A section header.
    Header(Section),
    /// A variable of a section: its key in lower case, and its value, `None`
    /// for a key written alone.
    Variable(Section, String, Option<String>),
    /// A line Git would not read, by its number. Git refuses the whole file
    /// for one; a caller that must not guess refuses too.
    Unread(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub items: Vec<Item>,
}

impl Config {
    /// Whether Git would read every line. A caller that must not guess
    /// refuses a file that is not whole, as Git does.
    pub fn whole(&self) -> bool {
        !self.items.iter().any(|i| matches!(i, Item::Unread(_)))
    }

    /// Every variable in the order written.
    pub fn variables(&self) -> impl Iterator<Item = (&Section, &str, Option<&str>)> {
        self.items.iter().filter_map(|item| match item {
            Item::Variable(at, key, value) => Some((at, key.as_str(), value.as_deref())),
            _ => None,
        })
    }

    /// The remotes in the order they first appear, each with the first
    /// `url` written for it.
    pub fn remotes(&self) -> Vec<(String, Option<String>)> {
        let mut found: Vec<(String, Option<String>)> = Vec::new();
        for item in &self.items {
            let (at, url) = match item {
                Item::Header(at) => (at, None),
                Item::Variable(at, key, value) => (
                    at,
                    (key == "url").then(|| value.clone().unwrap_or_default()),
                ),
                Item::Unread(_) => continue,
            };
            let named = at.sub.as_ref().filter(|name| !name.is_empty());
            let Some(name) = named.filter(|_| at.name == "remote") else {
                continue;
            };
            match found.iter_mut().find(|(seen, _)| seen == name) {
                Some((_, first)) => *first = first.take().or(url),
                None => found.push((name.clone(), url)),
            }
        }
        found
    }

    /// The paths of `include.path` and `includeIf.*.path`, in order. Every
    /// `includeIf` is taken, whatever its condition says: each could apply to
    /// some command, and a caller here is safer with one file too many.
    pub fn includes(&self) -> impl Iterator<Item = &str> {
        self.variables()
            .filter(|(at, key, _)| {
                *key == "path" && (at.name == "include" || at.name == "includeif")
            })
            .filter_map(|(_, _, value)| value)
    }
}

/// The configuration file of the Git directory `dir`.
pub fn file(dir: &Path) -> PathBuf {
    dir.join("config")
}

/// The file an include of `from` names: under `home` for `~/`, else relative
/// to the file that includes it.
pub fn included(from: &Path, value: &str, home: Option<&str>) -> PathBuf {
    match value.strip_prefix("~/").zip(home) {
        Some((rest, home)) => Path::new(home).join(rest),
        None => from.parent().unwrap_or(Path::new(".")).join(value),
    }
}

/// A line as written, for the two gates that admit only the plainest form of
/// a file and refuse the rest: blank and comment lines left out, each line
/// trimmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line<'a> {
    /// A line that starts a section header; `inner` is what stands between the
    /// brackets when the line also ends with one.
    Header {
        line: &'a str,
        inner: Option<&'a str>,
    },
    /// Any other line, at its first `=`.
    Assignment {
        line: &'a str,
        key: &'a str,
        value: Option<&'a str>,
    },
}

pub fn written(text: &str) -> impl Iterator<Item = Line<'_>> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(['#', ';']))
        .map(|line| match line.strip_prefix('[') {
            Some(rest) => Line::Header {
                line,
                inner: rest.strip_suffix(']'),
            },
            None => match line.split_once('=') {
                Some((key, value)) => Line::Assignment {
                    line,
                    key,
                    value: Some(value),
                },
                None => Line::Assignment {
                    line,
                    key: line,
                    value: None,
                },
            },
        })
}

/// Git's own blank characters.
fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn of_a_key(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-'
}

/// The characters of a file, with `\r\n` read as the end of a line.
struct Chars<'a> {
    rest: std::str::Chars<'a>,
    line: usize,
    /// The last character taken ended a line, or the text is at its end.
    ended: bool,
}

impl Chars<'_> {
    /// The next character; past the end, ends of lines, as Git reads them.
    fn next(&mut self) -> char {
        if self.ended {
            self.line = self.line.saturating_add(1);
        }
        let c = match self.rest.next() {
            Some('\r') if self.rest.as_str().starts_with('\n') => {
                self.rest.next();
                '\n'
            }
            Some(c) => c,
            None => '\n',
        };
        self.ended = c == '\n';
        c
    }

    fn done(&self) -> bool {
        self.rest.as_str().is_empty()
    }

    fn drop_line(&mut self) {
        while !self.ended {
            self.next();
        }
    }
}

/// The header after its `[`, up to and with its `]`.
fn header(chars: &mut Chars<'_>) -> Option<Section> {
    let mut name = String::new();
    loop {
        let c = chars.next();
        match c {
            ']' if !name.is_empty() => return Some(dotted(&name)),
            '\n' => return None,
            c if blank(c) => return quoted(chars, name),
            c if of_a_key(c) || c == '.' => name.push(c.to_ascii_lowercase()),
            _ => return None,
        }
    }
}

fn dotted(name: &str) -> Section {
    match name.split_once('.') {
        Some((name, sub)) => Section {
            name: name.to_owned(),
            sub: Some(sub.to_owned()),
        },
        None => Section {
            name: name.to_owned(),
            sub: None,
        },
    }
}

/// `[name "Sub"]` after the blank behind the name.
fn quoted(chars: &mut Chars<'_>, name: String) -> Option<Section> {
    let mut c = chars.next();
    while c != '\n' && blank(c) {
        c = chars.next();
    }
    if c != '"' {
        return None;
    }
    let mut sub = String::new();
    loop {
        match chars.next() {
            '"' => break,
            '\n' => return None,
            '\\' => match chars.next() {
                '\n' => return None,
                c => sub.push(c),
            },
            c => sub.push(c),
        }
    }
    if chars.next() != ']' {
        return None;
    }
    let mut at = dotted(&name);
    at.sub = Some(match at.sub {
        Some(before) => format!("{before}.{sub}"),
        None => sub,
    });
    Some(at)
}

/// The value after `=`, to the end of its line or lines.
fn value(chars: &mut Chars<'_>) -> Option<String> {
    let mut read = String::new();
    // The length up to the last character that is not an unquoted blank.
    let mut kept = 0;
    let (mut quote, mut comment) = (false, false);
    loop {
        let c = chars.next();
        if c == '\n' {
            if quote {
                return None;
            }
            read.truncate(kept);
            return Some(read);
        }
        if comment {
            continue;
        }
        if blank(c) && !quote {
            if !read.is_empty() {
                read.push(c);
            }
            continue;
        }
        if !quote && (c == ';' || c == '#') {
            comment = true;
            continue;
        }
        // Anything that is not a blank keeps the blanks before it, the
        // backslash of a continued line and a quote too.
        kept = read.len();
        let c = match c {
            '\\' => match chars.next() {
                '\n' => continue,
                't' => '\t',
                'b' => '\u{8}',
                'n' => '\n',
                c @ ('\\' | '"') => c,
                _ => return None,
            },
            '"' => {
                quote = !quote;
                continue;
            }
            c => c,
        };
        read.push(c);
        kept = read.len();
    }
}

/// A key that starts with `first`, and its value.
fn variable(chars: &mut Chars<'_>, first: char) -> Option<(String, Option<String>)> {
    let mut key = String::from(first.to_ascii_lowercase());
    let mut c = chars.next();
    while of_a_key(c) {
        key.push(c.to_ascii_lowercase());
        c = chars.next();
    }
    while c == ' ' || c == '\t' {
        c = chars.next();
    }
    match c {
        '\n' => Some((key, None)),
        '=' => value(chars).map(|value| (key, Some(value))),
        _ => None,
    }
}

/// What `text` says, in the order written.
pub fn read(text: &str) -> Config {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut chars = Chars {
        rest: text.chars(),
        line: 1,
        ended: false,
    };
    let mut items = Vec::new();
    // Keys before the first header have no section, as Git lists them.
    let outside = Section {
        name: String::new(),
        sub: None,
    };
    let mut section = outside.clone();
    while !chars.done() {
        let c = chars.next();
        let read = match c {
            c if blank(c) => continue,
            '#' | ';' => {
                chars.drop_line();
                continue;
            }
            '[' => {
                let found = header(&mut chars);
                section = found.clone().unwrap_or_else(|| outside.clone());
                found.map(Item::Header)
            }
            c if c.is_ascii_alphabetic() => variable(&mut chars, c)
                .map(|(key, value)| Item::Variable(section.clone(), key, value)),
            _ => None,
        };
        match read {
            Some(item) => items.push(item),
            None => {
                items.push(Item::Unread(chars.line));
                chars.drop_line();
            }
        }
    }
    Config { items }
}
