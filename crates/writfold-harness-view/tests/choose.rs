//! The installer's list as it is painted (#1155): at 100, 80 and 60 columns,
//! without colour and in ASCII; one, two and three rows; none, one and all
//! ticked. `WRITFOLD_BLESS=1 cargo test -p writfold-harness-view --test
//! choose` rewrites the files; review the diff before committing it.
use std::path::PathBuf;
use writfold_harness_view::{
    choose::{Chooser, Key, List, Row},
    glyph,
    layout::Room,
    tape::{ascii_cells, cells},
};

fn row(id: &str, label: &str, says: &str, does: &[(&str, &str)]) -> Row {
    Row {
        id: id.to_owned(),
        label: label.to_owned(),
        says: says.to_owned(),
        does: does
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect(),
    }
}

fn list(rows: usize) -> List {
    let mut all = vec![
        row(
            "plugin",
            "Claude Code plugin",
            "hooks and skills, so Claude Code works under a project's rules",
            &[
                (
                    "runs",
                    "$ claude plugin marketplace add writfold-dev/writfold",
                ),
                ("", "$ claude plugin install writfold@writfold"),
                (
                    "writes",
                    "Claude Code's own records under ~/.claude; this installer writes nothing there",
                ),
            ],
        ),
        row(
            "crawl",
            "The crawler",
            "fetches web pages into a snapshot store a KB can cite",
            &[
                (
                    "fetches",
                    "writfold-crawl, 2.9 MiB, checked by SHA-256 as the others were",
                ),
                ("writes", "~/.local/bin/writfold-crawl"),
            ],
        ),
        row(
            "path",
            "PATH",
            "so that a new terminal finds `writfold`",
            &[],
        ),
    ];
    all.truncate(rows);
    List {
        title: "Optional".to_owned(),
        lead: "Writfold is installed. Add anything else?".to_owned(),
        note: Some("None of these is needed to start.".to_owned()),
        rows: all,
    }
}

fn frame(chooser: &Chooser, width: usize, ascii: bool) -> String {
    let room = Room {
        draw: writfold_harness_view::markdown::Draw::Marks,
        width,
        measure: if ascii { ascii_cells } else { cells },
    };
    let mut out = String::new();
    for line in chooser.paint(room, None) {
        let text = match ascii {
            true => glyph::plain_text(&line.text),
            false => line.text,
        };
        out.push_str(text.trim_end());
        out.push('\n');
    }
    out
}

/// One file: the list of `rows` rows after each of these keys.
fn states(rows: usize) -> String {
    let all = [Key::Digit(1), Key::Digit(2), Key::Digit(3)];
    let mut out = String::new();
    for (ticked, keys) in [
        ("none", &all[..0]),
        ("one", &all[..1]),
        ("all", &all[..rows]),
    ] {
        for (title, width, ascii) in [
            ("100", 100, false),
            ("80", 80, false),
            ("60", 60, false),
            ("no colour, ascii", 100, true),
        ] {
            let mut chooser = Chooser::new(list(rows));
            chooser.bare = ascii;
            for key in keys {
                chooser.press(*key);
            }
            out.push_str(&format!("######## {ticked} ticked, {title}\n"));
            out.push_str(&frame(&chooser, width, ascii));
        }
    }
    out
}

#[test]
fn every_list_paints_its_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_choose");
    for (rows, name) in [(1, "one_row"), (2, "two_rows"), (3, "three_rows")] {
        let file = dir.join(format!("{name}.txt"));
        let got = states(rows);
        if std::env::var_os("WRITFOLD_BLESS").is_some() {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(&file, &got)?;
            continue;
        }
        let wanted = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}; bless it", file.display()))?;
        assert!(wanted == got, "{name}: frames changed:\n{got}");
    }
    Ok(())
}
