//! `/mode` says what the engine does (#1435): for every row of the screen, a
//! call that reaches for it, under every word that is the session's, in every
//! mode. A rule's word and a child's grants are about one call and are no
//! part of the screen.
use super::{MODES, Said, TestResult, admission, judged, rows};
use writfold_harness::event::{By, Mode, Now, Row, Says};
use writfold_harness::standings::{OWN_FILE, PROJECT_FILE};

/// The call of the table that each row speaks of.
const CALLS: [(Row, &str); 12] = [
    (Row::Change, "edit in the tree"),
    (Row::Commit, "commit"),
    (Row::Network, "run with network"),
    (Row::Web, "web, an origin on no list"),
    (Row::ReadOutside, "read beyond the tree"),
    (Row::SignIn, "read in a sign-in place"),
    (Row::WriteOutside, "edit beyond the tree"),
    (Row::Push, "git push typed into run"),
    (Row::Publish, "publish"),
    (Row::Delivery, "deliver"),
    (Row::Outside, "run outside"),
    (Row::Reserved, "edit of a reserved place"),
];

const SESSION: [Said; 11] = [
    Said::Nothing,
    Said::Held,
    Said::Ask,
    Said::Off,
    Said::ProjectNo,
    Said::NetworkOff,
    Said::NoOperator,
    Said::ChangeOff,
    Said::FoldersOff,
    Said::PublishOff,
    Said::OutsideOff,
];

fn word(cell: &str) -> Option<Now> {
    match () {
        () if cell.starts_with("held") => Some(Now::Runs),
        () if cell.starts_with("asks") => Some(Now::Asks),
        () if cell.starts_with("refused") => Some(Now::Refused),
        () => None,
    }
}

#[test]
fn every_row_of_the_screen_says_what_the_engine_does() -> TestResult {
    let place = admission::Place::new()?;
    let calls = rows::rows(&place);
    let mut differs = Vec::new();
    let mut compared = 0;
    for (row, name) in CALLS {
        let call = calls.iter().find(|call| call.name == name).ok_or(name)?;
        for said in SESSION {
            for (mode, mode_name) in MODES {
                let cell = judged::cell(&place, call, (said, mode))?;
                let engine = judged::started(&place, call, (said, mode))?;
                let shown = engine.modes_shown();
                let says: Option<&Says> = (shown.modes.iter())
                    .filter(|(of, _)| *of == engine.mode())
                    .flat_map(|(_, rows)| rows)
                    .find(|says| says.row == row);
                let (Some(says), Some(did)) = (says, word(&cell)) else {
                    continue;
                };
                compared += 1;
                // A command a file keeps in the sandbox is run, not refused:
                // the screen's `never` is about leaving it.
                let kept = row == Row::Outside && cell.contains("ran in the sandbox");
                let own = cell.contains(OWN_FILE) && says.now == Now::Refused;
                let theirs = cell.contains(PROJECT_FILE) && says.now == Now::Refused;
                let named = (!own || says.by.contains(&By::OwnFile))
                    && (!theirs || says.by.contains(&By::Project));
                if (says.now != did && !kept) || !named {
                    differs.push(format!(
                        "{name}, {:?}, {mode_name}: the screen says {:?} by {:?}, the engine: {cell}",
                        row, says.now, says.by
                    ));
                }
            }
        }
    }
    assert!(compared > 300, "{compared}");
    assert!(differs.is_empty(), "{}", differs.join("\n"));
    Ok(())
}

/// A yes given for the session is counted on its row, and only there.
#[test]
fn a_yes_for_the_session_is_counted_on_its_row() -> TestResult {
    let place = admission::Place::new()?;
    let calls = rows::rows(&place);
    let answered = [
        (Row::Commit, "commit"),
        (Row::Network, "run with network"),
        (Row::Web, "web, an origin on no list"),
        (Row::ReadOutside, "read beyond the tree"),
        (Row::Outside, "run outside"),
    ];
    for (row, name) in answered {
        let call = calls.iter().find(|call| call.name == name).ok_or(name)?;
        // A folder's yes is the box's tick.
        let tick = row == Row::ReadOutside;
        let engine = judged::yes_for_the_session(&place, call, (Mode::Auto, tick))?;
        let shown = engine.modes_shown();
        assert_eq!(shown.allowed, [(row, 1)], "{name}");
    }
    Ok(())
}

/// What the status line says of open is what a command does there: under
/// every word of the session's, it is said to stay in the sandbox exactly
/// when a plain one does.
#[test]
fn open_is_said_to_be_sandboxed_exactly_where_a_command_is() -> TestResult {
    let place = admission::Place::new()?;
    let calls = rows::rows(&place);
    let plain = (calls.iter())
        .find(|call| call.name == "run plain")
        .ok_or("run plain")?;
    let mut kept = 0;
    for said in SESSION {
        let engine = judged::started(&place, plain, (said, Mode::Open))?;
        let cell = judged::cell(&place, plain, (said, Mode::Open))?;
        if engine.mode() != Mode::Open {
            continue;
        }
        let inside = !cell.starts_with("held free");
        assert_eq!(engine.mode_shown().open_kept, inside, "{cell}");
        kept += usize::from(inside);
    }
    assert!(kept >= 4, "{kept}");
    Ok(())
}
