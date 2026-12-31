//! What the host tells the engine about children's models at each start
//! (#975, #1354, #1677): the session's choice, the operator's `model:<spec>`
//! statements in `[hold]`, the project's in `[only]`, and the efforts each
//! known model takes.
use crate::{
    providers::{self, models},
    roots::{Declared, own_harness_file, project_files},
    standings::models_in,
};
use std::path::{Path, PathBuf};
use writfold_harness::{
    children::{Listed, Takes, Told},
    drive::Driver,
    event::{Event, ModelChoice},
    port::Model,
    standings::StatementTable,
};
use writfold_harness_view::models::Efforts;
use writfold_runtime::fs::{Keep, lock, replace};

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

fn read(file: &Path) -> Result<Option<Declared>, String> {
    let Some(text) = crate::roots::file_text(file)? else {
        return Ok(None);
    };
    let said = crate::roots::parse(&text).map_err(|why| format!("{}: {why}", file.display()))?;
    Ok(Some(said))
}

fn listed_in(
    file: &Path,
    table: StatementTable,
    tree: &Path,
    home: Option<&Path>,
    why: &mut Vec<String>,
) -> Option<Vec<Listed>> {
    match read(file) {
        Ok(said) => said.and_then(|d| models_in(&d, table, tree, home)),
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
    session: ModelChoice,
) -> (Told, Vec<String>) {
    told_in(home, projects, Path::new("/"), session)
}

pub fn told_in(
    home: Option<&Path>,
    projects: &[PathBuf],
    tree: &Path,
    mut session: ModelChoice,
) -> (Told, Vec<String>) {
    session.id = providers::full(&session.id);
    let mut notes = Vec::new();
    let mine = home.map(|home| read(&own_harness_file(home)));
    let (mine, unread) = match mine {
        Some(Err(why)) => {
            notes.push(format!("{why}: no model is added for children"));
            (Declared::default(), true)
        }
        Some(Ok(said)) => (said.unwrap_or_default(), false),
        None => (Declared::default(), false),
    };
    let operator = models_in(&mine, StatementTable::Hold, tree, home).unwrap_or_default();
    let mut project: Option<Vec<Listed>> = None;
    for file in projects {
        let Some(list) = listed_in(file, StatementTable::Only, tree, home, &mut notes) else {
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
    let strict = unread || mine.strict.is_some_and(|(on, _)| on);
    (build_told(session, operator, project, strict), notes)
}

fn build_told(
    session: ModelChoice,
    operator: Vec<Listed>,
    project: Option<Vec<Listed>>,
    strict: bool,
) -> Told {
    let mut known: Vec<String> = models::TABLE
        .iter()
        .map(|row| format!("{}/{}", row.provider, row.id))
        .collect();
    known.extend(operator.iter().map(|one| one.id.clone()));
    known.push(session.id.clone());
    known.sort();
    known.dedup();
    let takes = (known.into_iter())
        .filter_map(|id| {
            let Efforts::Takes(words) = models::known(&providers::wire(&id)).efforts else {
                return None;
            };
            let efforts = words.iter().map(|w| (*w).to_owned()).collect();
            Some(Takes { id, efforts })
        })
        .collect();
    let provider_names = providers::PROVIDERS
        .iter()
        .map(|row| (row.id.to_owned(), row.name.to_owned()))
        .collect();
    Told {
        session,
        operator,
        project,
        strict,
        takes,
        providers: providers::ids(),
        provider_names,
    }
}

/// Remove child models belonging to providers that are not signed in (#1125),
/// returning one summary note naming what was left out (if any).
pub fn filter_unsigned(told: &mut Told, signed_in: &[String]) -> Option<String> {
    let session_prov = told.provider(&told.session);
    let providers = told.providers.clone();
    let names = told.provider_names.clone();
    let display = |id: &str| -> String {
        names
            .iter()
            .find(|(pid, _)| pid.eq_ignore_ascii_case(id))
            .map_or_else(|| id.to_owned(), |(_, name)| name.clone())
    };
    let is_signed_in = |prov: &str| {
        prov.eq_ignore_ascii_case(&session_prov)
            || signed_in.iter().any(|one| one.eq_ignore_ascii_case(prov))
    };
    let mut omitted = Vec::new();
    told.operator.retain(|row| {
        let prov = writfold_harness::names::read(&row.id, &providers, &session_prov).0;
        if is_signed_in(&prov) {
            true
        } else {
            omitted.push(format!("{} ({})", row.id, display(&prov)));
            false
        }
    });
    (!omitted.is_empty()).then(|| {
        format!(
            "child models of unsigned providers are not offered: {} · /login signs in",
            omitted.join(", ")
        )
    })
}

/// Build [`Told`] from already-loaded [`crate::standings::Settings`] (zero extra file reads).
pub fn told_from_settings(
    settings: &crate::standings::Settings,
    tree: &Path,
    home: Option<&Path>,
    mut session: ModelChoice,
) -> (Told, Vec<String>) {
    session.id = providers::full(&session.id);
    let mut notes = Vec::new();
    let (op, proj_lists, strict) = settings.child_models_listed(tree, home);
    let operator = op.unwrap_or_default();
    let mut project: Option<Vec<Listed>> = None;
    for (file, list) in proj_lists {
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
    (build_told(session, operator, project, strict), notes)
}

/// What the list of models marks (#1010).
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Marks {
    pub listed: bool,
    pub allowed: Vec<String>,
    pub removed: Vec<String>,
    pub unread: Vec<String>,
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
        self.home.as_deref().map(own_harness_file)
    }

    pub fn marks(&self) -> Marks {
        let mut why = Vec::new();
        let tree = Path::new("/");
        let children = self.mine().and_then(|file| {
            listed_in(
                &file,
                StatementTable::Hold,
                tree,
                self.home.as_deref(),
                &mut why,
            )
        });
        let listed = children.is_some();
        let allowed: Vec<String> = (children.into_iter().flatten()).map(|one| one.id).collect();
        let lists: Vec<Vec<Listed>> = (self.projects.iter())
            .filter_map(|file| {
                listed_in(
                    file,
                    StatementTable::Only,
                    tree,
                    self.home.as_deref(),
                    &mut why,
                )
            })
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
            unread: why,
        }
    }

    /// Change `[hold]` `model:<id>` in the operator's own file, and no other.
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
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let said = |why: std::io::Error| format!("{}: {why}", file.display());
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    let _one = lock(&file).map_err(said)?;
    let held = crate::roots::file_text(&file)?;
    let text = held
        .as_deref()
        .unwrap_or("schema = \"writfold-harness/1\"\n");
    let out = change(text).map_err(|why| format!("{}: {why}", file.display()))?;
    replace(&file, out.as_bytes(), Keep::Durable).map_err(said)
}

/// The project harness files of this session, each once.
pub fn projects(at: &crate::session::Where) -> Vec<PathBuf> {
    project_files(&at.cwd, &at.kb)
}

/// Tell the engine at this start, and give the row for the model.
pub fn tell(at: &crate::session::Where, driver: &mut Driver, model: &dyn Model) -> Option<String> {
    let session = model.choice()?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let (mut told, mut notes) = match &at.settings {
        Some(settings) => told_from_settings(settings, &at.cwd, home.as_deref(), session),
        None => told_in(home.as_deref(), &projects(at), &at.cwd, session),
    };
    let signed_in = signed_in_providers(&at.kb);
    if let Some(note) = filter_unsigned(&mut told, &signed_in) {
        notes.push(note);
    }
    let row = told.briefing();
    driver.push(Event::Children(Box::new(told)));
    for text in notes {
        driver.push(Event::Settled { text });
    }
    row
}

/// Providers that currently have an environment key or stored credential.
pub fn signed_in_providers(kb: &Path) -> Vec<String> {
    providers::PROVIDERS
        .iter()
        .filter(|row| {
            let src = crate::auth::Source::standard(**row, Some(kb.to_path_buf()));
            src.var(row.env).is_some() || src.stored().is_some()
        })
        .map(|row| row.id.to_owned())
        .collect()
}

#[cfg(test)]
mod tests;
