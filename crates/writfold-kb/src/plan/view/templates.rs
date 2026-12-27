//! The plan templates a run without a plan could take, from the KB and
//! the subject repository, and the files of those that do not read: `kb
//! lint` says why.
use crate::plan::template;
use std::path::Path;
use writfold_domain::plan_view::Template;

pub(super) fn defined(kb: &Path, repo: Option<(&Path, &str)>) -> (Vec<Template>, Vec<String>) {
    let mut roots = vec![(kb.to_owned(), String::new())];
    if let Some((top, name)) = repo {
        let kb_real = std::fs::canonicalize(kb).ok();
        if std::fs::canonicalize(top).ok() != kb_real {
            roots.push((top.to_owned(), format!("{name}:")));
        }
    }
    let mut out: Vec<Template> = Vec::new();
    let mut unreadable = Vec::new();
    for (root, prefix) in roots {
        let Ok(entries) = std::fs::read_dir(root.join(template::DIR)) else {
            continue;
        };
        let mut paths: Vec<_> = entries.filter_map(|e| Some(e.ok()?.path())).collect();
        paths.sort();
        for path in paths {
            let stem = path.file_name().and_then(|n| n.to_str());
            let Some(stem) = stem.and_then(|n| n.strip_suffix(".toml")) else {
                continue;
            };
            let source = format!("{prefix}{}/{stem}.toml", template::DIR);
            let parsed = crate::files::bytes(&path)
                .ok()
                .and_then(|bytes| template::parse_shown(&bytes, Some(stem), &source).ok());
            if let Some(parsed) = parsed {
                out.push(Template {
                    name: parsed.name,
                    description: parsed.description.unwrap_or_default(),
                    steps: parsed.steps.iter().map(|s| s.id.clone()).collect(),
                    source,
                    file: path.display().to_string(),
                });
            } else {
                unreadable.push(source);
            }
        }
    }
    (out, unreadable)
}
