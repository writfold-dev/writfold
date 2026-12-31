//! Filesystem helpers for background self-update (#1381):
//! cooldown state (`update-check.json`), writability and external-manager
//! detection, SHA-256 verification, and atomic pair swap with `.prev` rollback.
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use writfold_runtime::fs::{Keep, replace};

const MANAGED_PREFIXES: [&str; 4] = ["/usr/", "/opt/", "/nix/store/", "/snap/"];

/// Read the last update-check Unix timestamp from `state_file`, if present.
pub fn read_last_checked(state_file: &Path) -> Option<u64> {
    let text = fs::read_to_string(state_file).ok()?;
    let val: serde_json::Value = serde_json::from_str(&text).ok()?;
    val.get("checked_unix")?.as_u64()
}

/// Atomically persist `now_s` to `state_file` (`update-check.json`).
pub fn write_last_checked(state_file: &Path, now_s: u64) -> Result<(), String> {
    let Some(parent) = state_file.parent() else {
        return Err("update-check state path has no parent directory".to_owned());
    };
    fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    let body = format!("{{\"checked_unix\":{now_s}}}\n");
    replace(state_file, body.as_bytes(), Keep::Durable)
        .map_err(|e| format!("cannot replace {}: {e}", state_file.display()))
}

/// Whether `bin_dir` or `exe_path` belongs to an externally managed prefix
/// (OS package manager, Nix store, Snap, or Homebrew).
pub fn is_externally_managed(bin_dir: &Path, exe_path: &Path) -> bool {
    for candidate in [bin_dir, exe_path] {
        let canon = fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf());
        let text = canon.to_string_lossy();
        if MANAGED_PREFIXES.iter().any(|p| text.starts_with(p))
            || text.contains("/Cellar/")
            || text.contains("/homebrew/")
        {
            return true;
        }
    }
    false
}

/// Probe whether the current process can create and remove files in `bin_dir`.
pub fn is_dir_writable(bin_dir: &Path) -> bool {
    let probe = bin_dir.join(format!(".writfold-update-probe.{}", std::process::id()));
    let created = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    if created {
        let _ = fs::remove_file(&probe);
    }
    created
}

/// Verify `bytes` against a 64-character lowercase/uppercase SHA-256 hex digest.
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    let digest = Sha256::digest(bytes);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    actual.eq_ignore_ascii_case(expected_hex)
}

/// Preserve `.prev` rollback copies of the prior pair and atomically replace
/// both `writfold` and `writfold-agent` using `writfold_runtime::fs::replace`.
///
/// If replacing the second binary fails, rolls back the first binary from
/// `writfold.prev` so the installed pair never mixes two releases.
pub fn swap_pair(bin_dir: &Path, core_bytes: &[u8], agent_bytes: &[u8]) -> Result<(), String> {
    let core_dst = bin_dir.join("writfold");
    let agent_dst = bin_dir.join("writfold-agent");
    let core_prev = bin_dir.join("writfold.prev");
    let agent_prev = bin_dir.join("writfold-agent.prev");
    backup_if_exists(&core_dst, &core_prev)?;
    backup_if_exists(&agent_dst, &agent_prev)?;
    replace_executable(&core_dst, core_bytes)?;
    if let Err(why) = replace_executable(&agent_dst, agent_bytes) {
        if let Ok(old_core) = fs::read(&core_prev) {
            let _ = replace_executable(&core_dst, &old_core);
        }
        return Err(why);
    }
    Ok(())
}

fn replace_executable(path: &Path, bytes: &[u8]) -> Result<(), String> {
    replace(path, bytes, Keep::Durable)
        .map_err(|e| format!("cannot replace {}: {e}", path.display()))?;
    let mut perms = fs::metadata(path)
        .map_err(|e| format!("cannot stat {}: {e}", path.display()))?
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)
        .map_err(|e| format!("cannot chmod {}: {e}", path.display()))?;
    Ok(())
}

fn backup_if_exists(src: &Path, prev: &Path) -> Result<(), String> {
    if !src.is_file() {
        return Ok(());
    }
    let old = fs::read(src).map_err(|e| format!("cannot read {}: {e}", src.display()))?;
    replace_executable(prev, &old)
}
