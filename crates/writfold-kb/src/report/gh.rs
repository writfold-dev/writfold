//! The tracker through `gh`, as the operator, for the one tracker.
use super::posted::{LABEL, TRACKER};
use super::send::{Tracker, Unreached, holds};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use writfold_runtime::process::{self, ProcessError, TailLimits, TailedEnd};

/// The longest one call of `gh` is waited for.
const WAIT: Duration = Duration::from_secs(60);
/// Most stdout bytes kept from one `gh` call.
const CAP: usize = 8 * 1024 * 1024;
/// The code `gh` exits with when nobody is signed in.
const SIGNED_OUT: i32 = 4;
/// The one host, whatever the operator's `gh` points at.
const HOST: &str = "github.com";

/// The client the operator has.
#[derive(Clone, Debug)]
pub struct Gh {
    pub program: PathBuf,
    /// `OWNER/NAME` on github.com.
    pub tracker: String,
}

impl Default for Gh {
    fn default() -> Self {
        Gh {
            program: PathBuf::from("gh"),
            tracker: TRACKER.to_owned(),
        }
    }
}

fn failed(what: &str) -> Unreached {
    Unreached::Failed(what.to_owned())
}

/// The first of `issues`, as `gh` printed them, that holds `fingerprint`;
/// `field` names the address.
fn holding(
    text: &str,
    (field, ours): (&str, &str),
    fingerprint: &str,
) -> Result<Option<String>, Unreached> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| Unreached::Failed(format!("gh's list is not JSON: {e}")))?;
    let Some(issues) = value.as_array() else {
        return Err(failed("gh's list is not a list"));
    };
    Ok((issues.iter())
        .filter(|issue| holds(issue["body"].as_str().unwrap_or_default(), fingerprint))
        .filter_map(|issue| issue[field].as_str())
        .find(|address| address.starts_with(ours))
        .map(str::to_owned))
}

impl Gh {
    /// The client, for the tracker `OWNER/NAME`.
    #[must_use]
    pub fn to(tracker: &str) -> Self {
        Gh {
            tracker: tracker.to_owned(),
            ..Gh::default()
        }
    }

    /// `github.com/OWNER/NAME`.
    fn repo(&self) -> String {
        format!("{HOST}/{}", self.tracker)
    }

    /// What the address of one of the tracker's issues starts with.
    fn issues(&self) -> String {
        format!("https://{}/issues/", self.repo())
    }

    /// `gh`, pointed at the one host whatever the environment says.
    pub(super) fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .env("GH_PROMPT_DISABLED", "1")
            .env_remove("GH_HOST")
            .env_remove("GH_REPO");
        command
    }

    /// What `gh` printed for `args`, given `input`, when it exited 0 (#1678).
    fn run(&self, args: &[&str], input: Option<&str>) -> Result<String, Unreached> {
        self.run_within(args, input, WAIT)
    }

    fn run_within(
        &self,
        args: &[&str],
        input: Option<&str>,
        timeout: Duration,
    ) -> Result<String, Unreached> {
        let mut cmd = self.command();
        cmd.args(args);
        let limits = TailLimits {
            tail: CAP,
            timeout,
            grace: process::GRACE,
        };
        let ran =
            match process::run_bounded(&mut cmd, input.unwrap_or("").as_bytes(), limits, &|| false)
            {
                Ok(ran) => ran,
                Err(ProcessError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(Unreached::NoClient);
                }
                Err(e) => return Err(Unreached::NotStarted(format!("gh did not start: {e}"))),
            };
        match ran.end {
            TailedEnd::Exited(0) => Ok(String::from_utf8_lossy(&ran.stdout.bytes).into_owned()),
            TailedEnd::Exited(SIGNED_OUT) => Err(Unreached::NoClient),
            TailedEnd::Exited(code) => Err(Unreached::Failed(format!("gh exited {code}"))),
            TailedEnd::Signaled(_) => Err(failed("gh exited on a signal")),
            TailedEnd::TimedOut | TailedEnd::Stopped => Err(failed("gh did not answer in time")),
        }
    }
}

impl Gh {
    /// Whether `gh` is there and holds a sign-in for the host. Asked of this
    /// machine only, and what it prints, a token, is not read.
    #[must_use]
    pub fn signed_in(&self) -> bool {
        let mut cmd = self.command();
        cmd.args(["auth", "token", "--hostname", HOST]);
        let limits = TailLimits {
            tail: 0,
            timeout: WAIT,
            grace: process::GRACE,
        };
        process::run_bounded(&mut cmd, &[], limits, &|| false)
            .is_ok_and(|ran| ran.end == TailedEnd::Exited(0))
    }
}

impl Tracker for Gh {
    fn name(&self) -> &str {
        &self.tracker
    }

    fn find(&mut self, fingerprint: &str) -> Result<Option<String>, Unreached> {
        let query = format!("{fingerprint} in:body");
        let repo = self.repo();
        let text = self.run(
            &[
                "issue", "list", "--repo", &repo, "--state", "all", "--search", &query, "--json",
                "url,body",
            ],
            None,
        )?;
        holding(&text, ("url", &self.issues()), fingerprint)
    }

    /// The list of issues, not the search: those with the label, then all, in
    /// case the label was not taken from who posted.
    fn newest(&mut self, fingerprint: &str) -> Result<Option<String>, Unreached> {
        for label in [format!("&labels={LABEL}"), String::new()] {
            let path = format!(
                "repos/{}/issues?state=all&sort=created&direction=desc&per_page=100{label}",
                self.tracker
            );
            let text = self.run(&["api", "--hostname", HOST, &path], None)?;
            if let Some(found) = holding(&text, ("html_url", &self.issues()), fingerprint)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    fn create(&mut self, title: &str, body: &str) -> Result<String, Unreached> {
        let repo = self.repo();
        let text = self.run(
            &[
                "issue",
                "create",
                "--repo",
                &repo,
                "--label",
                LABEL,
                "--title",
                title,
                "--body-file",
                "-",
            ],
            Some(body),
        )?;
        (text.lines().rev())
            .map(str::trim)
            .find(|line| line.starts_with(&self.issues()))
            .map(str::to_owned)
            .ok_or_else(|| failed("gh printed no address of the issue"))
    }

    fn read(&mut self, address: &str) -> Result<(String, String), Unreached> {
        let repo = self.repo();
        let text = self.run(
            &[
                "issue",
                "view",
                address,
                "--repo",
                &repo,
                "--json",
                "title,body",
            ],
            None,
        )?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::Instant;

    /// A `gh` client that leaves a background process holding stdout open
    /// cannot hang `Gh::run_within` past its bound (#1678).
    #[test]
    fn gh_does_not_hang_when_a_descendant_holds_stdout_open()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = writfold_runtime::testdir::Dir::new("gh-pipe-holder")?;
        let fake = dir.path().join("fake-gh");
        let mark = format!("49.1678{}", std::process::id());
        std::fs::write(
            &fake,
            format!("#!/bin/sh\n(setsid sleep {mark} &)\necho ok\n"),
        )?;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755))?;
        let client = Gh {
            program: fake,
            tracker: "owner/repo".to_owned(),
        };
        let started = Instant::now();
        let out = client.run_within(&["noop"], None, Duration::from_secs(2));
        let elapsed = started.elapsed();
        // Clean up the intentionally detached sleeper if still alive.
        if let Ok(entries) = std::fs::read_dir("/proc") {
            let want = format!("sleep\0{mark}\0");
            for entry in entries.flatten() {
                if std::fs::read(entry.path().join("cmdline")).is_ok_and(|b| b == want.as_bytes())
                    && let Some(pid) = entry.file_name().to_str()
                {
                    let _ = Command::new("kill").args(["-KILL", pid]).status();
                }
            }
        }
        assert!(
            elapsed < Duration::from_secs(6),
            "gh hung for {elapsed:?} with a leaked pipe holder"
        );
        assert_eq!(out.map(|s| s.trim().to_owned()), Ok("ok".to_owned()));
        Ok(())
    }
}
