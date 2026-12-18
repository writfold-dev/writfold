//! `run COMMAND` with optional `{"write": bool, "network": bool,
//! "timeout_s": n}` (#456): one shell command in the work tree, contained.
//!
//! The proved `native::run::admit` decides whether it may start: never for
//! a read-only worker, only with `shell` granted, write and network only
//! when asked for and held, and never uncontained under the default policy
//! (an uncontained mode is the owner's open question; it stays refused).
//! What the command changed is observed before and after and attributed by
//! the proved `native::run::attribute`; a change the call had no right to
//! make is a violation. A command's exit is never a receipt
//! (`native::run::credits`): gates run with `kb gate run`, which Core
//! records. A command that outlives its time is stopped with every
//! descendant and returns an error, never nothing.
mod inventory;
mod sandbox;

use super::failed;
use crate::seen::Seen;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use writfold_core::guard::Fact;
use writfold_core::native::grants::Grants;
use writfold_core::native::run::{
    Admission, Attribution, Barred, Landed, Producer, Uncontained, Worker, admit, attribute,
    credits,
};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

/// Output kept per stream; the rest is counted, not kept.
const KEEP: usize = 64 * 1024;
const DEFAULT_TIMEOUT_S: u64 = 120;

pub struct Run {
    pub tree: PathBuf,
    pub kb: PathBuf,
    /// What the session's agents hold. Which grants a session starts with
    /// is the host's; subagents' grants are #478.
    pub held: Grants,
    pub seen: Seen,
}

/// What the call asked for.
struct Asked {
    write: bool,
    network: bool,
    timeout: Duration,
}

fn asked(args: &str) -> Asked {
    let value: serde_json::Value = serde_json::from_str(args).unwrap_or_default();
    Asked {
        write: value["write"].as_bool().unwrap_or(false),
        network: value["network"].as_bool().unwrap_or(false),
        timeout: Duration::from_secs(
            value["timeout_s"]
                .as_u64()
                .unwrap_or(DEFAULT_TIMEOUT_S)
                .clamp(1, 3600),
        ),
    }
}

fn barred(why: Barred) -> String {
    match why {
        Barred::ReadOnly => "refused: a read-only worker runs no command".into(),
        Barred::NoShell => "refused: this agent holds no shell grant".into(),
        Barred::Write => "refused: the command asked to write and this agent holds no write grant".into(),
        Barred::Network => "refused: the command asked for the network and this agent holds no network grant".into(),
        Barred::Uncontained => "refused: containment (bubblewrap with user namespaces) is not available here, and commands never run uncontained".into(),
    }
}

/// Read a stream to its end, keeping at most `KEEP` bytes.
fn drain(
    mut stream: impl std::io::Read + Send + 'static,
) -> std::thread::JoinHandle<(Vec<u8>, usize)> {
    std::thread::spawn(move || {
        let (mut kept, mut total, mut chunk) = (Vec::new(), 0_usize, [0_u8; 8192]);
        while let Ok(n) = stream.read(&mut chunk) {
            if n == 0 {
                break;
            }
            total = total.saturating_add(n);
            let room = KEEP.saturating_sub(kept.len());
            kept.extend_from_slice(chunk.get(..n.min(room)).unwrap_or(&[]));
        }
        (kept, total)
    })
}

/// How one contained process ended.
enum Ended {
    Exited(Option<i32>),
    TimedOut,
    NotStarted(String),
}

/// Run the sandboxed command; stop it and its descendants at `timeout`.
fn supervise(mut cmd: std::process::Command, timeout: Duration) -> (Ended, String) {
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(why) => return (Ended::NotStarted(why.to_string()), String::new()),
    };
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    let start = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ended::Exited(status.code()),
            Ok(None) if start.elapsed() >= timeout => {
                // The sandbox's process namespace ends with it: every
                // descendant is stopped too.
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "the timeout is reported; a child that already ended cannot be killed"
                )]
                let _ = child.kill();
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "reaping only; the timeout is reported"
                )]
                let _ = child.wait();
                break Ended::TimedOut;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(why) => break Ended::NotStarted(why.to_string()),
        }
    };
    let mut text = String::new();
    for (name, handle) in [("", out), ("stderr:\n", err)] {
        if let Some(Ok((kept, total))) = handle.map(std::thread::JoinHandle::join) {
            if !kept.is_empty() {
                text.push_str(name);
                text.push_str(&String::from_utf8_lossy(&kept));
            }
            if total > kept.len() {
                text.push_str(&format!("\n[{} more bytes not kept]\n", total - kept.len()));
            }
        }
    }
    (ended, text)
}

/// Where a changed path landed.
fn landed(path: &Path, tree: &Path, kb: &Path) -> Landed {
    let first = path
        .components()
        .next()
        .map(|part| part.as_os_str().to_owned());
    let reserved = first.is_some_and(|part| part == ".git" || part == ".writfold")
        || (kb != tree && tree.join(path).starts_with(kb));
    if reserved {
        Landed::Reserved
    } else {
        Landed::Granted
    }
}

impl Tool for Run {
    fn name(&self) -> &'static str {
        "run"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let want = asked(&call.args);
        let contained = if sandbox::available() {
            Fact::Met
        } else {
            Fact::Unmet
        };
        let admitted = admit(
            Worker::Writer,
            self.held,
            contained,
            Uncontained::Refuse,
            want.write,
            want.network,
        );
        let (write, network) = match admitted {
            Admission::Run { write, network, .. } => (write, network),
            Admission::Refused(why) => return failed(barred(why)),
        };
        let (Ok(tree), Ok(kb)) = (
            std::fs::canonicalize(&self.tree),
            std::fs::canonicalize(&self.kb),
        ) else {
            return failed("the work tree or the KB cannot be resolved".into());
        };
        let before = inventory::take(&tree);
        let (ended, mut text) = supervise(
            sandbox::command(&tree, &kb, &call.subject, write, network),
            want.timeout,
        );
        let after = inventory::take(&tree);
        let changed = inventory::changed(&before, &after);
        for path in &changed {
            self.seen.moved(&tree.join(path));
        }
        let places: Vec<Landed> = changed
            .iter()
            .map(|path| landed(path, &tree, &kb))
            .collect();
        let attributed = attribute(&places, before.complete && after.complete, write);
        report(ended, attributed, &changed, &mut text)
    }
}

fn report(
    ended: Ended,
    attributed: Attribution,
    changed: &[PathBuf],
    text: &mut String,
) -> Outcome {
    let status = match ended {
        Ended::Exited(code) => {
            text.push_str(&format!(
                "\nexit {}\n",
                code.map_or("signal".into(), |code| code.to_string())
            ));
            Status::Ok
        }
        Ended::TimedOut => {
            text.push_str("\ntimed out: the command and every process it started were stopped\n");
            Status::Error
        }
        Ended::NotStarted(why) => return failed(format!("the command did not start: {why}")),
    };
    let listed: Vec<String> = changed
        .iter()
        .take(20)
        .map(|path| path.display().to_string())
        .collect();
    let status = match attributed {
        Attribution::Clean => {
            text.push_str("changed nothing on disk\n");
            status
        }
        Attribution::Changed(count) => {
            text.push_str(&format!("changed {count}: {}\n", listed.join(", ")));
            status
        }
        Attribution::Unknown => {
            text.push_str("what it changed on disk is unknown: the inventory was incomplete\n");
            status
        }
        Attribution::Violation => {
            text.push_str(&format!(
                "violation: it changed what it had no right to: {}\n",
                listed.join(", ")
            ));
            Status::Error
        }
    };
    if !credits(Producer::Command) {
        text.push_str("a command's exit is not a gate result; gates run with `kb gate run`\n");
    }
    Outcome {
        status,
        text: std::mem::take(text),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

#[cfg(test)]
mod tests;
