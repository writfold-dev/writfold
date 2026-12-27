//! The skills the operator loads for the main agent: one in `/skills`
//! (#851), and those a prompt names (#1669).
use crate::core_policy::CorePolicy;
use writfold_harness::{drive::Driver, event::Event};

/// The operator loads a skill: what it said, or why it was not loaded.
pub(super) fn load(policy: &mut CorePolicy, skill: String) -> Event {
    match policy.operator_load(&skill) {
        Ok(text) => Event::Loaded { skill, text },
        Err(text) => Event::Settled { text },
    }
}

/// The skills a prompt names, loaded before the request it goes with: one
/// the conversation holds is not loaded again, and one that cannot be is
/// said, and the prompt goes all the same.
pub(super) fn load_named(policy: &mut CorePolicy, named: &mut Vec<String>, driver: &mut Driver) {
    for skill in std::mem::take(named) {
        match policy.load_if_new(&skill) {
            Ok(Some(text)) => driver.push(Event::Loaded { skill, text }),
            Ok(None) => {}
            Err(why) => driver.push(Event::Settled {
                text: format!("/{skill} stays text; {why}"),
            }),
        }
    }
}
