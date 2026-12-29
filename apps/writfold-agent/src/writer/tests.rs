//! Tests for the dedicated frame writer thread (#1794):
//! - unchanged frames write 0 bytes (inline and full screen)
//! - skipped frames diff against what the terminal actually holds, never go back
//! - one-shot outputs (commit rows, bell, OSC 52 copy) are joined, never dropped
//! - stateful outputs (title, mouse) are replaced
//! - lend pause/resume handshake completes synchronously
//! - source-level wiring check: no live-session terminal writes outside writer/terminal
use super::*;
use crate::theme::Depth;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use writfold_harness_view::line::Tone;

struct Gate {
    blocked: Mutex<bool>,
    in_write: Mutex<bool>,
    cond: Condvar,
}

impl Gate {
    fn new(blocked: bool) -> Arc<Self> {
        Arc::new(Gate {
            blocked: Mutex::new(blocked),
            in_write: Mutex::new(false),
            cond: Condvar::new(),
        })
    }

    fn wait_until_blocked_in_write(&self) {
        let mut inside = self.in_write.lock().unwrap_or_else(PoisonError::into_inner);
        while !*inside {
            inside = self
                .cond
                .wait(inside)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn release(&self) {
        let mut b = self.blocked.lock().unwrap_or_else(PoisonError::into_inner);
        *b = false;
        self.cond.notify_all();
    }
}

struct SharedSink {
    bytes: Arc<Mutex<Vec<u8>>>,
    gate: Option<Arc<Gate>>,
}

impl Write for SharedSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(gate) = &self.gate {
            {
                let mut inside = gate.in_write.lock().unwrap_or_else(PoisonError::into_inner);
                *inside = true;
                gate.cond.notify_all();
            }
            let mut b = gate.blocked.lock().unwrap_or_else(PoisonError::into_inner);
            while *b {
                b = gate.cond.wait(b).unwrap_or_else(PoisonError::into_inner);
            }
        }
        let mut out = self.bytes.lock().unwrap_or_else(PoisonError::into_inner);
        out.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn line(text: &str) -> Line {
    Line::new(Tone::Plain, text)
}

fn inline_frame(commit: &[&str], live: &[&str], cursor: Option<(usize, usize)>) -> Frame {
    Frame {
        commit: commit.iter().map(|s| line(s)).collect(),
        live: live.iter().map(|s| line(s)).collect(),
        fixed: 1,
        cursor,
    }
}

fn init(full: bool) -> Init {
    Init {
        full,
        moves: true,
        width: 80,
        height: 24,
        cursor_row: Some(0),
    }
}

#[test]
fn unchanged_frames_write_zero_bytes_inline_and_full() -> io::Result<()> {
    let mut inline = Inline::new(Vec::new());
    inline.set_width(80);
    inline.paint(inline_frame(&[], &["prompt"], Some((0, 2))))?;
    assert!(inline.last_bytes > 0);
    inline.paint(inline_frame(&[], &["prompt"], Some((0, 2))))?;
    assert_eq!(
        inline.last_bytes, 0,
        "unchanged inline frame must write 0 bytes"
    );

    let mut full = Inline::new(Vec::new());
    full.set_width(80);
    full.go_full(10)?;
    full.paint(inline_frame(&[], &["prompt"], Some((0, 2))))?;
    assert!(full.last_bytes > 0);
    full.paint(inline_frame(&[], &["prompt"], Some((0, 2))))?;
    assert_eq!(
        full.last_bytes, 0,
        "unchanged full frame must write 0 bytes"
    );
    Ok(())
}

#[test]
fn writer_skips_untaken_frames_joins_oneshots_and_reports_monotonic_wrote() -> io::Result<()> {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let gate = Gate::new(true);
    let queue = Queue::new(32);
    let writer = Writer::spawn(
        SharedSink {
            bytes: Arc::clone(&bytes),
            gate: Some(Arc::clone(&gate)),
        },
        Theme::new(Depth::True, false),
        init(false),
        queue.clone(),
        Instant::now(),
    )?;

    // Frame 1 blocks inside the writer's sink write.
    writer.inline_frame(1, inline_frame(&["row-1"], &["live-1"], Some((0, 1))));
    gate.wait_until_blocked_in_write();

    // While stalled, submit frames 2, 3, 4 with scrollback commits, 2 bells,
    // 2 clipboard copies, and 3 titles: commits and copies must join, bell
    // rings once, and frame 4 replaces frames 2 and 3 without blocking owner.
    writer.inline_frame(2, inline_frame(&["row-2"], &["live-2"], Some((0, 2))));
    writer.ring_bell();
    writer.copy("\x1b]52;c;QQ==\x07".to_owned());
    writer.set_title("title-old".to_owned());
    writer.inline_frame(3, inline_frame(&["row-3"], &["live-3"], Some((0, 3))));
    writer.ring_bell();
    writer.copy("\x1b]52;c;Qg==\x07".to_owned());
    writer.set_title("title-new".to_owned());
    writer.inline_frame(4, inline_frame(&["row-4"], &["live-4"], Some((0, 4))));

    gate.release();
    writer.finish()?;

    let mut wrote_ns = Vec::new();
    while let crate::queue::Taken::Item(Input::Wrote { frame_n, .. }) =
        queue.recv_timeout(Duration::from_millis(50))
    {
        wrote_ns.push(frame_n);
    }
    assert_eq!(
        wrote_ns,
        vec![1, 4],
        "frame 2 and 3 skipped, never went back"
    );

    let text =
        String::from_utf8_lossy(&bytes.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
    // Every scrollback commit row arrived in exact order.
    let p1 = text.find("row-1");
    let p2 = text.find("row-2");
    let p3 = text.find("row-3");
    let p4 = text.find("row-4");
    assert!(
        p1.is_some() && p1 < p2 && p2 < p3 && p3 < p4,
        "commits joined in order: {text:?}"
    );
    // Skipped live frames 2 and 3 were never written; final live-4 was written.
    assert!(!text.contains("live-2") && !text.contains("live-3"));
    assert!(text.contains("live-4"));
    // Both clipboard copies kept; only latest title written; bell rang once.
    assert!(text.contains("\x1b]52;c;QQ==\x07"));
    assert!(text.contains("\x1b]52;c;Qg==\x07"));
    assert!(!text.contains("title-old"));
    assert!(text.contains("\x1b]2;title-new\x07"));
    // Count standalone BEL bytes (excluding OSC terminators `\x07` after title/OSC52).
    let stripped = text
        .replace("\x1b]2;title-new\x07", "")
        .replace("\x1b]52;c;QQ==\x07", "")
        .replace("\x1b]52;c;Qg==\x07", "");
    assert_eq!(
        stripped.matches('\x07').count(),
        1,
        "bell must ring exactly once"
    );
    Ok(())
}

#[test]
fn pause_and_resume_handshake_flushes_lend_sequences() -> io::Result<()> {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let queue = Queue::new(16);
    let writer = Writer::spawn(
        SharedSink {
            bytes: Arc::clone(&bytes),
            gate: None,
        },
        Theme::new(Depth::True, false),
        init(false),
        queue,
        Instant::now(),
    )?;
    writer.pause_with(vec!["PRE-LEND".to_owned()]);
    {
        let text = String::from_utf8_lossy(&bytes.lock().unwrap_or_else(PoisonError::into_inner))
            .into_owned();
        assert!(text.contains("PRE-LEND"));
    }
    writer.resume_with(vec!["POST-LEND".to_owned()]);
    writer.finish()?;
    let text =
        String::from_utf8_lossy(&bytes.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
    assert!(text.contains("POST-LEND"));
    Ok(())
}

/// Source-level wiring check (#1794): no live-session interface module writes
/// directly to `stdout`; only `writer.rs` (on the writer thread), `terminal.rs`
/// (enter/leave/panic restore), and `live/play.rs` (moving stdout into
/// `Writer::spawn` and post-`term.leave()` summary lines) touch stdout.
#[test]
fn no_live_session_terminal_writes_outside_writer() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let checked_dirs = ["present", "edge", "inline", "full"];
    for dir in checked_dirs {
        let mut stack = vec![root.join(dir)];
        let single = root.join(format!("{dir}.rs"));
        if single.exists() {
            stack.push(single);
        }
        while let Some(path) = stack.pop() {
            if path.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&path) {
                    for entry in entries.flatten() {
                        stack.push(entry.path());
                    }
                }
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.contains("test") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap_or_default();
            let prod = src.split("#[cfg(test)]").next().unwrap_or(&src);
            assert!(
                !prod.contains("io::stdout") && !prod.contains("std::io::stdout"),
                "live-session module {} must not write to stdout directly (#1794)",
                path.display()
            );
        }
    }
    let play = std::fs::read_to_string(root.join("live/play.rs")).unwrap_or_default();
    let compact: String = play.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        !compact.contains("Inline::with_theme(io::stdout()"),
        "live/play.rs must pass io::stdout() to Writer::spawn, not Inline on the owner thread"
    );
    assert!(
        compact.contains("Writer::spawn(io::stdout(),"),
        "live/play.rs must own stdout on the dedicated writer thread"
    );
}

/// End-to-end `Present` + `Writer` check (#1794): when a turn closes blocks
/// and raises a question after `AWAY_MS` while the writer sink is stalled,
/// draining afterwards delivers every scrollback row and rings the bell once,
/// and `Input::Wrote` never marks `FrameClock` dirty (`FramesHaveCauses`).
#[test]
fn present_with_stalled_writer_keeps_scrollback_rings_bell_once_and_wrote_is_quiet()
-> io::Result<()> {
    use crate::present::{Present, Size};
    use writfold_harness::{event::View, id::AgentId, turn::Ended};
    use writfold_harness_view::{clock::Cause, presence::Bell, status::Fields};

    let bytes = Arc::new(Mutex::new(Vec::new()));
    let gate = Gate::new(true);
    let queue = Queue::new(32);
    let sink = SharedSink {
        bytes: Arc::clone(&bytes),
        gate: Some(Arc::clone(&gate)),
    };
    let writer = Writer::spawn(
        sink,
        Theme::new(Depth::True, false),
        init(false),
        queue.clone(),
        Instant::now(),
    )?;
    let mut present = Present::new(Fields::default(), crate::theme::cells);
    present.how.bell = Bell::All;
    present.writer = Some(writer);
    let (mut shadow, mut scene) = (Inline::new(io::sink()), crate::load::agents());
    let size = Size {
        width: 80,
        height: 24,
    };

    scene.apply(&View::AgentStatus {
        agent: AgentId::MAIN,
        status: "thinking".into(),
    });
    scene.apply(&View::Text {
        agent: AgentId::MAIN,
        text: "FIRST-BLOCK".into(),
    });
    present.clock.mark(Cause::Input);
    present.paint(100, &mut shadow, &scene, size)?;
    gate.wait_until_blocked_in_write();

    scene.apply(&View::TurnEnded {
        agent: AgentId::MAIN,
        how: Ended::Interrupted,
    });
    present.clock.mark(Cause::Stream);
    present.paint(65_000, &mut shadow, &scene, size)?;

    gate.release();
    let mut wrote = Vec::new();
    while let crate::queue::Taken::Item(item) = queue.recv_timeout(Duration::from_millis(100)) {
        if let Input::Wrote { frame_n, .. } = item {
            wrote.push(frame_n);
            let was_due = present.clock.due(66_100);
            present.input(item, &mut shadow, &scene, size)?;
            assert_eq!(present.clock.due(66_100), was_due, "FramesHaveCauses");
        }
    }
    present.finish_writer()?;
    assert!(!wrote.is_empty());
    let raw =
        String::from_utf8_lossy(&bytes.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
    assert!(raw.contains("FIRST-BLOCK"));
    let bells = raw
        .split("\x1b]")
        .enumerate()
        .map(|(i, p)| {
            if i == 0 {
                p
            } else {
                p.split_once('\x07').map_or("", |(_, r)| r)
            }
        })
        .map(|p| p.matches('\x07').count())
        .sum::<usize>();
    assert_eq!(bells, 1, "bell rang once");
    Ok(())
}
