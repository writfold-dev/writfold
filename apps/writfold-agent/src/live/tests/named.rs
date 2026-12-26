//! The skills a prompt names (#1669), through the live worker: they are
//! loaded before the request they go with, and only when they are not held.
use super::rows::{Sitting, TestResult, sit, world};
use super::*;

impl Sitting {
    /// Send `text` with the skills it names; the words said over it, and the
    /// notes the model was given with it.
    fn naming(&self, ids: &[&str], text: &str) -> TestResult<(Vec<String>, Vec<String>)> {
        let before = self.given()?.len();
        let ids = ids.iter().map(|id| (*id).to_owned()).collect();
        for msg in [
            Msg::Named(ids),
            Msg::Event(Event::Prompt {
                agent: AgentId::MAIN,
                text: text.into(),
            }),
        ] {
            (self.live.to.send(msg)).map_err(|gone| format!("the session is gone: {gone}"))?;
        }
        let mut said = Vec::new();
        loop {
            for view in self.live.views.recv_timeout(Duration::from_secs(60))? {
                match view {
                    View::TurnEnded { .. } => {
                        let given = self.given()?.split_off(before);
                        return Ok((said, given));
                    }
                    View::Notice { text, .. } => said.push(text),
                    _ => {}
                }
            }
        }
    }
}

fn skills(given: &[String]) -> Vec<&str> {
    (given.iter().map(String::as_str))
        .filter(|source| source.starts_with("skill:"))
        .collect()
}

#[test]
fn a_named_skill_goes_with_its_prompt_and_once() -> TestResult {
    let world = world("named")?;
    let sitting = sit(&world, Vec::new())?;
    let (said, given) = sitting.naming(&["notes", "child"], "read it with /notes and /child")?;
    assert_eq!(skills(&given), ["skill:notes", "skill:child"], "{said:?}");
    // Held by the conversation: nothing is loaded and nothing is said.
    let (said, given) = sitting.naming(&["notes"], "again with /notes")?;
    assert_eq!((said, skills(&given)), (Vec::new(), Vec::new()));
    sitting.over()
}

#[test]
fn a_skill_that_is_not_there_is_said_and_the_prompt_goes() -> TestResult {
    let world = world("gone")?;
    let sitting = sit(&world, Vec::new())?;
    let (said, given) = sitting.naming(&["ghost", "notes"], "with /ghost and /notes")?;
    assert_eq!(skills(&given), ["skill:notes"]);
    assert!(
        said.iter()
            .any(|row| row.starts_with("/ghost stays text; ")),
        "{said:?}"
    );
    sitting.over()
}
