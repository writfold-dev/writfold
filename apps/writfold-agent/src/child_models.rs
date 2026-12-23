//! What the host tells the engine about children's models at each start
//! (#975): the session's choice, the operator's `[model] children`, the
//! project's, and the efforts each known model takes.
use crate::{provider::models, roots::Declared};
use std::path::{Path, PathBuf};
use writfold_harness::{
    children::{Listed, Takes, Told},
    drive::Driver,
    event::{Event, ModelChoice},
    port::Model,
};

/// The most models the model is told it may choose.
const MOST: usize = 20;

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

/// A file that cannot be read says nothing: the start has refused it.
fn read(file: &Path) -> Option<Declared> {
    let text = std::fs::read_to_string(file).ok()?;
    crate::roots::parse(&text).ok()
}

/// What to tell, and a line for each model a project names that the
/// operator's list lacks: it is not added.
pub fn told(
    home: Option<&Path>,
    projects: &[PathBuf],
    session: ModelChoice,
) -> (Told, Vec<String>) {
    let mine = home.and_then(|home| read(&home.join(".config/writfold/harness.toml")));
    let mine = mine.unwrap_or_default();
    let operator = mine.children.unwrap_or_default();
    let mut project: Option<Vec<Listed>> = None;
    let mut notes = Vec::new();
    for file in projects {
        let Some(list) = read(file).and_then(|said| said.children) else {
            continue;
        };
        let lacks =
            |one: &&Listed| one.id != session.id && !operator.iter().any(|row| row.id == one.id);
        notes.extend(list.iter().filter(lacks).map(|one| {
            format!(
                "{} names {} for children, which your own list lacks: not added",
                file.display(),
                one.id
            )
        }));
        project = Some(match project.take() {
            None => list,
            Some(held) => meet(held, &list),
        });
    }
    let mut known = models::ids();
    known.extend(operator.iter().map(|one| one.id.clone()));
    known.push(session.id.clone());
    known.sort();
    known.dedup();
    let takes = (known.into_iter())
        .filter_map(|id| {
            let efforts = models::known(&id).efforts;
            let efforts: Vec<String> = efforts.iter().map(|w| (*w).to_owned()).collect();
            (!efforts.is_empty()).then_some(Takes { id, efforts })
        })
        .collect();
    let told = Told {
        session,
        operator,
        project,
        strict: mine.strict.is_some_and(|(on, _)| on),
        takes,
    };
    (told, notes)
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
    let row = row(&told);
    driver.push(Event::Children(Box::new(told)));
    for text in notes {
        driver.push(Event::Settled { text });
    }
    row
}

/// The row the model reads of the models it may name for a child; none when
/// there is nothing to choose.
pub fn row(told: &Told) -> Option<String> {
    let offered = told.offered(&told.session);
    if offered.is_empty() {
        return None;
    }
    let mut rows = vec![format!(
        "== MODELS A CHILD MAY RUN ON (`spawn` with `model` and `effort`; omit both for yours, {}) ==",
        told.session.id
    )];
    rows.extend(offered.iter().take(MOST).map(|(id, efforts, note)| {
        let note = note.as_ref().map(|note| format!(": {note}"));
        format!("- {id} (efforts {efforts}){}", note.unwrap_or_default())
    }));
    let more = offered.len().saturating_sub(MOST);
    if more > 0 {
        rows.push(format!("- and {more} more"));
    }
    rows.push("== END ==".to_owned());
    Some(rows.join("\n"))
}

#[cfg(test)]
mod tests;
