//! Prompt history (#454): the prompts the operator sent, recalled with Up
//! and Down across sessions. They are kept one per line in
//! `~/.config/writfold/history`, newest last, at most [`CAP`] of them, in a
//! file only the operator can read. A prompt that looks like it holds a
//! secret (a key, a token, a private key, the value of a secret in the
//! environment) is never written, and is dropped if it is found there.
use std::io::Write;
use std::path::{Path, PathBuf};

/// The most prompts kept. The file is rewritten when it holds twice this.
pub const CAP: usize = 500;

/// Words that begin a credential, wherever they stand in a prompt.
const MARKERS: [&str; 12] = [
    "sk-",
    "ghp_",
    "gho_",
    "github_pat_",
    "AKIA",
    "xoxb-",
    "xoxp-",
    "-----BEGIN",
    "Bearer ",
    "password=",
    "token=",
    "secret=",
];

/// Whether `text` looks like it holds a secret: a credential marker, or a
/// value of 8 characters or more of an environment variable named like one.
pub fn secret_like(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if MARKERS.iter().any(|m| text.contains(m))
        || lower.contains("api_key")
        || lower.contains("apikey=")
    {
        return true;
    }
    std::env::vars().any(|(name, value)| {
        let name = name.to_ascii_uppercase();
        let named = ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
            .iter()
            .any(|word| name.contains(word));
        named && value.len() >= 8 && text.contains(&value)
    })
}

/// The prompts, and where the operator is in them.
#[derive(Default)]
pub struct Recall {
    /// Oldest first.
    entries: Vec<String>,
    /// The entry on screen while browsing, and what was typed before.
    browsing: Option<(usize, String)>,
    file: Option<PathBuf>,
    lines: usize,
}

impl Recall {
    /// Nothing is read or written: demos and tests.
    pub fn off() -> Self {
        Recall::default()
    }

    /// The operator's history under `home`, as far as it can be read.
    pub fn open(home: &Path) -> Self {
        let file = home.join(".config/writfold/history");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut entries: Vec<String> = text
            .lines()
            .filter_map(|line| serde_json::from_str::<String>(line).ok())
            .filter(|entry| !entry.trim().is_empty() && !secret_like(entry))
            .collect();
        let lines = text.lines().count();
        let extra = entries.len().saturating_sub(CAP);
        entries.drain(..extra);
        Recall {
            entries,
            browsing: None,
            file: Some(file),
            lines,
        }
    }

    pub fn browsing(&self) -> bool {
        self.browsing.is_some()
    }

    /// Leave the entries: what is on screen is the operator's own text now.
    pub fn stop(&mut self) {
        self.browsing = None;
    }

    /// The next older prompt, with `typed` kept to come back to; `None` at
    /// the oldest or with no history.
    pub fn older(&mut self, typed: &str) -> Option<String> {
        let (at, stash) = match &self.browsing {
            Some((at, stash)) => (at.checked_sub(1)?, stash.clone()),
            None => (self.entries.len().checked_sub(1)?, typed.to_owned()),
        };
        let text = self.entries.get(at)?.clone();
        self.browsing = Some((at, stash));
        Some(text)
    }

    /// The next newer prompt, or what was typed before browsing.
    pub fn newer(&mut self) -> Option<String> {
        let (at, stash) = self.browsing.take()?;
        match self.entries.get(at + 1) {
            Some(text) => {
                self.browsing = Some((at + 1, stash));
                Some(text.clone())
            }
            None => Some(stash),
        }
    }

    /// A prompt was sent: kept unless it repeats the last or looks secret.
    pub fn remember(&mut self, text: &str) {
        self.browsing = None;
        let text = text.trim();
        if text.is_empty() || secret_like(text) || self.entries.last().is_some_and(|l| l == text) {
            return;
        }
        self.entries.push(text.to_owned());
        let extra = self.entries.len().saturating_sub(CAP);
        self.entries.drain(..extra);
        let Some(file) = self.file.clone() else {
            return;
        };
        self.lines += 1;
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a note that cannot be kept is dropped; recall is best effort"
        )]
        let _ = if self.lines > CAP * 2 {
            self.rewrite(&file)
        } else {
            Self::append(&file, text)
        };
    }

    fn append(file: &Path, text: &str) -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(file)?;
        writeln!(out, "{}", serde_json::to_string(text).unwrap_or_default())
    }

    /// Only the newest [`CAP`], in a new file moved into place.
    fn rewrite(&mut self, file: &Path) -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let extra = self.entries.len().saturating_sub(CAP);
        self.entries.drain(..extra);
        let temp = file.with_extension("new");
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&temp)?;
        for entry in &self.entries {
            writeln!(out, "{}", serde_json::to_string(entry).unwrap_or_default())?;
        }
        out.sync_all()?;
        std::fs::rename(&temp, file)?;
        self.lines = self.entries.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
