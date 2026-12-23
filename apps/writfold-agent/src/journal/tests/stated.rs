//! A statement of limits for the round trip (#880).
use writfold_harness::{
    event::{Event, Resets, Stated, Used, Window},
    id::AgentId,
};

/// Every part a window can hold, and one with its name alone read as none.
pub(super) fn stated(agent: AgentId) -> Event {
    let window = |resets| Window {
        name: "tokens".into(),
        length: Some(18_000),
        used: Some(6_200),
        left: Some((0, 5)),
        resets: Some(resets),
    };
    Event::ModelUsage {
        agent,
        used: Used::of(1),
        stated: Some(Box::new(Stated {
            at: 1_798_000_000,
            windows: vec![
                window(Resets::At(1_798_047_600)),
                window(Resets::After(360, "6m0s".into())),
                Window {
                    name: "requests".into(),
                    ..Window::default()
                },
            ],
        })),
    }
}

/// The cached count was not reported.
pub(super) fn usage(agent: AgentId) -> Event {
    let used = Used {
        input: Some(40),
        output: Some(2),
        ..Used::of(42)
    };
    let stated = None;
    Event::ModelUsage {
        agent,
        used,
        stated,
    }
}
