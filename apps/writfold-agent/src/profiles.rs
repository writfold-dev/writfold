//! Spawn by profile (#531): Core's agent profiles (`.writfold/agents/
//! <id>.toml`, `writfold-agent-profile/1`) say what a child asks for, and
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
use writfold_kb::agents::{DefKind, inspect};

/// The effect a tool name asks for, by its last word; `None` for a name
/// the table does not know.
pub fn effect_of(tool: &str) -> Option<&'static str> {
    let word = tool.rsplit('.').next().unwrap_or(tool);
    Some(match word {
        "read" | "search" | "diff" | "grep" | "glob" => "read",
        "edit" | "write" | "patch" => "write",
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
        ask: false,
    })
}

/// Every declared profile: what it asks, and the rows its child starts
/// with (the profile's instructions, then each skill's, in order). A
/// profile whose closure cannot be resolved is left out: the spawn then
/// says `agent prepare`'s refusal.
pub fn declared(kb: &Path) -> Vec<Profile> {
    let table = inspect::table_at(kb, None);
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
            askable: def.askable.as_ref().map(|names| {
                grants_named(names.iter().map(String::as_str)).unwrap_or(asks_of(&[]))
            }),
            rows: rows.into(),
        });
    }
    found
}

/// Tell the engine of the declared profiles, if there are any.
pub fn tell(kb: &Path, driver: &mut writfold_harness::drive::Driver) {
    let declared = declared(kb);
    if !declared.is_empty() {
        driver.push(writfold_harness::event::Event::Profiles(declared));
    }
}

#[cfg(test)]
mod tests;
