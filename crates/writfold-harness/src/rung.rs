//! The smaller rung (#1295): what would make an `outside` question
//! unnecessary, said as the box's `instead` row and as a refusal's `next:`
//! line. Words for the operator and the model; nothing here decides.
use crate::{detail::strings, tool::Call};

/// The `instead` row of an `outside` call: a folder to work in or to read
/// when the call names one, a tool of Writfold when its first words are a
/// Git verb the host does. Empty where nothing better is known.
pub(crate) fn instead(call: &Call) -> String {
    let (dir, tool) = git(&call.subject);
    let written = strings(&call.args, "write");
    let mut folders = written.clone();
    folders.extend(strings(&call.args, "read"));
    folders.sort();
    folders.dedup();
    let folder = match folders.as_slice() {
        [one] => Some((one.clone(), written.contains(one))),
        // Git named the folder itself; a verb the host does writes there.
        [] => (dir.filter(|at| at.starts_with('/') || at.starts_with("~/")))
            .filter(|_| tool.is_some())
            .map(|at| (at, true)),
        _ => None,
    };
    let folder = folder
        .filter(|(at, _)| !matches!(at.as_str(), "/" | "~" | "~/"))
        .map(|(at, writes)| match writes {
            true => format!("make {at} a work folder"),
            false => format!("ask to read {at}, without leaving the sandbox"),
        });
    let tool = tool.map(|name| format!("use the {name} tool"));
    let said: Vec<String> = folder.into_iter().chain(tool).collect();
    said.join(", and ")
}

/// The folder the line writes is a work folder already: nothing is to be
/// made, only `outside` to be left out.
pub(crate) fn in_work_already(instead: &mut String) {
    let made = instead.replacen(" a work folder", " is a work folder", 1);
    if let Some(rest) = made.strip_prefix("make ") {
        *instead = format!("leave out \"outside\": {rest}");
    }
}

/// The `next:` line of a refused `outside` call that named folders.
pub fn next(args: &str) -> Option<String> {
    if !args.contains("\"outside\":true") {
        return None;
    }
    let named = |key: &str| {
        let folders = strings(args, key);
        (!folders.is_empty()).then(|| format!("\"{key}\": {folders:?}"))
    };
    let (read, write) = (named("read"), named("write"));
    let writes = write.is_some();
    let parts: Vec<String> = read.into_iter().chain(write).collect();
    if parts.is_empty() {
        return None;
    }
    let kept = match writes {
        true => "; the operator can make a folder to write a work folder",
        false => "",
    };
    Some(format!(
        "ask again without \"outside\", with {}{kept}",
        parts.join(" and ")
    ))
}

/// The folder `git -C` names, and the tool that does the verb, of a line
/// whose first words are `git`.
fn git(command: &str) -> (Option<String>, Option<&'static str>) {
    let mut words = command.split_whitespace();
    if words.next() != Some("git") {
        return (None, None);
    }
    let mut dir = None;
    while let Some(word) = words.next() {
        match word {
            "-C" => dir = words.next().map(str::to_owned),
            "-c" => {
                words.next();
            }
            "add" | "commit" => return (dir, Some("commit")),
            "push" => return (dir, Some("push")),
            "worktree" if words.next() == Some("add") => return (dir, Some("worktree")),
            "merge" | "pull" if words.any(|w| w == "--ff-only") => return (dir, Some("forward")),
            "rebase" => return (dir, Some("forward")),
            _ => break,
        }
    }
    (dir, None)
}

#[cfg(test)]
mod tests;
