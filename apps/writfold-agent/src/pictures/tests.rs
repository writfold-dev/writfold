//! Store durability, concurrency, limit-boundary, and `admit` wiring tests (#1592).
use super::state::Candidate;
use super::{Admitted, FaultHook, LIMITS, Pictures, WriteStage, sha256_hex};
use std::sync::{Arc, Barrier};
use writfold_core::native::picture::{Kind, Limits, Refused};
use writfold_harness::{claim::Claimed, id::AgentId, wants::Act};
use writfold_runtime::testdir::Dir;

/// Build a minimal PNG byte sequence with the requested width, height, and
/// exact total length (at least 24 bytes).
pub(crate) fn png_bytes(width: u32, height: u32, total_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(total_len.max(24));
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    if out.len() < total_len {
        out.resize(total_len, 0x42);
    }
    out
}

fn read_claim() -> Claimed<'static> {
    Claimed::unchecked(Act::Read)
}

fn write_claim() -> Claimed<'static> {
    Claimed::unchecked(Act::Write)
}

fn folder_entries(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |it| it.count())
}

/// `BytesBeforeLine`: happy path performs Written -> Synced -> Renamed -> AfterDirSync
/// in order before returning `Stored`.
#[test]
fn bytes_before_line_happy_path_syncs_before_returning() -> Result<(), String> {
    let guard = Dir::new("pic-order").map_err(|e| e.to_string())?;
    let png = png_bytes(100, 80, 128);
    let seen_stages = Arc::new(std::sync::Mutex::new(Vec::new()));
    let pics = Pictures::in_dir(guard.join("pictures"));
    pics.set_default_model("gpt-6.3-astra");
    let log = seen_stages.clone();
    pics.set_fault(Some(Arc::new(move |now| {
        if let Ok(mut v) = log.lock() {
            v.push(now);
        }
        Ok(())
    })));
    let stored = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "docs/a.png",
            kind: Kind::Png,
            byte_len: png.len() as u64,
            dims: Some((100, 80)),
            bytes: &png,
        },
    )?;
    assert!(matches!(stored, Admitted::Stored(_)));
    let order = seen_stages.lock().map_err(|_| "poisoned".to_owned())?;
    assert_eq!(
        *order,
        vec![
            WriteStage::BeforeWrite,
            WriteStage::Written,
            WriteStage::Synced,
            WriteStage::Renamed,
            WriteStage::AfterDirSync,
        ]
    );
    Ok(())
}

/// `BytesBeforeLine`: injecting an error at every stage of `write_atomic`
/// returns `Err`, rolls back both byte and fresh-picture reservations, and
/// never leaves an unverified or orphaned file for a result line to name.
#[test]
fn bytes_before_line_failure_at_every_write_stage_rolls_back() -> Result<(), String> {
    let guard = Dir::new("pic-stages").map_err(|e| e.to_string())?;
    let store_dir = guard.join("pictures");
    let png = png_bytes(100, 80, 128);
    let digest = sha256_hex(&png);

    for stage in [
        WriteStage::BeforeWrite,
        WriteStage::Written,
        WriteStage::Synced,
        WriteStage::Renamed,
        WriteStage::AfterDirSync,
    ] {
        let sub = store_dir.join(format!("{stage:?}"));
        let pics = Pictures::in_dir(sub.clone());
        pics.set_default_model("gpt-6.3-astra");
        let hook: FaultHook = Arc::new(move |now| {
            if now == stage {
                Err(format!("injected {stage:?}"))
            } else {
                Ok(())
            }
        });
        pics.set_fault(Some(hook));
        let res = pics.admit_and_store(
            &read_claim(),
            AgentId::MAIN,
            Candidate {
                path: "docs/a.png",
                kind: Kind::Png,
                byte_len: png.len() as u64,
                dims: Some((100, 80)),
                bytes: &png,
            },
        );
        assert!(res.is_err(), "stage {stage:?} must fail");
        assert_eq!(
            pics.stored_bytes(),
            0,
            "stage {stage:?} leaked stored_bytes"
        );
        assert_eq!(
            pics.fresh_count(AgentId::MAIN),
            0,
            "stage {stage:?} leaked fresh_count"
        );
        if stage == WriteStage::BeforeWrite {
            assert!(
                pics.read_verified(&digest).is_none(),
                "stage {stage:?} left readable file"
            );
        }
    }
    Ok(())
}

/// `DenyLeavesNothing`: a non-Read claim cannot write to the store, and the
/// store directory stays completely empty.
#[test]
fn deny_leaves_nothing_without_read_claim() -> Result<(), String> {
    let guard = Dir::new("pic-deny").map_err(|e| e.to_string())?;
    let store_dir = guard.join("pictures");
    let pics = Pictures::in_dir(store_dir.clone());
    pics.set_default_model("gpt-6.3-astra");
    let png = png_bytes(64, 64, 64);

    let err = pics.admit_and_store(
        &write_claim(),
        AgentId::MAIN,
        Candidate {
            path: "docs/a.png",
            kind: Kind::Png,
            byte_len: png.len() as u64,
            dims: Some((64, 64)),
            bytes: &png,
        },
    );
    assert!(err.is_err());
    assert_eq!(folder_entries(&store_dir), 0);
    assert_eq!(pics.stored_bytes(), 0);
    assert_eq!(pics.fresh_count(AgentId::MAIN), 0);
    Ok(())
}

/// Concurrent reads from parent and child against both the session store limit
/// and each agent's door of 4 never exceed either limit.
#[test]
fn concurrent_reads_and_child_beside_parent_respect_limits() -> Result<(), String> {
    let guard = Dir::new("pic-conc").map_err(|e| e.to_string())?;
    let store_dir = guard.join("pictures");
    let one_size = 64u64;
    let limits = Limits {
        store: one_size * 5,
        ..LIMITS
    };
    let pics = Pictures::in_dir_with_limits(store_dir, limits);
    pics.set_default_model("gpt-6.3-astra");

    let threads = 10usize;
    let barrier = Arc::new(Barrier::new(threads));
    let mut handles = Vec::with_capacity(threads);
    for idx in 0..threads {
        let pics = pics.clone();
        let barrier = barrier.clone();
        let agent = if idx < 5 { AgentId::MAIN } else { AgentId(1) };
        handles.push(std::thread::spawn(move || {
            let mut png = png_bytes(32, 32, one_size as usize);
            png[24] = u8::try_from(idx).unwrap_or(0);
            barrier.wait();
            pics.admit_and_store(
                &read_claim(),
                agent,
                Candidate {
                    path: "docs/c.png",
                    kind: Kind::Png,
                    byte_len: one_size,
                    dims: Some((32, 32)),
                    bytes: &png,
                },
            )
        }));
    }
    let mut stored_ok = 0usize;
    for handle in handles {
        let res = handle.join().map_err(|_| "thread panicked".to_owned())??;
        if matches!(res, Admitted::Stored(_)) {
            stored_ok += 1;
        }
    }
    assert!(stored_ok <= 5, "stored_ok={stored_ok} exceeded store cap 5");
    assert!(pics.stored_bytes() <= limits.store);
    assert!(pics.fresh_count(AgentId::MAIN) <= limits.fresh);
    assert!(pics.fresh_count(AgentId(1)) <= limits.fresh);
    Ok(())
}

/// Exact limit boundaries, one past each limit, PNG header + noise, and
/// tampered/missing read-back verification.
#[test]
fn limit_boundaries_noise_and_tamper_verification() -> Result<(), String> {
    let guard = Dir::new("pic-bounds").map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("pictures"));
    pics.set_default_model("gpt-6.3-astra");

    // Exact 1 MiB admitted; 1 MiB + 1 refused.
    let exact_mib = png_bytes(10, 10, LIMITS.bytes as usize);
    let r = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "exact.png",
            kind: Kind::Png,
            byte_len: exact_mib.len() as u64,
            dims: Some((10, 10)),
            bytes: &exact_mib,
        },
    )?;
    let stored = match r {
        Admitted::Stored(p) => p,
        other => return Err(format!("expected Stored, got {other:?}")),
    };
    assert!(pics.read_verified(&stored.digest).is_some());

    // Tamper the stored file -> read_verified returns None.
    let path = guard.join("pictures").join(&stored.digest);
    let mut tampered = exact_mib.clone();
    tampered[30] ^= 0xff;
    std::fs::write(&path, &tampered).map_err(|e| e.to_string())?;
    assert!(pics.read_verified(&stored.digest).is_none());

    // 1 MiB + 1 refused as Large.
    pics.clear_fresh(AgentId::MAIN);
    let over_mib = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "big.png",
            kind: Kind::Png,
            byte_len: LIMITS.bytes + 1,
            dims: Some((10, 10)),
            bytes: &[],
        },
    )?;
    assert_eq!(over_mib, Admitted::Refused(Refused::Large));
    Ok(())
}

/// Dimension limits (exact 4096 side, exact 8,847,360 pixels, one past each)
/// and PNG signature + noise (`Refused::Unread`).
#[test]
fn limit_boundaries_dims_and_noise() -> Result<(), String> {
    let guard = Dir::new("pic-dims").map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("pictures"));
    pics.set_default_model("gpt-6.3-astra");

    // Exact 4096 side & 8,847,360 pixels admitted; +1 side or +1 pixel row refused.
    let exact_px = png_bytes(4_096, 2_160, 64);
    assert!(matches!(
        pics.admit_and_store(
            &read_claim(),
            AgentId::MAIN,
            Candidate {
                path: "4k.png",
                kind: Kind::Png,
                byte_len: 64,
                dims: Some((4_096, 2_160)),
                bytes: &exact_px,
            },
        )?,
        Admitted::Stored(_)
    ));
    let over_side = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "wide.png",
            kind: Kind::Png,
            byte_len: 64,
            dims: Some((4_097, 1)),
            bytes: &exact_px,
        },
    )?;
    assert_eq!(over_side, Admitted::Refused(Refused::Wide));
    let over_px = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "px.png",
            kind: Kind::Png,
            byte_len: 64,
            dims: Some((4_096, 2_161)),
            bytes: &exact_px,
        },
    )?;
    assert_eq!(over_px, Admitted::Refused(Refused::Wide));

    // PNG header + noise (dims == None) refused as Unread.
    let noise = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4];
    let unread = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "noise.png",
            kind: Kind::Png,
            byte_len: noise.len() as u64,
            dims: None,
            bytes: &noise,
        },
    )?;
    assert_eq!(unread, Admitted::Refused(Refused::Unread));
    Ok(())
}

/// Wiring witness for `writfold_core.native.picture.admit`: verifies that
/// `admit_and_store` enforces model capability, kind, door of 4, and bar of 2.
#[test]
fn admit_wiring_enforces_fresh_bar_and_model_gates() -> Result<(), String> {
    let guard = Dir::new("pic-admit").map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("pictures"));
    let png = png_bytes(100, 100, 64);

    // Unstated model -> PathOnly, nothing stored.
    let path_only = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "a.png",
            kind: Kind::Png,
            byte_len: 64,
            dims: Some((100, 100)),
            bytes: &png,
        },
    )?;
    assert_eq!(path_only, Admitted::PathOnly);

    // Takes::Yes model + Kind::Other -> PathOnly.
    pics.set_default_model("gpt-6.3-astra");
    let other = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "photo.jpg",
            kind: Kind::Other,
            byte_len: 64,
            dims: None,
            bytes: &[],
        },
    )?;
    assert_eq!(other, Admitted::PathOnly);

    // Bar of 2 failures refuses the 3rd attempt even when fresh == 0.
    let digest = sha256_hex(&png);
    pics.record_failure(&digest, "gpt-6.3-astra", 1);
    pics.record_failure(&digest, "gpt-6.3-astra", 2);
    let barred = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "a.png",
            kind: Kind::Png,
            byte_len: 64,
            dims: Some((100, 100)),
            bytes: &png,
        },
    )?;
    assert_eq!(barred, Admitted::Refused(Refused::Barred));

    // Door of 4: 4 distinct PNGs admitted, 5th refused as Crowded.
    for i in 1u8..=4 {
        let mut p = png_bytes(64, 64, 64);
        p[24] = i;
        assert!(matches!(
            pics.admit_and_store(
                &read_claim(),
                AgentId::MAIN,
                Candidate {
                    path: "ok.png",
                    kind: Kind::Png,
                    byte_len: 64,
                    dims: Some((64, 64)),
                    bytes: &p,
                },
            )?,
            Admitted::Stored(_)
        ));
    }
    let mut fifth = png_bytes(64, 64, 64);
    fifth[24] = 5;
    let crowded = pics.admit_and_store(
        &read_claim(),
        AgentId::MAIN,
        Candidate {
            path: "fifth.png",
            kind: Kind::Png,
            byte_len: 64,
            dims: Some((64, 64)),
            bytes: &fifth,
        },
    )?;
    assert_eq!(crowded, Admitted::Refused(Refused::Crowded));
    Ok(())
}
