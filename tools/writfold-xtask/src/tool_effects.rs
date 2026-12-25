//! A tool of the native harness writes and starts things only through the
//! helpers that take a claim (#1430): elsewhere under `tools/`, product code
//! names no call that writes a file, connects or starts a process. A call
//! imported by its bare name, and a write made by a crate outside `tools/`,
//! are not seen.
use crate::rust_syntax::is_test;
use serde_json::{Value, json};
use syn::visit::{self, Visit};

const TOOLS: &str = "apps/writfold-agent/src/tools";

/// The files that hold the helpers, each with what it may do.
pub const HELPERS: [(&str, &str); 8] = [
    ("edit.rs", "replaces a file, given a claim"),
    ("edit/create.rs", "makes a new file, given a claim"),
    (
        "beyond.rs",
        "makes the folders of a new file, given a claim",
    ),
    ("deliver.rs", "sends a candidate, given a claim"),
    ("commit/git.rs", "starts Git; what writes takes a claim"),
    ("run/sandbox.rs", "builds the command `supervise` starts"),
    ("run/group.rs", "builds the command `supervise` starts"),
    (
        "retain.rs",
        "the session's own store of results, which is no effect of a call",
    ),
];

const WRITES: [&str; 10] = [
    "write",
    "rename",
    "copy",
    "hard_link",
    "remove_file",
    "remove_dir",
    "remove_dir_all",
    "create_dir",
    "create_dir_all",
    "set_permissions",
];

/// Whether the path `a::b` names a call that writes, connects or starts.
fn effect(owner: &str, name: &str) -> bool {
    match owner {
        "fs" => WRITES.contains(&name),
        "File" => name == "create" || name == "create_new",
        "Command" | "OpenOptions" => name == "new",
        "TcpStream" | "UnixStream" => name.starts_with("connect"),
        _ => false,
    }
}

struct Effects<'a> {
    path: &'a str,
    diagnostics: &'a mut Vec<Value>,
}

impl<'ast> Visit<'ast> for Effects<'_> {
    fn visit_item(&mut self, node: &'ast syn::Item) {
        let attrs = match node {
            syn::Item::Mod(m) => &m.attrs,
            syn::Item::Fn(f) => &f.attrs,
            syn::Item::Impl(i) => &i.attrs,
            _ => return visit::visit_item(self, node),
        };
        if !is_test(attrs) {
            visit::visit_item(self, node);
        }
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        let mut last = node.segments.iter().rev();
        if let (Some(name), Some(owner)) = (last.next(), last.next())
            && effect(&owner.ident.to_string(), &name.ident.to_string())
        {
            let span = name.ident.span();
            self.diagnostics.push(json!({"rule": "unclaimed-effect", "path": self.path,
                "line": span.start().line, "column": span.start().column + 1,
                "message": format!("`{}::{}` in a tool outside the helpers that take a claim (#1430): call a helper, or make one and name its file in tool_effects::HELPERS with the reason", owner.ident, name.ident),
                "severity": "error"}));
        }
        visit::visit_path(self, node);
    }
}

/// Check one product source file.
pub fn check(path: &str, file: &syn::File, test: bool, diagnostics: &mut Vec<Value>) {
    let Some(within) = path.strip_prefix(TOOLS).and_then(|p| p.strip_prefix('/')) else {
        return;
    };
    // A test module in a file of its own carries its `cfg(test)` on the
    // `mod` line, which this file does not see.
    let tests = within.ends_with("tests.rs") || within.contains("tests/");
    if test || tests || HELPERS.iter().any(|(helper, _)| *helper == within) {
        return;
    }
    Effects { path, diagnostics }.visit_file(file);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &str, source: &str) -> usize {
        let Ok(file) = syn::parse_file(source) else {
            return usize::MAX;
        };
        let mut out = Vec::new();
        check(path, &file, false, &mut out);
        out.len()
    }

    #[test]
    fn a_raw_write_or_start_in_a_tool_is_refused() {
        let at = "apps/writfold-agent/src/tools/read.rs";
        assert_eq!(
            found(at, "fn f() { std::fs::write(\"a\", \"b\").ok(); }"),
            1
        );
        assert_eq!(found(at, "fn f() { Command::new(\"sh\"); }"), 1);
        assert_eq!(found(at, "fn f() { std::fs::read(\"a\").ok(); }"), 0);
        let test = "#[cfg(test)] mod t { fn f() { std::fs::write(\"a\", \"b\").ok(); } }";
        assert_eq!(found(at, test), 0);
        let helper = "apps/writfold-agent/src/tools/edit.rs";
        assert_eq!(
            found(helper, "fn f() { std::fs::rename(\"a\", \"b\").ok(); }"),
            0
        );
        let elsewhere = "crates/writfold-kb/src/x.rs";
        assert_eq!(
            found(elsewhere, "fn f() { std::fs::write(\"a\", \"b\").ok(); }"),
            0
        );
    }
}
