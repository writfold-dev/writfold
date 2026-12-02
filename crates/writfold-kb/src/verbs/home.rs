//! The project a brief is for when none is named (#328, law R). This module
//! finds the candidates: the project directory of the KB the working
//! directory is in, the projects of the assets whose locator is the
//! enclosing repository's URL, and whether the working directory is inside
//! the KB at all. The choice is the proved [`writfold_core::home::home`].
//! Reading the index and the clone's remotes, and the notes, are tested
//! (`tests/brief_home.rs`), not proved.
use crate::error::Result;
use crate::index::query;
use crate::stale::repos;
use crate::workspace::Workspace;
use std::path::Path;
use writfold_core::home::{self as kernel, Home};

/// What the working directory names as home.
pub enum Inferred {
    /// A project: its directory, or the one project of this repository's
    /// assets.
    Project(String),
    /// The KB itself: the working directory is inside it, in no project.
    Kb,
    /// This repository's assets name two or more projects.
    Ambiguous(Vec<String>),
    /// Nothing; the repository's URL, when it has one, for the note.
    Nothing(Option<String>),
}

impl Inferred {
    /// The project name, when the home is one project.
    pub fn project(self) -> Option<String> {
        match self {
            Self::Project(name) => Some(name),
            _ => None,
        }
    }

    /// The note `brief` adds when it inferred this.
    pub fn note(&self) -> Option<String> {
        match self {
            Self::Project(_) => None,
            Self::Kb => Some(
                "the working directory is in the KB, in no project directory: a KB-wide brief (pass a project to narrow it)"
                    .into(),
            ),
            Self::Ambiguous(names) => Some(format!(
                "the assets whose locator is this repository name {} projects ({}); showing a KB-wide brief (pass one, or --all)",
                names.len(),
                names.join(", ")
            )),
            Self::Nothing(Some(url)) => Some(format!(
                "no project matched the working directory: it is outside the KB, and no asset's locator is this repository ({url}); showing a KB-wide brief. Give it a home with `writfold kb record asset ID --kind K --name NAME --locator {url} --projects PROJECT`, or pass a project, or --all"
            )),
            Self::Nothing(None) => Some(
                "no project matched the working directory: it is outside the KB, in no repository with a remote; showing a KB-wide brief (pass a project, or --all)"
                    .into(),
            ),
        }
    }
}

pub(super) fn last_two(url: &str) -> Option<String> {
    let url = url
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_lowercase();
    let mut parts = url.rsplit(['/', ':']);
    let (name, org) = (parts.next()?, parts.next()?);
    (!name.is_empty() && !org.is_empty()).then(|| format!("{org}/{name}"))
}

/// The project directory of the KB that `cwd` is in, if it is a project.
fn directory(ws: &Workspace, conn: &rusqlite::Connection, cwd: &Path) -> Result<Option<String>> {
    let top = cwd
        .strip_prefix(&ws.root)
        .ok()
        .and_then(|inside| inside.components().next())
        .and_then(|c| c.as_os_str().to_str())
        .map(str::to_owned);
    Ok(match top {
        Some(top) if query::record(conn, &format!("project:{top}"))?.is_some() => Some(top),
        _ => None,
    })
}

/// The enclosing repository's URL (its declared one when a remote is at
/// it, else its first remote's, #198) and the distinct projects of the
/// assets whose locator names the same repository.
fn assets(
    ws: &Workspace,
    conn: &rusqlite::Connection,
    cwd: &Path,
) -> Result<(Option<String>, Vec<String>)> {
    let Some(dir) = cwd.ancestors().find_map(repos::git_dir) else {
        return Ok((None, Vec::new()));
    };
    let declared = crate::declared::read(&ws.root).unwrap_or_default();
    let url = match crate::declared::of_clone(&declared, &dir) {
        Some(d) => Some(d.url.clone()),
        None => crate::declared::remote_urls(&dir).into_iter().next(),
    };
    let Some(origin) = url.as_deref().and_then(last_two) else {
        return Ok((url, Vec::new()));
    };
    let found = query::records(conn, "kind = 'asset' ORDER BY id", &[])?;
    let mut projects: Vec<String> = found
        .iter()
        .filter(|a| {
            a.field("locator").and_then(|l| last_two(&l)).as_deref() == Some(origin.as_str())
        })
        .flat_map(|a| a.list("projects"))
        .collect();
    projects.sort();
    projects.dedup();
    Ok((url, projects))
}

/// The home `cwd` names, over an open index (session start reads it too).
pub fn infer_in(
    ws: &Workspace,
    conn: &rusqlite::Connection,
    git: bool,
    cwd: &Path,
) -> Result<Inferred> {
    let inside = cwd.strip_prefix(&ws.root).is_ok();
    let directory = directory(ws, conn, cwd)?;
    let (url, mut projects) = match (&directory, git) {
        (None, true) => assets(ws, conn, cwd)?,
        _ => (None, Vec::new()),
    };
    Ok(
        match kernel::home(directory.is_some(), projects.len(), inside) {
            Home::Directory => directory.map_or(Inferred::Nothing(url), Inferred::Project),
            Home::Asset => projects
                .pop()
                .map_or(Inferred::Nothing(None), Inferred::Project),
            Home::Kb => Inferred::Kb,
            Home::Ambiguous => Inferred::Ambiguous(projects),
            Home::Nothing => Inferred::Nothing(url),
        },
    )
}
