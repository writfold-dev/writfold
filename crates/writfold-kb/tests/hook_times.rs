//! The three times of a guard hook stand in two files (#1344): the deadline
//! the hook holds itself to, the time after which the plugin's command ends
//! it, and the host's timeout. Each must be below the next.
use writfold_kb::hook::site::{DEADLINE_MS, HOST_TIMEOUT_S, KILL_AFTER_S};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_plugin_registers_the_times_the_hook_is_built_for() -> TestResult {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/writfold/hooks/hooks.json");
    let config: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file)?)?;
    for event in ["PreToolUse", "Stop", "SubagentStop"] {
        let timeout = &config["hooks"][event][0]["hooks"][0]["timeout"];
        assert_eq!(timeout.as_u64(), Some(HOST_TIMEOUT_S), "{event}");
    }
    let command = config["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .ok_or("command")?;
    let ends = format!("timeout -s KILL {KILL_AFTER_S}");
    assert_eq!(command.matches(&ends).count(), 1, "{command}");
    assert!(
        command.contains(&format!("no answer in {KILL_AFTER_S} s")),
        "{command}"
    );
    const {
        assert!(DEADLINE_MS < KILL_AFTER_S * 1000);
        assert!(KILL_AFTER_S < HOST_TIMEOUT_S);
    }
    Ok(())
}
