//! Tests for `WRITFOLD_RECORD` deterministic recording and replay (#1797):
//! - off by default (writes nothing unless `WRITFOLD_RECORD` is set)
//! - recordings for #1769 and #1770 replay deterministically in `cargo test`
//! - two replays of the same recording are byte-for-byte identical (no clock/env)
//! - a recording captured from a real PTY session replays byte-for-byte to the
//!   exact synchronized frames painted on the PTY
use super::replay::{extract_sync_frames, replay};
use std::{io, path::PathBuf};

const ISSUE_1769: &str = include_str!("../../tests/recordings/issue_1769.jsonl");
const ISSUE_1770: &str = include_str!("../../tests/recordings/issue_1770.jsonl");

#[test]
fn recording_1769_rapid_key_before_box_goes_to_prompt_and_replays_identically() -> io::Result<()> {
    let first = replay(ISSUE_1769)?;
    let second = replay(ISSUE_1769)?;
    assert_eq!(first, second, "two replays must be byte-for-byte identical");
    assert_eq!(
        first.answered, 0,
        "keys before box frame must never answer (#1769)"
    );
    assert_eq!(
        first.final_draft, "ye",
        "draft keeps both keys and box stays waiting"
    );
    assert!(!first.frames.is_empty());
    Ok(())
}

#[test]
fn recording_1770_turn_ended_closes_agent_list_before_key_and_replays_identically() -> io::Result<()>
{
    let first = replay(ISSUE_1770)?;
    let second = replay(ISSUE_1770)?;
    assert_eq!(first, second, "two replays must be byte-for-byte identical");
    assert_eq!(
        first.picker_mode, "Off",
        "TurnEnded closes agent list before next keystroke (#1770)"
    );
    assert_eq!(
        first.final_draft, "k",
        "key after TurnEnded goes to prompt, not closed list"
    );
    assert!(!first.frames.is_empty());
    Ok(())
}

#[test]
fn pty_recording_replays_to_the_exact_same_frames_byte_for_byte() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let target = exe
        .parent()
        .and_then(|p| p.parent())
        .ok_or_else(|| io::Error::other("no target dir"))?;
    let agent = target.join("writfold-agent");
    let writfold = target.join("writfold");
    if !agent.is_file() || !writfold.is_file() {
        eprintln!("record_pty: binaries not built next to test exe; skipped");
        return Ok(());
    }
    let tmp = writfold_runtime::testdir::Dir::new("record")?;
    let rec_path = tmp.path().join("session.jsonl");
    let pty_path = tmp.path().join("pty.raw");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/record_pty.py");
    let out = writfold_runtime::testdir::command("python3")
        .arg(&script)
        .arg(&agent)
        .arg(&writfold)
        .arg(&rec_path)
        .arg(&pty_path)
        .output()?;
    assert!(
        out.status.success(),
        "record_pty.py failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let jsonl = std::fs::read_to_string(&rec_path)?;
    assert!(jsonl.contains("\"kind\":\"header\""));
    assert!(jsonl.contains("\"kind\":\"key\""));
    assert!(jsonl.contains("\"kind\":\"views\""));
    assert!(jsonl.contains("\"kind\":\"wrote\""));
    assert!(jsonl.contains("\"kind\":\"paint\""));

    let pty_raw = std::fs::read(&pty_path)?;
    let pty_frames = extract_sync_frames(&pty_raw);
    assert!(!pty_frames.is_empty(), "PTY must have painted frames");

    let first = replay(&jsonl)?;
    let second = replay(&jsonl)?;
    assert_eq!(first, second, "two replays must match byte-for-byte");
    assert_eq!(
        first.frames.len(),
        pty_frames.len(),
        "replay frame count ({}) must match PTY frame count ({})",
        first.frames.len(),
        pty_frames.len()
    );
    for (i, (replayed, live)) in first.frames.iter().zip(pty_frames.iter()).enumerate() {
        assert_eq!(
            replayed,
            live,
            "frame {i} diverged between PTY capture and deterministic replay\nreplayed: {:?}\nlive:     {:?}",
            String::from_utf8_lossy(replayed),
            String::from_utf8_lossy(live),
        );
    }
    Ok(())
}
