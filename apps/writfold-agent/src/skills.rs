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
use writfold_core::native::policy::{Need, host_satisfiable, need};
use writfold_harness_view::declared::Def;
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
        let top = writfold_kb::defs::files::enclosing(kb, cwd);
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

    /// What `/skills` lists (#851): every skill a file declares, one that
    /// cannot be loaded with the reason.
    pub fn listed(&self) -> Vec<Def> {
        let kind = writfold_kb::defs::graph::NodeKind::Skill;
        let mut found: Vec<Def> = (self.table.graph.ids(kind).into_iter())
            .map(|id| {
                let node =
                    (self.table.graph.nodes.iter()).find(|node| node.kind == kind && node.id == id);
                let mut def = Def {
                    id: id.to_owned(),
                    file: node.map(|node| node.file.clone()).unwrap_or_default(),
                    ..Def::default()
                };
                let found = self.table.find(DefKind::Skill, id);
                def.says = found
                    .and_then(|def| def.description.clone())
                    .unwrap_or_default();
                match self.load(id) {
                    Ok(loaded) => {
                        def.about = ends(&loaded.digest);
                        def.text = loaded.text;
                    }
                    Err(_) if self.broken(id) => {
                        def.off = Some("its file does not parse: cannot be loaded".to_owned());
                    }
                    Err(_) if self.fact(id) != Fact::Met => {
                        def.off = Some("defined twice: cannot be loaded".to_owned());
                    }
                    Err(why) => def.off = Some(why),
                }
                def
            })
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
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
        self.table
            .graph
            .unreadable(writfold_kb::defs::graph::NodeKind::Skill, id)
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
            .map_err(|why| format!("skill {id}: its instructions are not UTF-8: {why}"))?;
        Ok(Loaded {
            id: id.to_owned(),
            text,
            digest,
            plan: def.plan.clone(),
        })
    }
}

/// `5be1…c20a`: the ends of a digest.
fn ends(digest: &str) -> String {
    let hex = digest.trim_start_matches("sha256:");
    let tail = hex.len().saturating_sub(4);
    let part = |range: Option<&str>| range.unwrap_or_default().to_owned();
    format!("{}…{}", part(hex.get(..4)), part(hex.get(tail..)))
}

/// The skills a refusal owes, when that is all it owes: the proved
/// `native::policy::host_satisfiable` over each refusing rule's
/// requirements, classified by `native::policy::need`. Core naming a
/// delivery denial or a broken file, or a refusing rule with no
/// requirement, leaves the refusal owed. `None` otherwise.
pub fn owed(
    sited_rules: &[Value],
    delivery: bool,
    causes: usize,
    rules: &[Rule],
    skills: &Skills,
) -> Option<Vec<String>> {
    let mut needs = Vec::new();
    let mut ids = Vec::new();
    let refusing = (sited_rules.iter())
        .filter(|row| row["effect"] != "pass")
        .filter_map(|row| row["id"].as_str());
    for id in refusing {
        let Some(rule) = rules.iter().find(|rule| rule.id == id) else {
            needs.push(Need::Other);
            continue;
        };
        if rule.require.is_empty() {
            needs.push(Need::Other);
        }
        for require in &rule.require {
            let (load, declared) = match require {
                Require::Saw(
                    EventKind::Skill,
                    pattern,
                    writfold_kb::guard::rules::SawQual::Plain,
                ) => {
                    ids.push(pattern.clone());
                    (true, skills.fact(pattern))
                }
                _ => (false, Fact::Unknown),
            };
            needs.push(need(load, declared));
        }
    }
    if !host_satisfiable(!delivery && causes == 0, &needs) {
        return None;
    }
    ids.sort();
    ids.dedup();
    Some(ids)
}
