//! Server-sent events, as the provider documents them: lines of `field:
//! value`, a blank line ends a frame. The parser is incremental and works
//! on bytes, so a chunk may end anywhere, inside a UTF-8 letter or between
//! the CR and the LF of a line end. Parsing only; tested with fixtures.

/// One dispatched frame.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Frame {
    pub event: String,
    pub data: String,
}

/// A frame being built, and the bytes of a line not yet ended.
#[derive(Debug, Default)]
pub struct Sse {
    line: Vec<u8>,
    frame: Frame,
    has_data: bool,
}

impl Sse {
    /// Give the next bytes of the stream; the frames they complete.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Frame> {
        let mut done = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                let line = std::mem::take(&mut self.line);
                self.field(&String::from_utf8_lossy(&line), &mut done);
            } else {
                self.line.push(byte);
            }
        }
        done
    }

    /// Whether the stream stopped inside a line or a frame. A frame that
    /// was not ended by its blank line is never dispatched.
    pub fn unfinished(&self) -> bool {
        !self.line.is_empty() || self.has_data
    }

    fn field(&mut self, line: &str, done: &mut Vec<Frame>) {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            if self.has_data {
                done.push(std::mem::take(&mut self.frame));
            }
            self.frame = Frame::default();
            self.has_data = false;
            return;
        }
        // A line that starts with a colon is a comment (a keep-alive).
        if line.starts_with(':') {
            return;
        }
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match name {
            "event" => self.frame.event = value.to_owned(),
            "data" => {
                if self.has_data {
                    self.frame.data.push('\n');
                }
                self.frame.data.push_str(value);
                self.has_data = true;
            }
            // `id` and `retry` mean nothing to a stream that is never resumed.
            _ => {}
        }
    }
}
