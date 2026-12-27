//! The keys of the `/usage` screen, on the input thread (#961). While it is
//! open these are the only keys: nothing typed or pasted reaches the prompt.
use super::{Input, Reader};
use crate::full::WHEEL;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use std::time::Instant;
use writfold_harness_view::usage::Key;

/// A key while the screen has the keys.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScreenKey {
    Move(Key),
    /// The wheel: what scrolls, never what is chosen.
    Wheel(Key),
    /// `enter`, where the screen takes one.
    Take,
    Close,
    /// `r`: ask what is left again.
    Again,
    /// `c`: back to the current step of a plan.
    Current,
}

fn moved(key: &KeyEvent) -> Option<Key> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return None;
    }
    match key.code {
        KeyCode::Left | KeyCode::BackTab => Some(Key::Left),
        KeyCode::Right | KeyCode::Tab => Some(Key::Right),
        KeyCode::Char(digit @ '1'..='3') => digit
            .to_digit(10)
            .and_then(|number| u8::try_from(number).ok())
            .map(Key::Number),
        KeyCode::Up | KeyCode::Char('k') => Some(Key::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(Key::Down),
        KeyCode::PageUp => Some(Key::PageUp),
        KeyCode::PageDown => Some(Key::PageDown),
        KeyCode::Home | KeyCode::Char('g') => Some(Key::Top),
        KeyCode::End | KeyCode::Char('G') => Some(Key::Bottom),
        _ => None,
    }
}

fn leaves(key: &KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('c') => key.modifiers.contains(KeyModifiers::CONTROL),
        KeyCode::Esc => true,
        KeyCode::Char('q') => !key.modifiers.contains(KeyModifiers::CONTROL),
        _ => false,
    }
}

/// The wheel scrolls the screen.
fn wheel(mouse: MouseEvent) -> Vec<Input> {
    let key = match mouse.kind {
        MouseEventKind::ScrollUp => Key::Up,
        MouseEventKind::ScrollDown => Key::Down,
        _ => return Vec::new(),
    };
    vec![Input::Screen(ScreenKey::Wheel(key)); WHEEL]
}

impl Reader {
    fn screen_key(&mut self, key: &KeyEvent) -> Vec<Input> {
        if leaves(key) {
            // The next key is the prompt's, before the loop has painted.
            self.shared.set_screen(false);
            return vec![Input::Screen(ScreenKey::Close)];
        }
        if key.code == KeyCode::Char('r') && key.modifiers.is_empty() {
            return vec![Input::Screen(ScreenKey::Again)];
        }
        if key.code == KeyCode::Char('c') && key.modifiers.is_empty() {
            return vec![Input::Screen(ScreenKey::Current)];
        }
        if key.code == KeyCode::Enter && key.modifiers.is_empty() {
            return vec![Input::Screen(ScreenKey::Take)];
        }
        let moved = moved(key).map(|key| Input::Screen(ScreenKey::Move(key)));
        moved.into_iter().collect()
    }

    /// One terminal event while the screen is open.
    pub(super) fn under_screen(&mut self, event: Event, at: Instant) -> Vec<Input> {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.screen_key(&key),
            // A press, a drag and its end select, as anywhere.
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => vec![Input::Click {
                    column: mouse.column,
                    row: mouse.row,
                    at,
                    from: self.looked.from(at),
                }],
                MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left) => {
                    self.mouse(mouse)
                }
                _ => wheel(mouse),
            },
            Event::Resize(..) => vec![Input::Resize],
            _ => Vec::new(),
        }
    }
}
