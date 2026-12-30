//! Apply a parsed `harness.toml` (`Declared`) onto [`Standings`] (#1354).
use super::settings::same_tree;
use crate::roots::{Declared, ParsedScope, StatementBlock, expand};
use std::path::{Path, PathBuf};
use writfold_core::native::approval::{Standing, effective, project_ok};
use writfold_harness::standings::{
    DECLARED, FileStatement, KeptEntry, ScopeKind, Standings, StatementTable,
};

fn keep(standings: &mut Standings, name: &str, (said, own): (Standing, bool)) {
    if name == "report" {
        standings.report = if own {
            said
        } else {
            effective(said, standings.report)
        };
        return;
    }
    let words = if own {
        &mut standings.operator
    } else {
        &mut standings.project
    };
    let reach = DECLARED.into_iter().find(|reach| reach.name() == name);
    if let Some(slot) = reach.and_then(|reach| words.slot(reach)) {
        *slot = Some(slot.map_or(said, |held| effective(said, held)));
    }
}

fn refused_of_a_project(declared: &Declared, file: &Path) -> Result<(), String> {
    if let Some((what, line)) = declared.operators_only() {
        return Err(format!(
            "{}: line {line}: a project file cannot set {what}: only the operator's own harness file may",
            file.display()
        ));
    }
    if let Some((true, line)) = declared.record {
        return Err(format!(
            "{}: line {line}: a project file can only narrow: `[usage] record = true` is refused (the record is on unless a file says `false`)",
            file.display()
        ));
    }
    if let Some((true, line)) = declared.ask {
        return Err(format!(
            "{}: line {line}: a project file can only narrow: `[usage] ask = true` is refused (Codex is asked unless a file says `false`)",
            file.display()
        ));
    }
    Ok(())
}

fn standing_of(table: StatementTable) -> Standing {
    match table {
        StatementTable::Hold => Standing::Held,
        StatementTable::Ask => Standing::Ask,
        StatementTable::Never | StatementTable::Only => Standing::Off,
    }
}

fn short_file(own: bool) -> String {
    if own {
        "harness.toml".to_owned()
    } else {
        ".writfold/harness.toml".to_owned()
    }
}

/// Apply one file's parsed [`Declared`] to `standings`. `own` is the operator's file.
pub(crate) fn apply(
    standings: &mut Standings,
    declared: &Declared,
    (file, own): (&Path, bool),
    (work_tree, home): (&Path, Option<&Path>),
) -> Result<(), String> {
    if let Some(server) = declared.mcp.first() {
        if !own {
            return Err(format!(
                "{}: line {}: a project file cannot name an MCP server (`[mcp.{}]`): only the operator's own harness file may, because the host would start its command",
                file.display(),
                server.line,
                server.name
            ));
        }
        standings.servers = declared
            .mcp
            .iter()
            .map(|s| writfold_harness::standings::Server {
                name: s.name.clone(),
                command: s.command.clone(),
            })
            .collect();
    }
    if !own {
        refused_of_a_project(declared, file)?;
    }
    if let Some((wait, line)) = declared.ask_wait {
        if wait == 0 {
            return Err(format!(
                "{}: line {line}: `wait_s` is a number of seconds, at least 1; leave it out to wait",
                file.display()
            ));
        }
        standings.ask_wait_s = match (own, standings.ask_wait_s) {
            (false, Some(held)) => Some(held.min(wait)),
            _ => Some(wait),
        };
    }
    let mut only = OnlyLists::default();
    for block in &declared.statements {
        if !own && !project_ok(standing_of(block.table)) {
            return Err(format!(
                "{}: line {}: a project file cannot have `[hold]`: only the operator's own harness file may hold a scope",
                file.display(),
                block.line
            ));
        }
        if let Some((in_path, _)) = &block.in_tree
            && !same_tree(in_path, work_tree, home)
        {
            continue;
        }
        apply_block(standings, block, (file, own, home), &mut only)?;
    }
    intersect_opt(&mut standings.web_project, only.web);
    intersect_opt(&mut standings.rules.only_hosts, only.hosts);
    intersect_opt(&mut standings.rules.only_send, only.send);
    Ok(())
}

#[derive(Default)]
struct OnlyLists {
    web: Option<Vec<String>>,
    hosts: Option<Vec<String>>,
    send: Option<Vec<String>>,
}

fn intersect_opt(slot: &mut Option<Vec<String>>, added: Option<Vec<String>>) {
    let Some(list) = added else {
        return;
    };
    *slot = Some(match slot.take() {
        None => list,
        Some(held) => held.into_iter().filter(|o| list.contains(o)).collect(),
    });
}

fn apply_block(
    standings: &mut Standings,
    block: &StatementBlock,
    (file, own, home): (&Path, bool, Option<&Path>),
    only: &mut OnlyLists,
) -> Result<(), String> {
    let file_label = short_file(own);
    let bare = |k: ScopeKind| {
        block
            .scopes
            .iter()
            .any(|s| s.kind == k && s.target.is_none())
    };
    if bare(ScopeKind::Read) && bare(ScopeKind::Write) {
        keep(standings, "folders", (standing_of(block.table), own));
    }
    for scope in &block.scopes {
        standings.rules.statements.push(FileStatement {
            table: block.table,
            own,
            file: file_label.clone(),
            line: scope.line,
            scope: scope.raw.clone(),
            kind: scope.kind,
            target: scope.target.clone(),
        });
        apply_scope(
            standings,
            block,
            scope,
            (file, own, &file_label, home),
            only,
        )?;
    }
    Ok(())
}

fn apply_scope(
    standings: &mut Standings,
    block: &StatementBlock,
    scope: &ParsedScope,
    (file, own, file_label, home): (&Path, bool, &str, Option<&Path>),
    only: &mut OnlyLists,
) -> Result<(), String> {
    let said = standing_of(block.table);
    match (scope.kind, scope.target.as_deref()) {
        (ScopeKind::Change, None) => keep(standings, "change", (said, own)),
        (ScopeKind::Commit, None) => keep(standings, "commit", (said, own)),
        (ScopeKind::Network, None) => keep(standings, "network", (said, own)),
        (ScopeKind::Web, None) => keep(standings, "web", (said, own)),
        (ScopeKind::Outside, None) => keep(standings, "outside", (said, own)),
        (ScopeKind::Deliver, None) => keep(standings, "deliver", (said, own)),
        (ScopeKind::Publish, None) => keep(standings, "publish", (said, own)),
        (ScopeKind::Report, None) => keep(standings, "report", (said, own)),
        (ScopeKind::Web, Some(raw)) => apply_web(
            standings,
            block.table,
            (raw, scope.line),
            (file, own),
            &mut only.web,
        )?,
        (ScopeKind::Outside | ScopeKind::Network, Some(cmd)) => {
            apply_cmd(standings, block.table, scope.kind, cmd, own);
        }
        (ScopeKind::Host, Some(host)) => apply_named(
            block.table,
            own,
            host,
            (
                &mut standings.rules.held_hosts,
                &mut standings.rules.ask_hosts,
                &mut standings.rules.never_hosts,
                &mut only.hosts,
            ),
        ),
        (ScopeKind::Send, Some(provider)) => apply_named(
            block.table,
            own,
            provider,
            (
                &mut standings.rules.held_send,
                &mut standings.rules.ask_send,
                &mut standings.rules.never_send,
                &mut only.send,
            ),
        ),
        (ScopeKind::Read | ScopeKind::Work, Some(folder))
            if own && block.table == StatementTable::Hold && block.in_tree.is_some() =>
        {
            push_kept(standings, block, scope, folder, (file_label, home));
        }
        _ => {}
    }
    Ok(())
}

fn apply_web(
    standings: &mut Standings,
    table: StatementTable,
    (raw, line): (&str, usize),
    (file, own): (&Path, bool),
    only_web: &mut Option<Vec<String>>,
) -> Result<(), String> {
    let bare = raw.trim_end_matches('/');
    let Some(origin) = writfold_harness::web::origin_of(bare) else {
        return Err(format!(
            "{}: line {line}: `{raw}` is not an origin",
            file.display()
        ));
    };
    match table {
        StatementTable::Hold if own => {
            if !standings.web_operator.contains(&origin) {
                standings.web_operator.push(origin);
            }
        }
        StatementTable::Only => only_web.get_or_insert_with(Vec::new).push(origin),
        StatementTable::Never => standings.web_operator.retain(|o| o != &origin),
        _ => {}
    }
    Ok(())
}

fn apply_cmd(
    standings: &mut Standings,
    table: StatementTable,
    kind: ScopeKind,
    cmd: &str,
    own: bool,
) {
    let words: Vec<String> = cmd.split_whitespace().map(str::to_owned).collect();
    match (kind, table) {
        (ScopeKind::Outside, StatementTable::Never) => standings.never_outside.push(words),
        (ScopeKind::Outside, StatementTable::Ask) => {
            standings.rules.ask_outside_cmds.push((words, own))
        }
        (ScopeKind::Network, StatementTable::Hold) if own => {
            standings.rules.held_network_cmds.push(words)
        }
        (ScopeKind::Network, StatementTable::Ask) => standings.rules.ask_network_cmds.push(words),
        (ScopeKind::Network, StatementTable::Never) => {
            standings.rules.never_network_cmds.push((words, own))
        }
        _ => {}
    }
}

type NamedLists<'a> = (
    &'a mut Vec<String>,
    &'a mut Vec<String>,
    &'a mut Vec<String>,
    &'a mut Option<Vec<String>>,
);

fn apply_named(
    table: StatementTable,
    own: bool,
    value: &str,
    (held, ask, never, only): NamedLists<'_>,
) {
    match table {
        StatementTable::Hold if own => held.push(value.to_owned()),
        StatementTable::Ask => ask.push(value.to_owned()),
        StatementTable::Never => never.push(value.to_owned()),
        StatementTable::Only => only.get_or_insert_with(Vec::new).push(value.to_owned()),
        _ => {}
    }
}

fn push_kept(
    standings: &mut Standings,
    block: &StatementBlock,
    scope: &ParsedScope,
    folder: &str,
    (file_label, home): (&str, Option<&Path>),
) {
    let Some((in_tree, _)) = &block.in_tree else {
        return;
    };
    let expand_one = |p: &str| match home {
        Some(h) => expand(p, h).unwrap_or_else(|_| PathBuf::from(p)),
        None => PathBuf::from(p),
    };
    let tree = expand_one(in_tree);
    let tree = std::fs::canonicalize(&tree).unwrap_or(tree);
    let path = expand_one(folder);
    standings.rules.kept.push(KeptEntry {
        tree: tree.display().to_string(),
        path: path.display().to_string(),
        write: scope.kind == ScopeKind::Work,
        file: file_label.to_owned(),
        line: scope.line,
    });
}
