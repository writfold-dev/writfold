//! Rows shown under the composer for `/` commands, revocations, skills, and
//! sub-lists ranked through [`crate::rank`] (#1685).
use super::{COMMANDS, names};
use crate::{
    declared::{self, Declared},
    drafts::{self, Drafts},
    effort,
    list::Row,
    models::{self, Models},
    rank::{self, Source},
    sessions::{self, Sessions},
};
use std::collections::BTreeSet;
use writfold_harness::event::Granted;

/// What the rows are made from, besides what is typed.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    pub approvals: &'a [Granted],
    pub models: &'a Models,
    pub sessions: &'a Sessions,
    pub drafts: &'a Drafts,
    pub declared: &'a Declared,
    /// The skills the main agent holds.
    pub loaded: &'a BTreeSet<String>,
}

fn command_row(run: &str, help: &str, letters: &str) -> Row {
    let word = run.strip_prefix('/').unwrap_or(run);
    Row {
        id: run.to_owned(),
        label: run.to_owned(),
        marks: rank::shifted_marks(word, letters, 1),
        middle: help.to_owned(),
        ..Row::default()
    }
}

fn command_rows(letters: &str) -> Vec<Row> {
    let items = (COMMANDS.iter().enumerate()).map(|(order, &(run, help))| {
        let word = run.strip_prefix('/').unwrap_or(run);
        let fields = if run == "/effort" {
            ["effort", "thinking"]
        } else {
            [word, word]
        };
        (fields, order, (run, help))
    });
    let (ranked, _) = rank::rank_fields(items, letters, Source::Commands);
    ranked
        .into_iter()
        .map(|(run, help)| command_row(run, help, letters))
        .collect()
}

fn revoke_rows(approvals: &[Granted], letters: &str) -> Vec<Row> {
    let within = letters
        .get(.."approvals".len())
        .is_some_and(|head| head.eq_ignore_ascii_case("approvals"));
    if !within {
        return Vec::new();
    }
    let entries: Vec<(String, String)> = (approvals.iter())
        .filter(|held| !held.once)
        .map(|held| {
            (
                format!("approvals revoke {}", held.id),
                format!("revoke {}: {}", held.reach, held.words),
            )
        })
        .collect();
    let items = (entries.iter().enumerate())
        .map(|(order, (word, help))| ([word.as_str()], order, (word.as_str(), help.as_str())));
    let (ranked, _) = rank::rank_fields(items, letters, Source::Commands);
    ranked
        .into_iter()
        .map(|(word, help)| command_row(&format!("/{word}"), help, letters))
        .collect()
}

fn skill_rows(declared: &Declared, loaded: &BTreeSet<String>, letters: &str) -> Vec<Row> {
    let items = (declared.skills.iter().enumerate())
        .filter(|(_, def)| !names().any(|name| name.strip_prefix('/') == Some(def.id.as_str())))
        .map(|(order, def)| {
            let tie = if letters.is_empty() {
                (None, order)
            } else {
                (Some(def.id.as_str()), order)
            };
            ([def.id.as_str()], tie, def)
        });
    let (ranked, _) = rank::rank_fields(items, letters, Source::Skills);
    ranked
        .into_iter()
        .map(|def| {
            let is_loaded = loaded.contains(&def.id);
            let label = if is_loaded {
                format!("/{} · loaded", def.id)
            } else {
                format!("/{}", def.id)
            };
            Row {
                id: format!("/{} ", def.id),
                label,
                marks: rank::shifted_marks(&def.id, letters, 1),
                ..declared::row("", def, is_loaded)
            }
        })
        .collect()
}

/// The rows for what is typed, and the header over them: the commands that
/// match it through `words::rank`, after `/approvals` one revoke for each
/// approval in force, after `/model ` the models, after `/resume ` the
/// sessions, after `/skills ` and `/agents ` what is declared. A row's
/// identity is the line it runs.
pub fn rows(typed: &str, known: Known<'_>) -> (String, Vec<Row>) {
    let typed = super::trim_bom(typed);
    let listed = effort::rows(known.models, typed);
    if let Some(found) = listed
        .or_else(|| models::rows(known.models, typed))
        .or_else(|| sessions::rows(known.sessions, typed))
        .or_else(|| drafts::rows(known.drafts, typed))
        .or_else(|| declared::rows(known.declared, known.loaded, typed))
    {
        return found;
    }
    let Some(letters) = typed.strip_prefix('/') else {
        return (String::new(), Vec::new());
    };
    let mut rows = command_rows(letters);
    rows.extend(revoke_rows(known.approvals, letters));
    rows.extend(skill_rows(known.declared, known.loaded, letters));
    let header = if rows.is_empty() {
        ""
    } else {
        "commands · enter runs · esc closes"
    };
    (header.to_owned(), rows)
}
