use super::*;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn refused_rows_and_typed_home_or_root_cannot_be_entered() -> TestResult {
    let dir = Dir::new("wrong-state")?;
    let home = dir.join("home");
    let proj = home.join("work/harbor");
    std::fs::create_dir_all(&proj)?;
    let entries = vec![
        projects::Entry {
            seen_unix: 100,
            path: home.clone(),
        },
        projects::Entry {
            seen_unix: 90,
            path: PathBuf::from("/"),
        },
        projects::Entry {
            seen_unix: 80,
            path: proj.clone(),
        },
    ];
    let listed = projects::describe(&entries, &home, |_| Some("main".into()), |_| None);
    let mut state = WrongState::new(&home, &home, "0.7.0", listed, None);
    assert_eq!(state.screen.focus, 2);
    assert!(
        state
            .on_key(KeyCode::Char('~'), KeyModifiers::NONE)
            .is_none()
    );
    assert!(state.on_key(KeyCode::Enter, KeyModifiers::NONE).is_none());
    assert!(state.screen.note.is_some());
    state.on_key(KeyCode::Backspace, KeyModifiers::NONE);
    let chosen = state.on_key(KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(chosen, Some(WrongOutcome::Chosen(p)) if p == proj));
    let left = state.on_key(KeyCode::Esc, KeyModifiers::NONE);
    assert!(matches!(left, Some(WrongOutcome::Left(s)) if s.starts_with("next:")));
    Ok(())
}

#[test]
fn finds_other_checkout_run_when_shared_pointer_names_another_repo() -> TestResult {
    let dir = Dir::new("other-checkout")?;
    let home = dir.join("home");
    let kb = dir.join("kb");
    let repo_a = home.join("work/repo-a");
    let repo_b = home.join("work/repo-b");
    for d in [&kb, &repo_a, &repo_b] {
        std::fs::create_dir_all(d)?;
        let st = std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(d)
            .status()?;
        assert!(st.success());
    }
    let init = writfold_app::kb::main(&["init".into(), ".".into()], kb.clone());
    assert_eq!(init.code, 0, "{}", init.stderr);
    let made = writfold_app::kb::main(
        &[
            "checkpoint".into(),
            "--new-run".into(),
            "--project".into(),
            "alpha".into(),
            "--task".into(),
            "Restore timeout".into(),
            "--note".into(),
            "n".into(),
            "--kb".into(),
            kb.display().to_string(),
        ],
        repo_a.clone(),
    );
    assert_eq!(made.code, 0, "{}{}", made.stdout, made.stderr);
    let run_id = made
        .stdout
        .split_whitespace()
        .find(|w| w.starts_with("run-"))
        .ok_or("no run")?
        .to_owned();
    let state = kb.join(".git/writfold");
    std::fs::create_dir_all(state.join("worktrees"))?;
    std::fs::write(
        state.join("worktrees").join(&run_id),
        format!("{}\n", repo_a.display()),
    )?;
    writfold_kb::runs::set_current(&state, &run_id)?;
    let info = find_other_checkout_run(&kb, &repo_b, &home).ok_or("expected other checkout")?;
    assert_eq!(info.run_id, run_id);
    assert_eq!(info.title, "Restore timeout");
    assert_eq!(info.about_folder, "~/work/repo-a");
    assert_eq!(info.here_folder, "~/work/repo-b");
    Ok(())
}
