//! The state with a limit nearly used (#1115), which is never dropped.
use super::{Fields, Held, base};
use writfold_harness_view::usage::{Mood, Standing};

/// A share left that is low (#1115), beside the agent count.
pub(super) fn nearly() -> (&'static str, Fields, &'static str, bool, Held) {
    (
        "limit",
        Fields {
            ctx: Some(18),
            agents: Some(3),
            left: Some(Standing {
                text: "5 hours 8% left".into(),
                mood: Mood::Low,
            }),
            ..base()
        },
        "waiting on 2 spawns",
        false,
        Held::Prompt {
            working: true,
            rows: true,
        },
    )
}
