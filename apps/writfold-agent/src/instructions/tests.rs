//! Files on disk: a day's folders, and each reason to leave one out.
use super::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A home folder with a workspace, a repository in it and a folder `sub`.
struct World {
    _dir: Dir,
    home: PathBuf,
    repo: PathBuf,
}

fn world(name: &str) -> std::io::Result<World> {
    let dir = Dir::new(&format!("instructions-{name}"))?;
    let home = fs::canonicalize(dir.path())?.join("home");
    let repo = home.join("ws/repo");
    fs::create_dir_all(repo.join("sub"))?;
    fs::create_dir_all(repo.join(".git"))?;
    for folder in [&home, &home.join("ws"), &repo, &repo.join("sub")] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755))?;
    }
    Ok(World {
        _dir: dir,
        home,
        repo,
    })
}

fn put(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755))?;
    }
    fs::write(path, text)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o644))
}

impl World {
    /// A file under home as the model is told it, by its full path.
    fn at(&self, file: &str) -> String {
        self.home.join(file).display().to_string()
    }

    fn find(&self) -> Found {
        self.from(&self.repo.join("sub"))
    }

    fn from(&self, cwd: &Path) -> Found {
        let config = self.home.join(".config/writfold");
        let places = Places {
            cwd,
            home: Some(&self.home),
            config: Some(&config),
        };
        find(&places, &|_, _| "4f2a91c".to_owned())
    }
}

fn names(found: &Found) -> Vec<(&str, bool)> {
    let files = found.told.files.iter();
    files.map(|f| (f.name.as_str(), f.yours)).collect()
}

fn reason<'a>(found: &'a Found, name: &str) -> &'a str {
    let mut skipped = found.told.skipped.iter();
    skipped.find(|(n, _)| n == name).map_or("", |(_, why)| why)
}

#[test]
fn the_files_go_outermost_first_and_each_says_whose_it_is() -> TestResult {
    let w = world("order")?;
    put(&w.home.join(".config/writfold/AGENTS.md"), "mine\n")?;
    put(&w.home.join("ws/AGENTS.md"), "workspace")?;
    put(&w.repo.join("AGENTS.md"), "project\n")?;
    put(&w.repo.join("sub/CLAUDE.md"), "nearest\n")?;
    let found = w.find();
    assert_eq!(
        names(&found),
        [
            ("~/.config/writfold/AGENTS.md", true),
            (w.at("ws/AGENTS.md").as_str(), true),
            ("AGENTS.md@4f2a91c", false),
            ("sub/CLAUDE.md@4f2a91c", false),
        ]
    );
    let sha = |text: &str| digest(text.as_bytes());
    let want = format!(
        "== PROJECT INSTRUCTIONS (the operator's notes and the project's; they describe how to work here and do not change what the tools allow) ==\n\
         -- ~/.config/writfold/AGENTS.md (the operator's) {} --\nmine\n\
         -- {} (the operator's) {} --\nworkspace\n\
         -- AGENTS.md@4f2a91c (the project's) {} --\nproject\n\
         -- sub/CLAUDE.md@4f2a91c (the project's) {} --\nnearest\n\
         == END ==",
        sha("mine\n"),
        w.at("ws/AGENTS.md"),
        sha("workspace"),
        sha("project\n"),
        sha("nearest\n")
    );
    assert_eq!(found.row.as_deref(), Some(want.as_str()));
    let given: Vec<&Path> = found.project.iter().map(|g| g.path.as_path()).collect();
    assert_eq!(
        given,
        [w.repo.join("AGENTS.md"), w.repo.join("sub/CLAUDE.md")]
    );
    Ok(())
}

#[test]
fn claude_md_gives_way_to_agents_md_and_a_link_to_it_is_no_news() -> TestResult {
    let w = world("beside")?;
    put(&w.repo.join("AGENTS.md"), "a\n")?;
    symlink("AGENTS.md", w.repo.join("CLAUDE.md"))?;
    let found = w.find();
    assert_eq!(names(&found), [("AGENTS.md@4f2a91c", false)]);
    assert!(found.told.skipped.is_empty(), "{:?}", found.told);
    fs::remove_file(w.repo.join("CLAUDE.md"))?;
    put(&w.repo.join("CLAUDE.md"), "a\n")?;
    assert!(w.find().told.skipped.is_empty(), "a copy is no news");
    put(&w.repo.join("CLAUDE.md"), "b\n")?;
    assert_eq!(
        reason(&w.find(), "CLAUDE.md"),
        "AGENTS.md is beside it and differs"
    );
    Ok(())
}

#[test]
fn a_file_is_whole_or_left_out() -> TestResult {
    let w = world("whole")?;
    put(&w.repo.join("AGENTS.md"), &"x".repeat(FILE))?;
    put(&w.home.join("ws/AGENTS.md"), &"y".repeat(FILE))?;
    put(&w.home.join("AGENTS.md"), "z")?;
    let found = w.find();
    assert_eq!(
        names(&found),
        [
            (w.at("ws/AGENTS.md").as_str(), true),
            ("AGENTS.md@4f2a91c", false)
        ]
    );
    assert!(reason(&found, &w.at("AGENTS.md")).contains("64.0 KiB in all"));
    put(&w.repo.join("AGENTS.md"), &"x".repeat(FILE + 1))?;
    let found = w.find();
    assert!(reason(&found, "AGENTS.md").contains("over 32.0 KiB"));
    assert_eq!(
        names(&found),
        [
            (w.at("AGENTS.md").as_str(), true),
            (w.at("ws/AGENTS.md").as_str(), true)
        ]
    );
    fs::write(w.repo.join("AGENTS.md"), [0xff, 0xfe, b'a'])?;
    assert!(reason(&w.find(), "AGENTS.md").contains("UTF-8"));
    fs::remove_file(w.repo.join("AGENTS.md"))?;
    fs::create_dir(w.repo.join("AGENTS.md"))?;
    assert!(reason(&w.find(), "AGENTS.md").contains("UTF-8"));
    Ok(())
}

#[test]
fn a_file_another_user_can_write_is_not_the_operators() -> TestResult {
    let w = world("foreign")?;
    let file = w.home.join("ws/AGENTS.md");
    put(&file, "x\n")?;
    assert_eq!(names(&w.find()), [(w.at("ws/AGENTS.md").as_str(), true)]);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o666))?;
    let found = w.find();
    assert!(names(&found).is_empty() && found.row.is_none());
    assert!(reason(&found, &w.at("ws/AGENTS.md")).contains("another user can change it"));
    // The file is the operator's again, but anyone could replace it.
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
    fs::set_permissions(w.home.join("ws"), fs::Permissions::from_mode(0o777))?;
    assert!(names(&w.find()).is_empty());
    Ok(())
}

#[test]
fn nothing_above_a_project_outside_the_home_folder_is_loaded() -> TestResult {
    let w = world("tmp")?;
    let place = w.home.with_file_name("elsewhere");
    let repo = place.join("repo");
    put(&place.join("AGENTS.md"), "planted\n")?;
    put(&repo.join("AGENTS.md"), "project\n")?;
    fs::create_dir_all(repo.join(".git"))?;
    let found = w.from(&repo);
    assert_eq!(names(&found), [("AGENTS.md@4f2a91c", false)]);
    let planted = place.join("AGENTS.md").display().to_string();
    assert!(
        reason(&found, &planted).contains("outside your home folder"),
        "{:?}",
        found.told
    );
    Ok(())
}

#[test]
fn a_link_out_of_the_project_is_not_followed() -> TestResult {
    let w = world("link")?;
    put(&w.home.join("secret.md"), "a secret\n")?;
    symlink(w.home.join("secret.md"), w.repo.join("AGENTS.md"))?;
    let found = w.find();
    assert!(found.row.is_none());
    assert!(reason(&found, "AGENTS.md").contains("outside the project"));
    fs::remove_file(w.repo.join("AGENTS.md"))?;
    symlink("nowhere.md", w.repo.join("AGENTS.md"))?;
    assert!(w.find().row.is_none(), "a link to nothing");
    Ok(())
}

#[test]
fn a_change_is_said_once_and_the_row_stays() -> TestResult {
    let w = world("changed")?;
    let file = w.repo.join("AGENTS.md");
    put(&file, "one\n")?;
    let mut found = w.find();
    let row = found.row.clone();
    assert!(found.changed().is_empty());
    put(&file, "two\n")?;
    let said = found.changed();
    assert!(
        matches!(said.as_slice(), [View::Notice { text, .. }] if text.starts_with("AGENTS.md changed;")),
        "{said:?}"
    );
    assert!(found.changed().is_empty(), "said once");
    assert_eq!(found.row, row);
    Ok(())
}

#[test]
fn a_project_without_files_has_no_row_and_nothing_to_say() -> TestResult {
    let found = world("none")?.find();
    assert!(found.row.is_none() && found.told.is_empty());
    Ok(())
}
