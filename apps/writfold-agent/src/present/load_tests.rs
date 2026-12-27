//! What the loop writes into the prompt, and what is typed or pasted around
//! it (#1500): the events are placed in order, with no thread and no clock.
use super::*;
use crate::{
    edge::{Input, Reader, pick::Shared},
    theme::cells,
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::sync::Arc;

pub(super) const SIZE: Size = Size {
    width: 100,
    height: 30,
};

pub(super) struct Table {
    pub shared: Arc<Shared>,
    pub reader: Reader,
    pub present: Present,
    pub screen: Inline<Vec<u8>>,
    pub scene: Scene,
}

pub(super) fn table(typed: &str) -> io::Result<Table> {
    let shared: Arc<Shared> = Arc::default();
    let mut present = Present::new(Fields::default(), cells);
    present.shared = shared.clone();
    let mut table = Table {
        reader: Reader::new(shared.clone()),
        shared,
        present,
        screen: Inline::new(Vec::new()),
        scene: Scene::default(),
    };
    for letter in typed.chars() {
        table.key(KeyCode::Char(letter))?;
    }
    Ok(table)
}

impl Table {
    /// The reader reads; the loop has taken nothing of it yet.
    pub fn read(&mut self, code: KeyCode) -> Vec<Input> {
        let key = KeyEvent::new(code, KeyModifiers::NONE);
        self.reader.read(Event::Key(key))
    }

    /// The loop takes `inputs`, in order.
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
        let inputs = self.read(code);
        self.take(inputs)
    }

    /// A frame at `now`, whatever else is due.
    pub fn paint(&mut self, now: u64) -> io::Result<()> {
        self.present.clock.mark(Cause::Input);
        (self.present)
            .paint(now, &mut self.screen, &self.scene, SIZE)
            .map(|_| ())
    }
}

/// The input thread reads no key while one of these is with the loop
/// ([`Shared::await_menu`]), so what the loop writes is there for the next.
#[test]
fn a_key_that_may_write_the_prompt_holds_the_next_one_back() -> io::Result<()> {
    let holds = [
        ("/stat", KeyCode::Tab),
        ("/stat", KeyCode::Enter),
        ("/effort ", KeyCode::Left),
        ("/effort ", KeyCode::Right),
    ];
    for (typed, code) in holds {
        let mut table = table(typed)?;
        let inputs = table.read(code);
        assert!(table.shared.menu_out(), "{typed:?} {code:?}");
        table.take(inputs)?;
        assert!(!table.shared.menu_out(), "{typed:?} {code:?}");
    }
    for code in [KeyCode::Up, KeyCode::Down, KeyCode::Esc, KeyCode::Char('u')] {
        let mut table = table("/stat")?;
        table.read(code);
        assert!(!table.shared.menu_out(), "{code:?}");
    }
    Ok(())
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
    let inputs = table.read(KeyCode::Enter);
    let ran = inputs
        .iter()
        .any(|input| matches!(input, Input::Menu(_) | Input::Submit(_)));
    assert!(ran, "{inputs:?}");
    Ok(())
}

#[test]
fn a_paste_goes_after_what_the_loop_wrote() -> io::Result<()> {
    let mut table = table("")?;
    table.shared.load("taken back: ".to_owned());
    table.present.surface.load("taken back: ");
    let inputs = table.reader.read(Event::Paste("PASTED".to_owned()));
    table.take(inputs)?;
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

/// The input thread reads on while nothing it sent is waited for (#1769).
fn burst(table: &mut Table, keys: &[KeyCode]) -> io::Result<Vec<Step>> {
    let (mut inputs, mut steps) = (Vec::new(), Vec::new());
    for code in keys {
        if table.shared.menu_out() {
            steps.extend(table.take(std::mem::take(&mut inputs))?);
        }
        inputs.extend(table.read(*code));
    }
    steps.extend(table.take(inputs)?);
    Ok(steps)
}

#[test]
fn a_burst_that_opens_the_prompts_to_rewind_to_sends_nothing() -> io::Result<()> {
    let mut table = turned("delete the old branch")?;
    let keys = [KeyCode::Esc, KeyCode::Esc, KeyCode::Up, KeyCode::Enter];
    let mut steps = burst(&mut table, &keys)?;
    // The list's Enter has put the text back before the next letter.
    steps.extend(burst(&mut table, &[KeyCode::Char('!')])?);
    steps.retain(|step| *step != Step::Continue);
    assert_eq!(steps, [Step::Interrupt, Step::Rewind(0)]);
    assert_eq!(table.present.surface.typed(), "delete the old branch!");
    Ok(())
}

/// Down is read as the last child ends, and taken after its row is gone: the
/// list is open on neither side, and the letters are the prompt's (#1770).
#[test]
fn a_down_as_the_last_child_ends_leaves_the_keys_to_the_prompt() -> io::Result<()> {
    use writfold_harness::{event::View, id::AgentId, turn::Ended};
    for enters in [KeyCode::Down, KeyCode::Char('t')] {
        let mut table = turned("look")?;
        let agent = AgentId(1);
        table.scene.apply(&View::Prompt {
            agent: AgentId::MAIN,
            text: "look again".into(),
            places: Vec::new(),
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
        assert!(table.shared.rows());
        let ctrl = match enters {
            KeyCode::Char(_) => KeyModifiers::CONTROL,
            _ => KeyModifiers::NONE,
        };
        let inputs = (table.reader).read(Event::Key(KeyEvent::new(enters, ctrl)));
        assert!(table.shared.menu_out(), "the next key waits: {inputs:?}");
        table.scene.apply(&View::TurnEnded {
            agent: AgentId::MAIN,
            how: Ended::Settled,
        });
        table.paint(30)?;
        table.take(inputs)?;
        for letter in "fix the tests".chars() {
            table.key(KeyCode::Char(letter))?;
        }
        assert_eq!(table.present.surface.typed(), "fix the tests");
    }
    Ok(())
}
