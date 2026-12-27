use super::*;
use crate::auth::tests::Tmp;

fn session() -> ModelChoice {
    ModelChoice {
        id: "gpt-6.3-astra".into(),
        effort: None,
    }
}

fn write(dir: &Path, name: &str, text: &str) -> std::io::Result<PathBuf> {
    let file = dir.join(name);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&file, text)?;
    Ok(file)
}

const MINE: &str = r#"schema = "writfold-harness/1"
[model]
children = [
  # the small one
  { id = "gpt-6-luna", efforts = ["low", "medium"], note = "fast, for searches # not a comment" },
  { id = "other" },
]
strict = true
"#;

#[test]
fn the_operators_list_is_read_over_several_lines() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = Tmp::new("child-models")?;
    write(&tmp.0, ".config/writfold/harness.toml", MINE)?;
    let (told, notes) = told(Some(&tmp.0), &[], session());
    assert_eq!(notes, Vec::<String>::new());
    assert!(told.strict);
    assert_eq!(
        told.briefing().unwrap_or_default(),
        "== MODELS A CHILD MAY RUN ON (`spawn` with `model` and `effort`; omit both for yours, gpt-6.3-astra) ==\n\
         - gpt-6-luna (efforts low, medium): fast, for searches # not a comment\n\
         - other (efforts none, minimal, low, medium, high, xhigh, max)\n\
         == END =="
    );
    Ok(())
}

#[test]
fn a_projects_list_only_removes_and_says_what_it_could_not_add()
-> Result<(), Box<dyn std::error::Error>> {
    let tmp = Tmp::new("child-models-project")?;
    write(&tmp.0, ".config/writfold/harness.toml", MINE)?;
    let project = write(
        &tmp.0,
        "project.toml",
        "schema = \"writfold-harness/1\"\n[model]\nchildren = [{ id = \"gpt-6-luna\", efforts = [\"medium\", \"max\"] }, { id = \"dear\" }]\n",
    )?;
    let (told, notes) = told(Some(&tmp.0), std::slice::from_ref(&project), session());
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("names dear for children"), "{notes:?}");
    let offered = told.offered(&told.session);
    assert_eq!(offered.len(), 1, "{offered:?}");
    assert_eq!(
        (offered[0].0.as_str(), offered[0].1.as_str()),
        ("gpt-6-luna", "medium")
    );
    Ok(())
}

#[test]
fn with_no_list_the_model_is_told_nothing() {
    let (told, _) = told(None, &[], session());
    assert_eq!(told.briefing(), None);
}

#[test]
fn a_list_it_does_not_understand_is_an_error() {
    let bad = [
        "children = [{ id = \"a\" }",
        "children = [{ efforts = [\"low\"] }]",
        "children = [{ id = \"a\", cost = \"0\" }]",
        "children = [{ id = \"a\" }, { id = \"a\" }]",
        "children = [\"a\"]",
        "children = [{ id = \"a\" }] x",
    ];
    for line in bad {
        let text = format!("schema = \"writfold-harness/1\"\n[model]\n{line}\n");
        assert!(crate::roots::parse(&text).is_err(), "{line}");
    }
}

#[test]
fn a_project_file_may_narrow_children_and_name_no_model() {
    let file = |line: &str| format!("schema = \"writfold-harness/1\"\n[model]\n{line}\n");
    let only = |line: &str| {
        let said = crate::roots::parse(&file(line));
        said.map(|said| said.operators_only().map(|(what, _)| what))
    };
    assert_eq!(only("children = [{ id = \"a\" }]"), Ok(None));
    assert_eq!(only("strict = true"), Ok(Some("`[model] strict`")));
    assert_eq!(only("id = \"a\""), Ok(Some("`[model]`")));
}

#[test]
fn two_project_files_are_met_together() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = Tmp::new("child-models-two")?;
    write(&tmp.0, ".config/writfold/harness.toml", MINE)?;
    let file = |name: &str, list: &str| {
        let text = format!("schema = \"writfold-harness/1\"\n[model]\nchildren = [{list}]\n");
        write(&tmp.0, name, &text)
    };
    let one = file("one.toml", "{ id = \"gpt-6-luna\" }, { id = \"other\" }")?;
    let two = file("two.toml", "{ id = \"gpt-6-luna\", efforts = [\"low\"] }")?;
    let (told, _) = told(Some(&tmp.0), &[one, two], session());
    let offered = told.offered(&told.session);
    let offered: Vec<(&str, &str)> = offered
        .iter()
        .map(|(id, efforts, _)| (id.as_str(), efforts.as_str()))
        .collect();
    assert_eq!(offered, [("gpt-6-luna", "low")]);
    Ok(())
}

#[test]
fn a_file_that_does_not_read_adds_no_model_for_children() -> Result<(), Box<dyn std::error::Error>>
{
    let tmp = Tmp::new("child-models-unread")?;
    write(&tmp.0, ".config/writfold/harness.toml", MINE)?;
    let folder = tmp.0.join("project.toml");
    std::fs::create_dir(&folder)?;
    let (told, notes) = told(Some(&tmp.0), std::slice::from_ref(&folder), session());
    assert_eq!(told.project.as_deref().map(<[Listed]>::len), Some(0));
    assert!(
        notes.iter().any(|note| note.contains("project.toml")),
        "{notes:?}"
    );

    let home = tmp.0.join("broken");
    std::fs::create_dir_all(home.join(".config/writfold/harness.toml"))?;
    let (told, notes) = super::told(Some(&home), &[], session());
    assert!(told.strict && told.operator.is_empty(), "{told:?}");
    let files = Files {
        home: Some(tmp.0.clone()),
        projects: vec![folder],
    };
    let unread = files.marks().unread;
    assert!(
        unread.len() == 1 && unread[0].contains("project.toml"),
        "{unread:?}"
    );
    assert!(
        notes.iter().any(|note| note.contains("harness.toml")),
        "{notes:?}"
    );
    Ok(())
}

#[test]
fn a_model_is_allowed_in_the_operators_file_and_no_other() -> Result<(), String> {
    let dir = Tmp::new("child-models-allow")?;
    let io = |e: std::io::Error| e.to_string();
    let home = dir.path().join("home");
    let kept = write(dir.path(), "dotfiles/harness.toml", MINE).map_err(io)?;
    let linked = home.join(".config/writfold/harness.toml");
    std::fs::create_dir_all(home.join(".config/writfold")).map_err(io)?;
    std::os::unix::fs::symlink(&kept, &linked).map_err(io)?;
    let held = "schema = \"writfold-harness/1\"\n[model]\nchildren = [{ id = \"other\" }]\n";
    let project = write(dir.path(), "project/.writfold/harness.toml", held).map_err(io)?;
    let files = Files {
        home: Some(home),
        projects: vec![project.clone()],
    };
    assert_eq!(files.allow("added", true), Ok(()));
    assert!(
        std::fs::symlink_metadata(&linked).map_err(io)?.is_symlink(),
        "the link stays"
    );
    assert!(
        std::fs::read_to_string(&kept)
            .map_err(io)?
            .contains("{ id = \"added\" }")
    );
    assert_eq!(std::fs::read_to_string(&project).map_err(io)?, held);
    let marks = files.marks();
    assert!(marks.listed);
    assert_eq!(marks.allowed, ["added", "gpt-6-luna", "other"]);
    assert_eq!(marks.removed, ["added", "gpt-6-luna"]);
    assert_eq!(files.allow("added", false), Ok(()));
    assert_eq!(std::fs::read_to_string(&kept).map_err(io)?, MINE);
    std::fs::write(&kept, "[model\n").map_err(io)?;
    let refused = files.allow("added", true);
    assert!(refused.is_err_and(|why| why.contains("harness.toml")));
    assert_eq!(std::fs::read_to_string(&kept).map_err(io)?, "[model\n");
    Ok(())
}

/// Two sessions that keep an answer at once both find it (#1679).
#[test]
fn answers_kept_at_once_are_all_in_the_file() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("writfold-answers-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let file = dir.join("harness.toml");
    let ids: Vec<String> = (0..12).map(|n| format!("model-{n:02}")).collect();
    std::thread::scope(|scope| {
        let kept: Vec<_> = (ids.iter())
            .map(|id| {
                let file = &file;
                scope.spawn(move || {
                    super::rewrite(file, |text| crate::roots::edit::allow(text, id, true))
                })
            })
            .collect();
        (kept.into_iter())
            .try_for_each(|one| one.join().map_err(|_panic| "a writer died".to_owned())?)
    })?;
    let text = std::fs::read_to_string(&file).map_err(|why| why.to_string())?;
    for id in &ids {
        assert!(text.contains(id.as_str()), "{id} is lost: {text}");
    }
    std::fs::remove_dir_all(dir).map_err(|why| why.to_string())
}
