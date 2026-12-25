//! Every path written in code outside tests, with the module that writes it:
//! `use` trees, paths, macro arguments and bodies, attribute arguments and
//! the paths `serde` takes as strings.
use super::tokens;
use super::tree::{Source, test_only};
use syn::{
    Attribute,
    spanned::Spanned,
    visit::{self, Visit},
};

pub struct Written {
    pub module: Vec<String>,
    /// Index of the source file in the tree.
    pub source: usize,
    pub line: usize,
    pub segments: Vec<String>,
    /// A leaf of a `use` tree; `segments` then ends in the imported name.
    pub import: bool,
    pub glob: bool,
    pub rename: Option<String>,
}

pub fn written(sources: &[Source]) -> Vec<Written> {
    let mut found = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        if source.test {
            continue;
        }
        let mut collector = Collector {
            module: source.module.clone(),
            source: index,
            found: &mut found,
        };
        collector.visit_file(&source.file);
    }
    found
}

pub struct Collector<'a> {
    module: Vec<String>,
    source: usize,
    found: &'a mut Vec<Written>,
}

impl Collector<'_> {
    pub fn push(&mut self, segments: Vec<String>, line: usize) {
        self.found.push(Written {
            module: self.module.clone(),
            source: self.source,
            line,
            segments,
            import: false,
            glob: false,
            rename: None,
        });
    }

    fn tree(&mut self, tree: &syn::UseTree, prefix: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.tree(&path.tree, prefix);
                prefix.pop();
            }
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.tree(item, prefix);
                }
            }
            syn::UseTree::Name(name) => self.leaf(prefix, Some(&name.ident), None, tree),
            syn::UseTree::Rename(rename) => {
                let alias = rename.rename.to_string();
                self.leaf(prefix, Some(&rename.ident), Some(alias), tree);
            }
            syn::UseTree::Glob(_) => self.leaf(prefix, None, None, tree),
        }
    }

    fn leaf(
        &mut self,
        prefix: &[String],
        name: Option<&syn::Ident>,
        rename: Option<String>,
        tree: &syn::UseTree,
    ) {
        let mut segments = prefix.to_vec();
        match name {
            // `a::{self}` imports `a` under its own name.
            Some(name) if name == "self" => {}
            Some(name) => segments.push(name.to_string()),
            None => {}
        }
        self.push(segments, tree.span().start().line);
        if let Some(last) = self.found.last_mut() {
            last.import = true;
            last.glob = name.is_none();
            last.rename = rename;
        }
    }
}

/// The attributes of an item, so that a test-only one is skipped whole.
fn attributes(item: &syn::Item) -> &[Attribute] {
    use syn::Item::*;
    match item {
        Const(node) => &node.attrs,
        Enum(node) => &node.attrs,
        ExternCrate(node) => &node.attrs,
        Fn(node) => &node.attrs,
        ForeignMod(node) => &node.attrs,
        Impl(node) => &node.attrs,
        Macro(node) => &node.attrs,
        Mod(node) => &node.attrs,
        Static(node) => &node.attrs,
        Struct(node) => &node.attrs,
        Trait(node) => &node.attrs,
        TraitAlias(node) => &node.attrs,
        Type(node) => &node.attrs,
        Union(node) => &node.attrs,
        Use(node) => &node.attrs,
        _ => &[],
    }
}

/// The attributes of an expression that can stand as a statement.
fn expression(node: &syn::Expr) -> &[Attribute] {
    use syn::Expr::*;
    match node {
        Assign(node) => &node.attrs,
        Async(node) => &node.attrs,
        Await(node) => &node.attrs,
        Binary(node) => &node.attrs,
        Block(node) => &node.attrs,
        Call(node) => &node.attrs,
        Closure(node) => &node.attrs,
        ForLoop(node) => &node.attrs,
        If(node) => &node.attrs,
        Loop(node) => &node.attrs,
        Macro(node) => &node.attrs,
        Match(node) => &node.attrs,
        MethodCall(node) => &node.attrs,
        Path(node) => &node.attrs,
        Return(node) => &node.attrs,
        Struct(node) => &node.attrs,
        Try(node) => &node.attrs,
        While(node) => &node.attrs,
        _ => &[],
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_item(&mut self, node: &'ast syn::Item) {
        if !test_only(attributes(node)) {
            visit::visit_item(self, node);
        }
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        self.module.push(node.ident.to_string());
        visit::visit_item_mod(self, node);
        self.module.pop();
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        for attribute in &node.attrs {
            self.visit_attribute(attribute);
        }
        if node.leading_colon.is_none() {
            self.tree(&node.tree, &mut Vec::new());
        }
    }

    fn visit_item_extern_crate(&mut self, node: &'ast syn::ItemExternCrate) {
        // `extern crate self as name` names the crate root anew.
        if node.ident == "self" {
            self.push(vec!["crate".to_owned()], node.span().start().line);
            if let Some(last) = self.found.last_mut() {
                last.import = true;
                last.rename = node.rename.as_ref().map(|(_, name)| name.to_string());
            }
        }
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        if node.leading_colon.is_none() {
            let segments = node.segments.iter().map(|s| s.ident.to_string()).collect();
            self.push(segments, node.span().start().line);
        }
        visit::visit_path(self, node);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        self.visit_path(&node.path);
        tokens::scan(self, node.tokens.clone(), false);
    }

    fn visit_attribute(&mut self, node: &'ast Attribute) {
        if node.path().is_ident("doc") || node.path().is_ident("cfg") {
            return;
        }
        self.visit_path(node.path());
        match &node.meta {
            syn::Meta::List(list) => {
                let strings = node.path().is_ident("serde");
                tokens::scan(self, list.tokens.clone(), strings);
            }
            syn::Meta::NameValue(pair) => self.visit_expr(&pair.value),
            syn::Meta::Path(_) => {}
        }
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if !test_only(&node.attrs) {
            visit::visit_impl_item_fn(self, node);
        }
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        if !test_only(&node.attrs) {
            visit::visit_trait_item_fn(self, node);
        }
    }

    fn visit_stmt_macro(&mut self, node: &'ast syn::StmtMacro) {
        if !test_only(&node.attrs) {
            visit::visit_stmt_macro(self, node);
        }
    }

    fn visit_local(&mut self, node: &'ast syn::Local) {
        if !test_only(&node.attrs) {
            visit::visit_local(self, node);
        }
    }

    fn visit_expr(&mut self, node: &'ast syn::Expr) {
        if !test_only(expression(node)) {
            visit::visit_expr(self, node);
        }
    }

    fn visit_field(&mut self, node: &'ast syn::Field) {
        if !test_only(&node.attrs) {
            visit::visit_field(self, node);
        }
    }

    fn visit_variant(&mut self, node: &'ast syn::Variant) {
        if !test_only(&node.attrs) {
            visit::visit_variant(self, node);
        }
    }

    fn visit_arm(&mut self, node: &'ast syn::Arm) {
        if !test_only(&node.attrs) {
            visit::visit_arm(self, node);
        }
    }
}
