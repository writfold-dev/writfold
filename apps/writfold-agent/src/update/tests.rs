//! Loopback HTTP integration tests and wiring witnesses for background
//! self-update (#1381).
use super::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use writfold_core::native::update::Mode;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct TestServer {
    base: String,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TestServer {
    fn start(routes: HashMap<String, Vec<u8>>) -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let _ = listener.set_nonblocking(true);
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let h_hits = Arc::clone(&hits);
        let h_stop = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !h_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        h_hits.fetch_add(1, Ordering::SeqCst);
                        let _ = stream.set_nonblocking(false);
                        let mut buf = [0_u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        if let Some(body) = routes.get(path) {
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = stream.write_all(head.as_bytes());
                            let _ = stream.write_all(body);
                        } else {
                            let _ = stream.write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                        }
                        let _ = stream.flush();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(TestServer {
            base: format!("http://{addr}"),
            hits,
            stop,
            handle: Some(handle),
        })
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn manifest_script(ver: &str, core_sha: &str, agent_sha: &str) -> Vec<u8> {
    format!(
        "#!/bin/sh\nWRITFOLD_DEFAULT_VERSION=\"{ver}\"\n\
         WRITFOLD_DEFAULT_SHA256=\"{core_sha}\"\n\
         WRITFOLD_DEFAULT_AGENT_SHA256=\"{agent_sha}\"\n"
    )
    .into_bytes()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "wf-update-test-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn make_cfg(
    server: &TestServer,
    mode: Mode,
    current: &str,
    bin_dir: &Path,
    state_file: &Path,
    now_s: u64,
) -> Result<Config, String> {
    let cur = parse::parse_version(current).ok_or_else(|| format!("bad test version {current}"))?;
    Ok(Config {
        mode,
        current: cur,
        manifest_url: format!("{}/install.sh", server.base),
        download_base: format!("{}/releases", server.base),
        bin_dir: bin_dir.to_path_buf(),
        exe_path: bin_dir.join("writfold-agent"),
        state_file: state_file.to_path_buf(),
        now_s,
        cooldown_s: COOLDOWN_SECS,
    })
}

#[test]
fn pair_download_verifies_sha256_swaps_atomically_keeps_prev_and_notifies() -> TestResult {
    let core_new = b"NEW-CORE-BINARY-V12".to_vec();
    let agent_new = b"NEW-AGENT-BINARY-V12".to_vec();
    let mut routes = HashMap::new();
    routes.insert(
        "/install.sh".to_owned(),
        manifest_script(
            "0.7.0-dev.12",
            &sha256_hex(&core_new),
            &sha256_hex(&agent_new),
        ),
    );
    routes.insert(
        format!("/releases/v0.7.0-dev.12/{CORE_ASSET}"),
        core_new.clone(),
    );
    routes.insert(
        format!("/releases/v0.7.0-dev.12/{AGENT_ASSET}"),
        agent_new.clone(),
    );
    let server = TestServer::start(routes)?;

    let root = temp_dir("apply");
    let bin_dir = root.join("bin");
    let _ = std::fs::create_dir_all(&bin_dir);
    let _ = std::fs::write(bin_dir.join("writfold"), b"OLD-CORE-V11");
    let _ = std::fs::write(bin_dir.join("writfold-agent"), b"OLD-AGENT-V11");
    let state_file = root.join("state/update-check.json");

    let cfg = make_cfg(
        &server,
        Mode::Auto,
        "0.7.0-dev.11",
        &bin_dir,
        &state_file,
        200_000,
    )?;
    let outcome = run_once(&cfg);
    assert_eq!(
        outcome,
        Outcome::Applied("Writfold 0.7.0-dev.12 ready, restart to use it".to_owned())
    );
    assert_eq!(std::fs::read(bin_dir.join("writfold")).ok(), Some(core_new));
    assert_eq!(
        std::fs::read(bin_dir.join("writfold-agent")).ok(),
        Some(agent_new)
    );
    assert_eq!(
        std::fs::read(bin_dir.join("writfold.prev")).ok(),
        Some(b"OLD-CORE-V11".to_vec())
    );
    assert_eq!(
        std::fs::read(bin_dir.join("writfold-agent.prev")).ok(),
        Some(b"OLD-AGENT-V11".to_vec())
    );
    assert_eq!(server.hits(), 3);

    // Second check within cooldown makes zero HTTP requests (wiring check_due).
    let cfg_soon = make_cfg(
        &server,
        Mode::Auto,
        "0.7.0-dev.11",
        &bin_dir,
        &state_file,
        200_100,
    )?;
    assert_eq!(run_once(&cfg_soon), Outcome::Skipped);
    assert_eq!(server.hits(), 3);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn channel_gating_blocks_dev_for_stable_and_blocks_downgrades() -> TestResult {
    let bytes = b"BIN".to_vec();
    let sha = sha256_hex(&bytes);
    let mut routes = HashMap::new();
    routes.insert(
        "/install.sh".to_owned(),
        manifest_script("0.8.0-dev.1", &sha, &sha),
    );
    let server = TestServer::start(routes)?;

    let root = temp_dir("channel");
    let bin_dir = root.join("bin");
    let _ = std::fs::create_dir_all(&bin_dir);
    let state = root.join("state1/update-check.json");

    // Stable 0.7.0 must NEVER take 0.8.0-dev.1.
    let cfg_stable = make_cfg(&server, Mode::Auto, "0.7.0", &bin_dir, &state, 100_000)?;
    assert_eq!(run_once(&cfg_stable), Outcome::Skipped);
    assert_eq!(server.hits(), 1);

    // Newer dev 0.8.0-dev.2 must NEVER downgrade to 0.8.0-dev.1.
    let state2 = root.join("state2/update-check.json");
    let cfg_newer = make_cfg(
        &server,
        Mode::Auto,
        "0.8.0-dev.2",
        &bin_dir,
        &state2,
        100_000,
    )?;
    assert_eq!(run_once(&cfg_newer), Outcome::Skipped);
    assert_eq!(server.hits(), 2);

    // Same version skips.
    let state3 = root.join("state3/update-check.json");
    let cfg_same = make_cfg(
        &server,
        Mode::Auto,
        "0.8.0-dev.1",
        &bin_dir,
        &state3,
        100_000,
    )?;
    assert_eq!(run_once(&cfg_same), Outcome::Skipped);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn bad_checksum_leaves_old_binaries_untouched_and_reports_one_line() -> TestResult {
    let core_new = b"NEW-CORE".to_vec();
    let agent_tampered = b"TAMPERED-AGENT".to_vec();
    let mut routes = HashMap::new();
    routes.insert(
        "/install.sh".to_owned(),
        manifest_script("0.7.0-dev.12", &sha256_hex(&core_new), &"f".repeat(64)),
    );
    routes.insert(format!("/releases/v0.7.0-dev.12/{CORE_ASSET}"), core_new);
    routes.insert(
        format!("/releases/v0.7.0-dev.12/{AGENT_ASSET}"),
        agent_tampered,
    );
    let server = TestServer::start(routes)?;

    let root = temp_dir("badsha");
    let bin_dir = root.join("bin");
    let _ = std::fs::create_dir_all(&bin_dir);
    let _ = std::fs::write(bin_dir.join("writfold"), b"OLD-CORE");
    let _ = std::fs::write(bin_dir.join("writfold-agent"), b"OLD-AGENT");
    let state = root.join("state/update-check.json");

    let cfg = make_cfg(
        &server,
        Mode::Auto,
        "0.7.0-dev.11",
        &bin_dir,
        &state,
        100_000,
    )?;
    let outcome = run_once(&cfg);
    assert!(matches!(outcome, Outcome::Failed(ref s) if s.contains("checksum mismatch")));
    assert_eq!(
        std::fs::read(bin_dir.join("writfold")).ok(),
        Some(b"OLD-CORE".to_vec())
    );
    assert_eq!(
        std::fs::read(bin_dir.join("writfold-agent")).ok(),
        Some(b"OLD-AGENT".to_vec())
    );
    assert!(!bin_dir.join("writfold.prev").exists());
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn mode_off_makes_zero_http_requests_and_unwritable_or_managed_falls_back_to_notify() -> TestResult
{
    let bytes = b"NEW".to_vec();
    let sha = sha256_hex(&bytes);
    let mut routes = HashMap::new();
    routes.insert(
        "/install.sh".to_owned(),
        manifest_script("0.7.0-dev.12", &sha, &sha),
    );
    let server = TestServer::start(routes)?;

    let root = temp_dir("modes");
    let bin_dir = root.join("bin");
    let _ = std::fs::create_dir_all(&bin_dir);
    let state = root.join("state-off/update-check.json");

    // Mode::Off -> ZERO HTTP requests.
    let cfg_off = make_cfg(
        &server,
        Mode::Off,
        "0.7.0-dev.11",
        &bin_dir,
        &state,
        100_000,
    )?;
    assert_eq!(run_once(&cfg_off), Outcome::Skipped);
    assert_eq!(server.hits(), 0);

    // Mode::Notify -> fetches manifest ONLY (1 hit), downloads zero binaries.
    let state_n = root.join("state-notify/update-check.json");
    let cfg_notify = make_cfg(
        &server,
        Mode::Notify,
        "0.7.0-dev.11",
        &bin_dir,
        &state_n,
        100_000,
    )?;
    assert_eq!(
        run_once(&cfg_notify),
        Outcome::Notify("Writfold 0.7.0-dev.12 available · run the installer to update".to_owned())
    );
    assert_eq!(server.hits(), 1);

    // Externally managed path (/usr/local/bin) under Mode::Auto -> Notify only (wiring decide).
    let state_m = root.join("state-managed/update-check.json");
    let mut cfg_managed = make_cfg(
        &server,
        Mode::Auto,
        "0.7.0-dev.11",
        &bin_dir,
        &state_m,
        100_000,
    )?;
    cfg_managed.bin_dir = PathBuf::from("/usr/local/bin");
    cfg_managed.exe_path = PathBuf::from("/usr/local/bin/writfold-agent");
    assert_eq!(
        run_once(&cfg_managed),
        Outcome::Notify("Writfold 0.7.0-dev.12 available · run the installer to update".to_owned())
    );
    assert_eq!(server.hits(), 2);

    // Read-only bin dir under Mode::Auto -> Notify only (non-root check).
    let ro_dir = root.join("ro_bin");
    let _ = std::fs::create_dir_all(&ro_dir);
    let _ = std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555));
    let state_ro = root.join("state-ro/update-check.json");
    let cfg_ro = make_cfg(
        &server,
        Mode::Auto,
        "0.7.0-dev.11",
        &ro_dir,
        &state_ro,
        100_000,
    )?;
    if !fs::is_dir_writable(&ro_dir) {
        assert_eq!(
            run_once(&cfg_ro),
            Outcome::Notify(
                "Writfold 0.7.0-dev.12 available · run the installer to update".to_owned()
            )
        );
    }
    let _ = std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o755));
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn harness_toml_parses_update_mode_and_refuses_in_project_file() {
    let ok_auto =
        crate::roots::parse("schema = \"writfold-harness/1\"\n[update]\nmode = \"notify\"\n");
    assert!(ok_auto.is_ok(), "{ok_auto:?}");
    if let Ok(decl) = ok_auto {
        assert_eq!(decl.update.map(|(m, _)| m), Some(Mode::Notify));
        assert!(decl.operators_only().is_some());
    }
    let ok_off = crate::roots::parse("schema = \"writfold-harness/1\"\n[update]\nmode = \"off\"\n");
    assert!(ok_off.is_ok(), "{ok_off:?}");
    let bad =
        crate::roots::parse("schema = \"writfold-harness/1\"\n[update]\nmode = \"nightly\"\n");
    assert!(bad.is_err());
}
