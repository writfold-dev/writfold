//! The tracker through `gh`, as the operator, for the one tracker.
use super::posted::{LABEL, TRACKER};
use super::send::{Tracker, Unreached};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest one call of `gh` is waited for.
const WAIT: Duration = Duration::from_secs(60);
/// The code `gh` exits with when nobody is signed in.
const SIGNED_OUT: i32 = 4;

/// The client the operator has.
#[derive(Clone, Debug)]
pub struct Gh {
    pub program: PathBuf,
}

impl Default for Gh {
    fn default() -> Self {
        Gh {
            program: PathBuf::from("gh"),
        }
    }
}

fn failed(what: &str) -> Unreached {
    Unreached::Failed(what.to_owned())
}

impl Gh {
    /// What `gh` printed for `args`, when it exited 0.
    fn run(&self, args: &[&str]) -> Result<String, Unreached> {
        let spawned = Command::new(&self.program)
            .args(args)
            .env("GH_PROMPT_DISABLED", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Unreached::NoClient),
            Err(e) => return Err(Unreached::Failed(format!("gh did not start: {e}"))),
        };
        // Read beside the wait: a full pipe would otherwise hold it.
        let pipe = child.stdout.take();
        let reading = std::thread::spawn(move || {
            let mut text = String::new();
            pipe.map(|mut p| p.read_to_string(&mut text));
            text
        });
        let deadline = Instant::now() + WAIT;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(None) | Err(_) => {
                    child.kill().ok();
                    child.wait().ok();
                    return Err(failed("gh did not answer in time"));
                }
            }
        };
        let text = reading.join().unwrap_or_default();
        match status.code() {
            Some(0) => Ok(text),
            Some(SIGNED_OUT) => Err(Unreached::NoClient),
            code => Err(Unreached::Failed(format!(
                "gh exited {}",
                code.map_or_else(|| "on a signal".to_owned(), |c| c.to_string())
            ))),
        }
    }
}

impl Gh {
    /// Whether `gh` is there and holds a sign-in. Asked of this machine
    /// only, and what it prints, a token, is not read.
    #[must_use]
    pub fn signed_in(&self) -> bool {
        Command::new(&self.program)
            .args(["auth", "token"])
            .env("GH_PROMPT_DISABLED", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|done| done.success())
    }
}

impl Tracker for Gh {
    fn find(&mut self, fingerprint: &str) -> Result<Option<String>, Unreached> {
        let query = format!("{fingerprint} in:body");
        let text = self.run(&[
            "issue", "list", "--repo", TRACKER, "--state", "all", "--search", &query, "--json",
            "url",
        ])?;
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(e) => return Err(Unreached::Failed(format!("gh's list is not JSON: {e}"))),
        };
        Ok(value[0]["url"].as_str().map(str::to_owned))
    }

    fn create(&mut self, title: &str, body: &Path) -> Result<String, Unreached> {
        let body = body
            .to_str()
            .ok_or_else(|| failed("the body file's path is not text"))?;
        let text = self.run(&[
            "issue",
            "create",
            "--repo",
            TRACKER,
            "--label",
            LABEL,
            "--title",
            title,
            "--body-file",
            body,
        ])?;
        let ours = format!("https://github.com/{TRACKER}/issues/");
        (text.lines().rev())
            .map(str::trim)
            .find(|line| line.starts_with(&ours))
            .map(str::to_owned)
            .ok_or_else(|| failed("gh printed no address of the issue"))
    }

    fn read(&mut self, address: &str) -> Result<(String, String), Unreached> {
        let text = self.run(&[
            "issue",
            "view",
            address,
            "--repo",
            TRACKER,
            "--json",
            "title,body",
        ])?;
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(e) => return Err(Unreached::Failed(format!("gh's issue is not JSON: {e}"))),
        };
        let field = |name: &str| value[name].as_str().map(str::to_owned);
        field("title")
            .zip(field("body"))
            .ok_or_else(|| failed("gh's issue has no title or body"))
    }
}
