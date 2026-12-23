//! A draft's four texts in the operator's editor (#890): written to a file
//! beside the draft, edited, read back and redacted again.
use std::path::Path;
use std::process::Command;
use writfold_kb::report::{self, Draft, Record};

const HEAD: &str = "Edit the text under each heading and keep the headings. It is redacted\nagain when you save and quit.\n";
const NAMES: [&str; 4] = ["title", "expected", "got", "repro"];

fn heading(name: &str) -> String {
    format!("=== {name}")
}

fn written(record: &Record) -> String {
    let texts = [&record.title, &record.expected, &record.got, &record.repro];
    let mut out = HEAD.to_owned();
    for (name, text) in NAMES.into_iter().zip(texts) {
        out.push_str(&format!("{}\n{text}\n", heading(name)));
    }
    out
}

/// The text under each heading, in order.
fn read(file: &str) -> Result<[String; 4], String> {
    let mut texts: [Vec<&str>; 4] = Default::default();
    let mut found = 0_usize;
    for line in file.lines() {
        if NAMES.get(found).is_some_and(|name| line == heading(name)) {
            found = found.saturating_add(1);
        } else if let Some(text) = found.checked_sub(1).and_then(|at| texts.get_mut(at)) {
            text.push(line);
        }
    }
    if found != NAMES.len() {
        return Err("the headings were changed; the draft is as it was".to_owned());
    }
    Ok(texts.map(|lines| lines.join("\n").trim().to_owned()))
}

/// The editor the operator set.
pub fn editor() -> Result<String, String> {
    ["VISUAL", "EDITOR"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|set| !set.is_empty()))
        .ok_or_else(|| "set VISUAL or EDITOR to edit a draft".to_owned())
}

/// Runs `editor` on `file`. The terminal is the editor's meanwhile.
pub fn run(editor: &str, file: &Path) -> Result<(), String> {
    let done = Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$@\""))
        .arg("sh")
        .arg(file)
        .status()
        .map_err(|why| format!("the editor did not start: {why}"))?;
    match done.success() {
        true => Ok(()),
        false => Err(format!("the editor ended {done}; the draft is as it was")),
    }
}

/// Puts the draft `id` through `edit` and keeps what comes back.
pub fn edit(
    (kb, cwd): (&Path, &Path),
    id: &str,
    edit: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let drafts = report::drafts_at(kb, cwd).map_err(|why| why.to_string())?;
    let record = (drafts.load(id).map_err(|why| why.to_string())?)
        .ok_or_else(|| format!("no report {id}"))?;
    let file = (drafts.scratch(id, &written(&record))).map_err(|why| why.to_string())?;
    let back =
        edit(&file).and_then(|()| std::fs::read_to_string(&file).map_err(|why| why.to_string()));
    std::fs::remove_file(&file).ok();
    let [title, expected, got, repro] = read(&back?)?;
    let (login, home) = writfold_app::kb::who();
    let draft = Draft {
        about: record.about,
        kind: record.kind.word().to_owned(),
        title,
        expected,
        got,
        repro: Some(repro),
        login,
        secrets: writfold_app::kb::private_values(home.as_deref()),
        home,
        ..Draft::default()
    };
    report::reword(kb, cwd, id, &draft, writfold_kb::time::now()).map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_are_read_back_from_under_their_headings() -> Result<(), String> {
        let file = format!(
            "{HEAD}=== title\nA title\n=== expected\nOne\n\n=== three\n=== got\nTwo\n=== repro\n\n"
        );
        let [title, expected, got, repro] = read(&file)?;
        assert_eq!(title, "A title");
        assert_eq!(expected, "One\n\n=== three");
        assert_eq!((got.as_str(), repro.as_str()), ("Two", ""));
        assert!(read("=== title\nx\n=== got\ny\n").is_err());
        Ok(())
    }
}
