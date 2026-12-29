//! What a commit says, and the stream `git fast-import` builds it from.
use super::note::{Note, State};
use super::steps::Operator;

/// What is committed of one note.
pub(super) struct Plan<'a> {
    pub(super) note: &'a Note,
    pub(super) state: State,
    /// The published files that `HEAD` does not hold yet, with their blobs.
    pub(super) files: Vec<(String, String, u32)>,
    /// `(published, planned)` where the plan was cut.
    pub(super) part: Option<(usize, usize)>,
}

impl Plan<'_> {
    pub(super) fn subject(&self) -> String {
        let cut = self.part.map_or_else(String::new, |(n, of)| {
            format!(" (part: {n} of {of} files of an unfinished write)")
        });
        let words = format!("kb: {} {}", self.note.verb, self.note.subject);
        format!("{}{cut}", words.trim_end())
    }

    fn message(&self) -> String {
        let mut message = format!("{}\n\nWritfold-Verb: {}\n", self.subject(), self.note.verb);
        for (key, value) in [("Run", &self.note.run), ("Session", &self.note.session)] {
            if let Some(value) = value {
                message.push_str(&format!("Writfold-{key}: {value}\n"));
            }
        }
        if let Some((n, of)) = self.part {
            message.push_str(&format!("Writfold-Part: {n}/{of}\n"));
        }
        if self.state == State::Recovered {
            message.push_str("Writfold-Recovered: true\n");
        }
        message
    }

    pub(super) fn stream(&self, operator: &Operator, tip: Option<&str>) -> Vec<u8> {
        let message = self.message();
        let mut out = format!(
            "commit refs/writfold/pending/{}\nmark :1\nauthor {}\ncommitter {}\ndata {}\n{message}",
            self.note.id,
            operator.author,
            operator.committer,
            message.len(),
        );
        if let Some(tip) = tip {
            out.push_str(&format!("from {tip}\n"));
        }
        for (path, blob, mode) in &self.files {
            if *mode == 0 {
                out.push_str(&format!("D {path}\n"));
            } else {
                out.push_str(&format!("M {mode:o} {blob} {path}\n"));
            }
        }
        out.push_str("\nget-mark :1\ndone\n");
        out.into_bytes()
    }
}
