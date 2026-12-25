//! What the loop writes into the prompt, and what is typed or pasted around
//! it (#1500): the events are placed in order, with no thread and no clock.
use super::*;
use crate::{
    edge::{Input, Reader, pick::Shared},
    theme::cells,
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::sync::Arc;

const SIZE: Size = Size {
    width: 100,
    height: 30,
};

struct Table {
    shared: Arc<Shared>,
    reader: Reader,
    present: Present,
    screen: Inline<Vec<u8>>,
    scene: Scene,
}

fn table(typed: &str) -> io::Result<Table> {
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
    fn read(&mut self, code: KeyCode) -> Vec<Input> {
        let key = KeyEvent::new(code, KeyModifiers::NONE);
        self.reader.read(Event::Key(key))
    }

    /// The loop takes `inputs`, in order.
    fn take(&mut self, inputs: Vec<Input>) -> io::Result<Vec<Step>> {
        let mut steps = Vec::new();
        for input in inputs {
            let step = self
                .present
                .input(input, &mut self.screen, &self.scene, SIZE)?;
            steps.push(step);
        }
        Ok(steps)
    }

    fn key(&mut self, code: KeyCode) -> io::Result<Vec<Step>> {
        let inputs = self.read(code);
        self.take(inputs)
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
