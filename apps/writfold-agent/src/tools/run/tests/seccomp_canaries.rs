//! The system-call filter in a real sandbox (#649): a denied call fails,
//! and the common toolchains still work.
use super::*;

/// A line run in the sandbox: its status and text.
fn sandboxed(name: &str, line: &str) -> Result<(Status, String), String> {
    let out = tool(name)?.run_given(&call(line, serde_json::json!({})), &mut |_| {});
    Ok((out.status, out.text))
}

#[test]
fn a_denied_system_call_fails_with_eperm_in_the_sandbox() -> TestResult {
    if !contained() || writfold_runtime::contain::seccomp::denied().is_none() {
        return Ok(());
    }
    let (_, here) = sandboxed("seccomp-has", "command -v python3 || echo none")?;
    if here.starts_with("none") {
        eprintln!("python3 is not in the sandbox; the canary is skipped");
        return Ok(());
    }
    // `ptrace(PTRACE_TRACEME)` succeeds unfiltered; the filter makes it EPERM.
    let probe = "python3 -c 'import ctypes; l = ctypes.CDLL(None, use_errno=True); \
                 print(l.ptrace(0, 0, 0, 0), ctypes.get_errno())'";
    let (_, text) = sandboxed("seccomp-ptrace", probe)?;
    assert!(text.starts_with("-1 1\n"), "{text}");
    // A call that is not denied still works.
    let (_, ok) = sandboxed(
        "seccomp-getpid",
        "python3 -c 'import os; print(os.getpid() > 0)'",
    )?;
    assert!(ok.starts_with("True\n"), "{ok}");
    Ok(())
}

/// Where a program on this process's own PATH lives: the folder holding
/// its `bin`, resolved, so a sandbox can bind it read-only.
fn root_of(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find_map(|file| std::fs::canonicalize(file).ok())?;
    let bin = found.parent()?;
    Some(bin.parent()?.to_owned())
}

#[test]
fn the_common_toolchains_still_work_under_the_filter() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let mut ran = Vec::new();
    for (name, line) in [
        (
            "git",
            "git --version && git init -q /tmp/g && git -C /tmp/g status -s",
        ),
        (
            "python3",
            "python3 -c 'import json, subprocess; print(json.dumps([1]))'",
        ),
        ("node", "node -e 'console.log(JSON.stringify([1]))'"),
        ("cargo", "cargo --version"),
        (
            "rustc",
            "echo 'fn main() { println!(\"hi\"); }' > /tmp/h.rs && rustc -o /tmp/h /tmp/h.rs && /tmp/h",
        ),
    ] {
        let Some(root) = root_of(name) else {
            continue;
        };
        let mut run = tool("toolchain")?;
        run.roots = crate::roots::Shared::from(crate::roots::Roots {
            bind: vec![root.clone()],
            path: vec![root.join("bin")],
            ..Default::default()
        });
        let out = run.run_given(&call(line, serde_json::json!({})), &mut |_| {});
        assert_eq!(out.status, Status::Ok, "{name}: {}", out.text);
        assert!(
            !out.text.contains("Operation not permitted"),
            "{name}: {}",
            out.text
        );
        ran.push(name);
    }
    eprintln!("toolchains exercised in the sandbox: {ran:?}");
    Ok(())
}
