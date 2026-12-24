//! A crate's source files, found the way the compiler finds them: from the
//! root file along its `mod` declarations. Test code is what a `cfg` or
//! `#[test]` says it is, never what a file is called.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use syn::{Attribute, Item, Meta, punctuated::Punctuated, token::Comma};

pub struct Source {
    /// The module path of the file; empty for the crate root.
    pub module: Vec<String>,
    pub path: PathBuf,
    pub test: bool,
    pub file: syn::File,
    pub lines: usize,
}

pub struct Tree {
    pub sources: Vec<Source>,
    /// Source files under `src/` that no `mod` declaration reaches.
    pub unreached: Vec<PathBuf>,
}

/// Whether an item with these attributes exists only in a test or a
/// bounded-check build.
pub fn test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        let path = attribute.path();
        if path.is_ident("test") {
            return true;
        }
        path.is_ident("cfg")
            && attribute
                .parse_args::<Meta>()
                .is_ok_and(|m| implies_test(&m))
    })
}

fn implies_test(predicate: &Meta) -> bool {
    let path = predicate.path();
    if ["test", "kani", "loom"]
        .iter()
        .any(|name| path.is_ident(name))
    {
        return matches!(predicate, Meta::Path(_));
    }
    let Meta::List(list) = predicate else {
        return false;
    };
    let Ok(parts) = list.parse_args_with(Punctuated::<Meta, Comma>::parse_terminated) else {
        return false;
    };
    if path.is_ident("all") {
        parts.iter().any(implies_test)
    } else if path.is_ident("any") {
        !parts.is_empty() && parts.iter().all(implies_test)
    } else {
        false
    }
}

pub fn load(crate_root: &Path) -> Result<Tree, String> {
    let src = crate_root.join("src");
    let root = ["lib.rs", "main.rs"]
        .iter()
        .map(|name| src.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| format!("no lib.rs or main.rs under {}", src.display()))?;
    let mut sources = Vec::new();
    read(&root, Vec::new(), false, true, &mut sources)?;
    let reached: BTreeSet<_> = sources.iter().map(|source| source.path.clone()).collect();
    let mut files = Vec::new();
    walk(&src, &mut files)?;
    files.retain(|path| !reached.contains(path));
    Ok(Tree {
        sources,
        unreached: files,
    })
}

fn walk(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            walk(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files.sort();
    Ok(())
}

/// `owner` is true for a root or `mod.rs` file, whose children sit beside it.
fn read(
    path: &Path,
    module: Vec<String>,
    test: bool,
    owner: bool,
    sources: &mut Vec<Source>,
) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let file = syn::parse_file(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let test = test || test_only(&file.attrs);
    let beside = path.parent().ok_or("source without a directory")?;
    let below = match path.file_stem() {
        Some(stem) if !owner => beside.join(stem),
        _ => beside.to_path_buf(),
    };
    let place = Place {
        beside,
        below,
        inline: false,
    };
    let mut found = Vec::new();
    declared(&file.items, &module, test, &place, &mut found)?;
    let lines = text.matches('\n').count();
    sources.push(Source {
        module,
        path: path.to_path_buf(),
        test,
        file,
        lines,
    });
    for child in found {
        read(&child.path, child.module, child.test, child.owner, sources)?;
    }
    Ok(())
}

struct Place<'a> {
    beside: &'a Path,
    below: PathBuf,
    inline: bool,
}

struct Child {
    path: PathBuf,
    module: Vec<String>,
    test: bool,
    owner: bool,
}

fn declared(
    items: &[Item],
    module: &[String],
    test: bool,
    place: &Place<'_>,
    found: &mut Vec<Child>,
) -> Result<(), String> {
    for item in items {
        let Item::Mod(node) = item else { continue };
        let name = node.ident.to_string();
        let mut module = module.to_vec();
        module.push(name.clone());
        let test = test || test_only(&node.attrs);
        let given = path_attribute(&node.attrs);
        if let Some((_, items)) = &node.content {
            let inner = Place {
                beside: place.beside,
                below: place.below.join(given.as_deref().unwrap_or(&name)),
                inline: true,
            };
            declared(items, &module, test, &inner, found)?;
            continue;
        }
        let (path, owner) = match given {
            Some(given) if place.inline => (place.below.join(given), true),
            Some(given) => (place.beside.join(given), true),
            None => {
                let flat = place.below.join(format!("{name}.rs"));
                if flat.is_file() {
                    (flat, false)
                } else {
                    (place.below.join(&name).join("mod.rs"), true)
                }
            }
        };
        found.push(Child {
            path,
            module,
            test,
            owner,
        });
    }
    Ok(())
}

fn path_attribute(attributes: &[Attribute]) -> Option<String> {
    attributes.iter().find_map(|attribute| {
        let Meta::NameValue(pair) = &attribute.meta else {
            return None;
        };
        if !pair.path.is_ident("path") {
            return None;
        }
        let syn::Expr::Lit(literal) = &pair.value else {
            return None;
        };
        match &literal.lit {
            syn::Lit::Str(text) => Some(text.value()),
            _ => None,
        }
    })
}
