//! What the driver does for the journal and the policy when the engine
//! releases a call, ends a child or loads a skill for one (#527, #531).
use super::{Driver, Ports};
use crate::event::{Event, TaskFact, TaskOrder, View};

impl Driver {
    /// A call was released: its line is written, or kept here with no journal.
    pub(super) fn released(
        &mut self,
        release: crate::engine::report::Release,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        match ports.journal.as_deref_mut() {
            Some(journal) => {
                if let Err(why) = journal.released(&release) {
                    shown.push(View::Notice {
                        agent: release.agent,
                        text: format!("the session journal is incomplete: {why}"),
                    });
                }
            }
            None => self.unjournaled.push(release),
        }
    }

    /// A skill was put in a child's context: the policy records it as the
    /// child's own load.
    pub(super) fn loaded(
        &mut self,
        agent: crate::id::AgentId,
        skill: &str,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        if let Err(why) = ports.policy.loaded(agent, skill) {
            shown.push(View::Notice {
                agent,
                text: format!("the load of skill {skill} could not be recorded: {why}"),
            });
        }
    }

    /// Carry out an order about a background task. A task starts only when
    /// its start is on disk; one that cannot start has exited.
    pub(super) fn task(&mut self, order: &TaskOrder, ports: &mut Ports<'_>, shown: &mut Vec<View>) {
        let TaskOrder::Start { id, .. } = *order else {
            // Nothing runs that a refusal or a kill could not reach.
            ports.tools.task(order).ok();
            return;
        };
        let durable = match ports.journal.as_deref_mut() {
            Some(journal) => journal.durable(),
            None => Ok(()),
        };
        if let Err(why) = durable.and_then(|()| ports.tools.task(order)) {
            shown.push(View::Notice {
                agent: crate::id::AgentId::MAIN,
                text: format!("task {id} did not start: {why}"),
            });
            self.push(Event::Task(Box::new(TaskFact::Exited {
                id,
                code: 127,
                whole: true,
            })));
        }
    }

    /// A child ended: what the released lines say of it goes back as an event.
    pub(super) fn count(&mut self, agent: crate::id::AgentId, ports: &Ports<'_>) {
        let tally = match ports.journal.as_deref() {
            Some(journal) => journal.counts(agent),
            None => crate::engine::report::fold(&self.unjournaled, agent),
        };
        self.push(Event::Counted { agent, tally });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{AgentId, CallId};
    use crate::port::{Journal, Tools};
    use crate::tool::{Call, Tool};
    use std::sync::Mutex;

    /// What happened, in order.
    #[derive(Default)]
    struct Log(Mutex<Vec<&'static str>>);

    impl Log {
        fn note(&self, what: &'static str) {
            if let Ok(mut log) = self.0.lock() {
                log.push(what);
            }
        }
    }

    struct Disk<'a>(&'a Log, bool);

    impl Journal for Disk<'_> {
        fn applied(&mut self, _event: &Event) -> Result<(), String> {
            Ok(())
        }
        fn intent(&mut self, _call: &Call) -> Result<(), String> {
            Ok(())
        }
        fn durable(&mut self) -> Result<(), String> {
            self.0.note("durable");
            if self.1 {
                Ok(())
            } else {
                Err("the disk is full".into())
            }
        }
        fn released(&mut self, _: &crate::engine::report::Release) -> Result<(), String> {
            Ok(())
        }
        fn counts(&self, _agent: AgentId) -> crate::engine::report::Tally {
            Default::default()
        }
    }

    struct Host<'a>(&'a Log);

    impl Tools for Host<'_> {
        fn find(&self, _name: &str) -> Option<&dyn Tool> {
            None
        }
        fn task(&self, _order: &TaskOrder) -> Result<(), String> {
            self.0.note("start");
            Ok(())
        }
    }

    fn ordered(disk_works: bool) -> (Vec<&'static str>, Option<Event>) {
        let log = Log::default();
        let (mut model, mut policy) = (crate::mock::demo::model(), crate::mock::demo::policy());
        let (mut disk, host) = (Disk(&log, disk_works), Host(&log));
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &host,
            journal: Some(&mut disk),
        };
        let mut driver = Driver::default();
        let order = TaskOrder::Start {
            call: CallId(1),
            id: 1,
            command: "npm run dev".into(),
            writable: Vec::new(),
            network: false,
        };
        driver.task(&order, &mut ports, &mut Vec::new());
        let queued = driver.queue.pop_front();
        (log.0.into_inner().unwrap_or_default(), queued)
    }

    #[test]
    fn a_task_starts_only_once_its_start_is_on_disk() {
        assert_eq!(ordered(true), (vec!["durable", "start"], None));
        let exited = Event::Task(Box::new(TaskFact::Exited {
            id: 1,
            code: 127,
            whole: true,
        }));
        assert_eq!(ordered(false), (vec!["durable"], Some(exited)));
    }
}
