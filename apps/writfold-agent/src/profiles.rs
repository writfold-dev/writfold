//! Spawn by profile (#531): Core's agent profiles (`.writfold/agents/
//! <id>.toml`, `writfold-agent-profile/2`) say what a child asks for, and
//! the proved kernel still narrows it (`profile_only_asks`). The host reads
//! the declared profiles once, before the session starts, and tells the
//! engine (`Event::Profiles`, journaled). A spawn of a declared profile is
//! also `agent prepare` in process, at the `subagent-start` site
//! ([`crate::core_policy`]): a refusal there is the spawn's refusal.
//!
//! A profile's `tools` are the project's own names. They map to the
//! effects they could have by a fixed table (tested, never guessed): the
//! last word of the name, with `repo.read` and `read` the same. A name the
//! table does not know asks for nothing.
use std::path::Path;
use writfold_core::native::grants::Grants;
use writfold_harness::profile::{Profile, grants_named};
use writfold_harness_view::declared::Def;
use writfold_kb::agents::{DefKind, inspect, refs::Table};
use writfold_kb::defs::files::enclosing;

/// The effect a tool name asks for, by its last word; `None` for a name
/// the table does not know.
pub fn effect_of(tool: &str) -> Option<&'static str> {
    let word = tool.rsplit('.').next().unwrap_or(tool);
    Some(match word {
        "read" | "search" | "diff" | "grep" | "glob" => "read",
        "edit" | "write" | "patch" | "worktree" => "write",
        "run" | "shell" | "bash" | "exec" => "shell",
        "network" | "fetch" | "web" => "network",
        "kb" => "kb",
        "gate" => "gate",
        "plan" => "plan",
        "skill" => "skill",
        "spawn" => "spawn",
        "mail" => "mail",
        "deliver" => "deliver",
        "publish" => "publish",
        "commit" => "commit",
        "ask" => "ask",
        _ => return None,
    })
}

/// What a profile's tools ask for.
pub fn asks_of(tools: &[String]) -> Grants {
    let names = tools.iter().filter_map(|tool| effect_of(tool));
    grants_named(names).unwrap_or(Grants {
        read: false,
        write: false,
        shell: false,
        network: false,
        kb: false,
        gate: false,
        plan: false,
        skill: false,
        spawn: false,
        mail: false,
        deliver: false,
        publish: false,
        commit: false,
        ask: false,
    })
}

/// The definitions of the KB and of the repository around `cwd`, as `kb lint`
/// and the skills read them (#915).
pub fn table(kb: &Path, cwd: &Path) -> Table {
    inspect::table_at(kb, enclosing(kb, cwd).as_deref())
}

/// Every declared profile: what it asks, and the rows its child starts
/// with (the profile's instructions, then each skill's, in order). A
/// profile whose closure cannot be resolved is left out: the spawn then
/// says `agent prepare`'s refusal.
pub fn declared(kb: &Path, cwd: &Path) -> Vec<Profile> {
    let table = table(kb, cwd);
    let mut found = Vec::new();
    for def in table.defs.iter().filter(|def| def.kind == DefKind::Agent) {
        if inspect::decide(&table, &def.id).1.is_err() {
            continue;
        }
        let mut rows = vec![(
            format!("agent:{}", def.id),
            String::from_utf8_lossy(&inspect::instruction_bytes(def).unwrap_or_default())
                .into_owned(),
        )];
        for skill in def
            .skills
            .iter()
            .filter_map(|id| table.find(DefKind::Skill, id))
        {
            let bytes = inspect::instruction_bytes(skill).unwrap_or_default();
            rows.push((
                format!("skill:{}", skill.id),
                String::from_utf8_lossy(&bytes).into_owned(),
            ));
        }
        found.push(Profile {
            id: def.id.clone(),
            asks: asks_of(&def.tools),
            fuel: def.fuel,
            own: def.tree.as_deref() == Some("own"),
            model: def.model.clone(),
            effort: def.effort.clone(),
            askable: def.askable.as_ref().map(|names| {
                grants_named(names.iter().map(String::as_str)).unwrap_or(asks_of(&[]))
            }),
            rows: rows.into(),
        });
    }
    found
}

/// What `/agents` lists (#851): every profile a file declares, one that
/// cannot be spawned with the reason.
pub fn listed(kb: &Path, cwd: &Path) -> Vec<Def> {
    let table = table(kb, cwd);
    let top = enclosing(kb, cwd);
    let kind = writfold_kb::defs::graph::NodeKind::Agent;
    let mut found: Vec<Def> = (table.graph.nodes.iter())
        .filter(|node| node.kind == kind)
        .map(|node| {
            let file = format!(".writfold/agents/{}.toml", node.id);
            // The repository's files are named `REPOSITORY:PATH`.
            let root = match (&top, node.file.starts_with(".writfold/")) {
                (Some(top), false) => top.as_path(),
                _ => kb,
            };
            let def = table.find(DefKind::Agent, &node.id);
            let off = match (node.read, inspect::decide(&table, &node.id).1) {
                (false, _) => Some("its file does not parse: cannot be spawned".to_owned()),
                (true, Err(why)) => Some(format!("cannot be spawned: {why}")),
                (true, Ok(_)) => None,
            };
            Def {
                id: node.id.clone(),
                file: node.file.clone(),
                about: def.map(about).unwrap_or_default(),
                says: def
                    .and_then(|def| def.description.clone())
                    .unwrap_or_default(),
                text: std::fs::read_to_string(root.join(&file))
                    .unwrap_or_else(|why| format!("{file}: {why}")),
                off,
            }
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// Its tools, requests and tree, and what it may ask the operator for.
fn about(def: &writfold_kb::agents::Def) -> String {
    let mut parts = vec![if def.tools.is_empty() {
        "no tools".to_owned()
    } else {
        def.tools.join(", ")
    }];
    parts.extend(def.fuel.map(|fuel| format!("{fuel} requests")));
    parts.extend(def.tree.as_ref().map(|tree| format!("{tree} tree")));
    parts.extend(
        (def.askable.iter())
            .filter(|names| !names.is_empty())
            .map(|names| format!("may ask for {}", names.join(", "))),
    );
    parts.join(" · ")
}

/// Tell the engine of the declared profiles, if there are any.
/// Returns the declared profiles' IDs.
pub fn tell(
    (kb, cwd): (&Path, &Path),
    driver: &mut writfold_harness::drive::Driver,
) -> Vec<String> {
    let declared = declared(kb, cwd);
    let ids = declared.iter().map(|profile| profile.id.clone()).collect();
    if !declared.is_empty() {
        driver.push(writfold_harness::event::Event::Profiles(declared));
    }
    ids
}

#[cfg(test)]
mod tests;
