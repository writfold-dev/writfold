//! Skills in the harness (#466): the skills the KB and the repository
//! declare (Core's definition table, `writfold-skill/1`), loading one by ID
//! with its instruction digest, and reading from Core's judged rows whether
//! a refusal owes nothing but loading declared skills. Tested-only: whether
//! the host loads a skill for a refused call is `native::policy::
//! prerequisite`, and whether a skill is declared is Core's `Table::fact`.
use serde_json::Value;
use std::path::Path;
use writfold_core::compose::RefFact;
use writfold_core::guard::Fact;
use writfold_kb::agents::{
    DefKind,
    inspect::{instruction_bytes, table_at},
    refs::Table,
};
use writfold_kb::guard::{
    event::Kind as EventKind,
    rules::{Require, Rule},
};

/// The skills in view of one session.
pub struct Skills {
    table: Table,
}

/// A skill as it was loaded: its instructions and their SHA-256.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Loaded {
    pub id: String,
    pub text: String,
    pub digest: String,
    pub plan: Option<String>,
}

impl Skills {
    /// The definitions in the KB root and the repository enclosing `cwd`.
    pub fn open(kb: &Path, cwd: &Path) -> Self {
        let top = writfold_kb::defs::lint::enclosing(kb, cwd);
        Skills {
            table: table_at(kb, top.as_deref()),
        }
    }

    /// The declared skill IDs, sorted.
    pub fn declared(&self) -> Vec<String> {
        let mut ids: Vec<String> = (self.table.defs.iter())
            .filter(|def| def.kind == DefKind::Skill)
            .map(|def| def.id.clone())
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Whether `id` names exactly one declared skill: unknown when it is
    /// defined twice or its file does not parse.
    pub fn fact(&self, id: &str) -> Fact {
        match self.table.fact(DefKind::Skill, id) {
            RefFact::Found => Fact::Met,
            RefFact::Missing | RefFact::WrongKind => match self.broken(id) {
                true => Fact::Unknown,
                false => Fact::Unmet,
            },
            _ => Fact::Unknown,
        }
    }

    fn broken(&self, id: &str) -> bool {
        (self.table.broken.iter()).any(|(kind, stem)| *kind == DefKind::Skill && stem == id)
    }

    /// The skill's instructions and digest.
    pub fn load(&self, id: &str) -> Result<Loaded, String> {
        if self.fact(id) != Fact::Met {
            return Err(format!("skill {id} is not declared once"));
        }
        let def = (self.table.find(DefKind::Skill, id)).ok_or(format!("skill {id}: not found"))?;
        let bytes = instruction_bytes(def).map_err(|why| format!("skill {id}: {why}"))?;
        let digest = writfold_kb::write::atomic::digest(&bytes);
        let text = String::from_utf8(bytes)
            .map_err(|_| format!("skill {id}: its instructions are not UTF-8"))?;
        Ok(Loaded {
            id: id.to_owned(),
            text,
            digest,
            plan: def.plan.clone(),
        })
    }
}

/// The skills a refusal owes, when that is all it owes: every refusing
/// row's rule requires nothing but `saw:skill:<id>` of declared skills,
/// and Core named no delivery denial and no broken file. `None` otherwise.
pub fn owed(
    sited_rules: &[Value],
    delivery: bool,
    causes: usize,
    rules: &[Rule],
    skills: &Skills,
) -> Option<Vec<String>> {
    if delivery || causes > 0 {
        return None;
    }
    let refusing: Vec<&str> = (sited_rules.iter())
        .filter(|row| row["effect"] != "pass")
        .filter_map(|row| row["id"].as_str())
        .collect();
    if refusing.is_empty() {
        return None;
    }
    let mut ids = Vec::new();
    for id in refusing {
        let rule = rules.iter().find(|rule| rule.id == id)?;
        if rule.require.is_empty() {
            return None;
        }
        for require in &rule.require {
            match require {
                Require::Saw(EventKind::Skill, pattern, false)
                    if skills.fact(pattern) == Fact::Met =>
                {
                    ids.push(pattern.clone());
                }
                _ => return None,
            }
        }
    }
    ids.sort();
    ids.dedup();
    Some(ids)
}
