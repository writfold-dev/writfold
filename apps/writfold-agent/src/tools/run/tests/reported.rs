//! What a command changed is left for the post-tool site (#748).
use super::*;

#[test]
fn the_files_a_command_changed_are_left_for_the_post_tool_site_only_when_attributed() -> TestResult
{
    if !contained() {
        return Ok(());
    }
    let run = tool("reported")?;
    run.seen.shell_admitted(CallId(1), 0);
    run.run_given(
        &call("echo x > src/new.rs", serde_json::json!({"write": true})),
        &mut |_| {},
    );
    let taken = run.seen.shell_taken(CallId(1));
    assert_eq!(taken, Some((0, Some(vec![run.tree.join("src/new.rs")]))));
    // A difference a command that only read could not have made: it wrote
    // nothing (#954).
    std::fs::write(run.tree.join("src/outside.rs"), "x").map_err(|e| e.to_string())?;
    run.seen.shell_admitted(CallId(1), 0);
    run.run_given(&call("true", serde_json::json!({})), &mut |_| {});
    assert_eq!(run.seen.shell_taken(CallId(1)), Some((0, Some(Vec::new()))));
    Ok(())
}
