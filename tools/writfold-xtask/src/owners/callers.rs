//! Module-caller finder for concepts with `parts` and `callers` (#1695).
use super::scan::{Corpus, is_cfg_test};
use std::collections::BTreeMap;
use syn::{Path as SynPath, UseTree, visit::Visit};

/// Find top-level modules inside `owner`'s crate that reference `owner`'s module name.
pub fn find_callers(corpus: &Corpus, owner: &str) -> BTreeMap<String, (String, usize)> {
    let mut found = BTreeMap::new();
    let Some((crate_src, owner_mod)) = owner_crate_and_mod(owner) else {
        return found;
    };
    for rf in &corpus.rust {
        let Some(sub) = rf.rel.strip_prefix(&crate_src) else {
            continue;
        };
        let caller_mod = top_module(sub);
        if caller_mod == owner_mod || caller_mod == "lib" || caller_mod == "main" {
            continue;
        }
        if !rf.text.contains(&owner_mod) {
            continue;
        }
        let Some(file) = rf.parsed() else {
            continue;
        };
        let mut finder = CallerVisitor {
            target: &owner_mod,
            line: None,
            in_test: false,
        };
        finder.visit_file(file);
        if let Some(line) = finder.line {
            found.entry(caller_mod).or_insert((rf.rel.clone(), line));
        }
    }
    found
}

fn owner_crate_and_mod(owner: &str) -> Option<(String, String)> {
    let (prefix, rest) = owner.split_once("/src/")?;
    let module = top_module(rest);
    if module.is_empty() {
        return None;
    }
    Some((format!("{prefix}/src/"), module))
}

fn top_module(rel_under_src: &str) -> String {
    let first = rel_under_src.split('/').next().unwrap_or("");
    first.trim_end_matches(".rs").to_owned()
}

struct CallerVisitor<'a> {
    target: &'a str,
    line: Option<usize>,
    in_test: bool,
}

impl CallerVisitor<'_> {
    fn check_tree(&mut self, tree: &UseTree, after_root: bool) {
        if self.line.is_some() {
            return;
        }
        match tree {
            UseTree::Path(p) => {
                let id = p.ident.to_string();
                if !after_root && (id == "crate" || id == "super") {
                    self.check_tree(&p.tree, true);
                } else if after_root && id == self.target {
                    self.line = Some(p.ident.span().start().line);
                }
            }
            UseTree::Name(n) if after_root && n.ident == self.target => {
                self.line = Some(n.ident.span().start().line);
            }
            UseTree::Rename(r) if after_root && r.ident == self.target => {
                self.line = Some(r.ident.span().start().line);
            }
            UseTree::Group(g) => {
                for item in &g.items {
                    self.check_tree(item, after_root);
                }
            }
            _ => {}
        }
    }
}

impl<'ast> Visit<'ast> for CallerVisitor<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        let was = self.in_test;
        if is_cfg_test(&node.attrs) {
            self.in_test = true;
        }
        syn::visit::visit_item_mod(self, node);
        self.in_test = was;
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        if !self.in_test && !is_cfg_test(&node.attrs) {
            self.check_tree(&node.tree, false);
        }
    }

    fn visit_path(&mut self, node: &'ast SynPath) {
        if !self.in_test && self.line.is_none() {
            let mut segs = node.segments.iter();
            if let (Some(a), Some(b)) = (segs.next(), segs.next())
                && (a.ident == "crate" || a.ident == "super")
                && b.ident == self.target
            {
                self.line = Some(b.ident.span().start().line);
            }
        }
        syn::visit::visit_path(self, node);
    }
}
