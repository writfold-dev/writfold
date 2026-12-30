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

/// Inline mode (#530): mouse reporting turns on only while agent rows are
/// shown, turns off when children end, and stays off when `[screen] mouse = false`.
#[test]
fn inline_mouse_reporting_follows_agent_rows_and_honours_setting() -> std::io::Result<()> {
    use crate::{
        inline::Inline,
        present::{Present, Size},
        terminal::{MOUSE_OFF, MOUSE_ON},
        theme::cells,
    };
    use writfold_harness::{event::View, id::AgentId, turn::Ended};
    use writfold_harness_view::{clock::Cause, scene::Scene, status::Fields};

    let size = Size {
        width: 100,
        height: 30,
    };
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    let mut present = Present::new(Fields::default(), cells);
    present.how.mouse = true;
    let mut screen = Inline::new(Vec::new());

    // Alone: no agent rows, so mouse reporting stays off.
    present.clock.mark(Cause::Input);
    present.paint(100, &mut screen, &scene, size)?;
    assert!(!String::from_utf8_lossy(screen.wrote()).contains(MOUSE_ON));

    // Child spawns: mouse reporting turns on.
    scene.apply(&View::AgentAdded {
        agent: AgentId(1),
        parent: Some(AgentId::MAIN),
        name: "reviewer".into(),
    });
    scene.apply(&View::AgentStatus {
        agent: AgentId(1),
        status: "reading".into(),
    });
    present.clock.mark(Cause::Stream);
    present.paint(200, &mut screen, &scene, size)?;
    assert!(String::from_utf8_lossy(screen.wrote()).contains(MOUSE_ON));

    // Child finishes and retires (#1906): mouse reporting turns off.
    scene.apply(&View::TurnEnded {
        agent: AgentId(1),
        how: Ended::Settled,
    });
    present.clock.mark(Cause::Stream);
    present.paint(300, &mut screen, &scene, size)?;
    assert!(String::from_utf8_lossy(screen.wrote()).contains(MOUSE_OFF));

    // Setting off (#480): mouse reporting never turns on even with active child.
    let mut off = Present::new(Fields::default(), cells);
    off.how.mouse = false;
    let mut off_screen = Inline::new(Vec::new());
    scene.apply(&View::AgentAdded {
        agent: AgentId(2),
        parent: Some(AgentId::MAIN),
        name: "tester".into(),
    });
    scene.apply(&View::AgentStatus {
        agent: AgentId(2),
        status: "running".into(),
    });
    off.clock.mark(Cause::Input);
    off.paint(400, &mut off_screen, &scene, size)?;
    assert!(!String::from_utf8_lossy(off_screen.wrote()).contains(MOUSE_ON));
    Ok(())
}

/// Inline mode (#530): scrolling the mouse wheel while agent rows show opens
/// the pager, and Esc closes it back to inline.
#[test]
fn inline_mouse_wheel_opens_and_closes_pager_through_present() -> std::io::Result<()> {
    use crate::{
        edge::look::RawEvent,
        inline::Inline,
        present::{Present, Size},
        theme::cells,
    };
    use crossterm::event::{KeyCode, KeyEvent};
    use writfold_harness::{event::View, id::AgentId};
    use writfold_harness_view::{clock::Cause, scene::Scene, status::Fields};

    let size = Size {
        width: 100,
        height: 30,
    };
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::AgentAdded {
        agent: AgentId(1),
        parent: Some(AgentId::MAIN),
        name: "reviewer".into(),
    });
    scene.apply(&View::AgentStatus {
        agent: AgentId(1),
        status: "reading".into(),
    });
    let mut present = Present::new(Fields::default(), cells);
    let mut screen = Inline::new(Vec::new());
    present.clock.mark(Cause::Input);
    present.paint(10, &mut screen, &scene, size)?;
    assert!(!present.paging());

    let wheel = RawEvent::Event {
        event: Event::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: 5,
            row: 5,
            modifiers: KeyModifiers::NONE,
        }),
        came_ms: 20,
        read_ms: 20,
    };
    present.input(Input::Terminal(wheel), &mut screen, &scene, size)?;
    assert!(present.paging(), "wheel up in inline mode opens the pager");

    let esc = RawEvent::Event {
        event: Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        came_ms: 30,
        read_ms: 30,
    };
    present.input(Input::Terminal(esc), &mut screen, &scene, size)?;
    assert!(!present.paging(), "Esc closes the pager");
    crate::terminal::overlay(false);
    Ok(())
}
