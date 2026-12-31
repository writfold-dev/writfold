//! Prompt history (#454): the prompts the operator sent, recalled with Up
//! and Down across sessions. They are kept one per line in
//! `~/.config/writfold/history`, newest last, at most [`CAP`] of them, in a
//! file only the operator can read. A prompt that looks like it holds a
//! secret (a key, a token, a private key, the value of a secret in the
//! environment) is never written, and is dropped if it is found there.
//!
//! A text that was sent as a prompt and not as a line, because it began with
//! a paste, is written as `{"prompt": …}` (#1511): brought back, it is still
//! never a command. A plain line is read as it always was.
use keep::{Change, Keeper};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

mod keep;
pub use keep::Pending;

/// The most prompts kept. The file is rewritten when it holds twice this.
pub const CAP: usize = 500;

/// The longest prompt the file keeps, in bytes. A longer one holds a paste;
/// it is recalled until the session ends.
pub const LONGEST: usize = 8 * 1024;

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
    secret_line(text).is_some()
}

/// The 1-based line number of the first line in `text` that looks like a
/// secret (a credential marker, a private key header, or an env-var value of
/// at least 8 bytes), or `None` when none does (#1468).
pub fn secret_line(text: &str) -> Option<usize> {
    let env_secrets: Vec<String> = std::env::vars()
        .filter_map(|(name, value)| {
            let upper = name.to_ascii_uppercase();
            let named = ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
                .iter()
                .any(|word| upper.contains(word));
            (named && value.len() >= 8).then_some(value)
        })
        .collect();
    let matches_line = |line: &str| {
        let lower = line.to_ascii_lowercase();
        MARKERS.iter().any(|m| line.contains(m))
            || lower.contains("api_key")
            || lower.contains("apikey=")
            || lower.contains("password=")
            || lower.contains("token=")
            || lower.contains("secret=")
            || env_secrets.iter().any(|v| line.contains(v.as_str()))
    };
    for (idx, line) in text.split('\n').enumerate() {
        if matches_line(line) {
            return Some(idx.saturating_add(1));
        }
    }
    matches_line(text).then_some(1)
}

/// The prompts, and where the operator is in them.
#[derive(Default)]
pub struct Recall {
    /// Oldest first.
    entries: Vec<String>,
    /// The texts sent as prompts, this session's and the file's.
    prompts: HashSet<String>,
    /// The entry on screen while browsing, and what was typed before.
    browsing: Option<(usize, String)>,
    keeper: Option<Keeper>,
    lines: usize,
}

impl Recall {
    /// Nothing is read or written: demos and tests.
    pub fn off() -> Self {
        Recall::default()
    }

    /// The operator's history under `home`, as far as it can be read.
    pub fn open(home: &Path) -> Self {
        let env_home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let xdg = (env_home.as_deref() == Some(home))
            .then(|| std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from))
            .flatten();
        let dir = writfold_runtime::contain::own::operator_dir(Some(home), xdg.as_deref())
            .unwrap_or_else(|| home.join(".config/writfold"));
        let file = dir.join("history");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut prompts = HashSet::new();
        let mut entries: Vec<String> = text
            .lines()
            .filter_map(read)
            .filter(|(entry, _)| !entry.trim().is_empty() && !secret_like(entry))
            .map(|(entry, prompt)| {
                if prompt {
                    prompts.insert(entry.clone());
                }
                entry
            })
            .collect();
        let lines = text.lines().count();
        let extra = entries.len().saturating_sub(CAP);
        entries.drain(..extra);
        Recall {
            entries,
            prompts,
            browsing: None,
            keeper: Some(Keeper::start(file)),
            lines,
        }
    }

    /// `text` was sent, or stands, as a prompt and never a command.
    pub fn note_prompt(&mut self, text: &str) {
        self.prompts.insert(text.to_owned());
    }

    /// Whether `text` begins with what was sent as a prompt: that alone, or
    /// that and what was taken back or typed after it.
    pub fn was_prompt(&self, text: &str) -> bool {
        self.prompts.iter().any(|prompt| {
            let rest = text.strip_prefix(prompt.as_str());
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with("\n\n"))
        })
    }

    /// The history's line for `text`.
    fn line(&self, text: &str) -> String {
        match self.prompts.contains(text) {
            true => serde_json::json!({ "prompt": text }).to_string(),
            false => Value::from(text).to_string(),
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
    /// The file is written on the keeper's thread, never here (#1032).
    pub fn remember(&mut self, text: &str) {
        self.browsing = None;
        // Kept as it was sent: a paste's own blank space is part of it.
        if text.trim().is_empty()
            || secret_like(text)
            || self.entries.last().is_some_and(|l| l == text)
        {
            return;
        }
        self.entries.push(text.to_owned());
        let extra = self.entries.len().saturating_sub(CAP);
        self.entries.drain(..extra);
        let Some(keeper) = &self.keeper else {
            return;
        };
        if text.len() > LONGEST {
            return;
        }
        self.lines += 1;
        if self.lines > CAP * 2 {
            let short = self.entries.iter().filter(|e| e.len() <= LONGEST);
            let kept: Vec<String> = short.map(|entry| self.line(entry)).collect();
            self.lines = kept.len();
            keeper.tell(Change::Whole(kept));
        } else {
            keeper.tell(Change::Line(self.line(text)));
        }
    }

    /// What says when the file holds all that was sent.
    pub fn pending(&self) -> Option<Pending> {
        self.keeper.as_ref().map(|keeper| keeper.pending.clone())
    }
}

/// One line of the file: the text, and whether it was sent as a prompt.
fn read(line: &str) -> Option<(String, bool)> {
    match serde_json::from_str(line).ok()? {
        Value::String(text) => Some((text, false)),
        Value::Object(mut entry) => match entry.remove("prompt")? {
            Value::String(text) => Some((text, true)),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests;
