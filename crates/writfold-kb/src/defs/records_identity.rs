//! Path-identity checks and `--rename [--write]` for `kb lint --records` (#1757).
use super::Sink;
use super::files::File;
use crate::emit::Output;
use crate::error::{KbError, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use writfold_records::layout::{
    IdClaim, Kind, canonical_link_filename, classify, fold_id, has_case_collision, stem,
};
use writfold_sources::frontmatter::parse_frontmatter;

/// One planned rename of a misnamed record file (`old -> new`, KB-relative).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameMove {
    pub old: String,
    pub new: String,
    pub relationship: bool,
}

fn json_str(map: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    match map.get(key)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        _ => None,
    }
}

fn fm_get(text: &str, key: &str) -> Option<String> {
    let block = parse_frontmatter(text).ok()?;
    block
        .entries()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.trim().to_owned())
        .filter(|v| !v.is_empty() && v != "null")
}

/// Canonical KB-relative target path for a misnamed record file, if its
/// content states an ID/triple that disagrees with `rel`.
pub fn suggested_rename(rel: &str, kind: Kind, text: &str) -> Option<String> {
    let want = match kind {
        Kind::Asset => {
            let Value::Object(map) = serde_json::from_str::<Value>(text).ok()? else {
                return None;
            };
            let id = json_str(&map, "id")?;
            format!("inventory/assets/{id}.json")
        }
        Kind::Relationship => {
            let Value::Object(map) = serde_json::from_str::<Value>(text).ok()? else {
                return None;
            };
            let ty = json_str(&map, "type")?;
            let from = json_str(&map, "from")?;
            let to = json_str(&map, "to")?;
            let name = canonical_link_filename(&ty, &from, &to)?;
            format!("inventory/relationships/{name}")
        }
        Kind::Proposal => {
            let id = fm_get(text, "id")?;
            let id = id.strip_prefix("proposal/").unwrap_or(&id);
            if rel.ends_with("/proposal.md") {
                format!("proposals/{id}/proposal.md")
            } else {
                format!("proposals/{id}.md")
            }
        }
        Kind::Investigation => {
            let id = fm_get(text, "id")?;
            let id = id.strip_prefix("inv:").unwrap_or(&id);
            format!("investigations/{id}/README.md")
        }
        Kind::Ticket => {
            let raw = fm_get(text, "ticket")?;
            let full = crate::parse::ticket(&raw)?;
            if kind.path_id(rel).as_deref() == Some(full.as_str()) {
                return None;
            }
            let year = rel.split('/').nth(1).unwrap_or("unknown");
            let rest = stem(rel);
            format!("ktlo/{year}/{}-{rest}.md", full.to_ascii_lowercase())
        }
        _ => return None,
    };
    (want != rel).then_some(want)
}

/// Check misnamed help hints, duplicate path IDs (`records::holder`), and
/// case-only ID collisions (`records::has_case_defect`) across all records.
pub fn check_identity(files: &mut [File]) {
    let mut by_id: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut by_family: BTreeMap<Kind, Vec<(String, usize)>> = BTreeMap::new();
    for (idx, file) in files.iter_mut().enumerate() {
        let Some(kind) = classify(&file.shown) else {
            continue;
        };
        if kind.claims().id != IdClaim::Path {
            continue;
        }
        if let Some(target) = suggested_rename(&file.shown, kind, &file.text) {
            let cmd = format!("git mv {} {target}", file.shown);
            if let Some(diag) = file.report.diagnostics.first_mut() {
                if diag.help.is_none() {
                    diag.help = Some(cmd);
                }
            } else {
                let mut sink = Sink::new(&file.shown, &file.text);
                sink.error(
                    "identity.misnamed",
                    None,
                    format!("path disagrees with content identity; expected {target}"),
                )
                .help(cmd);
                file.report.extend(sink.report());
            }
        }
        if let Some(pid) = kind.path_id(&file.shown) {
            by_id.entry(pid.clone()).or_default().push(idx);
            by_family.entry(kind).or_default().push((pid, idx));
        }
    }
    report_duplicates(files, &by_id);
    report_case_defects(files, &by_family);
}

fn report_duplicates(files: &mut [File], by_id: &BTreeMap<String, Vec<usize>>) {
    for (id, indices) in by_id {
        if indices.len() < 2 {
            continue;
        }
        let path_bytes: Vec<Vec<u8>> = indices
            .iter()
            .map(|&i| files[i].shown.as_bytes().to_vec())
            .collect();
        let Some(win_pos) = writfold_core::records::holder(&path_bytes) else {
            continue;
        };
        let holder_path = files[indices[win_pos]].shown.clone();
        for (pos, &idx) in indices.iter().enumerate() {
            if pos == win_pos {
                continue;
            }
            let mut sink = Sink::new(&files[idx].shown, &files[idx].text);
            sink.error(
                "identity.duplicate",
                None,
                format!("duplicate record id `{id}`; `{holder_path}` holds it"),
            )
            .help(format!(
                "remove or rename this file; `{holder_path}` is the lowest path"
            ));
            files[idx].report.extend(sink.report());
        }
    }
}

fn report_case_defects(files: &mut [File], by_family: &BTreeMap<Kind, Vec<(String, usize)>>) {
    for entries in by_family.values() {
        let unique: Vec<&str> = entries
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !has_case_collision(&unique) {
            continue;
        }
        let mut folded: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
        for (id, idx) in entries {
            folded
                .entry(fold_id(id))
                .or_default()
                .push((id.clone(), *idx));
        }
        for group in folded.values() {
            let distinct: BTreeSet<&str> = group.iter().map(|(id, _)| id.as_str()).collect();
            if distinct.len() < 2 {
                continue;
            }
            let peers: Vec<String> = group
                .iter()
                .map(|(id, idx)| format!("`{id}` ({})", files[*idx].shown))
                .collect();
            let list = peers.join(", ");
            for (id, idx) in group {
                let mut sink = Sink::new(&files[*idx].shown, &files[*idx].text);
                sink.error(
                    "identity.case_collision",
                    None,
                    format!("record id `{id}` differs from another only in ASCII case: {list}"),
                )
                .help("rename one of the records so case-insensitive filesystems keep both".into());
                files[*idx].report.extend(sink.report());
            }
        }
    }
}

fn filter_rename_files(
    kb: &Path,
    paths: &[PathBuf],
    cwd: &Path,
    files: &mut Vec<File>,
) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut wanted = BTreeSet::new();
    for path in paths {
        let real = std::fs::canonicalize(cwd.join(path))
            .map_err(|e| KbError::Usage(format!("{}: {e}", path.display())))?;
        if let Some(f) = files
            .iter()
            .find(|f| std::fs::canonicalize(kb.join(&f.shown)).ok() == Some(real.clone()))
        {
            wanted.insert(f.shown.clone());
        } else {
            return Err(KbError::Usage(format!(
                "{}: not a record file kb lint reads",
                path.display()
            )));
        }
    }
    files.retain(|f| wanted.contains(&f.shown));
    Ok(())
}

/// Collect planned renames and case-collision messages for `kb lint --records --rename`.
pub fn rename_records(
    kb: &Path,
    paths: &[PathBuf],
    cwd: &Path,
    write: bool,
    json: bool,
) -> Result<Output> {
    let mut files = super::records::files(kb);
    filter_rename_files(kb, paths, cwd, &mut files)?;
    let mut moves = Vec::new();
    let mut case_errors = Vec::new();
    for file in &files {
        let Some(kind) = classify(&file.shown) else {
            continue;
        };
        if let Some(new) = suggested_rename(&file.shown, kind, &file.text) {
            moves.push(RenameMove {
                old: file.shown.clone(),
                new,
                relationship: kind == Kind::Relationship,
            });
        }
        for d in &file.report.diagnostics {
            if d.code == "identity.case_collision" {
                case_errors.push(format!("{}: {}", d.file, d.message));
            }
        }
    }
    let mut conflicts = Vec::new();
    let mut seen_targets: BTreeMap<&str, &str> = BTreeMap::new();
    for m in &moves {
        if let Some(other) = seen_targets.insert(m.new.as_str(), m.old.as_str()) {
            conflicts.push(format!(
                "refused: both {} and {} would rename to {}",
                other, m.old, m.new
            ));
        } else if kb.join(&m.new).exists() {
            conflicts.push(format!(
                "refused: {} cannot rename to {} (target already exists)",
                m.old, m.new
            ));
        }
    }
    let applied = if write && conflicts.is_empty() {
        for m in &moves {
            let dst = kb.join(&m.new);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent).map_err(KbError::Io)?;
            }
            std::fs::rename(kb.join(&m.old), &dst).map_err(KbError::Io)?;
        }
        true
    } else {
        false
    };
    let exit = if !conflicts.is_empty() || !case_errors.is_empty() {
        2
    } else {
        0
    };
    let drawn = render_rename(&moves, &conflicts, &case_errors, applied, json);
    Ok(Output {
        text: drawn,
        exit,
        report: None,
        shown: None,
        drawn: None,
    })
}

fn render_rename(
    moves: &[RenameMove],
    conflicts: &[String],
    case_errors: &[String],
    applied: bool,
    json: bool,
) -> String {
    if json {
        let items: Vec<Value> = moves
            .iter()
            .map(|m| {
                serde_json::json!({
                    "old": m.old,
                    "new": m.new,
                    "command": format!("git mv {} {}", m.old, m.new),
                    "relationship": m.relationship,
                    "applied": applied,
                })
            })
            .collect();
        return serde_json::json!({
            "applied": applied,
            "moves": items,
            "conflicts": conflicts,
            "case_collisions": case_errors,
        })
        .to_string()
            + "\n";
    }
    let mut out = String::new();
    for m in moves {
        if applied {
            out.push_str(&format!("renamed {} -> {}\n", m.old, m.new));
        } else {
            out.push_str(&format!("git mv {} {}\n", m.old, m.new));
        }
    }
    for c in conflicts {
        out.push_str(c);
        out.push('\n');
    }
    for c in case_errors {
        out.push_str("error: ");
        out.push_str(c);
        out.push('\n');
    }
    if moves.is_empty() && conflicts.is_empty() && case_errors.is_empty() {
        out.push_str("ok: no misnamed records\n");
    }
    out
}
