//! The rows of `/skills` and `/agents` (#851): what Core's definition table
//! held when the session started. A definition that cannot be used is an off
//! row with the reason.
use crate::{
    list::Row,
    rank::{self, Source},
};
use std::collections::BTreeSet;

/// The command words and the space their lists follow.
pub const SKILLS: &str = "/skills ";
pub const AGENTS: &str = "/agents ";

/// One declared skill or agent profile.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Def {
    pub id: String,
    /// The file that declares it, as rows show it.
    pub file: String,
    /// What the right cell says: the ends of a skill's digest, what a
    /// profile may do.
    pub about: String,
    /// The file's own description, for the model's list.
    pub says: String,
    /// What Ctrl+O reads.
    pub text: String,
    /// Why it cannot be loaded or spawned.
    pub off: Option<String>,
}

/// What the session declares.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Declared {
    pub skills: Vec<Def>,
    pub agents: Vec<Def>,
}

impl Declared {
    /// What the row of the list that runs `line` reads.
    pub fn reads(&self, line: &str) -> Option<&Def> {
        let within = |word: &str, defs: &'_ [Def]| {
            let id = line.strip_prefix(word)?;
            defs.iter().position(|def| def.id == id)
        };
        within(SKILLS, &self.skills)
            .and_then(|at| self.skills.get(at))
            .or_else(|| within(AGENTS, &self.agents).and_then(|at| self.agents.get(at)))
    }
}

pub(crate) fn row(word: &str, def: &Def, held: bool) -> Row {
    let label = match held {
        true => format!("{} · loaded", def.id),
        false => def.id.clone(),
    };
    Row {
        id: format!("{word}{}", def.id),
        label,
        marks: Vec::new(),
        middle: def.file.clone(),
        right: def.about.clone(),
        off: def.off.clone(),
    }
}

/// The rows for what is typed after either command word, and their header.
pub fn rows(
    declared: &Declared,
    loaded: &BTreeSet<String>,
    typed: &str,
) -> Option<(String, Vec<Row>)> {
    let none = BTreeSet::new();
    let (word, source, defs, loaded, full, empty) = match typed.strip_prefix(SKILLS) {
        Some(_) => (
            SKILLS,
            Source::Skills,
            &declared.skills,
            loaded,
            "skills · enter loads for main · ctrl+o reads · esc closes",
            "no skill is declared · they live in .writfold/skills/ of the KB or the repository",
        ),
        None => (
            AGENTS,
            Source::Agents,
            &declared.agents,
            &none,
            "agent profiles · the model spawns them · ctrl+o reads · esc closes",
            "no agent profile is declared · a spawn without one only reads",
        ),
    };
    let wanted = typed.strip_prefix(word)?.trim();
    let items = (defs.iter().enumerate()).map(|(order, def)| {
        let tie = if wanted.is_empty() {
            (None, order)
        } else {
            (Some(def.id.as_str()), order)
        };
        ([def.id.as_str()], tie, def)
    });
    let (found, _) = rank::rank_fields(items, wanted, source);
    let rows = found
        .into_iter()
        .map(|def| Row {
            marks: rank::marks(&def.id, wanted),
            ..row(word, def, loaded.contains(&def.id))
        })
        .collect();
    let header = if defs.is_empty() { empty } else { full };
    Some((header.to_owned(), rows))
}
