//! The mouse handler and keys that scroll as the wheel does (#873, #1796).
use super::{Input, Page, Reader, owner::ScreenOwner, pick::Local};
use crate::full::{Move, WHEEL};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use writfold_harness_view::picker::Mode;

/// The keys that move the full screen's window, whoever has the others.
pub(super) fn scrolls(key: &KeyEvent) -> Option<Move> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::PageUp => Some(Move::HalfUp),
        KeyCode::PageDown => Some(Move::HalfDown),
        KeyCode::Home if ctrl => Some(Move::Top),
        KeyCode::End if ctrl => Some(Move::End),
        KeyCode::Up if alt => Some(Move::PrevPrompt),
        KeyCode::Down if alt => Some(Move::NextPrompt),
        _ => None,
    }
}

impl Reader {
    /// Esc while a selection is dragged drops it, and does nothing else.
    pub(super) fn drops(&mut self, event: &Event) -> bool {
        let esc = matches!(event, Event::Key(key)
            if key.code == KeyCode::Esc && key.kind != KeyEventKind::Release);
        let drops = self.dragging && esc;
        self.dragging &= !drops;
        drops
    }

    /// The wheel, a drag and its end. The pager scrolls with the wheel too.
    pub(super) fn mouse(
        &mut self,
        mouse: MouseEvent,
        local: &Local,
        owner: &ScreenOwner,
    ) -> Vec<Input> {
        let (up, paging) = (
            mouse.kind == MouseEventKind::ScrollUp,
            self.paging || self.pick.mode == Mode::Open,
        );
        let long_front = owner.holder().filter(|_| local.long);
        match mouse.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                if !paging && long_front.is_some() =>
            {
                let wheel = writfold_harness_view::decide::Key::Wheel(!up);
                long_front
                    .into_iter()
                    .map(|front| Input::Box(front, wheel.clone()))
                    .collect()
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if paging => {
                vec![Input::Page(if up { Page::Up } else { Page::Down }); WHEEL]
            }
            MouseEventKind::ScrollUp
                if !local.full
                    && local.login == 0
                    && !local.rewinding
                    && !self.mailing
                    && !self.confirming =>
            {
                self.paging = true;
                vec![Input::Page(Page::Open)]
            }
            MouseEventKind::ScrollDown if !local.full => Vec::new(),
            MouseEventKind::ScrollUp => vec![Input::Scroll(Move::Up(WHEEL))],
            MouseEventKind::ScrollDown => vec![Input::Scroll(Move::Down(WHEEL))],
            MouseEventKind::Drag(MouseButton::Left) => {
                self.dragging = true;
                vec![Input::Drag {
                    column: mouse.column,
                    row: mouse.row,
                }]
            }
            MouseEventKind::Up(MouseButton::Left) => {
                self.dragging = false;
                vec![Input::Release]
            }
            _ => Vec::new(),
        }
    }
}
