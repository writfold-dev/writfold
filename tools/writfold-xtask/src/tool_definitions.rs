//! `xtask quality` check for the one table of model-visible tool definitions
//! (#1742, RFC `docs/rfcs/2026-12-26-the-surface-a-model-sees.md`).
//!
//! Refuses:
//! 1. an offered tool in `provider/tools.rs` with no line in `definitions/table.rs`;
//! 2. a multi-operation line (`operation` containing `+`) with `bound: None`;
//! 3. a missing `tests/golden/definitions.txt` or one missing any tool in the table.
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

const OFFERED: &str = "apps/writfold-agent/src/provider/tools.rs";
const TABLE: &str = "apps/writfold-agent/src/definitions/table.rs";
const GOLDEN: &str = "apps/writfold-agent/tests/golden/definitions.txt";

pub fn check(root: &Path, diagnostics: &mut Vec<Value>) -> Result<(), String> {
    let offered_path = root.join(OFFERED);
    if !offered_path.is_file() {
        return Ok(());
    }
    let offered_src = fs::read_to_string(&offered_path).map_err(|e| format!("{OFFERED}: {e}"))?;
    let offered = parse_known_tools(&offered_src);
    let table_path = root.join(TABLE);
    let Ok(table_src) = fs::read_to_string(&table_path) else {
        say(
            diagnostics,
            "tool-definition-missing",
            TABLE,
            1,
            "definitions table is missing".into(),
        );
        return Ok(());
    };
    let rows = parse_table_rows(&table_src);
    let listed: BTreeSet<&str> = rows.iter().map(|r| r.tool.as_str()).collect();
    for (tool, line) in &offered {
        if !listed.contains(tool.as_str()) {
            say(
                diagnostics,
                "tool-definition-missing",
                OFFERED,
                *line,
                format!("offered tool `{tool}` has no line in `{TABLE}`"),
            );
        }
    }
    for row in &rows {
        if row.operation.contains('+') && !row.has_bound {
            say(
                diagnostics,
                "tool-definition-bound",
                TABLE,
                row.line,
                format!(
                    "multi-operation tool `{}` ({}) must declare a `bound`",
                    row.tool, row.operation
                ),
            );
        }
    }
    let golden_path = root.join(GOLDEN);
    match fs::read_to_string(&golden_path) {
        Ok(golden) => {
            for tool in &listed {
                if !golden.lines().any(|l| l.starts_with(&format!("{tool} ")) || l.starts_with(&format!("{tool}|"))) {
                    say(
                        diagnostics,
                        "tool-definition-golden",
                        GOLDEN,
                        1,
                        format!("golden definitions table is missing `{tool}`; re-bless with WRITFOLD_BLESS=1"),
                    );
                }
            }
        }
        Err(_) => say(
            diagnostics,
            "tool-definition-golden",
            GOLDEN,
            1,
            "golden definitions table is missing; generate with WRITFOLD_BLESS=1 cargo test -p writfold-agent definitions".into(),
        ),
    }
    Ok(())
}

fn say(diagnostics: &mut Vec<Value>, rule: &str, path: &str, line: usize, message: String) {
    diagnostics.push(json!({
        "rule": rule,
        "severity": "error",
        "path": path,
        "line": line,
        "message": message,
    }));
}

fn parse_known_tools(src: &str) -> Vec<(String, usize)> {
    let mut in_known = false;
    let mut out = Vec::new();
    for (idx, line) in src.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("fn known(") {
            in_known = true;
            continue;
        }
        if !in_known {
            continue;
        }
        if trimmed == "}" {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix('"')
            && let Some((name, after)) = rest.split_once('"')
            && after.trim_start().starts_with("=>")
        {
            out.push((name.to_owned(), idx + 1));
        }
    }
    out
}

struct ParsedRow {
    tool: String,
    operation: String,
    has_bound: bool,
    line: usize,
}

fn parse_table_rows(src: &str) -> Vec<ParsedRow> {
    let mut rows = Vec::new();
    let mut in_row = false;
    let (mut tool, mut op, mut has_bound, mut start_line) =
        (String::new(), String::new(), false, 1_usize);
    for (idx, line) in src.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("DefinitionRow {") {
            in_row = true;
            tool.clear();
            op.clear();
            has_bound = false;
            start_line = idx + 1;
            continue;
        }
        if !in_row {
            continue;
        }
        if let Some(v) = field_str(trimmed, "tool:") {
            tool = v;
        } else if let Some(v) = field_str(trimmed, "operation:") {
            op = v;
        } else if let Some(rest) = trimmed.strip_prefix("bound:") {
            has_bound = rest.trim().starts_with("Some(");
        } else if trimmed == "}," || trimmed == "}" {
            if !tool.is_empty() {
                rows.push(ParsedRow {
                    tool: std::mem::take(&mut tool),
                    operation: std::mem::take(&mut op),
                    has_bound,
                    line: start_line,
                });
            }
            in_row = false;
        }
    }
    rows
}

fn field_str(line: &str, prefix: &str) -> Option<String> {
    let rest = line.strip_prefix(prefix)?.trim();
    let rest = rest.strip_prefix('"')?;
    let (val, _) = rest.split_once('"')?;
    Some(val.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_root(tag: &str) -> std::path::PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "writfold-xtask-defs-{}-{tag}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        let _ = fs::create_dir_all(&p);
        p
    }

    #[test]
    fn planted_tool_without_line_and_unbounded_multi_op_both_fail() -> Result<(), String> {
        let root = temp_root("missing");
        let write = |rel: &str, body: &str| {
            let p = root.join(rel);
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(p, body);
        };
        write(
            OFFERED,
            "fn known(name: &str) {\n match name {\n \"read\" => (),\n \"unlisted_tool\" => (),\n _ => return None,\n }\n}\n",
        );
        write(
            TABLE,
            "DefinitionRow {\n tool: \"read\",\n operation: \"look + change\",\n bound: None,\n},\n",
        );
        write(GOLDEN, "read       | file | look | files | -\n");
        let mut diags = Vec::new();
        check(&root, &mut diags)?;
        let rules: Vec<&str> = diags.iter().filter_map(|d| d["rule"].as_str()).collect();
        assert!(rules.contains(&"tool-definition-missing"), "{diags:?}");
        assert!(rules.contains(&"tool-definition-bound"), "{diags:?}");
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
