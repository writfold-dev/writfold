//! The whole retained transcript, for the pager and an opened agent.
use crate::cells::{Room, cells};
use crate::{
    layout::{self},
    line::{Line, Tone},
    scene::Scene,
    sticky::Anchors,
};
use writfold_harness::id::AgentId;

/// Every row of the transcript, a child's rows marked with its name; or,
/// with `only`, every row of that one agent's, unmarked.
pub fn transcript(scene: &Scene, room: Room, only: Option<AgentId>) -> Vec<Line> {
    transcript_with_anchors(scene, room, only).0
}

/// [`transcript`], together with sticky prompt anchors for the main output
/// pager (`only.is_none()`; opened child panes receive empty anchors, #1908).
pub fn transcript_with_anchors(
    scene: &Scene,
    room: Room,
    only: Option<AgentId>,
) -> (Vec<Line>, Anchors) {
    let mut out = Vec::new();
    let mut anchors = Anchors::default();
    for block in &scene.blocks {
        if only.is_some_and(|agent| agent != block.agent) {
            continue;
        }
        let start = out.len();
        if only.is_some() {
            out.extend(layout::receipted(block, room));
            block.colour.apply(out.get_mut(start..).unwrap_or_default());
            continue;
        }
        if block.agent == AgentId::MAIN {
            out.extend(layout::expanded(block, room));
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
        out.extend((layout::expanded(block, narrower).into_iter()).map(|line| {
            let mut marked = Line::new(Tone::Faint, mark.as_str())
                .filled(line.fill)
                .laid(mark.len().saturating_add(line.chrome), line.joins);
            for (tone, text) in line.runs() {
                marked.push(tone, text);
            }
            crate::cells::fit_line(marked, room)
        }));
        block.colour.apply(out.get_mut(start..).unwrap_or_default());
    }
    crate::cells::assert_frame(&out, room, &crate::cells::Declared::default());
    (out, anchors)
}
