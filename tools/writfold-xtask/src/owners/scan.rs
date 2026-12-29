//! Source matchers for `owners.toml` marks (`path`, `literal`, `item`) and
//! module `callers` (#1695). Reads source files only; builds nothing.
use super::parse::{Concept, Mark};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use syn::{
    ImplItemFn, ItemEnum, ItemFn, LitStr, Path as SynPath, UseTree, spanned::Spanned, visit::Visit,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub detail: String,
}

/// All workspace source files cached in memory for one owners pass.
pub struct Corpus {
    pub rust: Vec<RustFile>,
    pub scripts: Vec<ScriptFile>,
}

pub struct RustFile {
    pub rel: String,
    pub text: String,
    pub file: std::cell::OnceCell<Option<syn::File>>,
}

impl RustFile {
    pub(super) fn parsed(&self) -> Option<&syn::File> {
        self.file
            .get_or_init(|| syn::parse_file(&self.text).ok())
            .as_ref()
    }
}

pub struct ScriptFile {
    pub rel: String,
    pub text: String,
}

impl Corpus {
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut rust_paths = Vec::new();
        for dir in ["apps", "crates", "tools"] {
            collect_ext(&root.join(dir), "rs", &mut rust_paths);
        }
        rust_paths.sort();
        let mut rust = Vec::with_capacity(rust_paths.len());
        for abs in rust_paths {
            let rel = rel_path(root, &abs);
            if is_test_path(&rel) {
                continue;
            }
            let text = fs::read_to_string(&abs).map_err(|e| format!("{rel}: {e}"))?;
            rust.push(RustFile {
                rel,
                text,
                file: std::cell::OnceCell::new(),
            });
        }
        let mut script_paths = Vec::new();
        for dir in ["scripts", "laws"] {
            collect_ext(&root.join(dir), "py", &mut script_paths);
            collect_ext(&root.join(dir), "sh", &mut script_paths);
        }
        script_paths.sort();
        let mut scripts = Vec::with_capacity(script_paths.len());
        for abs in script_paths {
            let rel = rel_path(root, &abs);
            if rel.contains("test_") || rel.ends_with("_test.py") {
                continue;
            }
            let text = fs::read_to_string(&abs).map_err(|e| format!("{rel}: {e}"))?;
            scripts.push(ScriptFile { rel, text });
        }
        Ok(Corpus { rust, scripts })
    }
}

fn collect_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || name == "target" {
            continue;
        }
        if path.is_dir() {
            collect_ext(&path, ext, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(path);
        }
    }
}

fn rel_path(root: &Path, abs: &Path) -> String {
    abs.strip_prefix(root)
        .unwrap_or(abs)
        .to_string_lossy()
        .replace('\\', "/")
}

fn is_test_path(rel: &str) -> bool {
    rel.contains("/tests/")
        || rel.contains("/examples/")
        || rel.contains("/benches/")
        || rel.ends_with("/tests.rs")
        || rel.ends_with("_tests.rs")
        || rel.contains("/bounded.rs")
}

fn in_scope(rel: &str, scope: &[String]) -> bool {
    if scope.is_empty() {
        return true;
    }
    scope
        .iter()
        .any(|prefix| rel == prefix || rel.starts_with(&format!("{prefix}/")))
}

/// Cheap substring pre-filter: a file cannot match a mark unless it contains
/// every required identifier segment of at least one mark.
fn might_match_any(text: &str, marks: &[Mark]) -> bool {
    marks.iter().any(|m| match m {
        Mark::Path(p) => p
            .strip_prefix("std::")
            .unwrap_or(p)
            .split("::")
            .all(|seg| text.contains(seg)),
        Mark::Literal(needle) => text.contains(needle.as_str()),
        Mark::Item(spec) => {
            if let Some(rest) = spec.strip_prefix("enum with variants ") {
                text.contains("enum ")
                    && rest
                        .split(" and ")
                        .flat_map(|p| p.split(','))
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                        .all(|v| text.contains(v))
            } else if let Some(name) = spec.strip_prefix("fn ") {
                text.contains(name.trim())
            } else {
                true
            }
        }
    })
}

/// Find every mark match for `concept` across the corpus (including owner and
/// second sites — caller subtracts allowed locations).
pub fn find_marks(corpus: &Corpus, concept: &Concept) -> Vec<Hit> {
    if concept.marks.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for rf in &corpus.rust {
        if !in_scope(&rf.rel, &concept.scope) || !might_match_any(&rf.text, &concept.marks) {
            continue;
        }
        let Some(file) = rf.parsed() else {
            continue;
        };
        let mut visitor = MarkVisitor {
            rel: &rf.rel,
            marks: &concept.marks,
            hits: &mut hits,
            in_test: false,
        };
        visitor.visit_file(file);
    }
    for sf in &corpus.scripts {
        if !in_scope(&sf.rel, &concept.scope) {
            continue;
        }
        scan_script(&sf.rel, &sf.text, &concept.marks, &mut hits);
    }
    hits
}

fn scan_script(rel: &str, text: &str, marks: &[Mark], hits: &mut Vec<Hit>) {
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        for mark in marks {
            match mark {
                Mark::Literal(needle) if line.contains(needle.as_str()) => {
                    hits.push(Hit {
                        path: rel.to_owned(),
                        line: idx + 1,
                        detail: format!("literal `{needle}`"),
                    });
                }
                Mark::Item(spec) if spec.starts_with("def ") && trimmed.starts_with(spec) => {
                    hits.push(Hit {
                        path: rel.to_owned(),
                        line: idx + 1,
                        detail: format!("item `{spec}`"),
                    });
                }
                Mark::Path(_) | Mark::Literal(_) | Mark::Item(_) => {}
            }
        }
    }
}

struct MarkVisitor<'a> {
    rel: &'a str,
    marks: &'a [Mark],
    hits: &'a mut Vec<Hit>,
    in_test: bool,
}

pub(super) fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .meta
                .require_list()
                .ok()
                .is_some_and(|list| list.tokens.to_string().contains("test"))
    })
}

fn matches_path(joined: &str, target: &str) -> bool {
    let joined = joined.strip_prefix("std::").unwrap_or(joined);
    let target = target.strip_prefix("std::").unwrap_or(target);
    joined == target || joined.ends_with(&format!("::{target}"))
}

impl MarkVisitor<'_> {
    fn check_path(&mut self, joined: &str, line: usize) {
        if self.in_test {
            return;
        }
        for mark in self.marks {
            if let Mark::Path(target) = mark
                && matches_path(joined, target)
            {
                self.hits.push(Hit {
                    path: self.rel.to_owned(),
                    line,
                    detail: format!("path `{joined}`"),
                });
            }
        }
    }

    fn walk_use(&mut self, tree: &UseTree, prefix: String) {
        match tree {
            UseTree::Path(p) => self.walk_use(&p.tree, format!("{prefix}{}::", p.ident)),
            UseTree::Name(n) => {
                self.check_path(&format!("{prefix}{}", n.ident), n.span().start().line)
            }
            UseTree::Rename(r) => {
                self.check_path(&format!("{prefix}{}", r.ident), r.span().start().line)
            }
            UseTree::Glob(g) => {
                self.check_path(prefix.trim_end_matches("::"), g.span().start().line)
            }
            UseTree::Group(group) => {
                for item in &group.items {
                    self.walk_use(item, prefix.clone());
                }
            }
        }
    }
}

impl<'ast> Visit<'ast> for MarkVisitor<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        let was = self.in_test;
        if is_cfg_test(&node.attrs) {
            self.in_test = true;
        }
        syn::visit::visit_item_mod(self, node);
        self.in_test = was;
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        let was = self.in_test;
        if is_cfg_test(&node.attrs) || node.attrs.iter().any(|a| a.path().is_ident("test")) {
            self.in_test = true;
        }
        if !self.in_test {
            let name = node.sig.ident.to_string();
            for mark in self.marks {
                if let Mark::Item(spec) = mark
                    && spec
                        .strip_prefix("fn ")
                        .is_some_and(|want| want.trim() == name)
                {
                    self.hits.push(Hit {
                        path: self.rel.to_owned(),
                        line: node.sig.ident.span().start().line,
                        detail: format!("item `fn {name}`"),
                    });
                }
            }
        }
        syn::visit::visit_item_fn(self, node);
        self.in_test = was;
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        if !self.in_test {
            let name = node.sig.ident.to_string();
            for mark in self.marks {
                if let Mark::Item(spec) = mark
                    && spec
                        .strip_prefix("fn ")
                        .is_some_and(|want| want.trim() == name)
                {
                    self.hits.push(Hit {
                        path: self.rel.to_owned(),
                        line: node.sig.ident.span().start().line,
                        detail: format!("item `fn {name}`"),
                    });
                }
            }
        }
        syn::visit::visit_impl_item_fn(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast ItemEnum) {
        if !self.in_test {
            let variants: BTreeSet<String> =
                node.variants.iter().map(|v| v.ident.to_string()).collect();
            for mark in self.marks {
                if let Mark::Item(spec) = mark
                    && let Some(rest) = spec.strip_prefix("enum with variants ")
                {
                    let wanted: Vec<&str> = rest
                        .split(" and ")
                        .flat_map(|p| p.split(','))
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                        .collect();
                    if !wanted.is_empty() && wanted.iter().all(|w| variants.contains(*w)) {
                        self.hits.push(Hit {
                            path: self.rel.to_owned(),
                            line: node.ident.span().start().line,
                            detail: format!("item `{spec}`"),
                        });
                    }
                }
            }
        }
        syn::visit::visit_item_enum(self, node);
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        if !self.in_test && !is_cfg_test(&node.attrs) {
            self.walk_use(&node.tree, String::new());
        }
    }

    fn visit_path(&mut self, node: &'ast SynPath) {
        if !self.in_test {
            let joined = node
                .segments
                .iter()
                .map(|s| s.ident.to_string())
                .collect::<Vec<_>>()
                .join("::");
            self.check_path(&joined, node.span().start().line);
        }
        syn::visit::visit_path(self, node);
    }

    fn visit_lit_str(&mut self, node: &'ast LitStr) {
        if !self.in_test {
            let val = node.value();
            for mark in self.marks {
                if let Mark::Literal(needle) = mark
                    && val.contains(needle.as_str())
                {
                    self.hits.push(Hit {
                        path: self.rel.to_owned(),
                        line: node.span().start().line,
                        detail: format!("literal `{needle}`"),
                    });
                }
            }
        }
    }
}
