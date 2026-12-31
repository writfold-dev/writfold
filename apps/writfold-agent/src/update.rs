//! Background self-update for `writfold-agent` (#1381,
//! `docs/rfcs/2026-12-31-harness-self-update.md`).
//!
//! All eligibility, channel, mode, writability, external-manager, and cooldown
//! decisions live in the Lean-proved `writfold_core::native::update` kernel.
//! Network requests run on `crate::runtime` via a supervised [`Scope`] (zero
//! detached `JoinHandle` drops, `TAU-A020`) and send zero user, project, or
//! session data.
pub(crate) mod fs;
pub(crate) mod http;
pub(crate) mod parse;

use crate::wake::Bell;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{SystemTime, UNIX_EPOCH};
use writfold_core::native::update::{Action, Mode, Version, check_due, decide};

/// Default installer manifest URL (same request `install.sh` makes).
pub const DEFAULT_MANIFEST_URL: &str = "https://writfold.dev/install.sh";
/// Default GitHub releases download base URL.
pub const DEFAULT_DOWNLOAD_BASE: &str =
    "https://github.com/writfold-dev/writfold/releases/download";
/// Default check cadence: 24 hours.
pub const COOLDOWN_SECS: u64 = 86_400;

const CORE_ASSET: &str = "writfold-x86_64-linux-musl";
const AGENT_ASSET: &str = "writfold-agent-x86_64-linux-musl";

/// Parameters for one background self-update check.
#[derive(Clone, Debug)]
pub struct Config {
    pub mode: Mode,
    pub current: Version,
    pub manifest_url: String,
    pub download_base: String,
    pub bin_dir: PathBuf,
    pub exe_path: PathBuf,
    pub state_file: PathBuf,
    pub now_s: u64,
    pub cooldown_s: u64,
}

/// Result of running one update check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// Mode is off, cooldown has not elapsed, or no eligible upgrade exists.
    Skipped,
    /// Offline or transient network error (silent no-op).
    Offline,
    /// Newer version found, notify-only (`mode = notify`, unwritable, or managed).
    Notify(String),
    /// Both binaries downloaded, verified by SHA-256, and atomically swapped.
    Applied(String),
    /// Verification or swap failed; old binaries remain untouched.
    Failed(String),
}

impl Outcome {
    /// One quiet line to show the operator, or `None` for silent outcomes.
    pub fn notice(&self) -> Option<&str> {
        match self {
            Outcome::Skipped | Outcome::Offline => None,
            Outcome::Notify(s) | Outcome::Applied(s) | Outcome::Failed(s) => Some(s.as_str()),
        }
    }
}

/// Run one synchronous update check and optional verified pair swap.
pub fn run_once(cfg: &Config) -> Outcome {
    let last = fs::read_last_checked(&cfg.state_file);
    let due = check_due(
        cfg.mode,
        cfg.now_s,
        last.unwrap_or(0),
        last.is_some(),
        cfg.cooldown_s,
    );
    if !due {
        return Outcome::Skipped;
    }
    let Ok(raw) = http::get_bytes(&cfg.manifest_url, http::MAX_MANIFEST_BYTES) else {
        return Outcome::Offline;
    };
    let _ = fs::write_last_checked(&cfg.state_file, cfg.now_s);
    let Ok(script) = String::from_utf8(raw) else {
        return Outcome::Offline;
    };
    let Some(manifest) = parse::parse_manifest(&script) else {
        return Outcome::Offline;
    };
    let managed = fs::is_externally_managed(&cfg.bin_dir, &cfg.exe_path);
    let writable = !managed && fs::is_dir_writable(&cfg.bin_dir);
    let action = decide(cfg.mode, cfg.current, manifest.version, writable, managed);
    match action {
        Action::Skip => Outcome::Skipped,
        Action::Notify => Outcome::Notify(format!(
            "Writfold {} available · run the installer to update",
            manifest.version_str
        )),
        Action::Apply => fetch_and_apply(cfg, &manifest),
    }
}

fn fetch_and_apply(cfg: &Config, manifest: &parse::Manifest) -> Outcome {
    let base = cfg.download_base.trim_end_matches('/');
    let tag = format!("v{}", manifest.version_str);
    let core_url = format!("{base}/{tag}/{CORE_ASSET}");
    let agent_url = format!("{base}/{tag}/{AGENT_ASSET}");
    let Ok(core_bytes) = http::get_bytes(&core_url, http::MAX_BINARY_BYTES) else {
        return Outcome::Offline;
    };
    let Ok(agent_bytes) = http::get_bytes(&agent_url, http::MAX_BINARY_BYTES) else {
        return Outcome::Offline;
    };
    if !fs::verify_sha256(&core_bytes, &manifest.core_sha256)
        || !fs::verify_sha256(&agent_bytes, &manifest.agent_sha256)
    {
        return Outcome::Failed(format!(
            "update to {} skipped: checksum mismatch (nothing changed)",
            manifest.version_str
        ));
    }
    match fs::swap_pair(&cfg.bin_dir, &core_bytes, &agent_bytes) {
        Ok(()) => Outcome::Applied(format!(
            "Writfold {} ready, restart to use it",
            manifest.version_str
        )),
        Err(why) => Outcome::Failed(format!(
            "update to {} skipped: {why} (nothing changed)",
            manifest.version_str
        )),
    }
}

/// Supervised background update worker owned by an interactive session.
pub struct Background {
    _scope: crate::runtime::Scope,
    rx: Option<Receiver<String>>,
}

impl Background {
    /// Start a background check on `crate::runtime` if `mode != Mode::Off`.
    pub fn start(mode: Mode, wake: &Bell) -> Self {
        let scope = crate::runtime::Scope::new();
        if mode == Mode::Off {
            return Background {
                _scope: scope,
                rx: None,
            };
        }
        let Some(cfg) = default_config(mode) else {
            return Background {
                _scope: scope,
                rx: None,
            };
        };
        let (tx, rx) = crate::wake::channel(wake);
        scope.spawn_blocking(move || {
            let outcome = run_once(&cfg);
            if let Some(line) = outcome.notice() {
                let _ = tx.send(line.to_owned());
            }
        });
        Background {
            _scope: scope,
            rx: Some(rx),
        }
    }

    /// Take the finished quiet notice, if one has arrived.
    pub fn take_notice(&mut self) -> Option<String> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(line) => {
                self.rx = None;
                Some(line)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                None
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }

    /// Surface any arrived update notice into `scene` and mark `clock` dirty.
    pub fn show(
        &mut self,
        clock: &mut writfold_harness_view::clock::FrameClock,
        scene: &mut writfold_harness_view::scene::Scene,
    ) {
        if let Some(line) = self.take_notice() {
            scene.note(&writfold_harness_view::decide::escape(&line));
            clock.mark(writfold_harness_view::clock::Cause::Stream);
        }
    }
}

fn default_config(mode: Mode) -> Option<Config> {
    let current = parse::parse_version(crate::VERSION)?;
    let exe_path = std::env::current_exe().ok()?;
    let bin_dir = exe_path.parent()?.to_path_buf();
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let state_file = crate::start::projects::state_dir_here(&home).join("update-check.json");
    let now_s = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let manifest_url = std::env::var("WRITFOLD_UPDATE_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_MANIFEST_URL.to_owned());
    let download_base = std::env::var("WRITFOLD_UPDATE_BASE")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_DOWNLOAD_BASE.to_owned());
    Some(Config {
        mode,
        current,
        manifest_url,
        download_base,
        bin_dir,
        exe_path,
        state_file,
        now_s,
        cooldown_s: COOLDOWN_SECS,
    })
}

#[cfg(test)]
mod tests;
