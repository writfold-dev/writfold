//! The home a brief is for when none is named (#328): a project directory,
//! else the one project of the assets whose locator is this repository,
//! else the KB itself for a working directory inside it (a repository that
//! is its own KB). The choice is the proved `writfold_core::home::home`;
//! these tests cover the candidates the verb finds and the notes.
mod support;

use std::path::Path;
use support::{TestResult, World, git, world};
use writfold_kb::Verb;

fn brief(w: &World, cwd: &Path) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Brief {
        project: None,
        all: false,
    });
    request.cwd = cwd.to_path_buf();
    w.run(&request)
}

#[test]
fn a_repository_that_is_its_own_kb_is_home_at_its_root() -> TestResult {
    let w = world(&[])?;
    for cwd in [w.kb.clone(), w.kb.join("runs")] {
        let (text, code) = brief(&w, &cwd)?;
        assert_eq!(code, 0, "{text}");
        assert!(!text.contains("reason=no-home"), "{text}");
        assert!(
            text.contains("the working directory is in the KB, in no project directory"),
            "{text}"
        );
        // A KB-wide brief: every project's header row.
        assert!(
            text.contains("project:harbor") && text.contains("project:lantern"),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn a_project_directory_still_decides() -> TestResult {
    let w = world(&[])?;
    let (text, code) = brief(&w, &w.kb.join("harbor/log"))?;
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("project:harbor") && !text.contains("project:lantern"),
        "{text}"
    );
    Ok(())
}

#[test]
fn an_asset_of_this_repository_outranks_the_kb() -> TestResult {
    let w = world(&[])?;
    // The KB's own repository is the one harbor-api's locator names.
    let url = "git@example.invalid:acme/harbor-api.git";
    git(&w.kb, &["remote", "add", "upstream", url])?;
    let (text, code) = brief(&w, &w.kb)?;
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("project:harbor") && !text.contains("project:lantern"),
        "{text}"
    );
    assert!(!text.contains("in no project directory"), "{text}");
    Ok(())
}

#[test]
fn two_asset_projects_are_no_home_and_never_the_kb() -> TestResult {
    let w = world(&[])?;
    let url = "git@example.invalid:acme/harbor-api.git";
    git(&w.kb, &["remote", "add", "upstream", url])?;
    let asset = r#"{
  "id": "harbor-api-ui",
  "kind": "service",
  "name": "Harbor API console",
  "projects": ["lantern"],
  "schema_version": 1,
  "locator": "https://example.invalid/acme/harbor-api"
}
"#;
    std::fs::write(w.kb.join("inventory/assets/harbor-api-ui.json"), asset)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "a second asset"])?;
    let (text, code) = brief(&w, &w.kb)?;
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("reason=no-home"), "{text}");
    assert!(
        text.contains(
            "name 2 projects (harbor, lantern); showing a KB-wide brief (pass one, or --all)"
        ),
        "{text}"
    );
    Ok(())
}

#[test]
fn outside_the_kb_the_note_names_the_declaration() -> TestResult {
    let w = world(&[])?;
    let url = "https://example.invalid/acme/demo-service.git";
    git(&w.code, &["remote", "add", "upstream", url])?;
    let (text, code) = brief(&w, &w.code)?;
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("reason=no-home"), "{text}");
    assert!(
        text.contains(&format!(
            "no asset's locator is this repository ({url}); showing a KB-wide brief. Give it a home with `writfold kb record asset ID --kind K --name NAME --locator {url} --projects PROJECT`"
        )),
        "{text}"
    );
    // Declared, it is home.
    let asset = format!(
        "{{\n  \"id\": \"demo-service\",\n  \"kind\": \"service\",\n  \"name\": \"Demo\",\n  \"projects\": [\"lantern\"],\n  \"schema_version\": 1,\n  \"locator\": \"{url}\"\n}}\n"
    );
    std::fs::write(w.kb.join("inventory/assets/demo-service.json"), asset)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "declare demo-service"])?;
    let (text, code) = brief(&w, &w.code)?;
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("project:lantern") && !text.contains("project:harbor"),
        "{text}"
    );
    Ok(())
}
