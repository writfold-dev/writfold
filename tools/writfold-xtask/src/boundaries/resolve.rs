//! Which module a written path lands in: a table of what each module
//! declares and imports, and a walk along it through re-exports.
use super::tree::{Source, test_only};
use std::collections::{BTreeMap, BTreeSet};
use syn::{Item, UseTree};

#[derive(Default)]
struct Scope {
    modules: BTreeSet<String>,
    items: BTreeSet<String>,
    /// Imported name to its absolute path; `None` for another crate's.
    imports: BTreeMap<String, Option<Vec<String>>>,
    globs: Vec<Vec<String>>,
}

#[derive(Default)]
pub struct Names {
    scopes: BTreeMap<Vec<String>, Scope>,
}

/// Where a path goes: the top-level module it names, and the one that
/// defines what it names when re-exports lead further. `None` is the root.
pub struct Landing {
    pub direct: Option<String>,
    pub defined: Option<String>,
}

impl Names {
    pub fn new(sources: &[Source]) -> Self {
        let mut names = Self::default();
        // Declarations first: an import is read against them.
        for source in sources.iter().filter(|source| !source.test) {
            names.declare(&source.file.items, &source.module);
        }
        for source in sources.iter().filter(|source| !source.test) {
            names.import(&source.file.items, &source.module);
        }
        names
    }

    pub fn top_modules(&self) -> BTreeSet<String> {
        self.scopes
            .get([].as_slice())
            .map(|scope| scope.modules.clone())
            .unwrap_or_default()
    }

    fn declare(&mut self, items: &[Item], module: &[String]) {
        for item in items {
            let scope = self.scopes.entry(module.to_vec()).or_default();
            let named = match item {
                Item::Mod(node) if !test_only(&node.attrs) => {
                    scope.modules.insert(node.ident.to_string());
                    if let Some((_, items)) = &node.content {
                        let mut inner = module.to_vec();
                        inner.push(node.ident.to_string());
                        self.declare(items, &inner);
                    }
                    continue;
                }
                Item::Const(node) => &node.ident,
                Item::Enum(node) => &node.ident,
                Item::Fn(node) => &node.sig.ident,
                Item::Static(node) => &node.ident,
                Item::Struct(node) => &node.ident,
                Item::Trait(node) => &node.ident,
                Item::Type(node) => &node.ident,
                Item::Union(node) => &node.ident,
                Item::Macro(node) => match &node.ident {
                    Some(name) => {
                        // An exported macro is named at the root.
                        if node.attrs.iter().any(|a| a.path().is_ident("macro_export")) {
                            let mut path = module.to_vec();
                            path.push(name.to_string());
                            let root = self.scopes.entry(Vec::new()).or_default();
                            root.imports.insert(name.to_string(), Some(path));
                        }
                        self.scopes
                            .entry(module.to_vec())
                            .or_default()
                            .items
                            .insert(name.to_string());
                        continue;
                    }
                    None => continue,
                },
                _ => continue,
            };
            scope.items.insert(named.to_string());
        }
    }

    fn import(&mut self, items: &[Item], module: &[String]) {
        for item in items {
            match item {
                Item::Mod(node) if !test_only(&node.attrs) => {
                    if let Some((_, items)) = &node.content {
                        let mut inner = module.to_vec();
                        inner.push(node.ident.to_string());
                        self.import(items, &inner);
                    }
                }
                Item::Use(node) if !test_only(&node.attrs) && node.leading_colon.is_none() => {
                    self.tree(&node.tree, &mut Vec::new(), module);
                }
                _ => {}
            }
        }
    }

    fn tree(&mut self, tree: &UseTree, prefix: &mut Vec<String>, module: &[String]) {
        let (name, alias) = match tree {
            UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.tree(&path.tree, prefix, module);
                prefix.pop();
                return;
            }
            UseTree::Group(group) => {
                for item in &group.items {
                    self.tree(item, prefix, module);
                }
                return;
            }
            UseTree::Glob(_) => {
                if let Some(target) = self.absolute(prefix, module) {
                    let scope = self.scopes.entry(module.to_vec()).or_default();
                    scope.globs.push(target);
                }
                return;
            }
            UseTree::Name(name) => (name.ident.to_string(), None),
            UseTree::Rename(rename) => (rename.ident.to_string(), Some(rename.rename.to_string())),
        };
        let mut segments = prefix.clone();
        if name != "self" {
            segments.push(name);
        }
        let Some(alias) = alias.or_else(|| segments.last().cloned()) else {
            return;
        };
        let target = self.absolute(&segments, module);
        // `use name;` of a local declaration must not point at itself.
        let own = target.as_ref().is_some_and(|t| {
            t.len() == module.len() + 1 && t.starts_with(module) && t.last() == Some(&alias)
        });
        if !own {
            let scope = self.scopes.entry(module.to_vec()).or_default();
            scope.imports.insert(alias, target);
        }
    }

    /// The path from the crate root, or `None` for another crate's.
    pub fn absolute(&self, segments: &[String], module: &[String]) -> Option<Vec<String>> {
        let first = segments.first()?;
        let mut base = module.to_vec();
        if first == "crate" || first == "$crate" {
            return Some(segments[1..].to_vec());
        }
        // `self::super::super::a`: each `super` climbs from where `self` is.
        let skipped = usize::from(first == "self");
        let ups = segments[skipped..]
            .iter()
            .take_while(|s| *s == "super")
            .count();
        if skipped + ups > 0 {
            base.truncate(base.len().checked_sub(ups)?);
            return Some(joined(base, &segments[skipped + ups..]));
        }
        let scope = self.scopes.get(module)?;
        let local = scope.modules.contains(first)
            || scope.items.contains(first)
            || scope.imports.contains_key(first);
        local.then(|| joined(base, segments))
    }

    pub fn land(&self, path: &[String]) -> Option<Landing> {
        let head = path.first()?;
        let root = self.scopes.get([].as_slice())?;
        let direct = if root.modules.contains(head) {
            Some(head.clone())
        } else if let Some(import) = root.imports.get(head) {
            // A re-export at the root counts as its module; another
            // crate's is not an edge of this one.
            import.as_ref()?.first().cloned()
        } else if let Some(glob) = root.globs.iter().find(|glob| self.has(glob, head)) {
            glob.first().cloned()
        } else {
            None
        };
        Some(Landing {
            direct,
            defined: self.defined(path, 0),
        })
    }

    fn has(&self, module: &[String], name: &str) -> bool {
        self.scopes.get(module).is_some_and(|scope| {
            scope.modules.contains(name)
                || scope.items.contains(name)
                || scope.imports.contains_key(name)
        })
    }

    fn defined(&self, path: &[String], depth: usize) -> Option<String> {
        let mut at: Vec<String> = Vec::new();
        for (index, segment) in path.iter().enumerate() {
            let Some(scope) = self.scopes.get(&at) else {
                break;
            };
            if scope.modules.contains(segment) {
                at.push(segment.clone());
                continue;
            }
            let rest = &path[index + 1..];
            if depth < 16 {
                if let Some(Some(target)) = scope.imports.get(segment) {
                    return self.defined(&joined(target.clone(), rest), depth + 1);
                }
                if !scope.items.contains(segment)
                    && let Some(glob) = scope.globs.iter().find(|glob| self.has(glob, segment))
                {
                    return self.defined(&joined(glob.clone(), &path[index..]), depth + 1);
                }
            }
            break;
        }
        at.first().cloned()
    }
}

fn joined(mut base: Vec<String>, rest: &[String]) -> Vec<String> {
    base.extend_from_slice(rest);
    base
}
