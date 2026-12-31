//! The skills a prompt names (#1669), through the live worker: they are
//! loaded before the request they go with, and only when they are not held.
use super::rows::{SLOW, Sitting, TestResult, sit, skill, world};
use super::*;
use std::time::Instant;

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
                blocks: Vec::new(),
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

/// Sent while a request is out: the skill is in the same request as the
/// prompt that names it, never in a later one.
#[test]
fn a_skill_named_in_a_running_turn_goes_with_its_prompt() -> TestResult {
    let world = world("running")?;
    let sitting = sit(&world, vec![(0, vec![skill("child")])])?;
    let slow = Msg::Event(Event::Prompt {
        agent: AgentId::MAIN,
        text: SLOW.into(),
        blocks: Vec::new(),
    });
    (sitting.live.to.send(slow)).map_err(|gone| format!("the session is gone: {gone}"))?;
    let until = Instant::now() + Duration::from_secs(60);
    while !sitting.given()?.iter().any(|row| row == "request") {
        assert!(Instant::now() < until, "the request never went");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (said, given) = sitting.naming(&["notes"], "and /notes")?;
    let with: Vec<&[String]> = given.split(|row| row == "request").collect();
    let prompt = (with.iter()).find(|rows| rows.iter().any(|row| row == "prompt:and /notes"));
    let held = prompt.is_some_and(|rows| rows.iter().any(|row| row == "skill:notes"));
    assert!(held, "{given:?} {said:?}");
    sitting.over()
}
