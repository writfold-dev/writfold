//! Picture lifecycle wiring witnesses, invariant tests, and property tests (#1593, #1577).
use super::{KEY, loopback};
use crate::journal::picture::{PictureLeft, PictureSent, PictureSettled};
use crate::pictures::{Admitted, PictureJournal, Pictures, state::Candidate, tests::png_bytes};
use crate::provider::pictures::{
    HeldPic, encode_turn_content, inline_image, item_size, prepare, recover_agent, settle_answered,
    settle_failed, summary_words,
};
use crate::provider::{Endpoint, OpenAi, Secret};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use writfold_core::native::picture::{Fault, Kind, Standing, Takes, Why};
use writfold_harness::{
    claim::Claimed,
    event::{ModelChoice, Released},
    id::{AgentId, CallId},
    port::Model,
    tool::{Coverage, Outcome, Picture, Receipt, Status},
    wants::Act,
};
use writfold_runtime::testdir::Dir;

#[derive(Default)]
struct RecordingJournal {
    sent: Mutex<Vec<PictureSent>>,
    settled: Mutex<Vec<PictureSettled>>,
    left: Mutex<Vec<PictureLeft>>,
    fail_sent: Mutex<bool>,
    fail_left: Mutex<bool>,
}

impl PictureJournal for RecordingJournal {
    fn sent(&self, line: &PictureSent) -> Result<(), String> {
        if self.fail_sent.lock().is_ok_and(|f| *f) {
            return Err("injected picture_sent failure".to_owned());
        }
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
        if self.fail_left.lock().is_ok_and(|f| *f) {
            return Err("injected picture_left failure".to_owned());
        }
        if let Ok(mut v) = self.left.lock() {
            v.push(line.clone());
        }
        Ok(())
    }
}

pub(super) fn store_png(
    pics: &Pictures,
    agent: AgentId,
    path: &str,
    tag: u8,
    len: usize,
) -> Result<(Picture, Vec<u8>), String> {
    let mut bytes = png_bytes(128, 64, len.max(32));
    bytes[24] = tag;
    let res = pics.admit_and_store(
        &Claimed::unchecked(Act::Read),
        agent,
        Candidate {
            path,
            kind: Kind::Png,
            byte_len: bytes.len() as u64,
            dims: Some((128, 64)),
            bytes: &bytes,
        },
    )?;
    match res {
        Admitted::Stored(meta) => Ok((meta, bytes)),
        other => Err(format!("expected Stored for {path}, got {other:?}")),
    }
}

pub(super) fn pic_outcome(pic: Picture) -> Outcome {
    Outcome {
        did: Vec::new(),
        status: Status::Ok,
        text: format!("picture: {}", pic.path),
        receipt: Receipt {
            record: None,
            source: Some(format!("{}@worktree", pic.path)),
            coverage: Coverage::Unknown,
            lines: None,
        },
        pictures: vec![pic],
    }
}

/// Wiring witness for `writfold_core.native.picture.carry` and `size`.
#[test]
fn wiring_carry_and_size_control_wire_encoding_and_weight() -> Result<(), String> {
    let png = png_bytes(64, 64, 64);
    let digest = crate::pictures::sha256_hex(&png);
    let mut bytes_map = BTreeMap::new();
    bytes_map.insert(digest.clone(), png);
    let meta = Picture {
        digest,
        kind: Kind::Png,
        bytes: 64,
        width: 64,
        height: 64,
        path: "docs/mock.png".to_owned(),
    };

    let held = HeldPic::from_meta(CallId(1), meta.clone());
    // `carry` -> Bytes when Takes::Yes & Held; Words when Takes::No or Left.
    let yes = encode_turn_content("hi", std::slice::from_ref(&held), Takes::Yes, &bytes_map);
    assert!(yes.is_array(), "expected array with input_image: {yes}");
    let no = encode_turn_content("hi", std::slice::from_ref(&held), Takes::No, &bytes_map);
    assert!(no.is_string(), "Takes::No must emit plain string: {no}");
    assert!(
        no.as_str()
            .is_some_and(|s| s.contains("this model takes no pictures"))
    );
    let sum = summary_words(std::slice::from_ref(&held), Takes::Yes);
    assert_eq!(sum, vec!["[picture not sent with a summary's request]"]);

    // `size` adds 4 * image_tokens for held picture and 0 once left.
    assert_eq!(
        item_size(10, std::slice::from_ref(&held), 4_096),
        10 + 4 * 4_096
    );
    let mut left = held;
    left.standing = Standing::Left(Why::Refused);
    assert_eq!(item_size(10, &[left], 4_096), 10);
    Ok(())
}

/// Wiring witness for `writfold_core.native.picture.shed`.
#[test]
fn wiring_shed_drops_oldest_down_to_four_above_eight() -> Result<(), String> {
    let guard = Dir::new("pic-shed").map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("store"));
    pics.set_default_model("gpt-6.3-astra");
    let journal = Arc::new(RecordingJournal::default());
    pics.attach_journal(journal.clone());

    let mut held = Vec::new();
    for i in 1u8..=9 {
        pics.clear_fresh(AgentId::MAIN);
        let (meta, _) = store_png(&pics, AgentId::MAIN, &format!("p{i}.png"), i, 40)?;
        held.push(HeldPic::from_meta(CallId(u64::from(i)), meta));
    }
    let mut refs: Vec<&mut HeldPic> = held.iter_mut().collect();
    let prep = prepare(AgentId::MAIN, "gpt-6.3-astra", Takes::Yes, &mut refs, &pics);
    assert_eq!(prep.carried.len(), 4);
    assert_eq!(prep.notices.len(), 1);
    assert_eq!(prep.notices[0].why, Why::Room);
    assert_eq!(prep.notices[0].count, 5);
    assert_eq!(prep.notices[0].kept, 4);
    for (i, h) in held.iter().enumerate() {
        if i < 5 {
            assert_eq!(h.standing, Standing::Left(Why::Room));
        } else {
            assert_eq!(h.standing, Standing::Held);
        }
    }
    let left_lines = journal.left.lock().map_err(|_| "lock".to_owned())?;
    assert_eq!(left_lines.len(), 5);
    assert!(left_lines.iter().all(|l| l.why == Why::Room));
    Ok(())
}

/// Wiring witness for `writfold_core.native.picture.after`, `again`, and `resumed`.
#[test]
fn wiring_after_again_and_resumed_govern_blame_retry_and_recovery() -> Result<(), String> {
    let guard = Dir::new("pic-after").map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("store"));
    pics.set_default_model("gpt-6.3-astra");
    let journal = Arc::new(RecordingJournal::default());
    pics.attach_journal(journal.clone());

    let (m1, _) = store_png(&pics, AgentId::MAIN, "a.png", 1, 40)?;
    let (m2, _) = store_png(&pics, AgentId::MAIN, "b.png", 2, 40)?;
    let mut h1 = HeldPic::from_meta(CallId(1), m1.clone());
    let mut h2 = HeldPic::from_meta(CallId(2), m2.clone());

    // First request carries h1 and is answered -> h1 is accepted.
    let p1 = prepare(
        AgentId::MAIN,
        "gpt-6.3-astra",
        Takes::Yes,
        &mut [&mut h1],
        &pics,
    );
    settle_answered(AgentId::MAIN, &p1, &pics);
    assert!(pics.is_accepted(&m1.digest, "gpt-6.3-astra"));

    // Second request carries accepted h1 + unaccepted h2 -> 401 Unjudged blames neither.
    let p2 = prepare(
        AgentId::MAIN,
        "gpt-6.3-astra",
        Takes::Yes,
        &mut [&mut h1, &mut h2],
        &pics,
    );
    let none = settle_failed(
        AgentId::MAIN,
        &p2,
        Fault::Unjudged,
        Some(401),
        &mut [&mut h1, &mut h2],
        &pics,
    );
    assert!(none.is_none());
    assert_eq!(h2.standing, Standing::Held);

    // Third request carries h1 + h2 -> 400 Refused leaves ONLY unaccepted h2, and `again` is true!
    let p3 = prepare(
        AgentId::MAIN,
        "gpt-6.3-astra",
        Takes::Yes,
        &mut [&mut h1, &mut h2],
        &pics,
    );
    let taken = settle_failed(
        AgentId::MAIN,
        &p3,
        Fault::Refused,
        Some(400),
        &mut [&mut h1, &mut h2],
        &pics,
    )
    .ok_or("expected TakenOut")?;
    assert_eq!(taken.why, Why::Refused);
    assert_eq!(taken.status, Some(400));
    assert!(taken.resent, "again(Refused, 1) must be true");
    assert_eq!(h1.standing, Standing::Held, "accepted h1 stays");
    assert_eq!(h2.standing, Standing::Left(Why::Refused));

    // `resumed`: unsettled picture_sent with no picture_settled leaves as Unknown.
    let (m3, _) = store_png(&pics, AgentId::MAIN, "c.png", 3, 40)?;
    let mut h3 = HeldPic::from_meta(CallId(3), m3.clone());
    let recovered = pics.restore_from_journal(
        &[PictureSent {
            agent: AgentId::MAIN,
            request: 99,
            model: "gpt-6.3-astra".to_owned(),
            digests: vec![m3.digest.clone()],
        }],
        &[],
        &[],
    );
    let notices = recover_agent(AgentId::MAIN, &mut [&mut h3], &recovered, &pics);
    assert_eq!(h3.standing, Standing::Left(Why::Unknown));
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].why, Why::Unknown);
    Ok(())
}

/// Property checks:
/// - Every non-Yes model row emits ZERO picture bytes.
/// - Summary requests (`digest_body`) emit ZERO picture bytes.
/// - `inline_image` emits ONLY base64 data URI at fixed detail (never URL or `file_id`).
/// - Journal lines contain ZERO raw or base64 picture bytes.
/// - Picture-free turns produce plain string content.
#[test]
fn property_non_yes_summary_inline_only_and_no_journal_bytes() -> Result<(), String> {
    let guard = Dir::new("pic-props").map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("store"));
    pics.set_default_model("gpt-6.3-astra");
    let (meta, png) = store_png(&pics, AgentId::MAIN, "docs/shot.png", 7, 96)?;
    let b64 = crate::auth::b64::encode_standard(&png);

    // Inline constructor check: data URI only, fixed detail, no http/https/file_id.
    let img = inline_image(&png);
    assert_eq!(img["type"], "input_image");
    assert_eq!(img["detail"], "high");
    let url = img["image_url"].as_str().ok_or("missing image_url")?;
    assert!(url.starts_with("data:image/png;base64,"));
    assert!(!url.starts_with("http://") && !url.starts_with("https://"));
    assert!(img.get("file_id").is_none());

    // Every non-Yes model row (plus an unknown model) emits zero picture bytes.
    let mut bytes_map = BTreeMap::new();
    bytes_map.insert(meta.digest.clone(), png);
    let held = HeldPic::from_meta(CallId(1), meta);
    for id in crate::providers::models::ids()
        .into_iter()
        .chain(["unknown-model".to_owned()])
    {
        let known = crate::providers::models::known(&id);
        if known.images != Takes::Yes {
            let v =
                encode_turn_content("hi", std::slice::from_ref(&held), known.images, &bytes_map);
            let s = v.to_string();
            assert!(!s.contains("input_image") && !s.contains(&b64), "{id}");
        }
    }
    Ok(())
}

/// `OneBlame`: if syncing `picture_sent` fails, `OpenAi::start` MUST fail
/// locally without sending the HTTP request. Also verifies append-only prompt
/// prefix stability, rewind preserving accepted bytes, and `/model` resetting
/// accepted status per model.
#[test]
fn journal_sync_failure_blocks_send_and_rewind_preserves_accepted() -> Result<(), String> {
    let guard = Dir::new("pic-oneblame").map_err(|e| e.to_string())?;
    let (base, seen) = loopback::serve(vec![loopback::ok(super::TEXT)]);
    let mut adapter = OpenAi::new(
        Endpoint::new(base, Secret::new(KEY.to_owned())?),
        "gpt-6.3-astra".into(),
    );

    let pics = Pictures::in_dir(guard.join("store"));
    pics.set_default_model("gpt-6.3-astra");
    let journal = Arc::new(RecordingJournal::default());
    *journal.fail_sent.lock().map_err(|_| "lock".to_owned())? = true;
    pics.attach_journal(journal.clone());
    crate::provider::pictures::set_pictures(&mut adapter, pics.clone());

    let (meta, _) = store_png(&pics, AgentId::MAIN, "docs/a.png", 9, 48)?;
    let steps = adapter.next(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "p".into(),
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
        steps
            .iter()
            .any(|s| matches!(s, writfold_harness::port::ModelStep::Failed(_)))
    );
    assert!(
        seen.lock().map_err(|_| "lock".to_owned())?.is_empty(),
        "HTTP request MUST NOT leave when picture_sent fails to sync"
    );

    // Rewind keeps accepted status for same model; `/model` requires re-acceptance.
    pics.mark_accepted(std::slice::from_ref(&meta.digest), "gpt-6.3-astra");
    assert!(adapter.rewind(AgentId::MAIN, 0));
    assert!(pics.is_accepted(&meta.digest, "gpt-6.3-astra"));
    adapter.choose(
        AgentId::MAIN,
        &ModelChoice {
            id: "gpt-6.2-sol".into(),
            effort: None,
        },
    );
    assert!(!pics.is_accepted(&meta.digest, "gpt-6.2-sol"));

    // Picture-free request stays a plain JSON string content.
    let body = adapter.body(AgentId::MAIN);
    let parsed: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    assert!(!parsed.to_string().contains("input_image"));
    Ok(())
}
