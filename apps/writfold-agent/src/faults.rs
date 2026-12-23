//! The host drafts for its own faults (#891): a panic, and a journal that
//! cannot be written. The draft takes a declared name and a place in
//! Writfold's source, never the fault's message. A release build aborts on a
//! panic, so the panic is drafted by the hook, before the process ends.
use crate::session::Where;
use std::panic::Location;
use std::path::PathBuf;
use std::sync::{Mutex, Once};
use writfold_harness::{event::View, id::AgentId};
use writfold_kb::report::{Class, Fault, Kept, keep_fault};

/// Whose drafts a fault of this process goes to.
#[derive(Clone, Debug)]
pub struct Place {
    pub kb: PathBuf,
    pub cwd: PathBuf,
    pub session: String,
    pub clock: Option<i64>,
    /// Reports are off (#892): the host drafts nothing.
    pub off: bool,
}

impl Place {
    pub(crate) fn of(at: &Where) -> Place {
        Place {
            kb: at.kb.clone(),
            cwd: at.cwd.clone(),
            session: at.session.clone(),
            clock: at.clock,
            off: crate::session::reports_off(at),
        }
    }
}

static PLACE: Mutex<Option<Place>> = Mutex::new(None);

/// The session a panic is drafted for from now on; the hook is set once.
pub fn watch(place: Place) {
    static HOOK: Once = Once::new();
    if let Ok(mut held) = PLACE.lock() {
        *held = Some(place);
    }
    HOOK.call_once(|| {
        hook::install(|file, line| {
            let place = PLACE.try_lock().ok().and_then(|held| held.clone());
            if let Some(place) = place {
                drafted(&place, Class::Panic, (file, line));
            }
        });
    });
}

/// The name a fault in `file` is about: the tool whose source it is, else
/// the harness.
fn about(file: &str) -> &str {
    let tool = file.strip_prefix("apps/writfold-agent/src/tools/");
    let tool = tool.and_then(|rest| rest.split(['/', '.']).next());
    tool.unwrap_or("harness")
}

/// Drafts the fault, or counts it; none where no draft can be kept.
fn drafted(place: &Place, class: Class, (file, line): (&str, u32)) -> Option<Kept> {
    // A fault of the reports themselves would wait for its own lock.
    if place.off || file.starts_with("crates/writfold-kb/src/report/") {
        return None;
    }
    let fault = Fault::new(about(file), class, file, line)?;
    let now = place.clock.unwrap_or_else(writfold_kb::time::now);
    keep_fault(&place.kb, &place.cwd, &fault, &place.session, now).ok()
}

/// The host block for a journal that failed at `at`: shown for the first
/// draft of its kind.
pub fn journal(place: &Place, at: &Location<'_>) -> Option<View> {
    let kept = drafted(place, Class::JournalWrite, (at.file(), at.line()))?;
    kept.fresh.then(|| View::Injected {
        agent: AgentId::MAIN,
        source: format!("report:drafted {}", kept.record.id),
        text: "by the host \u{b7} kept on this machine, not sent \u{b7} /reports".to_owned(),
    })
}

mod hook;
#[cfg(test)]
mod tests;
