use crate::syntax::Audit;
use syn::{Path, UseTree, spanned::Spanned};

pub fn path(audit: &mut Audit<'_>, path: &Path) {
    let joined = path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>()
        .join("::");
    inspect(audit, &joined, path.span());
    if !audit.test
        && path.segments.last().is_some_and(|segment| {
            matches!(
                segment.ident.to_string().as_str(),
                "unwrap" | "expect" | "unwrap_unchecked"
            )
        })
    {
        audit.emit(
            "production-panic",
            path.span(),
            "panic-producing associated function",
        );
    }
}

pub fn imports(audit: &mut Audit<'_>, tree: &UseTree, prefix: String) {
    match tree {
        UseTree::Path(path) => imports(audit, &path.tree, format!("{prefix}{}::", path.ident)),
        UseTree::Name(name) => inspect(audit, &format!("{prefix}{}", name.ident), tree.span()),
        UseTree::Rename(rename) => {
            if prefix.is_empty() && rename.ident == "std" {
                audit.emit(
                    "core-io",
                    tree.span(),
                    "renamed std root conceals effect paths",
                );
            }
            inspect(audit, &format!("{prefix}{}", rename.ident), tree.span());
        }
        UseTree::Glob(_) => {
            if prefix == "std::" {
                audit.emit(
                    "core-io",
                    tree.span(),
                    "glob std import conceals effect paths",
                );
            }
            inspect(audit, prefix.trim_end_matches("::"), tree.span());
        }
        UseTree::Group(group) => {
            for child in &group.items {
                imports(audit, child, prefix.clone());
            }
        }
    }
}

/// The one module of `writfold-kb` that may read a file as the standard
/// library does; the others read through it (#1568).
const READS: &str = "crates/writfold-kb/src/files.rs";

fn plain_read(path: &str) -> bool {
    let path = path.strip_prefix("std::").unwrap_or(path);
    matches!(
        path,
        "fs::read" | "fs::read_to_string" | "fs::File::open" | "File::open"
    )
}

/// The one owner of what a repository's URL names (#1673).
const REPO_URL: &str = "crates/writfold-records/src/repo_url.rs";

/// A second normaliser of a URL has to take `.git` off it: refused outside
/// the owner, which offers `without_git` for a name.
pub fn repo_suffix(audit: &mut Audit<'_>, call: &syn::ExprMethodCall) {
    let method = call.method.to_string();
    let suffix = matches!(method.as_str(), "strip_suffix" | "trim_end_matches")
        && matches!(call.args.first(), Some(syn::Expr::Lit(arg))
            if matches!(&arg.lit, syn::Lit::Str(text) if text.value() == ".git"));
    if suffix && !audit.test && audit.path != REPO_URL {
        audit.emit(
            "repo-url-key",
            call.span(),
            format!("a repository's URL is read through {REPO_URL}"),
        );
    }
}

pub fn inspect(audit: &mut Audit<'_>, path: &str, span: proc_macro2::Span) {
    if audit.package == "writfold-kb" && !audit.test && audit.path != READS && plain_read(path) {
        audit.emit(
            "plain-read",
            span,
            format!("{path} waits on a pipe; read through {READS}"),
        );
    }
    let pure = audit.package == "writfold-domain";
    if pure && !audit.test {
        let mut segments = path.split("::");
        if segments.next() == Some("std")
            && matches!(
                segments.next(),
                Some("fs" | "net" | "process" | "env" | "time" | "thread" | "io")
            )
        {
            audit.emit("core-io", span, format!("ambient IO dependency {path}"));
        }
    }
    if audit.package == "writfold-domain" && path.split("::").any(|part| part == "Deserialize") {
        audit.emit(
            "domain-deserialize",
            span,
            "domain deserializer import or implementation",
        );
    }
    if matches!(audit.package, "writfold-domain" | "writfold-app")
        && (path == "serde_json::Value" || path.starts_with("serde_json::value::Value"))
    {
        audit.emit(
            "domain-value",
            span,
            "untyped JSON outside the bounded wire/catalog boundary",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::plain_read;

    #[test]
    fn a_plain_read_is_named_however_it_is_imported() {
        for path in [
            "std::fs::read",
            "std::fs::read_to_string",
            "std::fs::File::open",
            "fs::read",
            "File::open",
        ] {
            assert!(plain_read(path), "{path}");
        }
        for path in [
            "std::fs::read_dir",
            "std::fs::read_link",
            "crate::files::open",
            "writfold_runtime::fs::read_file",
        ] {
            assert!(!plain_read(path), "{path}");
        }
    }
}
