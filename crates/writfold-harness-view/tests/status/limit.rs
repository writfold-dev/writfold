//! The state with a limit nearly used (#885), which an API key states.
use super::{Fields, Held, base};

/// A limit nearly used (#885), beside the agent count.
pub(super) fn nearly() -> (&'static str, Fields, &'static str, bool, Held) {
    (
        "limit",
        Fields {
            ctx: Some(18),
            agents: Some(3),
            limit: Some("5 h 92%".into()),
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
