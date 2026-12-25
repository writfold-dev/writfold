//! A tool of the native harness writes and starts things only in a function
//! that takes a claim (#1430): elsewhere under `tools/`, product code names
//! no call that writes a file, connects or starts a process, except in the
//! functions listed here with their reason. A call imported by its bare
//! name, and a write made by a crate outside `tools/`, are not seen.
//!
//! A Git in a tool is held by two rules: it is built only by
//! `writfold_runtime::git::start` (the boundary check's `git-start`, #1440),
//! and what starts it, `.output()` or `.spawn()` here, takes the claim.
use crate::rust_syntax::is_test;
use serde_json::{Value, json};
use syn::visit::{self, Visit};

const TOOLS: &str = "apps/writfold-agent/src/tools";

/// The functions that take no claim, each by file and name, with why.
pub const EXEMPT: [(&str, &str, &str); 8] = [
    (
        "commit/git.rs",
        "command",
        "builds the Git command; starts nothing",
    ),
    (
        "commit/git.rs",
        "bounded",
        "starts Git for `run`, which takes reading verbs only, and for `change`, which takes a claim",
    ),
    ("run/sandbox.rs", "open", "builds what `supervise` starts"),
    ("run/group.rs", "watched", "builds what `supervise` starts"),
    ("read.rs", "pinned_if", "asks Git which commit a file is at"),
    ("read/pins.rs", "dirs", "asks Git where its folders are"),
    ("ignored.rs", "answer", "asks Git what it ignores"),
    (
        "retain.rs",
        "keep",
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
        // Writes what Git's index stores of each file (#1475).
        "stale" => name == "refresh_stale",
        _ => false,
    }
}

/// Methods that start a process when they take nothing.
const STARTS: [&str; 3] = ["spawn", "output", "status"];

struct Effects<'a> {
    path: &'a str,
    within: &'a str,
    /// Whether the function being read may do an effect.
    may: bool,
    diagnostics: &'a mut Vec<Value>,
}

/// Whether a parameter of this type is a claim in the function's hand:
/// `Claimed`, a reference to one, or a tuple that holds one. A type that only
/// mentions it, such as `Option<&Claimed>`, can be had with none.
fn claim(of: &syn::Type) -> bool {
    match of {
        syn::Type::Reference(one) => claim(&one.elem),
        syn::Type::Paren(one) => claim(&one.elem),
        syn::Type::Tuple(all) => all.elems.iter().any(claim),
        syn::Type::Path(named) => {
            let last = named.path.segments.last();
            last.is_some_and(|last| last.ident == "Claimed")
        }
        _ => false,
    }
}

impl Effects<'_> {
    fn enter(&mut self, signature: &syn::Signature) -> bool {
        let takes = (signature.inputs.iter())
            .any(|input| matches!(input, syn::FnArg::Typed(typed) if claim(&typed.ty)));
        let listed =
            (EXEMPT.iter()).any(|(file, name, _)| *file == self.within && signature.ident == name);
        std::mem::replace(&mut self.may, takes || listed)
    }

    fn found(&mut self, span: proc_macro2::Span, what: &str) {
        if !self.may {
            self.diagnostics.push(json!({"rule": "unclaimed-effect", "path": self.path,
                "line": span.start().line, "column": span.start().column + 1,
                "message": format!("`{what}` in a tool in a function that takes no `&Claimed` (#1430): take the claim, or list the function in tool_effects::EXEMPT with the reason"),
                "severity": "error"}));
        }
    }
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

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let before = self.enter(&node.sig);
        visit::visit_item_fn(self, node);
        self.may = before;
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if is_test(&node.attrs) {
            return;
        }
        let before = self.enter(&node.sig);
        visit::visit_impl_item_fn(self, node);
        self.may = before;
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        if node.args.is_empty() && STARTS.contains(&name.as_str()) {
            self.found(node.method.span(), &format!(".{name}()"));
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        let mut last = node.segments.iter().rev();
        if let (Some(name), Some(owner)) = (last.next(), last.next())
            && effect(&owner.ident.to_string(), &name.ident.to_string())
        {
            let what = format!("{}::{}", owner.ident, name.ident);
            self.found(name.ident.span(), &what);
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
    // `mod` line, which this file does not see. By exact name.
    let mut parts = within.split('/');
    let tests = parts.any(|part| part == "tests" || part == "tests.rs");
    if test || tests {
        return;
    }
    let mut effects = Effects {
        path,
        within,
        may: false,
        diagnostics,
    };
    effects.visit_file(file);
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
        let at = "apps/writfold-agent/src/tools/edit.rs";
        let write = "fn f() { std::fs::write(\"a\", \"b\").ok(); }";
        assert_eq!(found(at, write), 1);
        assert_eq!(found(at, "fn f() { Command::new(\"sh\"); }"), 1);
        for start in ["spawn", "output", "status"] {
            let source = format!("fn f(c: &mut C) {{ c.{start}().ok(); }}");
            assert_eq!(found(at, &source), 1, "{start}");
        }
        let git = "fn f(d: &Path) { start::operator(d, x, \"add\").map(|mut g| g.output()); }";
        assert_eq!(found(at, git), 1);
        assert_eq!(found(at, "fn f(d: &Path) { stale::refresh_stale(d); }"), 1);
        let thread = "fn f(s: &S) { s.spawn(|| 1); }";
        assert_eq!(found(at, thread), 0);
        assert_eq!(found(at, "fn f() { std::fs::read(\"a\").ok(); }"), 0);
        let claimed = "fn f(_: &Claimed<'_>) { std::fs::write(\"a\", \"b\").ok(); }";
        assert_eq!(found(at, claimed), 0);
        let held = "fn f((_, k): (&Claimed, &K)) { std::fs::write(\"a\", \"b\").ok(); }";
        assert_eq!(found(at, held), 0);
        let maybe = "fn f(_: Option<&Claimed>) { std::fs::write(\"a\", \"b\").ok(); }";
        assert_eq!(found(at, maybe), 1);
        let test = "#[cfg(test)] mod t { fn f() { std::fs::write(\"a\", \"b\").ok(); } }";
        assert_eq!(found(at, test), 0);
        let named = "apps/writfold-agent/src/tools/footests.rs";
        assert_eq!(found(named, write), 1);
        let own = "apps/writfold-agent/src/tools/run/tests.rs";
        assert_eq!(found(own, write), 0);
        let listed = "apps/writfold-agent/src/tools/retain.rs";
        assert_eq!(
            found(listed, "fn keep() { std::fs::write(\"a\", \"b\").ok(); }"),
            0
        );
        assert_eq!(found(listed, write), 1);
        let elsewhere = "crates/writfold-kb/src/x.rs";
        assert_eq!(found(elsewhere, write), 0);
    }
}
