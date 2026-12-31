//! Preimage admission, planning, effects, journal projection, and report
//! formatting for `merge {"from": "change:N"}` (#1865).
use crate::compose::proposal::{ProposalStore, ProposedFile, ProposedOp, ReadSnapshot};
use crate::journal::change::CellDigest;
use crate::seen::digest;
use crate::tools::bytes_of;
use crate::tools::edit::hex;
use crate::tools::edit::undo::digest_u64;
use std::path::Path;
use writfold_core::native::change::Held;
use writfold_core::native::change::cell::{CellAdmit, CellStanding, CellWant, Rule, admit_cell};
use writfold_harness::event::PlannedCommit;
use writfold_harness::id::AgentId;
use writfold_harness::wants::{Act, Places, Want, Wants};

pub(in crate::tools::commit::merge) fn planned_change(
    proposals: &ProposalStore,
    from: &str,
) -> Result<PlannedCommit, String> {
    let id = ProposalStore::parse_id(from).ok_or_else(|| {
        format!("merge: `{from}` does not name a proposed change (expected change:N)")
    })?;
    let prop = proposals
        .get(id)
        .ok_or_else(|| format!("{from} is not a proposed change of this session"))?;
    if prop.consumed {
        return Err(format!("{from} was already taken; nothing was changed"));
    }
    Ok(PlannedCommit {
        folder: None,
        branch: None,
        fresh: None,
        parent: None,
        places: Vec::new(),
        files: Vec::new(),
        hooks: Vec::new(),
        barred: None,
        made: None,
        push: None,
        forward: None,
        proposal: Some(prop.to_planned()),
    })
}

pub(in crate::tools::commit::merge) fn change_effects(
    proposals: &ProposalStore,
    agent: AgentId,
    from: &str,
    places: &dyn Places,
) -> Result<Wants, String> {
    let Some(id) = ProposalStore::parse_id(from) else {
        return Ok(Wants::one(Act::Write));
    };
    let Some(prop) = proposals.get(id) else {
        return Ok(Wants::one(Act::Write));
    };
    let mut must = Vec::new();
    for file in &prop.files {
        push_write_want(agent, &file.path, places, &mut must)?;
        if let ProposedOp::Move { dst_path, .. } = &file.op {
            push_write_want(agent, dst_path, places, &mut must)?;
        }
    }
    if must.is_empty() {
        must.push(Want::tree(Act::Write));
    }
    Ok(Wants::must(must))
}

fn push_write_want(
    agent: AgentId,
    path: &str,
    places: &dyn Places,
    must: &mut Vec<Want>,
) -> Result<(), String> {
    if let Some(err) = places.barred(agent, path) {
        return Err(err);
    }
    if let Some(err) = places.unwritten(agent, path) {
        return Err(err);
    }
    let (at, name) = places.path(agent, path);
    must.push(Want::new(Act::Write, at, name));
    Ok(())
}

fn admit_digest(
    path: &str,
    canonical: &Path,
    expected: &[u8],
    rule: Rule,
    read_only: bool,
) -> Result<(), String> {
    let want = CellWant::Digest(digest_u64(expected));
    let standing = match bytes_of(canonical) {
        Ok(bytes) => {
            let now = digest(&bytes);
            if now == expected {
                CellStanding::Stands {
                    digest: digest_u64(&now),
                    held: Held::Whole(0),
                    generation: 0,
                }
            } else {
                CellStanding::Moved
            }
        }
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => CellStanding::Absent,
        Err(_) => CellStanding::Unknown,
    };
    match admit_cell(true, want, rule, standing) {
        CellAdmit::Admit => Ok(()),
        CellAdmit::Refused(_) => {
            let role = if read_only {
                " (read by the script)"
            } else {
                ""
            };
            Err(format!(
                "refused: {path}{role} moved since the script ran; nothing was changed\nnext: run compose again"
            ))
        }
    }
}

fn admit_absent(path: &str, canonical: &Path) -> Result<(), String> {
    let standing = if canonical.symlink_metadata().is_ok() {
        CellStanding::Moved
    } else {
        CellStanding::Absent
    };
    match admit_cell(true, CellWant::Absent, Rule::Put, standing) {
        CellAdmit::Admit => Ok(()),
        CellAdmit::Refused(_) => Err(format!(
            "refused: {path} appeared since the script ran; nothing was changed\nnext: run compose again"
        )),
    }
}

pub(super) fn admit_file(file: &ProposedFile) -> Result<(), String> {
    match &file.op {
        ProposedOp::Splice { before_digest, .. } => admit_digest(
            &file.path,
            &file.canonical,
            before_digest,
            Rule::Splice,
            false,
        ),
        ProposedOp::WriteOver { before_digest, .. } => {
            admit_digest(&file.path, &file.canonical, before_digest, Rule::Put, false)
        }
        ProposedOp::Delete { before_digest, .. } => admit_digest(
            &file.path,
            &file.canonical,
            before_digest,
            Rule::Delete,
            false,
        ),
        ProposedOp::Create { .. } | ProposedOp::WriteNew { .. } => {
            admit_absent(&file.path, &file.canonical)
        }
        ProposedOp::Move {
            dst_path,
            dst_canonical,
            before_digest,
            ..
        } => {
            admit_digest(
                &file.path,
                &file.canonical,
                before_digest,
                Rule::Move,
                false,
            )?;
            admit_absent(dst_path, dst_canonical)
        }
    }
}

pub(super) fn admit_read_only(snap: &ReadSnapshot) -> Result<(), String> {
    admit_digest(&snap.path, &snap.canonical, &snap.digest, Rule::Put, true)
}

pub(super) fn journal_cells(files: &[ProposedFile]) -> Vec<CellDigest> {
    let mut cells = Vec::new();
    for f in files {
        let canon = f.canonical.display().to_string();
        match &f.op {
            ProposedOp::Splice {
                before_digest,
                after_digest,
                ..
            } => cells.push(CellDigest {
                path: f.path.clone(),
                canonical: canon,
                before: Some(hex(before_digest)),
                after: Some(hex(after_digest)),
                whole: false,
            }),
            ProposedOp::WriteOver {
                before_digest,
                after_digest,
                ..
            } => cells.push(CellDigest {
                path: f.path.clone(),
                canonical: canon,
                before: Some(hex(before_digest)),
                after: Some(hex(after_digest)),
                whole: true,
            }),
            ProposedOp::Create { after_digest, .. } | ProposedOp::WriteNew { after_digest, .. } => {
                cells.push(CellDigest {
                    path: f.path.clone(),
                    canonical: canon,
                    before: None,
                    after: Some(hex(after_digest)),
                    whole: true,
                });
            }
            ProposedOp::Delete { before_digest, .. } => cells.push(CellDigest {
                path: f.path.clone(),
                canonical: canon,
                before: Some(hex(before_digest)),
                after: None,
                whole: false,
            }),
            ProposedOp::Move {
                dst_path,
                dst_canonical,
                before_digest,
                ..
            } => {
                cells.push(CellDigest {
                    path: dst_path.clone(),
                    canonical: dst_canonical.display().to_string(),
                    before: None,
                    after: Some(hex(before_digest)),
                    whole: true,
                });
                cells.push(CellDigest {
                    path: f.path.clone(),
                    canonical: canon,
                    before: Some(hex(before_digest)),
                    after: None,
                    whole: false,
                });
            }
        }
    }
    cells
}

pub(super) fn format_applied_row(file: &ProposedFile) -> String {
    match &file.op {
        ProposedOp::Splice {
            before_digest,
            after_digest,
            places,
            ..
        } => {
            let word = if *places == 1 { "place" } else { "places" };
            format!(
                "  {}   sha256 {} -> {}   {places} {word}\n",
                file.path,
                hex(before_digest),
                hex(after_digest)
            )
        }
        ProposedOp::Create { after_digest, .. } | ProposedOp::WriteNew { after_digest, .. } => {
            format!(
                "  {}   absent -> sha256 {}   created\n",
                file.path,
                hex(after_digest)
            )
        }
        ProposedOp::WriteOver {
            before_digest,
            after_digest,
            ..
        } => format!(
            "  {}   sha256 {} -> {}   written whole\n",
            file.path,
            hex(before_digest),
            hex(after_digest)
        ),
        ProposedOp::Delete { before_digest, .. } => {
            format!(
                "  {}   sha256 {} -> absent\n",
                file.path,
                hex(before_digest)
            )
        }
        ProposedOp::Move {
            dst_path,
            before_digest,
            ..
        } => format!(
            "  {} -> {dst_path}   sha256 {}   moved, bytes unchanged\n",
            file.path,
            hex(before_digest)
        ),
    }
}

pub(super) fn file_label(file: &ProposedFile) -> String {
    match &file.op {
        ProposedOp::Move { dst_path, .. } => dst_path.clone(),
        _ => file.path.clone(),
    }
}

pub(super) fn torn_report(
    done: &[String],
    files: &[ProposedFile],
    idx: usize,
    why: &str,
) -> String {
    let failed_at = file_label(&files[idx]);
    if done.is_empty() {
        return format!("{failed_at}: not changed: {why}");
    }
    let rest: Vec<String> = files
        .get(idx..)
        .unwrap_or(&[])
        .iter()
        .map(file_label)
        .collect();
    format!(
        "changed {} of {} files, then stopped: {failed_at} is not as you saw it ({why})\n  hold the new text: {}      not changed: {}\nnext: read {failed_at}, then ask for the rest",
        done.len(),
        files.len(),
        done.join(", "),
        rest.join(", ")
    )
}
