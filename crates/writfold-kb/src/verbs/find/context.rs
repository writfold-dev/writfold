//! `find --context project=P` (#25, RFC `2026-11-17-find-next`): the order
//! a name tier offers its hits in, and the neighbour lines of a strong
//! hit. Both decisions are proved kernels: [`writfold_core::find::context_order`]
//! (a stable partition in the name tiers, so no hit is added or dropped)
//! and [`writfold_core::find::strong`] with [`writfold_core::find::neighbours`]
//! (lines, never rows). Without `--context` nothing here changes an answer.
use super::FoundRows;
use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::query;
use serde_json::json;

/// At most this many neighbour lines under a strong hit.
pub const NEIGHBOURS: usize = 5;

impl FoundRows<'_, '_> {
    /// One name tier's hits (`exact`, `normalized` or `prefix`), offered to
    /// the rows in the context order; each hit in the context's project is
    /// marked `because: project:P`.
    pub(super) fn tier(&mut self, hits: Vec<(String, &'static str, More)>) -> Result<()> {
        let Some(project) = self.filter.context.clone() else {
            for (id, tier, more) in hits {
                self.add(&id, tier, more)?;
            }
            return Ok(());
        };
        let mut inside = Vec::with_capacity(hits.len());
        for (id, _, _) in &hits {
            inside.push(self.home(id, &project)?);
        }
        let order = writfold_core::find::context_order(true, &inside);
        let mut hits: Vec<Option<(String, &'static str, More)>> =
            hits.into_iter().map(Some).collect();
        for at in order {
            let (Some(slot), Some(moved)) = (hits.get_mut(at), inside.get(at)) else {
                continue;
            };
            let Some((id, tier, more)) = slot.take() else {
                continue;
            };
            if *moved {
                self.because
                    .insert(self.hits.len(), format!("project:{project}"));
            }
            self.add(&id, tier, more)?;
        }
        Ok(())
    }

    /// Under `--context`: the row's `because` (JSON) and, for a strong hit,
    /// its neighbour lines in edge-key order, outgoing first, with `+N more`.
    pub(super) fn explain(&self, row: &mut Row, at: usize, tier: &str) -> Result<()> {
        if self.filter.context.is_none() {
            return Ok(());
        }
        if let Some(because) = self.because.get(&at) {
            row.extra.push(("because", json!([because])));
        }
        let normalized = (self.shows.iter())
            .filter(|s| matches!(s, super::Shows::Node("normalized", _)))
            .count();
        let strong = writfold_core::find::strong(tier == "exact", tier == "normalized", normalized);
        if !strong {
            return Ok(());
        }
        let conn = &self.session.conn;
        let total = query::edge_count(conn, &row.id)?;
        let lines = writfold_core::find::neighbours(strong, total, NEIGHBOURS);
        let (mut edges, _) = query::edges_within(conn, &row.id, true, lines.shown)?;
        let room = lines.shown.saturating_sub(edges.len());
        edges.extend(query::edges_within(conn, &row.id, false, room)?.0);
        for edge in edges {
            let other = if edge.src == row.id {
                &edge.dst
            } else {
                &edge.src
            };
            let arrow = if edge.src == row.id { "" } else { "← " };
            row.more.push(More {
                label: "linked",
                text: format!("{arrow}{} {other}", edge.rel),
                path: Some(edge.path),
                line: Some(edge.line),
                ..More::default()
            });
        }
        if lines.more > 0 {
            row.more.push(More {
                label: "linked",
                text: format!("+{} more (writfold kb context {})", lines.more, row.id),
                ..More::default()
            });
        }
        Ok(())
    }
}
