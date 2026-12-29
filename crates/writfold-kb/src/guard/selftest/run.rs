//! Running one registered command line with a probe on its stdin (#1678).
use super::Args;
use crate::hook::probe::ANSWER;
use serde_json::{Value, json};
use std::process::Command;
use std::time::Duration;
use writfold_runtime::process::{self, TailLimits, TailedEnd};

/// The timeout a registration without one is given.
const DEFAULT_SECONDS: u64 = 60;
/// Most stdout bytes kept from one probe line.
const CAP: usize = 64 * 1024;

/// The command as written, run by `sh -c` as the host runs it; its probe
/// line, or why it did not answer in time.
pub(super) fn probe(event: &str, named: &str, hook: &Value, args: &Args) -> Result<String, String> {
    let command = hook["command"]
        .as_str()
        .ok_or("the registration has no command")?;
    let seconds = hook["timeout"].as_u64().unwrap_or(DEFAULT_SECONDS);
    let input = json!({"hook_event_name": named, "writfold_probe": true,
        "cwd": args.cwd.display().to_string(), "session_id": "selftest-probe"});
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(command).current_dir(&args.cwd);
    if let Some(kb) = &args.kb {
        cmd.env("WRITFOLD_KB", kb);
    }
    let limits = TailLimits {
        tail: CAP,
        timeout: Duration::from_secs(seconds),
        grace: process::GRACE,
    };
    let ran = process::run_bounded(&mut cmd, input.to_string().as_bytes(), limits, &|| false)
        .map_err(|e| format!("cannot run `{command}`: {e}"))?;
    if matches!(ran.end, TailedEnd::TimedOut | TailedEnd::Stopped) {
        return Err(format!("no answer within the registration's {seconds} s"));
    }
    let text = String::from_utf8_lossy(&ran.stdout.bytes);
    let line = text.lines().next().unwrap_or("");
    let want = format!("{ANSWER} site={event} ");
    match line.starts_with(&want) {
        true => Ok(line.to_owned()),
        false => Err(match (ran.end, line.is_empty()) {
            (TailedEnd::Exited(0), true) => {
                "exited 0 with no answer: the command did not run writfold kb hook".into()
            }
            (TailedEnd::Exited(code), true) => format!("exited {code} with no answer"),
            _ => format!(
                "answered something else: {}",
                line.chars().take(80).collect::<String>()
            ),
        }),
    }
}
