#![forbid(unsafe_code)]
mod boundaries;
mod claims;
mod conventions;
mod graph;
mod kernels;
mod macros;
mod owners;
mod rings;
mod rust_attributes;
mod rust_json_macro;
mod rust_macro_audit;
mod rust_matches_macro;
mod rust_safety;
mod rust_syntax;
mod source;
mod syntax;
mod tokens;
mod tool_definitions;
mod tool_effects;

use serde_json::json;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

fn run() -> Result<bool, Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("quality") => {}
        Some("boundaries") => return Ok(boundaries::run(args)?),
        Some("kernels") => return Ok(kernels::run(args)?),
        Some("owners") => return Ok(owners::run(args)?),
        _ => {
            return Err(
                "usage: writfold-xtask quality --root PATH --metadata PATH --report PATH, boundaries, kernels, or owners"
                    .into(),
            );
        }
    }
    let mut options = BTreeMap::new();
    while let Some(key) = args.next() {
        if !matches!(key.as_str(), "--root" | "--metadata" | "--report") {
            return Err(format!("unknown option {key}").into());
        }
        let value = args.next().ok_or("option value missing")?;
        if options.insert(key, value).is_some() {
            return Err("duplicate option".into());
        }
    }
    let root = PathBuf::from(options.get("--root").ok_or("--root required")?).canonicalize()?;
    let metadata = fs::read(options.get("--metadata").ok_or("--metadata required")?)?;
    let metadata = serde_json::from_slice(&metadata)?;
    let report = options.get("--report").ok_or("--report required")?;
    let mut diagnostics = Vec::new();
    graph::check(&metadata, &mut diagnostics)?;
    tool_definitions::check(&root, &mut diagnostics)?;
    let mut idle = Vec::new();
    claims::check(&root, &mut idle)?;
    // Named on the terminal too: the report is a file of many findings.
    for one in &idle {
        let said = (
            one["path"].as_str(),
            one["line"].as_u64(),
            one["message"].as_str(),
        );
        if let (Some(path), Some(line), Some(message)) = said {
            writeln!(io::stderr(), "{path}:{line}: {message}")?;
        }
    }
    diagnostics.extend(idle);
    // Beside the source audit, so that the gate waits for the longer of the two.
    std::thread::scope(|scope| {
        let bounds = scope.spawn(|| {
            let mut found = Vec::new();
            boundaries::quality(&root, &metadata, &mut found).map(|()| found)
        });
        let owned = scope.spawn(|| {
            let mut found = Vec::new();
            owners::quality(&root, &mut found).map(|()| found)
        });
        source::check(&root, &metadata, &mut diagnostics)?;
        let found = bounds
            .join()
            .map_err(|panic| format!("the boundary check failed: {panic:?}"))??;
        diagnostics.extend(found);
        let owned = owned
            .join()
            .map_err(|panic| format!("the owners check failed: {panic:?}"))??;
        diagnostics.extend(owned);
        Ok::<_, String>(())
    })?;
    let success = !diagnostics.iter().any(|item| item["severity"] == "error");
    fs::write(
        report,
        serde_json::to_vec_pretty(&json!({"schema":1,"complete":true,"success":success,
        "scope":"all workspace Rust files, macro templates, declared and resolved Cargo dependencies",
        "diagnostics":diagnostics}))?,
    )?;
    Ok(success)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("quality infrastructure error: {error}");
            ExitCode::FAILURE
        }
    }
}
