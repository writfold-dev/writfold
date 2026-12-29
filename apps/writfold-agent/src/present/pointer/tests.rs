use super::Hand;
use crate::{
    edge::{Input, Reader, owner::ScreenOwner, pick::Local},
    select::Unit,
};
use crossterm::event::{Event, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};

/// The input a press of the button becomes, read at `at`.
fn read(reader: &mut Reader, local: &mut Local, owner: &mut ScreenOwner, at: Instant) -> Input {
    let down = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row: 2,
        modifiers: KeyModifiers::NONE,
    });
    reader.take(down, (0, 0, at), local, owner).remove(0)
}

/// What each of two presses, read `apart`, takes when the presenter gets to
/// the second one `held` after the first.
fn handled(apart: Duration, held: Duration) -> Vec<Unit> {
    let (mut reader, mut local, mut owner) =
        (Reader::default(), Local::default(), ScreenOwner::default());
    let began = Instant::now();
    let inputs = [
        read(&mut reader, &mut local, &mut owner, began),
        read(&mut reader, &mut local, &mut owner, began + apart),
    ];
    let mut hand = Hand::default();
    let mut taken = Vec::new();
    for input in inputs {
        if let Input::Click {
            column, row, at, ..
        } = input
        {
            taken.push(hand.press((column, row), at));
        }
        std::thread::sleep(held);
    }
    taken
}

/// #1143: presses in a row are counted by when they were read.
#[test]
fn presses_read_close_are_a_double_press_however_late_they_are_handled() {
    let slow = super::AGAIN + Duration::from_millis(50);
    let taken = handled(Duration::from_millis(100), slow);
    assert_eq!(taken, [Unit::Cell, Unit::Word]);
    let taken = handled(Duration::from_millis(500), Duration::ZERO);
    assert_eq!(taken, [Unit::Cell, Unit::Cell]);
}
