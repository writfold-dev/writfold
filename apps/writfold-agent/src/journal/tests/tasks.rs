//! The facts of background tasks, for the round trip.
use writfold_core::native::task::Limits;
use writfold_harness::{
    event::{Bounds, Event, TaskFact},
    id::CallId,
};

pub(super) fn events() -> Vec<Event> {
    let start = TaskFact::Start {
        call: CallId(7),
        contained: true,
        ignored: vec!["target".into()],
        bounds: Bounds {
            limits: Limits {
                session: 3,
                agent: 1,
            },
            life_s: 60,
        },
    };
    [
        start,
        TaskFact::Ask {
            call: CallId(8),
            id: 1,
            stop: true,
        },
        TaskFact::Heard {
            call: CallId(8),
            id: 1,
        },
        TaskFact::Exited {
            id: 1,
            code: -1,
            whole: false,
            ran_s: 192,
            lines: 96,
        },
        TaskFact::Wake,
        TaskFact::NotStarted {
            id: 1,
            why: "no room".into(),
        },
        TaskFact::Stop { id: 1 },
        TaskFact::Clock { id: 2, ran_s: 9 },
        TaskFact::Foreseen {
            call: CallId(7),
            writable: vec!["dist".into()],
            life_s: 3600,
        },
    ]
    .map(|fact| Event::Task(Box::new(fact)))
    .into()
}
