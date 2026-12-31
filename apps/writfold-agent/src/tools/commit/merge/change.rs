//! Applying a script-proposed change (`merge {"from": "change:N"}`) whole as
//! one `change` (#1865) with `/undo` preimage capture and `change`-style
//! torn-failure reporting.
mod admit;

use super::Merge;
use crate::compose::proposal::{ProposalStore, ProposedChange, ProposedFile, ProposedOp};
use crate::journal::change::OpenChange;
use crate::tools::edit::change::remove_checked;
use crate::tools::edit::create::publish_new;
use crate::tools::edit::publish;
use crate::tools::edit::undo::{Preimage, UndoCell};
use admit::{
    admit_file, admit_read_only, file_label, format_applied_row, journal_cells, torn_report,
};
pub(super) use admit::{change_effects, planned_change};
use std::path::Path;
use writfold_harness::claim::Claims;
use writfold_harness::did::Did;
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_harness::wants::Act;

impl Merge {
    fn apply_overwrite(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        file: &ProposedFile,
        (before_digest, after_bytes, after_digest, whole): (&[u8], &[u8], &[u8], bool),
    ) -> Result<Vec<UndoCell>, String> {
        let claimed = claims.path(Act::Write, &file.canonical)?;
        let pre =
            self.undo
                .capture_file(&claimed, call.id.0, &file.canonical, before_digest.to_vec());
        publish(
            &claimed,
            call.id.0,
            &file.canonical,
            after_bytes,
            before_digest,
        )?;
        if whole {
            self.seen
                .wrote_whole(call.agent, &file.canonical, after_digest.to_vec());
        } else {
            self.seen
                .wrote_splice(call.agent, &file.canonical, after_digest.to_vec());
        }
        Ok(vec![UndoCell {
            path: file.path.clone(),
            canonical: file.canonical.clone(),
            preimage: pre,
            after_digest: Some(after_digest.to_vec()),
        }])
    }

    fn apply_create(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        file: &ProposedFile,
        after_bytes: &[u8],
        after_digest: &[u8],
    ) -> Result<Vec<UndoCell>, String> {
        let claimed = claims.path(Act::Write, &file.canonical)?;
        publish_new(&claimed, &file.canonical, after_bytes)?;
        let canon =
            std::fs::canonicalize(&file.canonical).unwrap_or_else(|_| file.canonical.clone());
        self.seen
            .wrote_whole(call.agent, &canon, after_digest.to_vec());
        Ok(vec![UndoCell {
            path: file.path.clone(),
            canonical: canon,
            preimage: Preimage::Absent,
            after_digest: Some(after_digest.to_vec()),
        }])
    }

    fn apply_delete(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        file: &ProposedFile,
        before_digest: &[u8],
    ) -> Result<Vec<UndoCell>, String> {
        let claimed = claims.path(Act::Write, &file.canonical)?;
        let pre =
            self.undo
                .capture_file(&claimed, call.id.0, &file.canonical, before_digest.to_vec());
        remove_checked(&claimed, &file.canonical, before_digest)?;
        self.seen.deleted(call.agent, &file.canonical);
        Ok(vec![UndoCell {
            path: file.path.clone(),
            canonical: file.canonical.clone(),
            preimage: pre,
            after_digest: None,
        }])
    }

    fn apply_move(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        file: &ProposedFile,
        (dst_path, dst_canonical, before_digest, bytes): (&str, &Path, &[u8], &[u8]),
    ) -> Result<Vec<UndoCell>, String> {
        let claimed_dst = claims.path(Act::Write, dst_canonical)?;
        let claimed_src = claims.path(Act::Write, &file.canonical)?;
        let pre = self.undo.capture_file(
            &claimed_src,
            call.id.0,
            &file.canonical,
            before_digest.to_vec(),
        );
        publish_new(&claimed_dst, dst_canonical, bytes)?;
        remove_checked(&claimed_src, &file.canonical, before_digest)?;
        self.seen.deleted(call.agent, &file.canonical);
        let dst_canon =
            std::fs::canonicalize(dst_canonical).unwrap_or_else(|_| dst_canonical.to_path_buf());
        self.seen
            .wrote_whole(call.agent, &dst_canon, before_digest.to_vec());
        Ok(vec![
            UndoCell {
                path: dst_path.to_owned(),
                canonical: dst_canon,
                preimage: Preimage::Absent,
                after_digest: Some(before_digest.to_vec()),
            },
            UndoCell {
                path: file.path.clone(),
                canonical: file.canonical.clone(),
                preimage: pre,
                after_digest: None,
            },
        ])
    }

    fn apply_one_file(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        file: &ProposedFile,
    ) -> Result<Vec<UndoCell>, String> {
        match &file.op {
            ProposedOp::Splice {
                before_digest,
                after_bytes,
                after_digest,
                ..
            } => self.apply_overwrite(
                call,
                claims,
                file,
                (before_digest, after_bytes, after_digest, false),
            ),
            ProposedOp::WriteOver {
                before_digest,
                after_bytes,
                after_digest,
                ..
            } => self.apply_overwrite(
                call,
                claims,
                file,
                (before_digest, after_bytes, after_digest, true),
            ),
            ProposedOp::Create {
                after_bytes,
                after_digest,
                ..
            }
            | ProposedOp::WriteNew {
                after_bytes,
                after_digest,
                ..
            } => self.apply_create(call, claims, file, after_bytes, after_digest),
            ProposedOp::Delete { before_digest, .. } => {
                self.apply_delete(call, claims, file, before_digest)
            }
            ProposedOp::Move {
                dst_path,
                dst_canonical,
                before_digest,
                bytes,
                ..
            } => self.apply_move(
                call,
                claims,
                file,
                (dst_path, dst_canonical, before_digest, bytes),
            ),
        }
    }

    /// Take a `compose`-proposed change (`change:N`) whole as one `change`.
    pub(super) fn make_change(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        from: &str,
    ) -> Result<Outcome, String> {
        let id = ProposalStore::parse_id(from).ok_or_else(|| {
            format!("`{from}` does not name a proposed change (expected change:N)")
        })?;
        let proposal: ProposedChange = self
            .proposals
            .get(id)
            .ok_or_else(|| format!("{from} is not a proposed change of this session"))?;
        if proposal.consumed {
            return Err(format!("{from} was already taken; nothing was changed"));
        }
        for file in &proposal.files {
            admit_file(file)?;
        }
        for snap in &proposal.read_only {
            admit_read_only(snap)?;
        }
        let cells = journal_cells(&proposal.files);
        let multi = cells.len() > 1;
        if multi {
            let open = OpenChange {
                call: call.id,
                agent: call.agent,
                cells,
            };
            self.seen
                .journal_change_open(&open)
                .map_err(|why| format!("change journal failed before any write: {why}"))?;
        }
        self.apply_all_files(call, claims, &proposal, multi)
    }

    fn apply_all_files(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        proposal: &ProposedChange,
        multi: bool,
    ) -> Result<Outcome, String> {
        let mut done_names = Vec::new();
        let mut undo_cells = Vec::new();
        let mut rows = String::new();
        for (idx, file) in proposal.files.iter().enumerate() {
            #[cfg(test)]
            if let Some(hook) = &self.before_change_file
                && let Err(why) = hook(idx, &file.canonical)
            {
                return self.finish_torn(
                    call,
                    proposal,
                    multi,
                    (idx, &done_names, undo_cells, &why),
                );
            }
            match self.apply_one_file(call, claims, file) {
                Ok(cells) => undo_cells.extend(cells),
                Err(why) => {
                    return self.finish_torn(
                        call,
                        proposal,
                        multi,
                        (idx, &done_names, undo_cells, &why),
                    );
                }
            }
            done_names.push(file_label(file));
            rows.push_str(&format_applied_row(file));
        }
        self.undo.record_edit(call.id.0, call.agent, undo_cells);
        self.proposals.mark_consumed(proposal.id);
        if multi && let Err(why) = self.seen.journal_change_closed(call.id) {
            return Err(format!(
                "changed {} files, but closing the journal line failed: {why}\n{rows}",
                proposal.files.len()
            ));
        }
        let fcount = proposal.files.len();
        let pcount = proposal.total_places();
        let fword = if fcount == 1 { "file" } else { "files" };
        let pword = if pcount == 1 { "place" } else { "places" };
        Ok(Outcome {
            pictures: Vec::new(),
            did: vec![Did::Edited {
                places: u64::try_from(pcount).unwrap_or(u64::MAX),
            }],
            status: Status::Ok,
            text: format!(
                "merged change:{} ({fcount} {fword}, {pcount} {pword})\n{rows}",
                proposal.id
            ),
            receipt: Receipt {
                record: None,
                source: Some(format!("change:{}", proposal.id)),
                coverage: Coverage::Whole,
                lines: None,
            },
        })
    }

    fn finish_torn(
        &self,
        call: &Call,
        proposal: &ProposedChange,
        multi: bool,
        (idx, done_names, undo_cells, why): (usize, &[String], Vec<UndoCell>, &str),
    ) -> Result<Outcome, String> {
        if !undo_cells.is_empty() {
            self.undo.record_edit(call.id.0, call.agent, undo_cells);
            self.proposals.mark_consumed(proposal.id);
        }
        if multi {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best-effort close of torn change journal line"
            )]
            let _ = self.seen.journal_change_closed(call.id);
        }
        Err(torn_report(done_names, &proposal.files, idx, why))
    }
}
