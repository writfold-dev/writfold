//! `/mode` and the box of open (#1297, #1298): the two ways, beside
//! Shift+Tab and the start flags, by which the operator switches. Only they
//! make these events.
use super::{Command, Live, Present, Scene, Step, send};
use writfold_harness::event::{Event, Mode, mode_within};
use writfold_harness_view::{open_box::Opened, scene::mode::word};

/// The operator's `/mode` or an answer of the box.
pub(super) fn step(step: Step, present: &mut Present, to: (&mut Scene, &Live)) {
    match step {
        Step::Slash(Command::Mode(wanted)) => command(wanted, present, to),
        Step::Opened(choice) => opened(choice, present, to),
        _ => {}
    }
}

/// `/mode NAME`, or `/mode` for what is in force.
fn command(wanted: Option<Mode>, present: &mut Present, (scene, live): (&mut Scene, &Live)) {
    let ceiling = scene.mode_ceiling();
    match wanted {
        None => {
            let open = match scene.open_in_cycle() {
                true => "Shift+Tab goes round all four",
                false => "Shift+Tab goes confirm, auto, flow; `/mode open` turns the sandbox off",
            };
            scene.note(&format!(
                "mode {} · at most {} here · {open}",
                word(scene.mode_in_force()),
                word(ceiling)
            ));
        }
        // Not yet allowed here: the box says what it means first.
        Some(Mode::Open)
            if !scene.open_in_cycle()
                && scene.mode_in_force() != Mode::Open
                && mode_within(Mode::Open, ceiling) =>
        {
            present.show_open_box();
        }
        Some(mode) => send(live, Event::Mode(mode)),
    }
}

/// The box was answered.
fn opened(choice: Opened, present: &mut Present, (scene, live): (&mut Scene, &Live)) {
    present.close_open_box();
    let keep = match choice {
        Opened::No => return scene.note("open stays off"),
        Opened::Session => false,
        Opened::Keep => match keep_in_cycle() {
            Ok(()) => true,
            Err(why) => {
                scene.note(&format!("kept for this session only: {why}"));
                false
            }
        },
    };
    send(live, Event::AllowOpen { keep });
    send(live, Event::Mode(Mode::Open));
}

/// Write it into the operator's own file.
fn keep_in_cycle() -> Result<(), String> {
    let home = std::env::var_os("HOME").ok_or("there is no home folder")?;
    let file = std::path::Path::new(&home).join(".config/writfold/harness.toml");
    crate::child_models::rewrite(&file, crate::roots::edit::keep_open)
}
