//! The facts of background tasks, for the round trip.
use writfold_harness::{
    event::{Event, TaskFact},
    id::{AgentId, CallId},
};

/// The facts of background tasks (#989).
pub(super) fn events() -> Vec<Event> {
    let start = TaskFact::Start {
        call: CallId(7),
        contained: true,
        reach: writfold_core::native::run::Reach {
            write: true,
            network: false,
            folders: true,
            outside: false,
        },
        approved: true,
        writes_named: false,
        ignored: vec!["target".into()],
    };
    [
        start,
        TaskFact::Exited {
            id: 1,
            code: -1,
            whole: false,
        },
        TaskFact::Stop { id: 1, by: None },
        TaskFact::Stop {
            id: 2,
            by: Some(AgentId(3)),
        },
        TaskFact::Clock { id: 2, ran_s: 9 },
    ]
    .map(|fact| Event::Task(Box::new(fact)))
    .into()
}
