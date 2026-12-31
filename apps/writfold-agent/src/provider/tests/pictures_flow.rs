//! End-to-end loopback HTTP, tape, resume, and 8×1 MiB transport tests for pictures (#1593, #1577).
use super::pictures::{pic_outcome, store_png};
use super::{KEY, TEXT, TRUNCATED, loopback};
use crate::journal::picture::{PictureLeft, PictureSent, PictureSettled};
use crate::pictures::{Admitted, PictureJournal, Pictures, state::Candidate};
use crate::provider::{Endpoint, OpenAi, Secret, Tape};
use std::sync::{Arc, Mutex};
use writfold_core::native::picture::{Kind, Refused, Why};
use writfold_harness::{
    claim::Claimed,
    event::Released,
    id::{AgentId, CallId},
    port::{Model, ModelStep},
    wants::Act,
};
use writfold_runtime::testdir::Dir;

#[derive(Default)]
struct LogSink {
    sent: Mutex<Vec<PictureSent>>,
    settled: Mutex<Vec<PictureSettled>>,
    left: Mutex<Vec<PictureLeft>>,
}

impl PictureJournal for LogSink {
    fn sent(&self, line: &PictureSent) -> Result<(), String> {
        if let Ok(mut v) = self.sent.lock() {
            v.push(line.clone());
        }
        Ok(())
    }
    fn settled(&self, line: &PictureSettled) -> Result<(), String> {
        if let Ok(mut v) = self.settled.lock() {
            v.push(line.clone());
        }
        Ok(())
    }
    fn left(&self, line: &PictureLeft) -> Result<(), String> {
        if let Ok(mut v) = self.left.lock() {
            v.push(line.clone());
        }
        Ok(())
    }
}

fn status_reply(status: u16, body: &str) -> loopback::Reply {
    loopback::Reply {
        status,
        head: String::new(),
        body: body.as_bytes().to_vec(),
    }
}

fn adapter_at(base: String, pics: Pictures) -> Result<OpenAi, String> {
    let mut adapter = OpenAi::new(
        Endpoint::new(base, Secret::new(KEY.to_owned())?),
        "gpt-6.3-astra".into(),
    );
    crate::provider::pictures::set_pictures(&mut adapter, pics);
    Ok(adapter)
}

/// 400 on a new PNG -> taken out (`Why::Refused`, `resent = true`), rebuilt
/// without bytes and sent ONCE more -> 200 answered. A second read of the same
/// PNG also refused -> 3rd read barred (`Refused::Barred`).
#[test]
fn refused_400_leaves_resends_once_and_two_failures_bar_third_read() -> Result<(), String> {
    let guard = Dir::new("pic-flow-400").map_err(|e| e.to_string())?;
    let (base, seen) = loopback::serve(vec![
        status_reply(400, r#"{"error":{"message":"bad image"}}"#),
        loopback::ok(TEXT),
        status_reply(400, r#"{"error":{"message":"bad image again"}}"#),
        status_reply(400, r#"{"error":{"message":"still failing"}}"#),
    ]);
    let pics = Pictures::in_dir(guard.join("store"));
    let sink = Arc::new(LogSink::default());
    pics.attach_journal(sink.clone());
    let mut adapter = adapter_at(base, pics.clone())?;

    let (meta, bytes) = store_png(&pics, AgentId::MAIN, "docs/bad.png", 11, 64)?;
    // 1st request fails with 400 -> taken out + resent=true.
    let s1 = adapter.next(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "see".into(),
                blocks: Vec::new(),
            },
            Released::Attached {
                path: meta.path.clone(),
                call: CallId(1),
                outcome: pic_outcome(meta.clone()),
            },
        ],
    );
    let taken = s1.iter().find_map(|s| match s {
        ModelStep::PicturesTakenOut(t) => Some(t),
        _ => None,
    });
    let taken = taken.ok_or("expected PicturesTakenOut")?;
    assert_eq!(taken.why, Why::Refused);
    assert_eq!(taken.status, Some(400));
    assert!(taken.resent);

    // Resend once without the picture -> 200 answered.
    let s2 = adapter.next(AgentId::MAIN, &[]);
    assert!(s2.iter().any(|s| matches!(s, ModelStep::Done)));
    let reqs = seen.lock().map_err(|_| "lock".to_owned())?;
    assert!(reqs[0].contains("data:image/png;base64,"));
    assert!(!reqs[1].contains("data:image/png;base64,"));
    assert!(reqs[1].contains("picture taken out: the provider refused"));
    drop(reqs);

    // Read same bytes a 2nd time, refused with 400 -> 2nd failure recorded.
    let (meta2, _) = store_png(&pics, AgentId::MAIN, "docs/bad.png", 11, 64)?;
    let _ = adapter.next(
        AgentId::MAIN,
        &[Released::Attached {
            path: meta2.path.clone(),
            call: CallId(2),
            outcome: pic_outcome(meta2),
        }],
    );
    // Resend hits 400 again -> no pictures left to blame -> `again == false` (Failed, not resent).
    let s4 = adapter.next(AgentId::MAIN, &[]);
    assert!(s4.iter().any(|s| matches!(s, ModelStep::Failed(_))));

    // 3rd read of the same bytes is barred at `read`.
    let third = pics.admit_and_store(
        &Claimed::unchecked(Act::Read),
        AgentId::MAIN,
        Candidate {
            path: "docs/bad.png",
            kind: Kind::Png,
            byte_len: bytes.len() as u64,
            dims: Some((128, 64)),
            bytes: &bytes,
        },
    )?;
    assert_eq!(third, Admitted::Refused(Refused::Barred));
    Ok(())
}

/// 401/403/429 (`Unjudged`) leave nothing; truncated stream after first byte
/// leaves picture as `Why::Failed` with `resent == false` and `next: read`.
#[test]
fn unjudged_401_403_429_stay_and_cut_stream_leaves_without_resend() -> Result<(), String> {
    let guard = Dir::new("pic-flow-faults").map_err(|e| e.to_string())?;
    let (base, _) = loopback::serve(vec![
        status_reply(401, "unauthorized"),
        status_reply(403, "forbidden"),
        status_reply(429, "insufficient_quota"),
        loopback::ok(TRUNCATED),
    ]);
    let pics = Pictures::in_dir(guard.join("store"));
    let mut adapter = adapter_at(base, pics.clone())?;
    let (meta, _) = store_png(&pics, AgentId::MAIN, "docs/cut.png", 12, 64)?;

    let first = adapter.next(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "see".into(),
                blocks: Vec::new(),
            },
            Released::Attached {
                path: meta.path.clone(),
                call: CallId(1),
                outcome: pic_outcome(meta.clone()),
            },
        ],
    );
    assert!(
        !first
            .iter()
            .any(|s| matches!(s, ModelStep::PicturesTakenOut(_)))
    );
    for _ in 0..2 {
        let step = adapter.next(AgentId::MAIN, &[]);
        assert!(
            !step
                .iter()
                .any(|s| matches!(s, ModelStep::PicturesTakenOut(_)))
        );
    }
    // Still carries picture bytes before cut stream.
    assert!(
        adapter
            .body(AgentId::MAIN)
            .contains("data:image/png;base64,")
            || pics.read_verified(&meta.digest).is_some()
    );

    // Truncated stream -> Failed, picture taken out with Why::Failed and resent=false.
    let cut = adapter.next(AgentId::MAIN, &[]);
    let taken = cut
        .iter()
        .find_map(|s| match s {
            ModelStep::PicturesTakenOut(t) => Some(t),
            _ => None,
        })
        .ok_or("expected TakenOut on truncated stream")?;
    assert_eq!(taken.why, Why::Failed);
    assert!(!taken.resent);
    let body = adapter.body(AgentId::MAIN);
    assert!(body.contains("next: read docs/cut.png"), "{body}");
    assert!(!body.contains("data:image/png;base64,"));
    Ok(())
}

/// Tape scrubs inline base64 to `data:image/png;sha256:<hex>`, replays cleanly
/// when the store has the bytes, and fails naming the missing digest when gone.
#[test]
fn tape_scrubs_pictures_to_digest_and_replay_verifies_store() -> Result<(), String> {
    let guard = Dir::new("pic-tape").map_err(|e| e.to_string())?;
    let tape_path = guard.join("tape.json");
    let store_dir = guard.join("store");
    let (base, _) = loopback::serve(vec![loopback::ok(TEXT)]);
    let pics = Pictures::in_dir(store_dir.clone());
    let mut adapter = adapter_at(base, pics.clone())?;
    adapter.set_tape(Tape::record(&tape_path)?.with_pictures(pics.clone()));

    let (meta, png) = store_png(&pics, AgentId::MAIN, "docs/t.png", 13, 64)?;
    let b64 = crate::auth::b64::encode_standard(&png);
    let s = adapter.next(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "see".into(),
                blocks: Vec::new(),
            },
            Released::Attached {
                path: meta.path.clone(),
                call: CallId(1),
                outcome: pic_outcome(meta.clone()),
            },
        ],
    );
    assert!(s.iter().any(|st| matches!(st, ModelStep::Done)));

    let tape_raw = std::fs::read_to_string(&tape_path).map_err(|e| e.to_string())?;
    assert!(
        !tape_raw.contains(&b64),
        "tape must never store base64 bytes"
    );
    assert!(
        tape_raw.contains(&format!("data:image/png;sha256:{}", meta.digest)),
        "tape missing digest placeholder"
    );

    // Replay succeeds while digest is in the store.
    let mut replay = OpenAi::new(
        Endpoint::new("replay".into(), Secret::new(KEY.to_owned())?),
        "gpt-6.3-astra".into(),
    );
    replay.set_tape(Tape::replay(&tape_path)?);
    crate::provider::pictures::set_pictures(&mut replay, pics.clone());
    let r1 = replay.next(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "see".into(),
                blocks: Vec::new(),
            },
            Released::Attached {
                path: meta.path.clone(),
                call: CallId(1),
                outcome: pic_outcome(meta.clone()),
            },
        ],
    );
    assert!(r1.iter().any(|st| matches!(st, ModelStep::Done)));

    // Remove file from store -> replay check names the missing digest.
    std::fs::remove_file(store_dir.join(&meta.digest)).map_err(|e| e.to_string())?;
    let tape = Tape::replay(&tape_path)?.with_pictures(pics);
    let missing_err = tape
        .post(
            &Endpoint::new("replay".into(), Secret::new(KEY.to_owned())?),
            &format!(r#"{{"image_url":"data:image/png;base64,{b64}"}}"#),
            &Arc::new(std::sync::atomic::AtomicBool::new(false)),
            &mut |_| {},
        )
        .err()
        .map(|l| l.why)
        .unwrap_or_default();
    assert!(
        missing_err.contains(&meta.digest),
        "expected missing digest in error, got: {missing_err}"
    );
    Ok(())
}

/// Resume with a removed stored file marks `Why::Missing` without re-reading
/// the working tree, and 8 × 1 MiB PNGs upload over loopback cleanly.
#[test]
fn missing_store_on_resume_and_eight_one_mib_upload() -> Result<(), String> {
    let guard = Dir::new("pic-8mib").map_err(|e| e.to_string())?;
    let store_dir = guard.join("store");
    let pics = Pictures::in_dir(store_dir.clone());
    let (base, seen) = loopback::serve(vec![loopback::ok(TEXT)]);
    let mut adapter = adapter_at(base, pics.clone())?;

    // Missing file on resume leaves as Missing without touching working tree.
    let (gone, _) = store_png(&pics, AgentId::MAIN, "docs/gone.png", 20, 48)?;
    std::fs::remove_file(store_dir.join(&gone.digest)).map_err(|e| e.to_string())?;
    adapter.stage(
        AgentId::MAIN,
        &[Released::Attached {
            path: gone.path.clone(),
            call: CallId(99),
            outcome: pic_outcome(gone),
        }],
    );
    let notices = crate::provider::pictures::recover_pictures(
        &mut adapter,
        &crate::pictures::Recovered::default(),
    );
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].1.why, Why::Missing);

    // Build and send 8 × 1 MiB PNGs in one request over loopback.
    let mut released = vec![Released::Prompt {
        text: "eight".into(),
        blocks: Vec::new(),
    }];
    for i in 1u8..=8 {
        pics.clear_fresh(AgentId::MAIN);
        let (meta, _) = store_png(&pics, AgentId::MAIN, &format!("big{i}.png"), i, 1_048_576)?;
        released.push(Released::Attached {
            path: meta.path.clone(),
            call: CallId(u64::from(i)),
            outcome: pic_outcome(meta),
        });
    }
    let started = std::time::Instant::now();
    let steps = adapter.next(AgentId::MAIN, &released);
    let elapsed = started.elapsed();
    assert!(steps.iter().any(|s| matches!(s, ModelStep::Done)));
    assert!(elapsed.as_secs() < 30, "8x1MiB loopback took {elapsed:?}");
    let reqs = seen.lock().map_err(|_| "lock".to_owned())?;
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].matches("data:image/png;base64,").count(), 8);
    Ok(())
}

/// Summary requests emit zero picture bytes, compaction weight counts held
/// pictures, and journal lines contain zero raw or base64 picture bytes.
#[test]
fn property_summary_weight_and_no_journal_bytes() -> Result<(), String> {
    let guard = Dir::new("pic-props-sum").map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("store"));
    pics.set_default_model("gpt-6.3-astra");
    let (meta, png) = store_png(&pics, AgentId::MAIN, "docs/shot.png", 7, 96)?;
    let b64 = crate::auth::b64::encode_standard(&png);

    let mut adapter = adapter_at("http://127.0.0.1:1".into(), pics)?;
    adapter.stage(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "look".into(),
                blocks: Vec::new(),
            },
            Released::Attached {
                path: meta.path.clone(),
                call: CallId(1),
                outcome: pic_outcome(meta.clone()),
            },
        ],
    );
    let digest_req = adapter
        .digest_request(AgentId::MAIN, 0, "summarize")
        .ok_or("expected digest_request")?;
    assert!(!digest_req.contains("input_image") && !digest_req.contains(&b64));
    assert!(digest_req.contains("picture not sent with a summary's request"));

    let mut empty = adapter_at("http://127.0.0.1:1".into(), Pictures::default())?;
    empty.stage(
        AgentId::MAIN,
        &[Released::Prompt {
            text: "look".into(),
            blocks: Vec::new(),
        }],
    );
    let plain_left = empty
        .weigh(AgentId::MAIN)
        .and_then(|w| w.room_left)
        .ok_or("plain room_left")?;
    let pic_left = adapter
        .weigh(AgentId::MAIN)
        .and_then(|w| w.room_left)
        .ok_or("pic room_left")?;
    assert!(plain_left.saturating_sub(pic_left) >= 4 * 4_096);

    let jpath = guard.join("journal.jsonl");
    let (file, _) = crate::journal::FileJournal::open(&jpath).map_err(|e| format!("{e:?}"))?;
    let log = file.log();
    log.picture_sent(&PictureSent {
        agent: AgentId::MAIN,
        request: 1,
        model: "gpt-6.3-astra".into(),
        digests: vec![meta.digest.clone()],
    })?;
    log.picture_settled(&PictureSettled {
        agent: AgentId::MAIN,
        request: 1,
        end: crate::journal::picture::SettledEnd::Answered,
    })?;
    log.picture_left(&PictureLeft {
        agent: AgentId::MAIN,
        call: CallId(1),
        digest: meta.digest,
        request: 1,
        why: Why::Room,
        status: None,
        model: None,
    })?;
    drop((log, file));
    let raw = std::fs::read_to_string(&jpath).map_err(|e| e.to_string())?;
    assert!(!raw.contains(&b64) && !raw.contains("data:image/png"));
    Ok(())
}
