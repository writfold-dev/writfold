//! One `kb` line, read (#1713): Core's request with its author written by
//! the host (#1714), a flow's text, or why the line is not run.
use std::path::PathBuf;
use writfold_kb::{Author, Hold, Request, Withheld};

/// Who the reading of a line for its effects names; it never reaches Core.
const NOBODY: &str = "model";

/// A line the tool runs.
pub(crate) enum Line {
    /// Core's request; whether the host wrote a `--by` Core may not take.
    Core {
        request: Box<Request>,
        offered_by: bool,
    },
    /// `flow show`, which Core reads apart from its verbs: the arguments
    /// after `flow`, and the file `--check` compares.
    Flow {
        args: Vec<String>,
        check: Option<PathBuf>,
    },
}

/// Why a line is not a [`Line`].
pub(crate) enum Unread {
    /// It asks for help, which runs nothing.
    Help(String),
    /// Nothing runs, and why.
    Not(String),
}

fn refusal(words: &[String], withheld: Withheld) -> Unread {
    let named = |word: &&String| !word.starts_with('-');
    let verb: Vec<&str> = (words.iter().take(2).take_while(named))
        .map(String::as_str)
        .collect();
    let next = match withheld.next {
        writfold_kb::SHELL => format!(
            "the operator runs `writfold kb {}` in a shell",
            verb.join(" ")
        ),
        next => next.to_owned(),
    };
    Unread::Not(format!(
        "kb {}: not offered to the kb tool: {}; next: {next}",
        verb.join(" "),
        withheld.why
    ))
}

fn not_yours(by: &str) -> Unread {
    Unread::Not(format!(
        "kb: a statement through this tool is the model's and is recorded as by {by}; leave `--by` out. If it is a person's statement you need, ask the operator to make it."
    ))
}

fn names_somebody(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| word == "--by" || word.starts_with("--by="))
}

fn no_author(words: &[String]) -> Unread {
    let verb = words.first().map_or("", String::as_str);
    Unread::Not(format!(
        "kb {verb}: `--by` records nothing for this line; leave it out"
    ))
}

/// `flow show [ID] [--check FILE]`, `--check` against `cwd`.
fn flow(words: &[String], cwd: &std::path::Path) -> Result<Line, Unread> {
    let mut args = words.get(1..).unwrap_or_default().to_vec();
    let mut check = None;
    let mut rest = args.iter_mut();
    while let Some(word) = rest.next() {
        if word == "--check"
            && let Some(file) = rest.next()
        {
            let at = cwd.join(&file);
            file.clone_from(&at.to_string_lossy().into_owned());
            check = Some(at);
        } else if word == "--cwd" {
            return Err(Unread::Not("kb: the call's folder is fixed".into()));
        }
    }
    Ok(Line::Flow { args, check })
}

/// Core's request for `words`, `--by` written where the verb keeps who did
/// it: a line that names anybody else is refused.
fn signed(words: &[String], cwd: PathBuf, by: &str) -> Result<(Box<Request>, bool), Unread> {
    use writfold_app::kb::args::{Parsed, parse};
    let why = match parse(words, cwd.clone()) {
        Parsed::Request(mut request) => {
            if let Hold::Withheld(withheld) = request.verb.offer().hold {
                return Err(refusal(words, withheld));
            }
            let offered = match request.verb.author() {
                None if names_somebody(words) => return Err(no_author(words)),
                None => false,
                Some(Author::Required(said)) if said == by => false,
                Some(Author::Optional(Some(said))) if said == by => false,
                Some(Author::Optional(said @ None)) => {
                    *said = Some(by.to_owned());
                    true
                }
                Some(_) => return Err(not_yours(by)),
            };
            return Ok((request, offered));
        }
        Parsed::Help(text) => return Err(Unread::Help(text.to_string())),
        Parsed::Usage(message) => message,
        Parsed::Refused(error) => error.to_string(),
    };
    // A verb that must name somebody does not parse without `--by`.
    let mut with = words.to_vec();
    with.extend(["--by".to_owned(), by.to_owned()]);
    if let Parsed::Request(mut request) = parse(&with, cwd)
        && matches!(request.verb.author(), Some(Author::Required(_)))
    {
        return match request.verb.offer().hold {
            Hold::Withheld(withheld) => Err(refusal(words, withheld)),
            Hold::Reads | Hold::Writes => Ok((request, false)),
        };
    }
    Err(Unread::Not(why))
}

/// Read `words` for a call in `cwd` whose statements are `by`'s.
pub(crate) fn read(words: &[String], cwd: PathBuf, by: &str) -> Result<Line, Unread> {
    if words
        .iter()
        .any(|arg| arg == "--kb" || arg.starts_with("--kb="))
    {
        return Err(Unread::Not(
            "kb: the session's KB is fixed; --kb is not accepted".into(),
        ));
    }
    if let Some(withheld) = writfold_kb::withheld_line(words) {
        return Err(refusal(words, withheld));
    }
    if words.first().is_some_and(|word| word == "flow") {
        return flow(words, &cwd);
    }
    let (mut request, offered_by) = signed(words, cwd, by)?;
    if request.contain.allow_secret_shape != writfold_kb::workspace::SecretBypass::None {
        request.contain.allow_secret_shape = writfold_kb::workspace::SecretBypass::Model;
    }
    Ok(Line::Core {
        request,
        offered_by,
    })
}

/// [`read`] for what a line would do, before anybody is named.
pub(crate) fn judged(words: &[String], cwd: PathBuf) -> Result<Line, Unread> {
    read(words, cwd, NOBODY)
}

#[cfg(test)]
mod tests;
