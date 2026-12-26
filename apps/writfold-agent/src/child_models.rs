//! What the host tells the engine about children's models at each start
//! (#975): the session's choice, the operator's `[model] children`, the
//! project's, and the efforts each known model takes.
use crate::{
    providers::{self, models},
    roots::Declared,
};
use std::path::{Path, PathBuf};
use writfold_harness::{
    children::{Listed, Takes, Told},
    drive::Driver,
    event::{Event, ModelChoice},
    port::Model,
};
use writfold_harness_view::models::Efforts;

/// Both lists' models, and of each only the efforts both allow.
fn meet(held: Vec<Listed>, theirs: &[Listed]) -> Vec<Listed> {
    let both = |mut one: Listed| {
        let other = theirs.iter().find(|row| row.id == one.id)?;
        one.efforts = match (one.efforts, &other.efforts) {
            (Some(mine), Some(more)) => Some(
                mine.into_iter()
                    .filter(|word| more.contains(word))
                    .collect(),
            ),
            (mine, more) => mine.or_else(|| more.clone()),
        };
        Some(one)
    };
    held.into_iter().filter_map(both).collect()
}

/// What `file` says, or none where nothing stands. The models it lists for
/// children are named in full.
fn read(file: &Path) -> Result<Option<Declared>, String> {
    let Some(text) = crate::roots::file_text(file)? else {
        return Ok(None);
    };
    let mut said =
        crate::roots::parse(&text).map_err(|why| format!("{}: {why}", file.display()))?;
    for one in said.children.iter_mut().flatten() {
        one.id = providers::full(&one.id);
    }
    Ok(Some(said))
}

/// The children `file` lists. One that does not read allows none, and `why`
/// takes the reason: a list only removes.
fn listed_in(file: &Path, why: &mut Vec<String>) -> Option<Vec<Listed>> {
    match read(file) {
        Ok(said) => said.and_then(|said| said.children),
        Err(said) => {
            why.push(format!("{said}: no model is added for children"));
            Some(Vec::new())
        }
    }
}

/// What to tell, and a line for each model a project names that the
/// operator's list lacks: it is not added.
pub fn told(
    home: Option<&Path>,
    projects: &[PathBuf],
    mut session: ModelChoice,
) -> (Told, Vec<String>) {
    session.id = providers::full(&session.id);
    let mut notes = Vec::new();
    let mine = home.map(|home| read(&home.join(".config/writfold/harness.toml")));
    // The operator's own file that does not read adds no model, and is taken
    // as strict.
    let (mine, unread) = match mine {
        Some(Err(why)) => {
            notes.push(format!("{why}: no model is added for children"));
            (Declared::default(), true)
        }
        Some(Ok(said)) => (said.unwrap_or_default(), false),
        None => (Declared::default(), false),
    };
    let operator = mine.children.unwrap_or_default();
    let mut project: Option<Vec<Listed>> = None;
    for file in projects {
        let Some(list) = listed_in(file, &mut notes) else {
            continue;
        };
        let lacks =
            |one: &&Listed| one.id != session.id && !operator.iter().any(|row| row.id == one.id);
        notes.extend(list.iter().filter(lacks).map(|one| {
            format!(
                "{} names {} for children, which your own list lacks: not added",
                file.display(),
                providers::short(&one.id)
            )
        }));
        project = Some(match project.take() {
            None => list,
            Some(held) => meet(held, &list),
        });
    }
    let mut known: Vec<String> = models::ids().iter().map(|id| providers::full(id)).collect();
    known.extend(operator.iter().map(|one| one.id.clone()));
    known.push(session.id.clone());
    known.sort();
    known.dedup();
    let takes = (known.into_iter())
        .filter_map(|id| {
            // One that takes none is told so; one not known stays untold.
            let Efforts::Takes(words) = models::known(&providers::wire(&id)).efforts else {
                return None;
            };
            let efforts = words.iter().map(|w| (*w).to_owned()).collect();
            Some(Takes { id, efforts })
        })
        .collect();
    let told = Told {
        session,
        operator,
        project,
        strict: unread || mine.strict.is_some_and(|(on, _)| on),
        takes,
        providers: providers::ids(),
    };
    (told, notes)
}

/// What the list of models marks (#1010).
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Marks {
    /// The operator's file has a `children` list, empty or not.
    pub listed: bool,
    pub allowed: Vec<String>,
    /// Those a project's list removes.
    pub removed: Vec<String>,
}

/// The operator's harness file and the project's.
#[derive(Clone, Debug, Default)]
pub struct Files {
    pub home: Option<PathBuf>,
    pub projects: Vec<PathBuf>,
}

impl Files {
    pub fn of(at: &crate::session::Where) -> Self {
        Files {
            home: std::env::var_os("HOME").map(PathBuf::from),
            projects: projects(at),
        }
    }

    pub fn told(&self, session: ModelChoice) -> (Told, Vec<String>) {
        told(self.home.as_deref(), &self.projects, session)
    }

    fn mine(&self) -> Option<PathBuf> {
        let home = self.home.as_ref()?;
        Some(home.join(".config/writfold/harness.toml"))
    }

    pub fn marks(&self) -> Marks {
        let mut why = Vec::new();
        let children = self.mine().and_then(|file| listed_in(&file, &mut why));
        let listed = children.is_some();
        let allowed: Vec<String> = (children.into_iter().flatten()).map(|one| one.id).collect();
        let lists: Vec<Vec<Listed>> = (self.projects.iter())
            .filter_map(|file| listed_in(file, &mut why))
            .collect();
        let removed: Vec<String> = (allowed.iter())
            .filter(|id| {
                !lists
                    .iter()
                    .all(|list| list.iter().any(|one| one.id == **id))
            })
            .cloned()
            .collect();
        let short = |ids: Vec<String>| ids.iter().map(|id| providers::short(id)).collect();
        Marks {
            listed,
            allowed: short(allowed),
            removed: short(removed),
        }
    }

    /// Change `[model] children` in the operator's own file, and no other.
    pub fn allow(&self, id: &str, on: bool) -> Result<(), String> {
        let file = self.mine().ok_or("there is no home folder")?;
        rewrite(&file, |text| crate::roots::edit::allow(text, id, on))
    }
}

/// Change the operator's own `file` by `change`: it is written whole beside
/// itself and moved into place, and a file that is not there is begun.
pub fn rewrite(
    file: &Path,
    change: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), String> {
    // A linked file is written where it lives, so the link stays.
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let said = |why: std::io::Error| format!("{}: {why}", file.display());
    let held = match writfold_runtime::fs::read_file_to_string(&file) {
        Ok(text) => Some(text),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
        Err(why) => return Err(said(why)),
    };
    let text = held
        .as_deref()
        .unwrap_or("schema = \"writfold-harness/1\"\n");
    let out = change(text).map_err(|why| format!("{}: {why}", file.display()))?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    let beside = file.with_extension("toml.new");
    std::fs::write(&beside, out).map_err(said)?;
    if let Ok(before) = std::fs::metadata(&file) {
        std::fs::set_permissions(&beside, before.permissions()).map_err(said)?;
    }
    std::fs::rename(&beside, &file).map_err(said)
}

/// The project harness files of this session, each once.
pub fn projects(at: &crate::session::Where) -> Vec<PathBuf> {
    let mut files = vec![
        at.cwd.join(".writfold/harness.toml"),
        at.kb.join(".writfold/harness.toml"),
    ];
    // In a KB that is its own repository both are one file.
    files.dedup();
    files
}

/// Tell the engine at this start, and give the row for the model. A model
/// that has no choice of its own (a test's) tells nothing.
pub fn tell(at: &crate::session::Where, driver: &mut Driver, model: &dyn Model) -> Option<String> {
    let session = model.choice()?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let (told, notes) = told(home.as_deref(), &projects(at), session);
    let row = told.briefing();
    driver.push(Event::Children(Box::new(told)));
    for text in notes {
        driver.push(Event::Settled { text });
    }
    row
}

#[cfg(test)]
mod tests;
