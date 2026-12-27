//! The command-line reader the guards share, from
//! [`writfold_core::command`]: simple commands with quotes and escapes
//! removed, here-document bodies set aside as data, and each command's
//! invocation and directory. It never runs or expands anything.
//!
//! A command of our own program (`writfold kb …`) is compared in one order,
//! the verb and its positionals first and every other word after them, as
//! the program's own parser splits the line ([`read_by`]): an option typed
//! between two words of a rule does not step past it. Tested, not proved.
use std::sync::OnceLock;
use writfold_core::command as core;
pub use writfold_core::command::{Dir, Invocation, Why, Word, command, matches, segments};

/// How `writfold kb` reads the words after `kb`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Tail {
    /// The verb and its positionals, in the order the program takes them.
    Split(Vec<String>),
    /// Help is shown and nothing runs.
    Help,
    /// The program does not read this line, or nothing here can.
    Unread,
}

/// The program's own reading of a tail.
pub type Reader = fn(&[String]) -> Tail;

static READER: OnceLock<Reader> = OnceLock::new();

/// Read our own program's lines by `reader`, the parser it runs them with.
/// Every host that judges a call gives it first; until then a line of ours
/// cannot be told, and a rule judges it the strictest way ([`names`]).
pub fn read_by(reader: Reader) {
    // A second caller hands the same parser.
    READER.get_or_init(|| reader);
}

fn read(tail: &[String]) -> Option<Tail> {
    READER.get().map(|reader| reader(tail))
}

fn expansion(word: &str) -> bool {
    word.contains(['$', '`'])
}

/// The words after `writfold kb`, when the command is our program's.
fn tail(words: &[String]) -> Option<&[String]> {
    match words {
        [program, kb, tail @ ..] if program == "writfold" && kb == "kb" => Some(tail),
        _ => None,
    }
}

/// One command's words in the one order, `expands` moved with them.
fn ordered((mut inv, mut expands): (Invocation, Vec<bool>)) -> (Invocation, Vec<bool>) {
    if inv.words.first().is_some_and(|word| word == "writfold.exe") {
        inv.words.splice(..1, ["writfold".to_owned()]);
    }
    let Some(Tail::Split(leading)) = tail(&inv.words).and_then(read) else {
        return (inv, expands);
    };
    let mut rest: Vec<(String, bool)> = (inv.words.iter().enumerate())
        .skip(2)
        .map(|(at, word)| (word.clone(), expands.get(at).copied().unwrap_or(false)))
        .collect();
    let mut first = Vec::with_capacity(leading.len());
    for word in leading {
        match rest.iter().position(|(other, _)| *other == word) {
            Some(at) => first.push(rest.remove(at)),
            // Not a word of the line: leave it as written.
            None => return (inv, expands),
        }
    }
    inv.words.truncate(2);
    expands.resize(2, false);
    for (word, unread) in first.into_iter().chain(rest) {
        inv.words.push(word);
        expands.push(unread);
    }
    (inv, expands)
}

/// [`writfold_core::command::invocations`], our own program's words in the
/// one order.
pub fn invocations(line: &str, cwd: &str, home: Option<&str>) -> Vec<Invocation> {
    (core::invocations(line, cwd, home).into_iter())
        .map(|inv| {
            let unread = vec![false; inv.words.len()];
            ordered((inv, unread)).0
        })
        .collect()
}

/// [`writfold_core::command::read_invocations`], likewise.
pub fn read_invocations(line: &str, cwd: &str, home: Option<&str>) -> Vec<(Invocation, Vec<bool>)> {
    (core::read_invocations(line, cwd, home).into_iter())
        .map(ordered)
        .collect()
}

/// Whether a command of ours cannot be told: the program or a subcommand is
/// an expansion, one of the two words after `kb` is, another program adds
/// words to it, or the program's parser does not read it.
fn unsure(inv: &Invocation) -> bool {
    match inv.words.as_slice() {
        [program, kb, ..] if kb == "kb" && expansion(program) => true,
        [program, sub, ..] if program == "writfold" && sub != "kb" => expansion(sub),
        words => tail(words).is_some_and(|tail| {
            inv.partial
                || tail.iter().take(2).any(|w| expansion(w))
                || !matches!(read(tail), Some(Tail::Split(_) | Tail::Help))
        }),
    }
}

/// Whether a rule's `commands` name `inv`: a whole-word prefix, and for a
/// command of ours that cannot be told, any word after `writfold kb` that
/// the line holds (or an expansion, which may be any of them, or nothing at
/// all where another program adds the words). The rules so named are all
/// judged, so the strictest of them decides.
pub fn names(commands: &[Vec<String>], inv: &Invocation) -> bool {
    if commands.iter().any(|c| matches(c, &inv.words)) {
        return true;
    }
    if !unsure(inv) {
        return false;
    }
    let held = inv.words.get(1..).unwrap_or_default();
    let any = held.iter().any(|w| expansion(w)) || (inv.partial && held.len() == 1);
    commands.iter().any(|command| {
        tail(command).is_some_and(|named| any || named.iter().any(|w| held.contains(w)))
    })
}
