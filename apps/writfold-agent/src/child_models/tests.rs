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
strict = true
[hold]
scopes = [
  # the small one
  "model:gpt-6-luna",
  "model:other",
]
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
         - gpt-6-luna (efforts none, low, medium, high, xhigh, max)\n\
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
        "schema = \"writfold-harness/1\"\n[only]\nscopes = [\"model:gpt-6-luna\", \"model:dear\"]\n",
    )?;
    let (told, notes) = told(Some(&tmp.0), std::slice::from_ref(&project), session());
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("names dear for children"), "{notes:?}");
    let offered = told.offered(&told.session);
    assert_eq!(offered.len(), 1, "{offered:?}");
    assert_eq!(offered[0].0.as_str(), "gpt-6-luna");
    Ok(())
}

#[test]
fn with_no_list_the_model_is_told_nothing() {
    let (told, _) = told(None, &[], session());
    assert_eq!(told.briefing(), None);
}

#[test]
fn old_children_key_is_refused_with_the_new_spelling() {
    let text = "schema = \"writfold-harness/1\"\n[model]\nchildren = [\"a\"]\n";
    let why = crate::roots::parse(text).err().unwrap_or_default();
    assert!(
        why.contains("[model] children") && why.contains("model:"),
        "{why}"
    );
}

#[test]
fn a_project_file_may_narrow_children_and_name_no_model() {
    let only = |body: &str| {
        let text = format!("schema = \"writfold-harness/1\"\n{body}\n");
        let said = crate::roots::parse(&text);
        said.map(|said| said.operators_only().map(|(what, _)| what))
    };
    assert_eq!(only("[only]\nscopes = [\"model:a\"]"), Ok(None));
    assert_eq!(only("[model]\nstrict = true"), Ok(Some("`[model] strict`")));
    assert_eq!(only("[model]\nid = \"a\""), Ok(Some("`[model]`")));
}

#[test]
fn two_project_files_are_met_together() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = Tmp::new("child-models-two")?;
    write(&tmp.0, ".config/writfold/harness.toml", MINE)?;
    let file = |name: &str, list: &str| {
        let text = format!("schema = \"writfold-harness/1\"\n[only]\nscopes = [{list}]\n");
        write(&tmp.0, name, &text)
    };
    let one = file("one.toml", "\"model:gpt-6-luna\", \"model:other\"")?;
    let two = file("two.toml", "\"model:gpt-6-luna\"")?;
    let (told, _) = told(Some(&tmp.0), &[one, two], session());
    let offered = told.offered(&told.session);
    let ids: Vec<&str> = offered.iter().map(|(id, _, _)| id.as_str()).collect();
    assert_eq!(ids, ["gpt-6-luna"]);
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
    let held = "schema = \"writfold-harness/1\"\n[only]\nscopes = [\"model:other\"]\n";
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
            .contains("\"model:added\"")
    );
    assert_eq!(std::fs::read_to_string(&project).map_err(io)?, held);
    let marks = files.marks();
    assert!(marks.listed);
    assert_eq!(marks.allowed, ["added", "gpt-6-luna", "other"]);
    assert_eq!(marks.removed, ["added", "gpt-6-luna"]);
    assert_eq!(files.allow("added", false), Ok(()));
    assert!(
        !std::fs::read_to_string(&kept)
            .map_err(io)?
            .contains("\"model:added\"")
    );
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
