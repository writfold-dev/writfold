//! The row over the three: the open goal (#1600), where the run's plan is
//! (#1654), or both. A session with neither has no such row.
use super::{
    Fields, cells,
    row::{self, Row},
};
use crate::cells::Room;
use crate::line::Tone;

/// Where a plan is, for one row.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Stepped {
    pub template: String,
    /// `step 4 of 7 · review`, or the word of a plan that is over.
    pub place: String,
    /// `owes 1 gate`, or nothing.
    pub owes: String,
}

/// The cells a goal's row leaves beside its words: the word `goal` before
/// them, and what stands after the gutter of the right column.
const GOAL_BESIDE: usize = 9;
/// The narrowest terminal that has the row.
const ROW_WIDTH: usize = 60;
/// Below this a goal's words leave no room for the step.
const BOTH_WIDTH: usize = 80;

/// The rows added: one while there is a goal or a plan, none where the
/// terminal is narrow or short.
pub fn goal_rows(open: bool, room: Room, height: usize) -> usize {
    usize::from(open && room.width >= ROW_WIDTH && height >= cells::SHORT)
}

pub(super) fn row(
    fields: &Fields,
    columns: cells::Columns,
    room: Room,
    height: usize,
) -> Option<Row> {
    let open = fields.goal.is_some() || fields.step.is_some();
    if goal_rows(open, room, height) == 0 {
        return None;
    }
    let mut line = Row::new(room);
    line.to(cells::LEFT);
    let most = columns.right.saturating_sub(cells::LEFT + GOAL_BESIDE);
    let shown = |text: &str| crate::decide::escape(text);
    if let Some(words) = &fields.goal {
        line.push(Tone::Accent, "GOAL  ");
        let step = (fields.step.as_ref()).filter(|_| room.width >= BOTH_WIDTH);
        let taken = step.map_or(0, |s| {
            crate::cells::cells(&s.place, room.measure).saturating_add(3)
        });
        let words = row::cut(words, most.saturating_sub(taken), room.measure);
        line.push(Tone::Plain, &words);
        if let Some(step) = step {
            line.push(Tone::Dim, " · ");
            line.push(Tone::Plain, &shown(&step.place));
        }
        if let Some(share) = &fields.goal_share {
            share.draw(&mut line, columns, room);
        }
    } else if let Some(step) = &fields.step {
        let is_flow = step.place.starts_with('✓')
            || step.place.starts_with('▸')
            || step.place.starts_with('○');
        line.push(Tone::Accent, if is_flow { "FLOW  " } else { "PLAN  " });
        let mut said = if is_flow {
            format!("{}  {}", shown(&step.template), shown(&step.place))
        } else {
            format!("{}   {}", shown(&step.template), shown(&step.place))
        };
        if !step.owes.is_empty() {
            said.push_str("   ");
            said.push_str(&step.owes);
        }
        let room_left = columns.edge().saturating_sub(cells::LEFT + 6);
        line.push(Tone::Plain, &row::cut(&said, room_left, room.measure));
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::Draw;
    use crate::status::{Held, lines};

    fn room(width: usize) -> Room {
        Room {
            width,
            measure: |_| 1,
            draw: Draw::Full,
        }
    }

    fn top(fields: &Fields, width: usize) -> String {
        let held = Held::Editing;
        let rows = lines(fields, held, None, room(width), 40);
        rows.first().map(|row| row.text.clone()).unwrap_or_default()
    }

    #[test]
    fn a_plan_has_a_row_and_a_goals_row_takes_the_step_where_it_fits() {
        let mut fields = Fields {
            step: Some(Stepped {
                template: "change".into(),
                place: "step 4 of 7 · review".into(),
                owes: "owes 1 gate".into(),
            }),
            ..Fields::default()
        };
        assert_eq!(
            top(&fields, 110).trim_end(),
            "  PLAN  change   step 4 of 7 · review   owes 1 gate"
        );
        fields.goal = Some("retry gives up after a budget".into());
        let row = top(&fields, 110);
        assert!(
            row.contains("GOAL  retry") && row.contains("step 4 of 7"),
            "{row}"
        );
        assert!(!top(&fields, 70).contains("step 4"));
        assert!(!top(&fields, 50).contains("goal"));
    }

    #[test]
    fn a_followed_flow_pipeline_renders_its_marks_on_the_status_line() {
        let fields = Fields {
            step: Some(Stepped {
                template: "task".into(),
                place: "✓ research  ▸ change 2/4: tests  ○ deliver".into(),
                owes: String::new(),
            }),
            ..Fields::default()
        };
        assert_eq!(
            top(&fields, 110).trim_end(),
            "  FLOW  task  ✓ research  ▸ change 2/4: tests  ○ deliver"
        );
    }
}
