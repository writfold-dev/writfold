//! What `/effort` and `/model` leave for the next session (#1382).
use crate::present::{Present, Step};
use crate::providers::models::known;
use writfold_harness::event::ModelChoice;
use writfold_harness_view::{scene::Scene, status::Fields};
use writfold_runtime::testdir::Dir;
use std::{fs::Permissions, os::unix::fs::PermissionsExt as _};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const MINE: &str = "# kept by hand\nschema = \"writfold-harness/1\"\n\n[model]\nid   = \"gpt-6.2-sol\"\neffort = \"medium\"\n";

fn present(home: &std::path::Path) -> Present {
    let mut present = Present::new(Fields::default(), crate::theme::cells);
    present.kept = crate::efforts::Kept::open(Some(home));
    present.models.used = ModelChoice {
        id: "gpt-6.3-astra".to_owned(),
        effort: None,
    };
    present.models.all = vec![known("gpt-6.3-astra"), known("gpt-6.2-sol")];
    present
}

/// The line as typed: the choice it sends, and how its row ends.
fn typed(present: &mut Present, line: &str) -> (Option<ModelChoice>, Option<String>) {
    let step = present.run_line(line.to_owned(), &Scene::default());
    let sent = match step {
        Step::Slash(writfold_harness_view::slash::Command::Model(choice, _)) => Some(choice),
        _ => None,
    };
    (sent, present.row_end.take())
}

#[test]
fn a_typed_effort_is_remembered_and_harness_toml_is_left_alone() -> TestResult {
    let dir = Dir::new("effort-typed")?;
    let folder = dir.join(".config/writfold");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("harness.toml"), MINE)?;
    let file = folder.join("efforts");
    let mut present = present(dir.path());
    let remembered = Some("remembered for new sessions".to_owned());

    let (_, end) = typed(&mut present, "/effort high");
    assert_eq!(end, remembered);
    assert_eq!(
        std::fs::read_to_string(&file)?,
        "openai/gpt-6.3-astra high\n"
    );
    // Said again, the word in use is remembered still, and a file that
    // already holds it is not written: the folder may refuse a write.
    present.models.used.effort = Some("high".to_owned());
    std::fs::set_permissions(&folder, Permissions::from_mode(0o500))?;
    let said = present.run_line("/effort high".to_owned(), &Scene::default());
    std::fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
    assert!(matches!(said, Step::Continue));
    assert_eq!(
        present.note.take().as_deref(),
        Some("gpt-6.3-astra is already at effort high · remembered for new sessions\n")
    );
    // Another terminal took the line out since: said, it is kept again.
    std::fs::write(&file, "")?;
    typed(&mut present, "/effort high");
    assert_eq!(
        std::fs::read_to_string(&file)?,
        "openai/gpt-6.3-astra high\n"
    );
    present.models.used.effort = None;
    // A word the model does not take is sent only when insisted on, and is
    // not remembered either way.
    assert_eq!(typed(&mut present, "/effort enormous --force").1, None);
    assert_eq!(
        std::fs::read_to_string(&file)?,
        "openai/gpt-6.3-astra high\n"
    );
    assert_eq!(typed(&mut present, "/effort default").1, remembered);
    assert_eq!(std::fs::read_to_string(&file)?, "");

    let (sent, end) = typed(&mut present, "/model gpt-6.2-sol low");
    assert_eq!(sent.and_then(|c| c.effort).as_deref(), Some("low"));
    assert_eq!(
        end.as_deref(),
        Some("this session only: harness.toml sets medium")
    );
    assert_eq!(std::fs::read_to_string(&file)?, "");
    assert_eq!(std::fs::read_to_string(folder.join("harness.toml"))?, MINE);
    Ok(())
}

#[test]
fn another_model_takes_the_effort_it_starts_on() -> TestResult {
    let dir = Dir::new("effort-other")?;
    crate::efforts::keep(dir.path(), "gpt-6.2-sol", Some("low"))?;
    let mut present = present(dir.path());
    present.models.used.effort = Some("high".to_owned());
    let models = present.models_now(&Scene::default());
    assert_eq!(
        models.starts.get("gpt-6.2-sol").map(String::as_str),
        Some("low")
    );
    let (sent, end) = typed(&mut present, "/model gpt-6.2-sol");
    let sent = sent.ok_or("no choice was sent")?;
    assert_eq!(sent.effort.as_deref(), Some("low"));
    // No effort was named, so none is set, and the row says so.
    assert_eq!(
        end.as_deref(),
        Some("nothing is remembered: the model is this session's and no effort was named")
    );
    assert_eq!(present.effort_from(&sent), Some("this session"));
    Ok(())
}
