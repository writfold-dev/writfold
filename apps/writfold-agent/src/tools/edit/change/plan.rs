//! Planning and preimage admission for `write`, `delete`, `move`, and
//! multi-file `changes` (#1736), decided before any write by the proved
//! `native::change::{admit, move_cells}` and `native::splice::batch::apply_all`.
use super::super::{Edit, beyond, digest, many};
use super::ops::{FileOp, Meta, Planned, dev_of_ancestor, lost_of, refusal_text, standing_of};
use crate::seen::AgentView;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use writfold_core::native::change::cell::{CellAdmit, CellStanding, CellWant, Rule, admit_cell};
use writfold_core::native::change::{Admitted, Entry, Standing, Want, admit, move_cells};
use writfold_core::native::splice::batch::{Edited, Replace, apply_all};
use writfold_harness::claim::Claims;
use writfold_harness::tool::Call;
use writfold_harness::wants::Act;

#[derive(Default)]
struct PlanState {
    ids: BTreeMap<PathBuf, u64>,
    entries: Vec<Entry>,
    metas: Vec<Meta>,
    planned: Vec<Planned>,
    splice_err: Option<String>,
}

impl PlanState {
    fn cell_id(&mut self, path: &Path) -> u64 {
        let next = u64::try_from(self.ids.len()).unwrap_or(u64::MAX);
        *self.ids.entry(path.to_path_buf()).or_insert(next)
    }

    fn push(&mut self, entry: Entry, meta: Meta) {
        self.entries.push(entry);
        self.metas.push(meta);
    }
}

impl Edit {
    fn new_target(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        subject: &str,
    ) -> Result<(PathBuf, Option<PathBuf>), String> {
        let root = self.root_of(call, subject)?;
        let beyond_path = beyond::held((call, claims), Act::Write, (&root, subject));
        let place = match &beyond_path {
            Some(real) => self.new_beyond(call, subject, real)?,
            None => self.new_place(call, subject)?,
        };
        Ok((place, beyond_path))
    }

    fn path_exists(&self, call: &Call, claims: &Claims<'_>, subject: &str) -> bool {
        let Ok(root) = self.root_of(call, subject) else {
            return false;
        };
        if let Some(real) = beyond::held((call, claims), Act::Write, (&root, subject)) {
            return real.symlink_metadata().is_ok();
        }
        root.join(subject).symlink_metadata().is_ok()
    }

    fn plan_splice(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        st: &mut PlanState,
        path: String,
        edits: Vec<Replace>,
    ) -> Result<(), String> {
        let target = self.file(call, claims, &path)?;
        let text = crate::tools::bytes_of(&target.from).map_err(|why| format!("{path}: {why}"))?;
        let was = digest(&text);
        let view = self.seen.view(call.agent, &target.file);
        let generation = self.seen.generation(&target.file);
        let cell = st.cell_id(&target.file);
        st.push(
            Entry {
                cell,
                want: Want::Named,
                standing: standing_of(&view, &was, generation),
            },
            Meta {
                path: path.clone(),
                verb: "edit",
                lost: lost_of(&view),
            },
        );
        let after = match apply_all(&text, &edits, view.to_splice_view(), &was, generation) {
            Edited::Applied(bytes) => bytes,
            Edited::Refused(balk, at) => {
                if st.splice_err.is_none() {
                    st.splice_err = Some(many::refusal(
                        balk,
                        lost_of(&view),
                        &path,
                        &text,
                        &edits,
                        at,
                    ));
                }
                Vec::new()
            }
        };
        let new_digest = digest(&after);
        st.planned.push(Planned::Splice {
            path,
            target,
            was,
            after,
            new_digest,
            places: edits.len(),
        });
        Ok(())
    }

    fn plan_create(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        st: &mut PlanState,
        path: String,
        text: String,
    ) -> Result<(), String> {
        let (place, beyond_path) = self.new_target(call, claims, &path)?;
        let present = place.symlink_metadata().is_ok();
        let cell = st.cell_id(&place);
        st.push(
            Entry {
                cell,
                want: Want::Absent,
                standing: if present {
                    Standing::Moved
                } else {
                    Standing::Absent
                },
            },
            Meta {
                path: path.clone(),
                verb: "create",
                lost: None,
            },
        );
        let after = text.into_bytes();
        let new_digest = digest(&after);
        st.planned.push(Planned::Create {
            path,
            place,
            beyond: beyond_path,
            after,
            new_digest,
        });
        Ok(())
    }

    fn plan_write(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        st: &mut PlanState,
        path: String,
        text: String,
    ) -> Result<(), String> {
        let after = text.into_bytes();
        let new_digest = digest(&after);
        if self.path_exists(call, claims, &path) {
            let target = self.file(call, claims, &path)?;
            let now_bytes =
                crate::tools::bytes_of(&target.from).map_err(|why| format!("{path}: {why}"))?;
            let was = digest(&now_bytes);
            let view = self.seen.view(call.agent, &target.file);
            let generation = self.seen.generation(&target.file);
            let cell = st.cell_id(&target.file);
            st.push(
                Entry {
                    cell,
                    want: Want::Whole { allow_absent: true },
                    standing: standing_of(&view, &was, generation),
                },
                Meta {
                    path: path.clone(),
                    verb: "write",
                    lost: lost_of(&view),
                },
            );
            st.planned.push(Planned::WriteOver {
                path,
                target,
                was,
                after,
                new_digest,
            });
        } else {
            let (place, beyond_path) = self.new_target(call, claims, &path)?;
            let cell = st.cell_id(&place);
            st.push(
                Entry {
                    cell,
                    want: Want::Whole { allow_absent: true },
                    standing: Standing::Absent,
                },
                Meta {
                    path: path.clone(),
                    verb: "write",
                    lost: None,
                },
            );
            st.planned.push(Planned::WriteNew {
                path,
                place,
                beyond: beyond_path,
                after,
                new_digest,
            });
        }
        Ok(())
    }

    fn plan_delete(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        st: &mut PlanState,
        path: String,
    ) -> Result<(), String> {
        if !self.path_exists(call, claims, &path) {
            let (place, _) = self.new_target(call, claims, &path)?;
            let cell = st.cell_id(&place);
            st.push(
                Entry {
                    cell,
                    want: Want::Whole {
                        allow_absent: false,
                    },
                    standing: Standing::Absent,
                },
                Meta {
                    path,
                    verb: "delete",
                    lost: None,
                },
            );
            return Ok(());
        }
        let target = self.file(call, claims, &path)?;
        let now_bytes =
            crate::tools::bytes_of(&target.from).map_err(|why| format!("{path}: {why}"))?;
        let was = digest(&now_bytes);
        let view = self.seen.view(call.agent, &target.file);
        let generation = self.seen.generation(&target.file);
        let cell = st.cell_id(&target.file);
        st.push(
            Entry {
                cell,
                want: Want::Whole {
                    allow_absent: false,
                },
                standing: standing_of(&view, &was, generation),
            },
            Meta {
                path: path.clone(),
                verb: "delete",
                lost: lost_of(&view),
            },
        );
        st.planned.push(Planned::Delete { path, target, was });
        Ok(())
    }

    fn plan_move(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        st: &mut PlanState,
        src: String,
        dst: String,
    ) -> Result<(), String> {
        let src_target = self.file(call, claims, &src)?;
        let (dst_place, dst_beyond) = self.new_target(call, claims, &dst)?;
        if dev_of_ancestor(&src_target.file) != dev_of_ancestor(&dst_place) {
            return Err(format!(
                "refused: cannot move {src} to {dst} across two file systems; nothing was changed"
            ));
        }
        let bytes =
            crate::tools::bytes_of(&src_target.from).map_err(|why| format!("{src}: {why}"))?;
        let src_digest = digest(&bytes);
        let view = self.seen.view(call.agent, &src_target.file);
        let generation = self.seen.generation(&src_target.file);
        let src_whole = matches!(&view, AgentView::Had(r) if r.whole);
        let src_id = st.cell_id(&src_target.file);
        let dst_id = st.cell_id(&dst_place);
        let dst_standing = if dst_place.symlink_metadata().is_ok() {
            Standing::Moved
        } else {
            Standing::Absent
        };
        let pair = move_cells(
            src_id,
            dst_id,
            standing_of(&view, &src_digest, generation),
            dst_standing,
        );
        st.push(
            pair.first,
            Meta {
                path: dst.clone(),
                verb: "move",
                lost: None,
            },
        );
        st.push(
            pair.second,
            Meta {
                path: src.clone(),
                verb: "move",
                lost: lost_of(&view),
            },
        );
        st.planned.push(Planned::Move {
            src_path: src,
            dst_path: dst,
            src: src_target,
            dst_place,
            dst_beyond,
            bytes,
            digest: src_digest,
            src_whole,
        });
        Ok(())
    }

    /// Resolve, check preimages with `native::change::admit`, and precompute
    /// every write before any byte is written.
    pub(super) fn plan(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        ops: Vec<FileOp>,
    ) -> Result<Vec<Planned>, String> {
        let mut st = PlanState::default();
        for op in ops {
            match op {
                FileOp::Splice { path, edits } => {
                    self.plan_splice(call, claims, &mut st, path, edits)?
                }
                FileOp::Create { path, text } => {
                    self.plan_create(call, claims, &mut st, path, text)?
                }
                FileOp::Write { path, text } => {
                    self.plan_write(call, claims, &mut st, path, text)?
                }
                FileOp::Delete { path } => self.plan_delete(call, claims, &mut st, path)?,
                FileOp::Move { src, dst } => self.plan_move(call, claims, &mut st, src, dst)?,
            }
        }
        if let Admitted::Refused { at, why } = admit(&st.entries) {
            let meta = st.metas.get(at).cloned().unwrap_or(Meta {
                path: call.subject.clone(),
                verb: "edit",
                lost: None,
            });
            return Err(refusal_text(why, &meta));
        }
        // Verify each individual cell through unified `change::cell::admit_cell` (#1737).
        for (idx, entry) in st.entries.iter().enumerate() {
            let meta = st.metas.get(idx);
            let (want, rule) = match (entry.want, meta.map(|m| m.verb)) {
                (Want::Absent, _) => (CellWant::Absent, Rule::Put),
                (Want::Named | Want::Found, _) => (CellWant::Bytes, Rule::Splice),
                (Want::Whole { allow_absent: true }, _) => {
                    (CellWant::View { whole: true }, Rule::Put)
                }
                (
                    Want::Whole {
                        allow_absent: false,
                    },
                    Some("delete"),
                ) => (CellWant::View { whole: true }, Rule::Delete),
                (
                    Want::Whole {
                        allow_absent: false,
                    },
                    _,
                ) => (CellWant::View { whole: true }, Rule::Move),
            };
            let standing = match entry.standing {
                Standing::Absent => CellStanding::Absent,
                Standing::Moved => CellStanding::Moved,
                Standing::Unknown => CellStanding::Unknown,
                Standing::Stands { held, generation } => CellStanding::Stands {
                    digest: 0,
                    held,
                    generation,
                },
            };
            if let CellAdmit::Refused(_) = admit_cell(true, want, rule, standing) {
                let path = meta.map_or(call.subject.as_str(), |m| m.path.as_str());
                return Err(format!(
                    "refused: {path} failed unified cell admission; nothing was changed"
                ));
            }
        }
        if let Some(err) = st.splice_err {
            return Err(err);
        }
        Ok(st.planned)
    }
}
