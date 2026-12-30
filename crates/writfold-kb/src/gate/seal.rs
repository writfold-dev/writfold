//! Sealed goal/flow checks, local caught-share weak-gate floor, retry
//! disclosure, and held-out verdict rendering (#1889).
//!
//! Before work begins, [`seal_run`] records the SHA-256 digests of each
//! sealed gate's definition and check files under
//! `<KB git dir>/writfold/seals/<run>.json` (mode 0600, local). During work:
//! - Any write targeting a sealed check path is denied by [`write_denied`].
//! - [`verify`] re-hashes every sealed file and routes the result through
//!   [`writfold_core::gate::sealed::seal_verdict`]; any modification voids
//!   passing outcomes via [`writfold_core::gate::sealed::sealed_pass`].
//! - [`format_catch_share`] reports local (touched-region) caught share
//!   honestly as a weak-gate floor via [`writfold_core::gate::sealed::catch_floor`].
//! - [`format_retry`] discloses prior failed attempts beside every pass via
//!   [`writfold_core::gate::sealed::retry_note`].
//! - [`render_verdict`] hides held-out check body/details from non-operators
//!   via [`writfold_core::gate::sealed::show_details`].
use super::def::Definition;
pub(crate) use super::seal_view::append_row_notes;
pub use super::seal_view::{format_catch_share, format_retry, render_verdict, status_notes};
use crate::workspace::Workspace;
use serde_json::{Value, json};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use writfold_core::gate::Outcome;
use writfold_core::gate::sealed::{SealVerdict, seal_verdict, sealed_pass};

/// Directory under `<KB git dir>/writfold/` holding run seal manifests.
pub const DIR: &str = "seals";
/// Schema of a run seal manifest.
pub const SCHEMA: &str = "writfold-seal/1";

/// One sealed check file with its pre-work SHA-256 digest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SealedFile {
    /// Repository- or KB-relative path of the check file.
    pub path: String,
    /// Absolute path resolved when sealed.
    pub abs_path: String,
    /// `sha256:<hex>` recorded before work started.
    pub digest: String,
}

/// One sealed gate entry recorded before work starts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SealedGate {
    pub gate: String,
    pub held_out: bool,
    pub files: Vec<SealedFile>,
    /// Optional local (touched-region) mutant caught count when measured.
    pub caught: u32,
    /// Optional local (touched-region) planted mutant count when measured.
    pub planted: u32,
}

/// Full seal manifest for a run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub schema: String,
    pub run: String,
    pub gates: Vec<SealedGate>,
}

/// Specification for sealing one gate before work begins.
#[derive(Clone, Debug)]
pub struct SealSpec {
    pub gate: String,
    pub held_out: bool,
    /// Additional check file paths (relative to `subject_top`) to seal.
    pub extra_paths: Vec<String>,
    pub caught: u32,
    pub planted: u32,
}

/// Path to the seal manifest for `run`, when the KB is under Git.
pub fn manifest_path(ws: &Workspace, run: &str) -> Option<PathBuf> {
    let repo = ws.repo.as_ref()?;
    let safe: String = run
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() {
        return None;
    }
    Some(
        repo.git_dir
            .join("writfold")
            .join(DIR)
            .join(format!("{safe}.json")),
    )
}

fn encode_manifest(m: &Manifest) -> Value {
    let gates: Vec<Value> = m
        .gates
        .iter()
        .map(|g| {
            let files: Vec<Value> = g
                .files
                .iter()
                .map(|f| {
                    json!({
                        "path": f.path,
                        "abs_path": f.abs_path,
                        "digest": f.digest,
                    })
                })
                .collect();
            json!({
                "gate": g.gate,
                "held_out": g.held_out,
                "files": files,
                "caught": g.caught,
                "planted": g.planted,
            })
        })
        .collect();
    json!({
        "schema": m.schema,
        "run": m.run,
        "gates": gates,
    })
}

fn decode_manifest(text: &str) -> Option<Manifest> {
    let v: Value = serde_json::from_str(text).ok()?;
    let schema = v["schema"].as_str()?.to_owned();
    let run = v["run"].as_str()?.to_owned();
    let mut gates = Vec::new();
    for g in v["gates"].as_array()? {
        let mut files = Vec::new();
        for f in g["files"].as_array()? {
            files.push(SealedFile {
                path: f["path"].as_str()?.to_owned(),
                abs_path: f["abs_path"].as_str()?.to_owned(),
                digest: f["digest"].as_str()?.to_owned(),
            });
        }
        gates.push(SealedGate {
            gate: g["gate"].as_str()?.to_owned(),
            held_out: g["held_out"].as_bool().unwrap_or(false),
            files,
            caught: u32::try_from(g["caught"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX),
            planted: u32::try_from(g["planted"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX),
        });
    }
    Some(Manifest { schema, run, gates })
}

/// Read the seal manifest for `run` if one exists.
pub fn load(ws: &Workspace, run: &str) -> Option<Manifest> {
    let path = manifest_path(ws, run)?;
    let text = crate::files::text(&path).ok()?;
    let parsed = decode_manifest(&text)?;
    (parsed.schema == SCHEMA && parsed.run == run).then_some(parsed)
}

/// Read all seal manifests present in the KB's Git dir (used for write
/// protection when the active run is looked up from the seat).
pub fn load_all(ws: &Workspace) -> Vec<Manifest> {
    let Some(repo) = ws.repo.as_ref() else {
        return Vec::new();
    };
    let dir = repo.git_dir.join("writfold").join(DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if let Ok(text) = crate::files::text(entry.path())
            && let Some(m) = decode_manifest(&text)
            && m.schema == SCHEMA
        {
            out.push(m);
        }
    }
    out
}

fn hash_file(path: &Path, shown: &str) -> Result<SealedFile, String> {
    let abs = std::fs::canonicalize(path)
        .map_err(|e| format!("cannot resolve sealed check {}: {e}", path.display()))?;
    let digest = super::places::digest_file(&abs)
        .map_err(|e| format!("cannot hash sealed check {}: {e}", abs.display()))?;
    Ok(SealedFile {
        path: shown.to_owned(),
        abs_path: abs.display().to_string(),
        digest,
    })
}

fn collect_gate_files(
    def: &Definition,
    subject_top: &Path,
    extra: &[String],
) -> Result<Vec<SealedFile>, String> {
    let mut files = Vec::new();
    let def_file = def.dir.join(format!("{}.toml", def.id));
    files.push(hash_file(&def_file, &def.path)?);
    if let Some(instr) = &def.instructions {
        let p = def.dir.join(&instr.path);
        files.push(hash_file(
            &p,
            &format!("{}/{}", super::def::DIR, instr.path),
        )?);
    }
    for (rel, _) in &def.files {
        let p = def.dir.join(rel);
        files.push(hash_file(&p, rel)?);
    }
    for rel in extra {
        let p = subject_top.join(rel);
        files.push(hash_file(&p, rel)?);
    }
    Ok(files)
}

/// Seal the specified gates for `run` before work starts, pinning every check
/// file's SHA-256 digest in `<KB git dir>/writfold/seals/<run>.json`.
pub fn seal_run(
    ws: &Workspace,
    run: &str,
    subject_top: &Path,
    specs: &[SealSpec],
) -> Result<Manifest, String> {
    let path = manifest_path(ws, run).ok_or("sealing checks needs a KB under Git")?;
    let mut gates = Vec::new();
    for spec in specs {
        let def = super::def::find_repository(&ws.root, Some(subject_top), &spec.gate)
            .map_err(|e| format!("cannot seal gate {}: {e}", spec.gate))?;
        let files = collect_gate_files(&def, subject_top, &spec.extra_paths)?;
        gates.push(SealedGate {
            gate: spec.gate.clone(),
            held_out: spec.held_out,
            files,
            caught: spec.caught,
            planted: spec.planted,
        });
    }
    let manifest = Manifest {
        schema: SCHEMA.to_owned(),
        run: run.to_owned(),
        gates,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create seals dir {}: {e}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(&encode_manifest(&manifest))
        .map_err(|e| format!("cannot encode seal manifest: {e}"))?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("cannot write seal manifest {}: {e}", path.display()))?;
    std::io::Write::write_all(&mut f, format!("{json}\n").as_bytes())
        .map_err(|e| format!("cannot write seal manifest {}: {e}", path.display()))?;
    Ok(manifest)
}

/// Verify all sealed files of `gate_id` in `run` against their pre-work
/// digests, deciding integrity through the proved [`seal_verdict`] kernel.
pub fn verify_manifest(manifest: &Manifest, gate_id: &str) -> (SealVerdict, Vec<String>) {
    let Some(entry) = manifest.gates.iter().find(|g| g.gate == gate_id) else {
        return (SealVerdict::Unsealed, Vec::new());
    };
    let mut intact = Vec::with_capacity(entry.files.len());
    let mut changed = Vec::new();
    for file in &entry.files {
        let now = super::places::digest_file(Path::new(&file.abs_path)).ok();
        let ok = now.as_deref() == Some(file.digest.as_str());
        if !ok {
            changed.push(file.path.clone());
        }
        intact.push(ok);
    }
    let verdict = seal_verdict(entry.files.len(), &intact);
    (verdict, changed)
}

/// Verify sealed gate integrity for `run` and `gate_id` from the workspace's
/// seal manifest.
pub fn verify(ws: &Workspace, run: &str, gate_id: &str) -> (SealVerdict, Vec<String>) {
    match load(ws, run) {
        Some(manifest) => verify_manifest(&manifest, gate_id),
        None => (SealVerdict::Unsealed, Vec::new()),
    }
}

/// Verify sealed gate integrity when only the KB root is available (such as
/// inside `gate::judged`).
pub fn verify_at_root(kb_root: &Path, run: &str, gate_id: &str) -> (SealVerdict, Vec<String>) {
    let Ok(ws) = crate::workspace::discover(Some(kb_root), kb_root) else {
        return (SealVerdict::Unsealed, Vec::new());
    };
    verify(&ws, run, gate_id)
}

/// Apply the proved [`sealed_pass`] kernel so modifying any sealed check
/// voids a passing outcome.
pub fn judge_outcome(outcome: Outcome, verdict: SealVerdict) -> Outcome {
    sealed_pass(outcome, verdict)
}

/// Check whether a file write to `target` is blocked because `target` is a
/// sealed check file in any active seal manifest.
pub fn write_denied(ws: &Workspace, target: &Path) -> Option<String> {
    let canon = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let target_str = canon.display().to_string();
    for manifest in load_all(ws) {
        for gate in &manifest.gates {
            for file in &gate.files {
                if file.abs_path == target_str {
                    return Some(format!(
                        "sealed check {} (gate {}, run {}) is closed to the agent during work; any edit voids the gate pass",
                        file.path, gate.gate, manifest.run
                    ));
                }
            }
        }
    }
    None
}
