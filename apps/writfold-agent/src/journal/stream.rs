//! One read-only streaming journal reader (#1406): yields past lines on disk,
//! then `StreamItem::Live`, then each newly appended complete line as it
//! arrives. Used by `wait`, `show`, and `agents`.
use super::Refused;
use super::decode::{self, DecodeError, Line};
use super::stamp::{self, Build};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_harness::{event::Event, id::CallId, tool::ResultClass};

/// One item yielded by [`StreamReader`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamItem {
    /// One decoded journal line with its 1-based line number and envelope metadata.
    Line {
        line_number: usize,
        seq: Option<u64>,
        at: Option<u64>,
        class: Option<ResultClass>,
        line: Box<Line>,
    },
    /// An unknown optional line kind skipped by this reader.
    Skipped {
        line_number: usize,
        seq: Option<u64>,
        kind: String,
    },
    /// A non-consecutive `seq` jump was observed before the following line.
    Gap { expected: u64, got: u64 },
    /// Boundary between lines present when opened and live appends after it.
    Live,
}

/// Incremental, lock-free streaming reader over one journal file.
pub struct StreamReader {
    path: PathBuf,
    offset: u64,
    line_number: usize,
    last_seq: Option<u64>,
    emitted_live: bool,
    skipped_unknown: usize,
    contract: Option<u64>,
    builds: Vec<Option<Build>>,
    chunks: BTreeMap<CallId, String>,
}

impl StreamReader {
    /// Open `path` for streaming reads (read-only, takes no lock).
    pub fn open(path: &Path) -> Result<Self, Refused> {
        if !path.exists() {
            return Err(Refused::Unreadable(format!(
                "no such journal: {}",
                path.display()
            )));
        }
        Ok(Self {
            path: path.to_path_buf(),
            offset: 0,
            line_number: 0,
            last_seq: None,
            emitted_live: false,
            skipped_unknown: 0,
            contract: None,
            builds: Vec::new(),
            chunks: BTreeMap::new(),
        })
    }

    /// Number of unknown optional lines skipped so far.
    pub fn skipped_unknown(&self) -> usize {
        self.skipped_unknown
    }

    /// Latest contract version stamped on `session_start` / `resumed`, if any.
    pub fn contract(&self) -> Option<u64> {
        self.contract
    }

    /// Build stamps seen on `session_start` / `resumed` lines so far.
    pub fn builds(&self) -> &[Option<Build>] {
        &self.builds
    }

    /// Read all complete lines currently on disk, followed by `StreamItem::Live`.
    pub fn read_past(&mut self) -> Result<Vec<StreamItem>, Refused> {
        let mut items = self.poll()?;
        if !self.emitted_live {
            self.emitted_live = true;
            items.push(StreamItem::Live);
        }
        Ok(items)
    }

    /// Poll for any newly appended complete lines since the last read.
    pub fn poll(&mut self) -> Result<Vec<StreamItem>, Refused> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(why) if why.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(why) => return Err(Refused::Unreadable(why.to_string())),
        };
        let len = file
            .metadata()
            .map_err(|why| Refused::Unreadable(why.to_string()))?
            .len();
        if len <= self.offset {
            return Ok(Vec::new());
        }
        file.seek(SeekFrom::Start(self.offset))
            .map_err(|why| Refused::Unreadable(why.to_string()))?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)
            .map_err(|why| Refused::Unreadable(why.to_string()))?;
        let whole = buf
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |last| last.saturating_add(1));
        if whole == 0 {
            return Ok(Vec::new());
        }
        self.offset = self
            .offset
            .saturating_add(u64::try_from(whole).unwrap_or(u64::MAX));
        let mut out = Vec::new();
        for raw in buf[..whole].split_inclusive(|byte| *byte == b'\n') {
            self.decode_one(raw, &mut out)?;
        }
        Ok(out)
    }

    /// Yield all past lines, then `StreamItem::Live`, then poll every `interval`
    /// for new lines. Passes `Some(item)` for each stream item and `None` on
    /// each idle boundary between polls; stops when `on_step` returns `Break`.
    pub fn follow(
        &mut self,
        interval: Duration,
        mut on_step: impl FnMut(Option<StreamItem>) -> ControlFlow<()>,
    ) -> Result<(), Refused> {
        for item in self.read_past()? {
            if on_step(Some(item)).is_break() {
                return Ok(());
            }
        }
        loop {
            for item in self.poll()? {
                if on_step(Some(item)).is_break() {
                    return Ok(());
                }
            }
            if on_step(None).is_break() {
                return Ok(());
            }
            std::thread::sleep(interval);
        }
    }

    fn decode_one(&mut self, raw: &[u8], out: &mut Vec<StreamItem>) -> Result<(), Refused> {
        self.line_number = self.line_number.saturating_add(1);
        let text = std::str::from_utf8(raw)
            .map_err(|why| Refused::Damaged(self.line_number, why.to_string()))?;
        let trimmed = text.trim_end_matches('\n');
        if let Some(build) = stamp::on_line(raw) {
            self.builds.push(build);
        }
        let parsed =
            decode::line_with_chunks(trimmed, &mut self.chunks).map_err(|err| match err {
                DecodeError::Damaged(why) => Refused::Damaged(self.line_number, why),
                DecodeError::MustUnderstand { kind, required } => Refused::RequiresContract {
                    line: self.line_number,
                    required,
                    kind,
                },
            })?;
        if let Some(c) = parsed.meta.contract {
            self.contract = Some(c);
        }
        if let Some(seq) = parsed.meta.seq {
            if let Some(prev) = self.last_seq {
                let expected = prev.saturating_add(1);
                if seq != expected {
                    out.push(StreamItem::Gap { expected, got: seq });
                }
            }
            self.last_seq = Some(seq);
        }
        if let Line::Applied(Event::ToolOutput { call, chunk }) = &parsed.line {
            self.chunks.entry(*call).or_default().push_str(chunk);
        }
        if let Line::Unknown { kind } = parsed.line {
            self.skipped_unknown = self.skipped_unknown.saturating_add(1);
            out.push(StreamItem::Skipped {
                line_number: self.line_number,
                seq: parsed.meta.seq,
                kind,
            });
            return Ok(());
        }
        out.push(StreamItem::Line {
            line_number: self.line_number,
            seq: parsed.meta.seq,
            at: parsed.meta.at,
            class: parsed.meta.class,
            line: Box::new(parsed.line),
        });
        Ok(())
    }
}
