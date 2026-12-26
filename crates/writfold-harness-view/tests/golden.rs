//! Golden frames (#557): the same events paint the same frame, at 100 and
//! 60 columns and in ASCII. `WRITFOLD_BLESS=1 cargo test -p
//! writfold-harness-view --test golden` rewrites the files; review the
//! diff of the frames before committing it.
mod tapes;

use std::path::PathBuf;
use tapes::all;
use writfold_harness_view::cells::Room;
use writfold_harness_view::tape::{Session, Step, ascii_cells, cells, play, render};

fn room(width: usize) -> Room {
    Room {
        draw: writfold_harness_view::cells::Draw::Full,
        width,
        measure: cells,
    }
}

/// A room for a terminal without UTF-8: laid out by what is painted.
fn ascii_room(width: usize) -> Room {
    Room {
        draw: writfold_harness_view::cells::Draw::Marks,
        width,
        measure: ascii_cells,
    }
}

/// The three renderings of one tape.
fn frames(tape: &[Step]) -> String {
    let mut out = String::new();
    for (title, width, ascii) in [("100", 100, false), ("60", 60, false), ("ascii", 100, true)] {
        out.push_str(&format!("######## {title}\n"));
        let room = if ascii {
            ascii_room(width)
        } else {
            room(width)
        };
        out.push_str(&render(&play(tape, room), ascii));
    }
    out
}

fn path(name: &str) -> PathBuf {
    let root = env!("CARGO_MANIFEST_DIR");
    PathBuf::from(root)
        .join("tests/golden")
        .join(format!("{name}.txt"))
}

/// The first rows that differ, as `-` wanted and `+` got, with numbers.
fn row_diff(wanted: &str, got: &str) -> String {
    let (wanted, got): (Vec<_>, Vec<_>) = (wanted.lines().collect(), got.lines().collect());
    let mut out = String::new();
    for at in 0..wanted.len().max(got.len()) {
        let (a, b) = (wanted.get(at), got.get(at));
        if a != b {
            out.push_str(&format!("row {}:\n  - {a:?}\n  + {b:?}\n", at + 1));
            if out.lines().count() > 24 {
                break;
            }
        }
    }
    out
}

#[test]
fn every_state_paints_its_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    let states = all().into_iter().map(|(name, tape)| (name, frames(&tape)));
    let bless = std::env::var_os("WRITFOLD_BLESS").is_some();
    for (name, got) in states.chain(tapes::design::pages()) {
        let file = path(name);
        if bless {
            std::fs::write(&file, &got)?;
            continue;
        }
        let wanted = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}; bless it", file.display()))?;
        assert!(
            wanted == got,
            "{name}: frames changed\n{}",
            row_diff(&wanted, &got)
        );
    }
    Ok(())
}

#[test]
fn every_golden_file_has_a_tape() -> Result<(), Box<dyn std::error::Error>> {
    let names: Vec<String> = (all().into_iter().map(|(name, _)| name))
        .chain(tapes::design::pages().into_iter().map(|(name, _)| name))
        .map(|name| format!("{name}.txt"))
        .collect();
    let dir = path("x").parent().map(PathBuf::from).unwrap_or_default();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        assert!(names.contains(&file), "{file} has no tape");
    }
    Ok(())
}

#[test]
fn the_ascii_frames_hold_only_ascii_and_fit_their_width() -> Result<(), Box<dyn std::error::Error>>
{
    for (name, tape) in all() {
        for width in [100, 60] {
            let shown = play(&tape, ascii_room(width));
            let ascii = render(&shown, true);
            let stray: Vec<char> = ascii.chars().filter(|c| !c.is_ascii()).collect();
            assert!(stray.is_empty(), "{name} at {width}: {stray:?}");
            for line in shown
                .scrollback
                .iter()
                .chain(&shown.live)
                .chain(&shown.pager)
            {
                let mapped = writfold_harness_view::glyph::plain_text(&line.text);
                assert!(mapped.len() <= width, "{name} at {width}: {mapped:?}");
            }
        }
    }
    Ok(())
}

/// Without colour, paired states still differ: the rows' text alone says
/// which is which (#561).
#[test]
fn paired_states_differ_with_tones_and_fills_removed() {
    let text = |tape: &[Step]| -> Vec<String> {
        play(tape, room(100))
            .pager
            .into_iter()
            .map(|line| line.text)
            .collect()
    };
    let call = |status, trailer: &str| {
        vec![
            tapes::main_agent(),
            tapes::start(tapes::MAIN, 1, "read", "a.rs"),
            tapes::finish(1, status, trailer),
        ]
    };
    let ok = writfold_harness::tool::Status::Ok;
    let complete = text(&call(ok, "# coverage=complete source=a record=ledger:s#1"));
    let partial = text(&call(
        ok,
        "# coverage=partial left=2 source=a record=ledger:s#1",
    ));
    let unknown = text(&call(ok, "# coverage=unknown source=a record=ledger:s#1"));
    assert!(complete != partial && partial != unknown && complete != unknown);
    let edit = text(
        &tapes::all()
            .into_iter()
            .find(|(name, _)| *name == "edit_applied")
            .map(|(_, tape)| tape)
            .unwrap_or_default(),
    );
    assert!(
        edit.iter().any(|row| row.contains(" - ")) && edit.iter().any(|row| row.contains(" + "))
    );
    let refused = text(
        &tapes::all()
            .into_iter()
            .find(|(name, _)| *name == "refusals")
            .map(|(_, tape)| tape)
            .unwrap_or_default(),
    );
    assert!(refused.iter().any(|row| row.contains("✗ refused")));
    assert!(!complete.iter().any(|row| row.contains('✗')));
}

/// A small deterministic generator, so the property needs no library.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap_or(0) % bound.max(1)
    }
}

/// Real tapes joined in an order no hand wrote, the last one cut short
/// (so blocks are left open). Each is kept whole: the engine never sends a
/// call's output after its result, and a closed block never changes.
fn shuffled(seed: u64) -> Vec<Step> {
    let mut rng = Lcg(seed);
    let named = all();
    let mut tape = vec![tapes::main_agent()];
    let parts = rng.next(5).saturating_add(1);
    for part in 0..parts {
        let Some((_, steps)) = named.get(rng.next(named.len())) else {
            continue;
        };
        let body = steps.get(1..).unwrap_or_default();
        let keep = if part + 1 == parts {
            rng.next(body.len().saturating_add(1))
        } else {
            body.len()
        };
        tape.extend(body.iter().take(keep).cloned());
    }
    tape
}

#[test]
fn painting_twice_from_fresh_state_gives_equal_frames() -> Result<(), Box<dyn std::error::Error>> {
    for seed in 0..60 {
        let tape = shuffled(seed);
        for width in [100, 60] {
            assert_eq!(
                play(&tape, room(width)),
                play(&tape, room(width)),
                "seed {seed}"
            );
        }
    }
    Ok(())
}

#[test]
fn splitting_a_tape_changes_neither_the_final_frame_nor_the_committed_rows()
-> Result<(), Box<dyn std::error::Error>> {
    for seed in 0..60 {
        let tape = shuffled(seed);
        let whole = play(&tape, room(60));
        for cut in 0..=tape.len() {
            // A session knows its terminal: a box lays its command by it.
            let mut session = Session {
                room: Some(room(60)),
                ..Session::default()
            };
            for (at, step) in tape.iter().enumerate() {
                if at == cut {
                    session.frame(room(60));
                }
                session.step(step);
            }
            // The agent rows' columns are the one thing a paint leaves
            // behind: they only grow within a turn (#1130).
            session.scene.measure_anew();
            let split = session.shown(room(60));
            assert_eq!(split, whole, "seed {seed} cut {cut}");
        }
    }
    Ok(())
}

#[test]
fn no_source_of_the_view_reads_a_clock_or_the_environment() -> Result<(), Box<dyn std::error::Error>>
{
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(src)?.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path)?;
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        for banned in [
            "std::time",
            "std::env",
            "SystemTime",
            "Instant::now",
            "std::process",
        ] {
            assert!(!code.contains(banned), "{} reads {banned}", path.display());
        }
    }
    Ok(())
}

#[test]
fn every_refusal_ends_in_exactly_one_next_row() -> Result<(), Box<dyn std::error::Error>> {
    for (name, tape) in all() {
        for width in [100, 60] {
            let rows = play(&tape, room(width)).pager;
            let text: Vec<&str> = rows.iter().map(|line| line.text.as_str()).collect();
            let refusals = text
                .iter()
                .filter(|row| row.contains("✗ refused at"))
                .count();
            let nexts = text
                .iter()
                .filter(|row| row.trim_start().starts_with("next:"))
                .count();
            assert_eq!(refusals, nexts, "{name} at {width}");
            for (at, row) in text.iter().enumerate() {
                if row.contains("✗ refused at") {
                    let after = text.get(at + 1..).unwrap_or_default();
                    let end = after
                        .iter()
                        .position(|row| row.trim_start().starts_with("next:"));
                    assert!(end.is_some(), "{name} at {width}: no next row after {row}");
                }
            }
        }
    }
    Ok(())
}

/// The flag on a row counts the mail queued and not yet carried or
/// returned, at every step of any tape.
#[test]
fn the_mail_flag_counts_what_is_queued_and_not_yet_delivered()
-> Result<(), Box<dyn std::error::Error>> {
    use writfold_harness::{bus::Sender, event::View};
    for seed in 0..120 {
        let tape = shuffled(seed);
        let mut session = Session::default();
        let mut waiting = std::collections::BTreeMap::<u32, i64>::new();
        for step in &tape {
            session.step(step);
            if let Step::View(view) = step {
                match view {
                    View::MailQueued { to, .. } => *waiting.entry(to.0).or_default() += 1,
                    View::MailDelivered { to, .. } | View::MailBounced { to, .. } => {
                        *waiting.entry(to.0).or_default() -= 1;
                    }
                    _ => {}
                }
            }
            // A tape may add the same agent again; the first row counts.
            for row in session.scene.agents.iter().filter(|row| {
                session
                    .scene
                    .agents
                    .iter()
                    .find(|first| first.agent == row.agent)
                    == Some(row)
            }) {
                let want = waiting.get(&row.agent.0).copied().unwrap_or(0);
                assert_eq!(
                    i64::from(row.mail),
                    want,
                    "seed {seed} agent {}",
                    row.agent.0
                );
            }
        }
    }
    let _ = Sender::Operator;
    Ok(())
}

/// A row with mail waiting shows its flag whole at every width.
#[test]
fn a_row_with_mail_keeps_its_flag_at_every_width() {
    let mut tape = vec![tapes::main_agent()];
    tape.extend(tapes::tester());
    tape.push(tapes::start(
        tapes::TESTER,
        9,
        "run",
        "cargo test -p harbor timeout",
    ));
    tape.push(Step::View(writfold_harness::event::View::MailQueued {
        from: writfold_harness::bus::Sender::Operator,
        to: tapes::TESTER,
        text: "x".into(),
    }));
    for width in 20..=120 {
        let live = play(&tape, room(width)).live;
        let row = live.iter().find(|line| line.text.contains("te"));
        assert!(
            row.is_some_and(|line| line.text.contains("✉ 1")),
            "width {width}: {row:?}"
        );
    }
}
