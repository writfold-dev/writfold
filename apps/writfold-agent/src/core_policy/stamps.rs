//! Policy read-stamp collection and O(k) stat re-sampling for TOCTOU
//! re-check before a performer starts (#1741).
use super::CorePolicy;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use writfold_harness::id::AgentId;
use writfold_harness::site::CellStamp;
use writfold_harness::tool::{Call, Kind};
use writfold_kb::guard::ledger;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn mix_u64(hash: &mut u64, val: u64) {
    for byte in val.to_le_bytes() {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
}

/// Fingerprint one path via `stat` (size, mtime, mtime_nsec, inode).
/// Missing paths hash to a stable sentinel distinct from any existing file.
pub(super) fn stat_fingerprint(path: &Path) -> u64 {
    let mut h = FNV_OFFSET;
    match std::fs::metadata(path) {
        Ok(meta) => {
            mix_u64(&mut h, 1);
            mix_u64(&mut h, meta.len());
            mix_u64(&mut h, meta.mtime().cast_unsigned());
            mix_u64(&mut h, meta.mtime_nsec().cast_unsigned());
            mix_u64(&mut h, meta.ino());
        }
        Err(_) => {
            mix_u64(&mut h, 0);
        }
    }
    h
}

/// Collect the cells Core's guard site reads when judging `call`:
/// `.writfold` guard rules folders, session ledger, and call target where local.
pub(super) fn collect(policy: &CorePolicy, agent: AgentId, call: &Call) -> Vec<CellStamp> {
    let mut targets = Vec::new();
    let kb_rules = policy.ws.root.join(".writfold").join("rules");
    targets.push(kb_rules.display().to_string());
    let cwd = policy.cwd_of(agent.0);
    let cwd_rules = cwd.join(".writfold").join("rules");
    if cwd_rules != kb_rules {
        targets.push(cwd_rules.display().to_string());
    }
    if let Some(ledger_file) = ledger::path(&policy.ws, &policy.session) {
        targets.push(ledger_file.display().to_string());
    }
    if matches!(call.kind, Kind::Commit | Kind::Forward | Kind::Worktree)
        && let Some(repo) = &policy.ws.repo
    {
        targets.push(repo.git_dir.join("HEAD").display().to_string());
    }
    targets
        .into_iter()
        .map(|target| {
            let at_judgement = stat_fingerprint(Path::new(&target));
            CellStamp {
                target,
                at_judgement,
            }
        })
        .collect()
}

/// Re-sample each recorded stamp target with one `stat` call.
pub(super) fn resample(stamps: &[CellStamp]) -> Vec<u64> {
    stamps
        .iter()
        .map(|stamp| stat_fingerprint(Path::new(&stamp.target)))
        .collect()
}
