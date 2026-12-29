//! Locate every non-test function in `crates/writfold-core/src`, insert
//! `#[deprecated(note = "probe:<path>")]` markers in a scratch tree, and
//! record each function's post-insertion line span so intra-core call edges
//! can be traced back to external workspace callers (#1692).
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use syn::{ImplItem, Item, Type, spanned::Spanned};

/// Line span (1-indexed, inclusive) of one marked function in a scratch file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FnSpan {
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
}

/// Every marked function path plus line spans keyed by relative path
/// (`crates/writfold-core/src/...`).
pub struct Marked {
    pub found: BTreeSet<String>,
    pub spans: BTreeMap<String, Vec<FnSpan>>,
}

/// Mark every non-test function and inherent method under `core_src`.
pub fn mark_all(core_src: &Path) -> Result<Marked, String> {
    let mut files = Vec::new();
    collect_rs(core_src, &mut files)?;
    let mut found = BTreeSet::new();
    let mut spans: BTreeMap<String, Vec<FnSpan>> = BTreeMap::new();
    for file in files {
        let Some(prefix) = module_prefix(core_src, &file) else {
            continue;
        };
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let parsed =
            syn::parse_file(&text).map_err(|e| format!("{}: parse error: {e}", file.display()))?;
        let starts = line_starts(&text);
        let mut hits = Vec::new();
        visit_items(&parsed.items, &prefix, &starts, &mut hits, &mut found);
        if hits.is_empty() {
            continue;
        }
        hits.sort_by_key(|h| h.offset);
        let updated = apply_insertions(&text, &hits);
        fs::write(&file, &updated).map_err(|e| format!("{}: {e}", file.display()))?;
        let rel = rel_key(core_src, &file)?;
        spans.insert(rel, shifted_spans(&hits));
    }
    Ok(Marked { found, spans })
}

/// Find the innermost function containing `line` in `file_spans`.
pub fn enclosing(file_spans: &[FnSpan], line: usize) -> Option<&str> {
    file_spans
        .iter()
        .filter(|s| s.start_line <= line && line <= s.end_line)
        .min_by_key(|s| s.end_line - s.start_line)
        .map(|s| s.path.as_str())
}

struct Hit {
    offset: usize,
    path: String,
    start_line: usize,
    end_line: usize,
}

fn apply_insertions(text: &str, hits: &[Hit]) -> String {
    let mut out = text.to_owned();
    for hit in hits.iter().rev() {
        let attr = format!("#[deprecated(note = \"probe:{}\")]\n", hit.path);
        out.insert_str(hit.offset, &attr);
    }
    out
}

fn shifted_spans(hits: &[Hit]) -> Vec<FnSpan> {
    hits.iter()
        .enumerate()
        .map(|(i, hit)| {
            // Each earlier insertion added one newline line before this item,
            // plus one for this item's own attribute line.
            let shift = i + 1;
            let nested = hits
                .iter()
                .filter(|o| o.offset > hit.offset && o.end_line <= hit.end_line)
                .count();
            FnSpan {
                path: hit.path.clone(),
                start_line: hit.start_line + shift,
                end_line: hit.end_line + shift + nested,
            }
        })
        .collect()
}

fn rel_key(core_src: &Path, file: &Path) -> Result<String, String> {
    let rel = file
        .strip_prefix(core_src)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let tail = rel.to_string_lossy().replace('\\', "/");
    Ok(format!("crates/writfold-core/src/{tail}"))
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        entries.push(entry.path());
    }
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_rs(&path, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn module_prefix(core_src: &Path, file: &Path) -> Option<Vec<String>> {
    let rel = file.strip_prefix(core_src).ok()?;
    let mut parts: Vec<String> = rel
        .iter()
        .filter_map(|p| p.to_str().map(str::to_owned))
        .collect();
    let last = parts.pop()?;
    if last == "tests.rs" || parts.iter().any(|p| p == "tests") {
        return None;
    }
    let stem = last.strip_suffix(".rs")?;
    if stem != "lib" && stem != "mod" {
        parts.push(stem.to_owned());
    }
    Some(parts)
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (idx, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

fn offset_of(starts: &[usize], span: proc_macro2::Span) -> usize {
    let loc = span.start();
    let base = starts.get(loc.line.saturating_sub(1)).copied().unwrap_or(0);
    base + loc.column
}

fn join_path(prefix: &[String], tail: &[&str]) -> String {
    let mut all: Vec<&str> = prefix.iter().map(String::as_str).collect();
    all.extend(tail);
    all.join(".")
}

fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .meta
                .require_list()
                .ok()
                .is_some_and(|list| list.tokens.to_string().trim() == "test")
    })
}

fn type_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(tp) => tp.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

fn visit_items(
    items: &[Item],
    prefix: &[String],
    starts: &[usize],
    hits: &mut Vec<Hit>,
    found: &mut BTreeSet<String>,
) {
    for item in items {
        match item {
            Item::Fn(func) if !is_cfg_test(&func.attrs) => {
                let name = func.sig.ident.to_string();
                let path = join_path(prefix, &[&name]);
                let span = func.span();
                hits.push(Hit {
                    offset: offset_of(starts, span),
                    path: path.clone(),
                    start_line: span.start().line,
                    end_line: span.end().line,
                });
                found.insert(path);
            }
            Item::Impl(imp) if imp.trait_.is_none() && !is_cfg_test(&imp.attrs) => {
                let Some(ty) = type_ident(&imp.self_ty) else {
                    continue;
                };
                for sub in &imp.items {
                    if let ImplItem::Fn(method) = sub
                        && !is_cfg_test(&method.attrs)
                    {
                        let name = method.sig.ident.to_string();
                        let path = join_path(prefix, &[&ty, &name]);
                        let span = method.span();
                        hits.push(Hit {
                            offset: offset_of(starts, span),
                            path: path.clone(),
                            start_line: span.start().line,
                            end_line: span.end().line,
                        });
                        found.insert(path);
                    }
                }
            }
            Item::Mod(m) if !is_cfg_test(&m.attrs) => {
                if let Some((_, sub_items)) = &m.content {
                    let mut next = prefix.to_vec();
                    next.push(m.ident.to_string());
                    visit_items(sub_items, &next, starts, hits, found);
                }
            }
            _ => {}
        }
    }
}
