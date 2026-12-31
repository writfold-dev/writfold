//! What the owner writes into the prompt, and bursts around it (#1500,
//! #1769, #1770, #1796): all events flow through the single owner with no
//! cross-thread wait and no clock.
use super::*;
use crate::{
    edge::{Input, look::RawEvent},
    theme::cells,
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

pub(super) const SIZE: Size = Size {
    width: 100,
    height: 30,
};

pub(super) struct Table {
    pub present: Present,
    pub screen: Inline<Vec<u8>>,
    pub scene: Scene,
}

pub(super) fn table(typed: &str) -> io::Result<Table> {
    let mut table = Table {
        present: Present::new(Fields::default(), cells),
        screen: Inline::new(Vec::new()),
        scene: Scene::default(),
    };
    for letter in typed.chars() {
        table.key(KeyCode::Char(letter))?;
    }
    Ok(table)
}

impl Table {
    pub fn raw_event(&mut self, event: Event, ms: u64) -> io::Result<Step> {
        let raw = RawEvent::Event {
            event,
            came_ms: ms,
            read_ms: ms,
        };
        self.present
            .input(Input::Terminal(raw), &mut self.screen, &self.scene, SIZE)
    }

    pub fn take(&mut self, inputs: Vec<Input>) -> io::Result<Vec<Step>> {
        let mut steps = Vec::new();
        for input in inputs {
            let step = self
                .present
                .input(input, &mut self.screen, &self.scene, SIZE)?;
            steps.push(step);
        }
        Ok(steps)
    }

    pub fn key(&mut self, code: KeyCode) -> io::Result<Vec<Step>> {
        let now = self.present.owner.now();
        let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        let step = self.raw_event(event, now)?;
        Ok(vec![step])
    }

    pub fn paint(&mut self, now: u64) -> io::Result<()> {
        self.present.clock.mark(Cause::Input);
        (self.present)
            .paint(now, &mut self.screen, &self.scene, SIZE)
            .map(|_| ())
    }
}

#[test]
fn what_follows_a_tab_goes_after_what_it_wrote() -> io::Result<()> {
    let mut table = table("/stat")?;
    table.key(KeyCode::Tab)?;
    table.key(KeyCode::Char('x'))?;
    assert_eq!(table.present.surface.typed(), "/statusx");
    Ok(())
}

#[test]
fn a_command_run_after_a_tab_does_not_come_back() -> io::Result<()> {
    let mut table = table("/stat")?;
    table.key(KeyCode::Tab)?;
    let steps = table.key(KeyCode::Enter)?;
    assert!(
        steps.contains(&Step::Slash(writfold_harness_view::slash::Command::Status)),
        "{steps:?}"
    );
    table.key(KeyCode::Char('z'))?;
    assert_eq!(table.present.surface.typed(), "z");
    Ok(())
}

#[test]
fn a_second_enter_runs_what_the_first_one_wrote() -> io::Result<()> {
    let mut table = table("/model")?;
    table.key(KeyCode::Enter)?;
    assert_eq!(table.present.surface.typed(), "/model ");
    let step = table.key(KeyCode::Enter)?;
    assert!(
        step.iter()
            .any(|s| matches!(s, Step::Slash(_) | Step::Continue)),
        "{step:?}"
    );
    Ok(())
}

#[test]
fn a_paste_goes_after_what_the_loop_wrote() -> io::Result<()> {
    let mut table = table("")?;
    table.present.load_prompt("taken back: ".to_owned());
    let now = table.present.owner.now();
    table.raw_event(Event::Paste("PASTED".to_owned()), now)?;
    table.key(KeyCode::Char('!'))?;
    assert_eq!(table.present.surface.typed(), "taken back: PASTED!");
    Ok(())
}

/// A turn that asked `text` and ended.
pub(super) fn turned(text: &str) -> io::Result<Table> {
    use writfold_harness::{event::View, id::AgentId, turn::Ended};
    let mut table = table(text)?;
    table.key(KeyCode::Enter)?;
    let agent = AgentId::MAIN;
    let views = [
        View::AgentAdded {
            agent,
            parent: None,
            name: "main".into(),
        },
        View::Prompt {
            agent,
            text: text.into(),
            places: Vec::new(),
            blocks: Vec::new(),
        },
        View::TurnEnded {
            agent,
            how: Ended::Settled,
        },
    ];
    for view in &views {
        table.scene.apply(view);
    }
    table.paint(10)?;
    Ok(table)
}

/// Send an entire burst of raw terminal events as one batch with zero
/// cross-thread waits (#1769, #1770, #1796).
fn burst_batch(table: &mut Table, keys: &[KeyCode]) -> io::Result<Vec<Step>> {
    let now = table.present.owner.now();
    let batch: Vec<RawEvent> = keys
        .iter()
        .map(|&code| RawEvent::Event {
            event: Event::Key(KeyEvent::new(code, KeyModifiers::NONE)),
            came_ms: now,
            read_ms: now,
        })
        .collect();
    let mut steps = Vec::new();
    for raw in batch {
        steps.push(table.present.input(
            Input::Terminal(raw),
            &mut table.screen,
            &table.scene,
            SIZE,
        )?);
    }
    Ok(steps)
}

/// #1769: the whole burst arrives as one batch; rewind puts the text back
/// synchronously before the trailing `!` is decoded.
#[test]
fn a_burst_that_opens_the_prompts_to_rewind_to_sends_nothing() -> io::Result<()> {
    let mut table = turned("delete the old branch")?;
    let keys = [
        KeyCode::Esc,
        KeyCode::Esc,
        KeyCode::Up,
        KeyCode::Enter,
        KeyCode::Char('!'),
    ];
    let mut steps = burst_batch(&mut table, &keys)?;
    steps.retain(|step| *step != Step::Continue);
    assert_eq!(steps, [Step::Interrupt, Step::Rewind(0)]);
    assert_eq!(table.present.surface.typed(), "delete the old branch!");
    Ok(())
}

/// #1770: Down / Ctrl+T arrives in a burst as the last child ends; regardless
/// of whether the view lands before or after the key, the list is closed on
/// the single owner and all letters land in the prompt.
#[test]
fn a_down_as_the_last_child_ends_leaves_the_keys_to_the_prompt() -> io::Result<()> {
    use writfold_harness::{event::View, id::AgentId, turn::Ended};
    for enters in [KeyCode::Down, KeyCode::Char('t')] {
        for view_first in [true, false] {
            let mut table = turned("look")?;
            let agent = AgentId(1);
            table.scene.apply(&View::Prompt {
                agent: AgentId::MAIN,
                text: "look again".into(),
                places: Vec::new(),
                blocks: Vec::new(),
            });
            table.scene.apply(&View::AgentAdded {
                agent,
                parent: Some(AgentId::MAIN),
                name: "child".into(),
            });
            table.scene.apply(&View::AgentStatus {
                agent,
                status: "reading".into(),
            });
            table.paint(20)?;
            assert!(table.present.local.rows);
            let ctrl = match enters {
                KeyCode::Char(_) => KeyModifiers::CONTROL,
                _ => KeyModifiers::NONE,
            };
            let trigger = Event::Key(KeyEvent::new(enters, ctrl));
            if view_first {
                table.scene.apply(&View::TurnEnded {
                    agent: AgentId::MAIN,
                    how: Ended::Settled,
                });
                table.paint(40)?;
                table.raw_event(trigger, 40)?;
            } else {
                table.raw_event(trigger, 20)?;
                table.scene.apply(&View::TurnEnded {
                    agent: AgentId::MAIN,
                    how: Ended::Settled,
                });
                table.paint(40)?;
            }
            let letters: Vec<KeyCode> = "fix the tests".chars().map(KeyCode::Char).collect();
            burst_batch(&mut table, &letters)?;
            assert_eq!(
                table.present.surface.typed(),
                "fix the tests",
                "enters={enters:?} view_first={view_first}"
            );
        }
    }
    Ok(())
}
