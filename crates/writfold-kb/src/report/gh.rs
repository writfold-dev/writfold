//! The tracker through `gh`, as the operator, for the one tracker.
use super::posted::{LABEL, TRACKER};
use super::send::{Tracker, Unreached, holds};
use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest one call of `gh` is waited for.
const WAIT: Duration = Duration::from_secs(60);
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
            .env_remove("GH_REPO")
            .stderr(Stdio::null());
        command
    }

    /// What `gh` printed for `args`, given `input`, when it exited 0.
    fn run(&self, args: &[&str], input: Option<&str>) -> Result<String, Unreached> {
        let spawned = (self.command())
            .args(args)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Unreached::NoClient),
            Err(e) => return Err(Unreached::NotStarted(format!("gh did not start: {e}"))),
        };
        // Written and read beside the wait: a full pipe would otherwise hold
        // it. A child that does not read its input says so by its exit.
        let writing = (child.stdin.take().zip(input.map(str::to_owned)))
            .map(|(mut pipe, text)| std::thread::spawn(move || pipe.write_all(text.as_bytes())));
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
                    drop(reading.join());
                    if let Some(writing) = writing {
                        drop(writing.join());
                    }
                    return Err(failed("gh did not answer in time"));
                }
            }
        };
        let text = reading.join().unwrap_or_default();
        let unread = writing.is_some_and(|writing| !matches!(writing.join(), Ok(Ok(()))));
        match status.code() {
            Some(0) if unread => Err(failed("gh did not read what it was given")),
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
    /// Whether `gh` is there and holds a sign-in for the host. Asked of this
    /// machine only, and what it prints, a token, is not read.
    #[must_use]
    pub fn signed_in(&self) -> bool {
        (self.command())
            .args(["auth", "token", "--hostname", HOST])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|done| done.success())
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
