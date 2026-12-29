use crate::rings;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub fn check(metadata: &Value, diagnostics: &mut Vec<Value>) -> Result<(), String> {
    let packages = metadata["packages"]
        .as_array()
        .ok_or("metadata packages missing")?;
    let members = metadata["workspace_members"]
        .as_array()
        .ok_or("workspace members missing")?;
    let nodes = metadata["resolve"]["nodes"]
        .as_array()
        .ok_or("resolved dependency graph missing")?;
    let by_id: BTreeMap<_, _> = packages
        .iter()
        .filter_map(|package| package["id"].as_str().map(|id| (id, package)))
        .collect();
    let local: BTreeSet<_> = members.iter().filter_map(Value::as_str).collect();
    if local.is_empty() || by_id.len() != packages.len() {
        return Err("invalid package identities".into());
    }
    let edges: BTreeMap<_, _> = nodes
        .iter()
        .filter_map(|node| node["id"].as_str().map(|id| (id, node)))
        .collect();
    let root = Path::new(
        metadata["workspace_root"]
            .as_str()
            .ok_or("workspace root missing")?,
    );
    for id in &local {
        let package = by_id
            .get(id)
            .ok_or("workspace member absent from packages")?;
        let name = package["name"].as_str().ok_or("package name missing")?;
        let Some(place) = rings::place(name) else {
            issue(
                diagnostics,
                "architecture",
                name,
                "unclassified workspace member",
            );
            continue;
        };
        declarations(root, name, package, &place, diagnostics)?;
        let mut seen = BTreeSet::new();
        walk(id, name, &by_id, &edges, &local, &mut seen, diagnostics)?;
    }
    Ok(())
}

/// A `testing` feature lets a test make what only a claim or the engine
/// otherwise makes (#1430), so no normal or build dependency turns one on,
/// and no default does.
fn testing_stays_out(name: &str, package: &Value, diagnostics: &mut Vec<Value>) {
    let testing = |list: &Value| {
        let mut words = list.as_array().into_iter().flatten();
        words.any(|word| word.as_str().is_some_and(|word| word.ends_with("testing")))
    };
    if testing(&package["features"]["default"]) {
        issue(
            diagnostics,
            "testing-feature",
            name,
            "a default turns on `testing`",
        );
    }
    for dependency in package["dependencies"].as_array().into_iter().flatten() {
        if dependency["kind"] != "dev" && testing(&dependency["features"]) {
            let target = dependency["name"].as_str().unwrap_or("?");
            issue(diagnostics, "testing-feature", name, target);
        }
    }
}

fn declarations(
    root: &Path,
    name: &str,
    package: &Value,
    place: &rings::Place,
    diagnostics: &mut Vec<Value>,
) -> Result<(), String> {
    testing_stays_out(name, package, diagnostics);
    let manifest = Path::new(
        package["manifest_path"]
            .as_str()
            .ok_or("manifest missing")?,
    );
    if !place.located(root, name, manifest) {
        issue(
            diagnostics,
            "placement",
            name,
            &manifest.display().to_string(),
        );
    }
    if !place.targets_match(name, package)? {
        issue(
            diagnostics,
            "binary-owner",
            name,
            "unexpected binary targets",
        );
    }
    // Cargo's declaration list retains disabled optional, renamed, build,
    // dev and target-specific dependencies, independent of the host graph.
    for dependency in package["dependencies"]
        .as_array()
        .ok_or("dependencies missing")?
    {
        let target = dependency["name"]
            .as_str()
            .ok_or("dependency name missing")?;
        let admitted = !dependency["path"].is_string() || place.permits(target);
        if !admitted {
            issue(
                diagnostics,
                "architecture",
                name,
                &format!("forbidden local dependency {target} ({dependency})"),
            );
        }
        if forbidden_tls(target) {
            issue(diagnostics, "tls", name, target);
        }
    }
    Ok(())
}

fn walk<'a>(
    id: &'a str,
    owner: &str,
    packages: &BTreeMap<&'a str, &'a Value>,
    edges: &BTreeMap<&'a str, &'a Value>,
    local: &BTreeSet<&str>,
    seen: &mut BTreeSet<&'a str>,
    diagnostics: &mut Vec<Value>,
) -> Result<(), String> {
    if !seen.insert(id) {
        return Ok(());
    }
    let package = packages.get(id).ok_or("resolved package absent")?;
    let name = package["name"]
        .as_str()
        .ok_or("resolved package name absent")?;
    if owner == "writfold" && !local.contains(id) && !rings::kb_dependency(name) {
        issue(diagnostics, "kb-dependency", owner, name);
    }
    if forbidden_tls(name) {
        issue(diagnostics, "tls", owner, name);
    }
    network(owner, name, diagnostics);
    let platform = matches!(owner, "writfold-crawl" | "writfold-fetch") && http_closure(name);
    if sqlite_closure(name)
        && !platform
        && !matches!(
            owner,
            "writfold-index" | "writfold-kb" | "writfold-app" | "writfold" | "writfold-agent"
        )
    {
        issue(
            diagnostics,
            "native-dependency",
            owner,
            &format!(
                "{name} compiles native code and is admitted only for writfold-index / writfold-kb"
            ),
        );
    }
    if terminal_closure(name)
        && !platform
        && !git_runtime_shim(owner, name)
        && owner != "writfold-agent"
        && !(matches!(owner, "writfold-app" | "writfold") && cli_closure(name))
        && !(owner == "writfold" && name == "unicode-width")
    {
        issue(
            diagnostics,
            "terminal-dependency",
            owner,
            &format!("{name} is the terminal stack, admitted only for the agent"),
        );
    }
    if owner == "writfold-domain" && !local.contains(id) && !pure_dependency(name) {
        issue(
            diagnostics,
            "core-dependency",
            owner,
            &format!("unadmitted external dependency {name}"),
        );
    }
    let node = edges.get(id).ok_or("resolved node absent")?;
    for dependency in node["deps"].as_array().ok_or("resolved deps absent")? {
        if loom_only(dependency) {
            continue;
        }
        let next = dependency["pkg"]
            .as_str()
            .ok_or("resolved dependency identity absent")?;
        if local.contains(id) {
            let target = packages.get(next).ok_or("edge target absent")?;
            let target_name = target["name"].as_str().ok_or("edge target name absent")?;
            if local.contains(next)
                && !rings::place(name).is_some_and(|place| place.permits(target_name))
            {
                issue(
                    diagnostics,
                    "architecture",
                    name,
                    &format!("resolved edge to {target_name}: {dependency}"),
                );
            }
        }
        walk(next, owner, packages, edges, local, seen, diagnostics)?;
    }
    Ok(())
}

fn loom_only(dependency: &Value) -> bool {
    dependency["dep_kinds"].as_array().is_some_and(|kinds| {
        !kinds.is_empty()
            && kinds
                .iter()
                .all(|k| k["target"].as_str() == Some("cfg(loom)"))
    })
}

fn network(owner: &str, name: &str, diagnostics: &mut Vec<Value>) {
    if network_closure(name)
        && !matches!(
            owner,
            "writfold-agent" | "writfold-crawl" | "writfold-fetch"
        )
    {
        let why = format!(
            "{name} is a network client, admitted only for the agent, the crawler and their fetch crate"
        );
        issue(diagnostics, "network-dependency", owner, &why);
    }
}

fn forbidden_tls(name: &str) -> bool {
    name == "native-tls"
        || name == "tokio-native-tls"
        || name == "hyper-tls"
        || name == "openssl"
        || name.starts_with("openssl-")
}

/// HTTP clients and the TLS stack under them. The `writfold` binary, the KB
/// and the libraries stay network-free (#412): only the applications that
/// speak to a provider or fetch pages link them.
fn network_closure(name: &str) -> bool {
    name.starts_with("ureq")
        || name.starts_with("rustls")
        || name.starts_with("webpki")
        || name.starts_with("hyper")
        || name.starts_with("reqwest")
        || matches!(
            name,
            "ring" | "h2" | "tungstenite" | "attohttpc" | "minreq" | "isahc" | "curl"
        )
}

/// What `ureq`'s TLS stack builds with beyond the HTTP crates themselves:
/// `ring`'s C build (`cc` and its helpers), `log`, and the Windows import
/// shims. Admitted for the crawler, as for the agent; never for the KB.
fn http_closure(name: &str) -> bool {
    name.starts_with("windows_")
        || matches!(
            name,
            "log" | "windows-targets" | "cc" | "find-msvc-tools" | "shlex"
        )
}

/// The reviewed closure that compiles the bundled SQLite amalgamation (C,
/// through `cc`) into the static binary, with its Rust wrapper. It is
/// admitted only where the KB index needs it; anywhere else it is an
/// unclassified change.
fn sqlite_closure(name: &str) -> bool {
    matches!(
        name,
        "rusqlite"
            | "libsqlite3-sys"
            | "cc"
            | "find-msvc-tools"
            | "shlex"
            | "pkg-config"
            | "vcpkg"
            | "hashlink"
            | "fallible-iterator"
            | "fallible-streaming-iterator"
    )
}

/// The reviewed closure of crossterm 0.28 (the harness terminal's input and
/// raw mode): its signal, event-loop and platform crates. Crates the rest of
/// the workspace already resolves by name (`libc`, `bitflags`, `rustix`, …)
/// are not listed. Admitted only for `writfold-agent` (#487); `writfold`
/// measures cells with `unicode-width` alone. Anywhere else it is an
/// unclassified change.
fn terminal_closure(name: &str) -> bool {
    [
        "crossterm",
        "signal-hook",
        "winapi",
        "windows_",
        "windows-targets",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
        || matches!(
            name,
            "lock_api"
                | "log"
                | "mio"
                | "parking_lot"
                | "parking_lot_core"
                | "redox_syscall"
                | "scopeguard"
                | "unicode-segmentation"
                | "unicode-width"
        )
}

/// Pure-Rust synchronization and platform shims pulled in by the `gix-*`
/// read-only Git crates (`writfold-runtime`, #1894, RFC
/// 2026-12-29-gix-readonly-git). Admitted for `writfold-runtime` and its
/// downstream Core crates while keeping `crossterm`, `signal-hook*`, `mio`
/// and `unicode-width` strictly restricted to the agent.
fn git_runtime_shim(owner: &str, name: &str) -> bool {
    matches!(
        owner,
        "writfold-runtime" | "writfold-index" | "writfold-kb" | "writfold-app" | "writfold"
    ) && gix_closure(name)
}

fn gix_closure(name: &str) -> bool {
    matches!(
        name,
        "lock_api"
            | "log"
            | "parking_lot"
            | "parking_lot_core"
            | "redox_syscall"
            | "scopeguard"
            | "winapi-util"
    )
}

/// clap and the crates it builds with (#55): the argument parser of
/// `writfold` and `writfold kb`, pure Rust with no IO of its own. `heck`
/// (derive names) and `strsim` (did-you-mean) are also in the terminal
/// stack; through clap they are admitted for `writfold-app` too.
fn cli_closure(name: &str) -> bool {
    name.starts_with("clap")
        || name.starts_with("anstyle")
        || matches!(
            name,
            "anstream" | "colorchoice" | "utf8parse" | "is_terminal_polyfill" | "heck" | "strsim"
        )
}

fn pure_dependency(name: &str) -> bool {
    // Exact reviewed pure arithmetic/proof/compiler-support closure. New
    // dependencies need classification, not an IO denylist that silently ages.
    matches!(
        name,
        "num-bigint"
            | "num-integer"
            | "num-traits"
            | "autocfg"
            | "syn"
            | "quote"
            | "proc-macro2"
            | "unicode-ident"
            | "convert_case"
            | "synstructure"
            | "indexmap"
            | "hashbrown"
            | "equivalent"
            | "tauten"
            | "tauten-macros"
            | "tauten-pool-kernel"
    )
}

fn issue(diagnostics: &mut Vec<Value>, rule: &str, package: &str, message: &str) {
    diagnostics.push(json!({"rule":rule,"package":package,"message":message,"severity":"error"}));
}
