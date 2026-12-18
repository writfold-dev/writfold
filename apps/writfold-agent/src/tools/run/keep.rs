//! What a command's output shows (#536): the first `HEAD` and the last
//! `TAIL` bytes of each stream, cut at line boundaries, the middle counted.
//! The failure is at the end, so the end must survive. What is cut is also
//! retained whole up to the retention limit (#534, [`super::super::retain`]);
//! the tail is kept separately so it survives even past that limit. Rows
//! streamed to the view are display-only: the record is the outcome.
use super::super::retain::RETAIN;
use std::collections::VecDeque;
use std::sync::mpsc::SyncSender;

pub const HEAD: usize = 16 * 1024;
pub const TAIL: usize = 48 * 1024;

/// One stream as drained: its first `RETAIN` bytes, its last `TAIL` bytes
/// and how many bytes it had in all.
#[derive(Default)]
pub struct Drained {
    pub first: Vec<u8>,
    pub last: VecDeque<u8>,
    pub total: usize,
}

impl Drained {
    pub fn push(&mut self, bytes: &[u8]) {
        self.total = self.total.saturating_add(bytes.len());
        let room = RETAIN.saturating_sub(self.first.len());
        self.first
            .extend_from_slice(bytes.get(..bytes.len().min(room)).unwrap_or(&[]));
        self.last.extend(bytes);
        let extra = self.last.len().saturating_sub(TAIL);
        self.last.drain(..extra);
    }

    /// Whether the stream is short enough to show whole.
    pub fn fits(&self) -> bool {
        self.total <= HEAD + TAIL
    }

    /// What is shown, and how many bytes are left out of it.
    pub fn shown(&self) -> (String, usize) {
        let last: Vec<u8> = self.last.iter().copied().collect();
        if self.fits() {
            // Everything is in `first` (it holds `RETAIN` > `HEAD + TAIL`).
            return (String::from_utf8_lossy(&self.first).into_owned(), 0);
        }
        // Whole lines only: the head ends after its last newline and the
        // tail starts after its first one.
        let head = self.first.get(..HEAD).unwrap_or(&self.first);
        let head_end = head.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let tail_from = last.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
        let head = head.get(..head_end).unwrap_or(&[]);
        let tail = last.get(tail_from..).unwrap_or(&[]);
        let hidden = self.total.saturating_sub(head.len() + tail.len());
        let text = format!(
            "{}[{hidden} bytes left out here]\n{}",
            String::from_utf8_lossy(head),
            String::from_utf8_lossy(tail)
        );
        (text, hidden)
    }
}

/// Read a stream to its end, and offer what it reads to the view (`rows`:
/// display only, dropped when the view is behind).
pub fn drain(
    mut stream: impl std::io::Read + Send + 'static,
    rows: SyncSender<Vec<u8>>,
) -> std::thread::JoinHandle<Drained> {
    std::thread::spawn(move || {
        let (mut drained, mut chunk) = (Drained::default(), [0_u8; 8192]);
        while let Ok(n) = stream.read(&mut chunk) {
            let Some(read) = chunk.get(..n).filter(|read| !read.is_empty()) else {
                break;
            };
            drained.push(read);
            rows.try_send(read.to_vec()).ok();
        }
        drained
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(count: usize) -> Vec<u8> {
        (0..count)
            .flat_map(|i| format!("line {i:06}\n").into_bytes())
            .collect()
    }

    #[test]
    fn output_within_the_limit_is_shown_whole() {
        let mut drained = Drained::default();
        let text = lines(1000);
        drained.push(&text);
        assert_eq!(
            drained.shown(),
            (String::from_utf8_lossy(&text).into_owned(), 0)
        );
    }

    #[test]
    fn the_end_survives_even_past_the_retention_limit() {
        let text = lines(800_000);
        assert!(text.len() > RETAIN);
        let mut drained = Drained::default();
        for part in text.chunks(7_777) {
            drained.push(part);
        }
        let (shown, hidden) = drained.shown();
        assert!(shown.starts_with("line 000000\n"));
        assert!(
            shown.ends_with("line 799999\n"),
            "the failure at the end is gone"
        );
        assert!(hidden > 0 && shown.contains("bytes left out here"));
        for row in shown.lines().filter(|row| !row.starts_with('[')) {
            assert!(
                row.len() == 11 && row.starts_with("line "),
                "cut row: {row:?}"
            );
        }
        assert!(shown.len() <= HEAD + TAIL + 64);
    }

    #[test]
    fn chunking_does_not_change_what_is_shown() {
        let text = lines(30_000);
        let mut whole = Drained::default();
        whole.push(&text);
        let mut pieces = Drained::default();
        for part in text.chunks(1) {
            pieces.push(part);
        }
        assert_eq!(pieces.shown(), whole.shown());
    }
}
