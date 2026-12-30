//! The effort a new session of a model starts on (#1382): the one
//! `[model] effort` names for its `[model] id`, else the one last set for
//! the model with `/effort` or `/model`, else the model's own.
//! `~/.config/writfold/efforts` holds the set ones, a line `ID WORD` for
//! each model. `harness.toml` is never written for it.
use crate::providers::{self, models};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use writfold_harness::event::ModelChoice;
use writfold_harness_view::models::Efforts;
use writfold_runtime::fs::{Keep, lock, replace};

/// Where a starting effort is from, as `/status` says it.
pub const REMEMBERED: &str = "remembered";
pub const DECLARED: &str = "harness.toml";

fn file(home: &Path) -> PathBuf {
    crate::roots::state_dir(home).join("efforts")
}

/// The id and word of a line, when it is `ID WORD`.
fn line(text: &str) -> Option<(&str, &str)> {
    let mut words = text.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some(id), Some(word), None) => Some((id, word)),
        _ => None,
    }
}

/// The remembered words by the model's name as a screen shows it. A file
/// that cannot be read remembers nothing.
pub fn read(home: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(file(home)).unwrap_or_default();
    (text.lines().filter_map(line))
        .map(|(id, word)| (providers::short(id), word.to_owned()))
        .collect()
}

/// Set the line of `id` to `word`, or take it out. Every other line is kept,
/// one that is not `ID WORD` too, and the file is written whole beside
/// itself and moved into place.
pub fn keep(home: &Path, id: &str, word: Option<&str>) -> Result<(), String> {
    let path = file(home);
    // A linked file is written where it lives, so the link stays.
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    let said = |why: std::io::Error| format!("{}: {why}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    let _one = lock(&path).map_err(said)?;
    let held = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
        Err(why) => return Err(said(why)),
    };
    let name = providers::short(id);
    let others = (held.as_deref().unwrap_or_default().lines())
        .filter(|text| line(text).is_none_or(|(id, _)| providers::short(id) != name));
    let mut out: String = others.map(|text| format!("{text}\n")).collect();
    if let Some(word) = word {
        out.push_str(&format!("{} {word}\n", providers::full(id)));
    }
    // Nothing to change, a file that is not there included.
    if out == held.unwrap_or_default() {
        return Ok(());
    }
    replace(&path, out.as_bytes(), Keep::Durable).map_err(said)
}

/// The words `id` takes: any a provider names for a model that is not known.
fn takes(id: &str) -> Vec<&'static str> {
    match models::known(&providers::wire(id)).efforts {
        Efforts::Unknown => writfold_harness::children::effort_names().to_vec(),
        Efforts::Takes(words) => words.to_vec(),
    }
}

/// The model of a new session and its effort, from already-loaded [`crate::standings::Settings`].
pub fn model_with(
    home: Option<&Path>,
    settings: &crate::standings::Settings,
    asked: Option<String>,
) -> (ModelChoice, Vec<String>) {
    let (mut choice, ids) = settings.model(asked);
    let start = Kept::open_with(home, Some(settings)).start(&choice.id);
    choice.effort = start.map(|(word, _)| word);
    (choice, ids)
}

/// The model of a new session and its effort, with the operator's own list
/// for `/model`.
#[cfg(test)]
pub fn model(home: Option<&Path>, asked: Option<String>) -> (ModelChoice, Vec<String>) {
    let (mut choice, ids) = crate::standings::model(home, asked);
    let start = Kept::open(home).start(&choice.id);
    choice.effort = start.map(|(word, _)| word);
    (choice, ids)
}

/// What the operator's files say of efforts.
#[derive(Clone, Debug, Default)]
pub struct Kept {
    home: Option<PathBuf>,
    /// The model `[model] effort` is for, and its word.
    declared: Option<(String, String)>,
    remembered: BTreeMap<String, String>,
}

impl Kept {
    #[cfg(test)]
    pub fn open(home: Option<&Path>) -> Self {
        Self::open_with(home, None)
    }

    pub fn open_with(home: Option<&Path>, settings: Option<&crate::standings::Settings>) -> Self {
        // `[model] effort` is for its `id`, or else the default.
        let (id, effort) = match settings {
            Some(loaded) => loaded.declared_model(),
            None => crate::standings::declared_model(home),
        };
        let id = id.unwrap_or_else(|| crate::provider::DEFAULT_MODEL.to_owned());
        Kept {
            home: home.map(Path::to_path_buf),
            declared: effort.map(|word| (id, word)),
            remembered: home.map(read).unwrap_or_default(),
        }
    }

    /// The word the files give `id`, whether or not it takes it.
    fn said(&self, id: &str) -> Option<(&str, &'static str)> {
        let name = providers::short(id);
        match &self.declared {
            Some((of, word)) if *of == name => Some((word, DECLARED)),
            _ => (self.remembered.get(&name)).map(|word| (word.as_str(), REMEMBERED)),
        }
    }

    /// The effort a session starts `id` on, and where it is from; none is
    /// the model's own.
    pub fn start(&self, id: &str) -> Option<(String, &'static str)> {
        let (word, from) = self.said(id)?;
        takes(id).contains(&word).then(|| (word.to_owned(), from))
    }

    /// What the start says of a word that `id` does not take.
    pub fn unused(&self, id: &str) -> Option<String> {
        let (word, from) = self.said(id)?;
        let takes = takes(id);
        if takes.contains(&word) {
            return None;
        }
        let name = providers::short(id);
        if from == REMEMBERED {
            return Some(format!(
                "the remembered effort {word} is not one {name} takes: not used"
            ));
        }
        let takes = match takes.is_empty() {
            true => "none".to_owned(),
            false => takes.join(", "),
        };
        Some(format!(
            "[model] effort = \"{word}\" is not one {name} takes: not used · it takes {takes}"
        ))
    }

    /// Remember `word` for `id`, none being the model's own, and give what
    /// the row of the choice says of it.
    pub fn set(&mut self, id: &str, word: Option<&str>) -> Option<String> {
        let name = providers::short(id);
        if let Some((of, declared)) = &self.declared
            && *of == name
        {
            return Some(format!("this session only: harness.toml sets {declared}"));
        }
        let home = self.home.as_deref()?;
        Some(match keep(home, id, word) {
            Ok(()) => {
                match word {
                    Some(word) => self.remembered.insert(name, word.to_owned()),
                    None => self.remembered.remove(&name),
                };
                "remembered for new sessions".to_owned()
            }
            Err(why) => format!("not remembered: {why}"),
        })
    }
}

#[cfg(test)]
mod tests;
