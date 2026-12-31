//! The whole retained transcript, for the pager and an opened agent.
use crate::cells::{Room, cells};
use crate::{
    cache,
    layout::{self},
    line::{Line, Tone},
    place::{self, RowMeta},
    scene::{BlockKind, Scene},
    sticky::Anchors,
};
use writfold_harness::id::AgentId;

/// Every row of the transcript, a child's rows marked with its name; or,
/// with `only`, every row of that one agent's, unmarked.
pub fn transcript(scene: &Scene, room: Room, only: Option<AgentId>) -> Vec<Line> {
    transcript_with_meta(scene, room, only).0
}

/// [`transcript`], together with sticky prompt anchors for the main output
/// pager (`only.is_none()`; opened child panes receive empty anchors, #1908).
pub fn transcript_with_anchors(
    scene: &Scene,
    room: Room,
    only: Option<AgentId>,
) -> (Vec<Line>, Anchors) {
    let (rows, anchors, _) = transcript_with_meta(scene, room, only);
    (rows, anchors)
}

/// [`transcript_with_anchors`], together with per-row [`RowMeta`] for resize
/// scroll/selection anchors (#1798), search highlighting (#1802), and paste
/// copy expansion (#1467).
pub fn transcript_with_meta(
    scene: &Scene,
    room: Room,
    only: Option<AgentId>,
) -> (Vec<Line>, Anchors, Vec<RowMeta>) {
    let mut out = Vec::new();
    let mut anchors = Anchors::default();
    let mut metas = Vec::new();
    for (block_idx, block) in scene.blocks.iter().enumerate() {
        if only.is_some_and(|agent| agent != block.agent) {
            continue;
        }
        let start = out.len();
        if only.is_some() {
            let (rows, expands) = layout::receipted_with_expands(block, room);
            let starts = text_starts(block, room);
            let block_meta =
                place::meta_for_block(block_idx, block, &rows, starts.as_deref(), &expands);
            out.extend(rows);
            metas.extend(block_meta);
            block.colour.apply(out.get_mut(start..).unwrap_or_default());
            continue;
        }
        if block.agent == AgentId::MAIN {
            let (rows, expands) = layout::expanded_with_expands(block, room);
            let starts = text_starts(block, room);
            let block_meta =
                place::meta_for_block(block_idx, block, &rows, starts.as_deref(), &expands);
            out.extend(rows);
            metas.extend(block_meta);
            block.colour.apply(out.get_mut(start..).unwrap_or_default());
            let len = out.len().saturating_sub(start);
            anchors.record_block(block, start, len);
            continue;
        }
        let name = (scene.agents.iter())
            .find(|row| row.agent == block.agent)
            .map_or("agent", |row| row.name.as_str());
        let mark = format!("{name} │ ");
        let narrower = Room {
            draw: crate::cells::Draw::Full,
            width: room.width.saturating_sub(cells(&mark, room.measure)),
            measure: room.measure,
        };
        let (rows, mut expands) = layout::expanded_with_expands(block, narrower);
        for (_, lo, hi, _) in &mut expands {
            *lo = lo.saturating_add(mark.len());
            *hi = hi.saturating_add(mark.len());
        }
        let starts = text_starts(block, narrower);
        let marked_rows: Vec<Line> = rows
            .into_iter()
            .map(|line| {
                let mut marked = Line::new(Tone::Faint, mark.as_str())
                    .filled(line.fill)
                    .laid(mark.len().saturating_add(line.chrome), line.joins);
                for (tone, text) in line.runs() {
                    marked.push(tone, text);
                }
                crate::cells::fit_line(marked, room)
            })
            .collect();
        let block_meta =
            place::meta_for_block(block_idx, block, &marked_rows, starts.as_deref(), &expands);
        out.extend(marked_rows);
        metas.extend(block_meta);
        block.colour.apply(out.get_mut(start..).unwrap_or_default());
    }
    crate::cells::assert_frame(&out, room, &crate::cells::Declared::default());
    (out, anchors, metas)
}

fn text_starts(block: &crate::scene::Block, room: Room) -> Option<Vec<usize>> {
    if block.kind != BlockKind::Text {
        return None;
    }
    let laid = cache::text_rows(block.body.trim_end(), !block.open, room);
    Some(laid.into_iter().map(|r| r.start).collect())
}
