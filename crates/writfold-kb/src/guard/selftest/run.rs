//! Running one registered command line with a probe on its stdin.
use super::Args;
use crate::hook::probe::ANSWER;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The timeout a registration without one is given.
const DEFAULT_SECONDS: u64 = 60;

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
    cmd.arg("-c")
        .arg(command)
        .current_dir(&args.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(kb) = &args.kb {
        cmd.env("WRITFOLD_KB", kb);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot run `{command}`: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // A command that exits at once need not read it.
        if let Err(e) = stdin.write_all(input.to_string().as_bytes())
            && e.kind() != std::io::ErrorKind::BrokenPipe
        {
            return Err(format!("cannot write the probe: {e}"));
        }
    }
    let mut out = child.stdout.take().ok_or("no stdout")?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        out.read_to_string(&mut text)
            .map(|_| text)
            .unwrap_or_default()
    });
    let end = Instant::now() + Duration::from_secs(seconds);
    let waited = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if Instant::now() >= end => {
                if let Err(e) = child.kill() {
                    break Err(format!(
                        "no answer within {seconds} s and it would not stop: {e}"
                    ));
                }
                if let Err(e) = child.wait() {
                    break Err(e.to_string());
                }
                break Err(format!("no answer within the registration's {seconds} s"));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                child.kill().ok();
                child.wait().ok();
                break Err(e.to_string());
            }
        }
    };
    let text = reader
        .join()
        .map_err(|e| format!("the reader panicked: {e:?}"));
    let status = waited?;
    let text = text?;
    let line = text.lines().next().unwrap_or("");
    let want = format!("{ANSWER} site={event} ");
    match line.starts_with(&want) {
        true => Ok(line.to_owned()),
        false => Err(match (status.code(), line.is_empty()) {
            (Some(0), true) => {
                "exited 0 with no answer: the command did not run writfold kb hook".into()
            }
            (Some(code), true) => format!("exited {code} with no answer"),
            _ => format!(
                "answered something else: {}",
                line.chars().take(80).collect::<String>()
            ),
        }),
    }
}
