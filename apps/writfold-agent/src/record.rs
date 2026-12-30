//! Deterministic queue recorder and replay (#1797, RFC
//! `2026-12-27-one-owner-of-the-screen`).
//!
//! Off by default: nothing is written anywhere unless `WRITFOLD_RECORD=<file>`
//! is set by the operator. When enabled, the owner appends one JSONL line per
//! taken queue item (stamped keys, pastes, resizes, standstills, returns,
//! names-thread rows/walks, writer `Wrote` notices), engine view batch,
//! deadline wakeup, and frame paint. [`replay::replay`] runs a recording
//! through `Present` + `Inline` at a fixed geometry with no clock and no
//! environment, reproducing the exact synchronized terminal frames byte for
//! byte.
#[cfg(test)]
mod decode;
#[cfg(test)]
mod replay;
mod types;
mod views;

#[cfg(test)]
mod tests;

pub use types::{RecFields, RecFound, RecKeyCode, RecOpening};
pub use views::RecView;

use crate::edge::{Input, look::RawEvent, words::Said};
use crossterm::event::Event as TermEvent;
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{BufWriter, Write},
    path::Path,
};
use writfold_harness::event::View;

/// One recorded line in a `WRITFOLD_RECORD` JSONL file.
#[tauten::persisted]
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    Header {
        width: usize,
        height: usize,
        full: bool,
        moves: bool,
        markdown: bool,
        mouse: bool,
        depth: String,
        ascii: bool,
        light: bool,
        cursor_row: Option<usize>,
        keyed: bool,
        cut_at: u64,
        opening: Box<RecOpening>,
        fields: Box<RecFields>,
        notes: Vec<String>,
    },
    Views {
        views: Vec<RecView>,
    },
    Starting {
        active: bool,
    },
    Key {
        code: RecKeyCode,
        mods: u8,
        came_ms: u64,
        read_ms: u64,
    },
    Paste {
        text: String,
        came_ms: u64,
        read_ms: u64,
    },
    Resize {
        width: u16,
        height: u16,
    },
    Standstill {
        now_ms: u64,
    },
    Returned {
        now_ms: u64,
    },
    Rows {
        found: RecFound,
    },
    Walked {
        files: Vec<String>,
        complete: bool,
    },
    Looked {
        name: String,
        files: Vec<String>,
    },
    Wrote {
        frame_n: u64,
        now_ms: u64,
        top: Option<usize>,
        len: usize,
    },
    Deadline {
        now_ms: u64,
    },
    Paint {
        was_ms: u64,
        now_ms: u64,
        width: usize,
        height: usize,
    },
}

/// Optional JSONL writer controlled by `WRITFOLD_RECORD`.
#[derive(Default)]
pub struct Recorder {
    out: Option<BufWriter<File>>,
}

impl Recorder {
    /// Open `WRITFOLD_RECORD` when set to a non-empty path; otherwise off.
    pub fn from_env() -> Self {
        let Some(path) = std::env::var_os("WRITFOLD_RECORD").filter(|v| !v.is_empty()) else {
            return Recorder { out: None };
        };
        Self::open(Path::new(&path))
    }

    pub fn open(path: &Path) -> Self {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(path)
            .ok();
        Recorder {
            out: file.map(BufWriter::new),
        }
    }

    pub fn active(&self) -> bool {
        self.out.is_some()
    }

    pub fn write(&mut self, entry: &Entry) {
        let Some(out) = self.out.as_mut() else {
            return;
        };
        if let Ok(line) = serde_json::to_string(entry) {
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        }
    }

    pub fn views(&mut self, batch: &[View]) {
        if !self.active() || batch.is_empty() {
            return;
        }
        let views = batch.iter().map(RecView::from_view).collect();
        self.write(&Entry::Views { views });
    }

    pub fn starting(&mut self, active: bool) {
        if self.active() {
            self.write(&Entry::Starting { active });
        }
    }

    pub fn deadline(&mut self, now_ms: u64) {
        if self.active() {
            self.write(&Entry::Deadline { now_ms });
        }
    }

    pub fn paint(&mut self, was_ms: u64, now_ms: u64, width: usize, height: usize) {
        if self.active() {
            self.write(&Entry::Paint {
                was_ms,
                now_ms,
                width,
                height,
            });
        }
    }

    pub fn input(&mut self, input: &Input) {
        if !self.active() {
            return;
        }
        let entry = match input {
            Input::Terminal(RawEvent::Event {
                event,
                came_ms,
                read_ms,
            }) => match event {
                TermEvent::Key(key) => Entry::Key {
                    code: RecKeyCode::from_code(key.code),
                    mods: key.modifiers.bits(),
                    came_ms: *came_ms,
                    read_ms: *read_ms,
                },
                TermEvent::Paste(text) => Entry::Paste {
                    text: text.clone(),
                    came_ms: *came_ms,
                    read_ms: *read_ms,
                },
                TermEvent::Resize(width, height) => Entry::Resize {
                    width: *width,
                    height: *height,
                },
                _ => return,
            },
            Input::Terminal(RawEvent::Standstill { now_ms }) => {
                Entry::Standstill { now_ms: *now_ms }
            }
            Input::Terminal(RawEvent::Returned { now_ms }) => Entry::Returned { now_ms: *now_ms },
            Input::File(Said::Rows(found)) => Entry::Rows {
                found: RecFound::from_found(found),
            },
            Input::File(Said::Walked { files, complete }) => Entry::Walked {
                files: files.iter().cloned().collect(),
                complete: *complete,
            },
            Input::File(Said::Looked { name, files }) => Entry::Looked {
                name: name.clone(),
                files: files.clone(),
            },
            Input::Wrote {
                frame_n,
                now_ms,
                top,
                len,
            } => Entry::Wrote {
                frame_n: *frame_n,
                now_ms: *now_ms,
                top: *top,
                len: *len,
            },
            _ => return,
        };
        self.write(&entry);
    }
}
