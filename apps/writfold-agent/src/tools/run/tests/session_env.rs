//! `run` starts every command in the session it belongs to (#767).
use super::*;

#[test]
fn every_command_is_started_in_the_session_it_belongs_to() -> TestResult {
    // A Git hook a command starts reads `WRITFOLD_SESSION`; unnamed, its
    // `sites.whole` would be unknown (#767).
    let own = Dir::new("run-session-env").map_err(|e| e.to_string())?;
    let dir = own.path();
    let mut open = sandbox::open(dir, sandbox::Program::Shell("echo $WRITFOLD_SESSION"), "s7");
    let out = open.output().map_err(|e| e.to_string())?;
    assert_eq!(String::from_utf8_lossy(&out.stdout), "s7\n");
    if contained() {
        let more = sandbox::Folders::default();
        let program = sandbox::Program::Shell("echo $WRITFOLD_SESSION");
        let mut boxed = sandbox::command(
            dir,
            dir,
            program,
            (false, false),
            (&more, &Default::default()),
            "s7",
        );
        let out = boxed.output().map_err(|e| e.to_string())?;
        assert_eq!(String::from_utf8_lossy(&out.stdout), "s7\n");
    }
    Ok(())
}
