//! Legacy TOML → `.vocab` planning and migration helpers (`kb vocab fmt` & `kb migrate`, #1815).
use super::fmt_cmd::{GITATTR_LINE, collect_toml_files, collect_vocab_files};
use super::load::Vocabulary;
use super::{DIR, KINDS, LIFECYCLES, RELATIONS};
use crate::emit::{Output, Row};
use crate::error::{KbError, Result};
use crate::workspace::Workspace;
use crate::write::{Op, atomic::digest};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Planned TOML → `.vocab` conversion (shared with `kb migrate`).
pub struct TomlPlan {
    pub before_id: String,
    pub toml_paths: Vec<PathBuf>,
    pub vocab_files: BTreeMap<PathBuf, String>,
}

/// Plan conversion of a legacy TOML vocabulary to `.vocab` files (without touching disk).
pub fn plan_from_toml(root: &Path) -> Result<Option<TomlPlan>> {
    let toml_paths = collect_toml_files(root);
    let vocab_paths = collect_vocab_files(root);
    if toml_paths.is_empty() || !vocab_paths.is_empty() {
        return Ok(None);
    }
    let Some(toml_vocab) = super::load::load_toml(root) else {
        return Ok(None);
    };
    if !toml_vocab.problems().is_empty() {
        return Err(KbError::Refused(
            "TOML vocabulary has unread files; fix them before converting with `kb vocab fmt`"
                .into(),
        ));
    }
    for file in &toml_vocab.lifecycles.files {
        if let Ok(life) = &file.value {
            for need in &life.needs {
                for g in &need.gates {
                    if !g.starts_with("gate:") {
                        return Err(KbError::Refused(format!(
                            "{}: [needs] entry {g:?} on `{}` is not `gate:<id>` and has no `.vocab` form",
                            file.shown, need.key.value
                        )));
                    }
                }
            }
        }
    }
    let before_id = toml_vocab.identity();
    let vocab_files = render_by_namespace(&toml_vocab)?;
    Ok(Some(TomlPlan {
        before_id,
        toml_paths,
        vocab_files,
    }))
}

/// Convert a legacy TOML vocabulary to `.vocab` files, verifying exact `identity=` parity.
pub fn convert_from_toml(root: &Path, toml_paths: &[PathBuf], check: bool) -> Result<Output> {
    let Some(plan) = plan_from_toml(root)? else {
        return Err(KbError::Refused(
            "no TOML vocabulary found to convert".into(),
        ));
    };
    if check {
        return Ok(Output {
            exit: 2,
            text: format!(
                "vocabulary is still in TOML ({} file(s)); run `writfold kb vocab fmt` to convert to {} `.vocab` file(s)\n",
                toml_paths.len(),
                plan.vocab_files.len()
            ),
            report: None,
            shown: None,
            drawn: None,
        });
    }
    for (rel, body) in &plan.vocab_files {
        let dest = root.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, body)?;
    }
    let backups: Vec<(PathBuf, Vec<u8>)> = plan
        .toml_paths
        .iter()
        .filter_map(|p| {
            crate::files::bytes(root.join(p))
                .ok()
                .map(|b| (p.clone(), b))
        })
        .collect();
    for p in &plan.toml_paths {
        let _ = std::fs::remove_file(root.join(p));
    }
    let after = super::load_vocab::load_vocab_with(root, crate::defs::discover::list);
    let after_id = after.as_ref().map(Vocabulary::identity).unwrap_or_default();
    if after_id != plan.before_id {
        for rel in plan.vocab_files.keys() {
            let _ = std::fs::remove_file(root.join(rel));
        }
        for (p, bytes) in backups {
            let _ = std::fs::write(root.join(p), bytes);
        }
        return Err(KbError::Refused(format!(
            "converted `.vocab` identity ({after_id}) differs from TOML identity ({}); rolled back",
            plan.before_id
        )));
    }
    for dir in [KINDS, RELATIONS, LIFECYCLES] {
        let _ = std::fs::remove_dir(root.join(dir));
    }
    ensure_gitattributes(root)?;
    Ok(Output {
        exit: 0,
        text: format!(
            "converted {} TOML file(s) to {} `.vocab` file(s) (identity={})\n",
            plan.toml_paths.len(),
            plan.vocab_files.len(),
            super::check::short(&after_id)
        ),
        report: None,
        shown: None,
        drawn: None,
    })
}

fn render_by_namespace(v: &Vocabulary) -> Result<BTreeMap<PathBuf, String>> {
    let mut namespaces: BTreeMap<String, ()> = BTreeMap::new();
    for f in &v.kinds.files {
        namespaces.insert(f.ns.clone(), ());
    }
    for f in &v.relations.files {
        namespaces.insert(f.ns.clone(), ());
    }
    for f in &v.lifecycles.files {
        namespaces.insert(f.ns.clone(), ());
    }
    let mut out = BTreeMap::new();
    for ns in namespaces.keys() {
        let sub = filter_namespace(v, ns);
        let raw = super::print::document_only(&sub);
        let formatted = writfold_records::vocab::format(&raw).map_err(|d| {
            KbError::Refused(format!(
                "generated `.vocab` for namespace `{ns}` failed check: [{}] {}",
                d.code, d.message
            ))
        })?;
        let path = if ns.is_empty() {
            PathBuf::from(format!("{DIR}/vocabulary.vocab"))
        } else {
            PathBuf::from(format!("{DIR}/{ns}/vocabulary.vocab"))
        };
        out.insert(path, formatted);
    }
    Ok(out)
}

fn filter_namespace(v: &Vocabulary, ns: &str) -> Vocabulary {
    let keep_k = v
        .kinds
        .files
        .iter()
        .filter(|f| f.ns == ns)
        .cloned()
        .collect();
    let keep_r = v
        .relations
        .files
        .iter()
        .filter(|f| f.ns == ns)
        .cloned()
        .collect();
    let keep_l = v
        .lifecycles
        .files
        .iter()
        .filter(|f| f.ns == ns)
        .cloned()
        .collect();
    let keep_u = v
        .rules
        .files
        .iter()
        .filter(|f| f.ns == ns)
        .cloned()
        .collect();
    Vocabulary {
        kinds: super::load::Group {
            files: keep_k,
            ..v.kinds.clone()
        },
        relations: super::load::Group {
            files: keep_r,
            ..v.relations.clone()
        },
        lifecycles: super::load::Group {
            files: keep_l,
            ..v.lifecycles.clone()
        },
        rules: super::load::Group {
            files: keep_u,
            ..v.rules.clone()
        },
        up: std::cell::OnceCell::new(),
        graph: std::cell::OnceCell::new(),
    }
}

fn ensure_gitattributes(root: &Path) -> Result<()> {
    let path = root.join(".gitattributes");
    let existing = crate::files::text(&path).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == GITATTR_LINE) {
        return Ok(());
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(GITATTR_LINE);
    next.push('\n');
    std::fs::write(&path, next)?;
    Ok(())
}

/// Plan TOML → `.vocab` + `.gitattributes` ops for `kb migrate` (#1815).
pub fn plan_migrate(ws: &Workspace, ops: &mut Vec<Op>, rows: &mut Vec<Row>) -> Result<()> {
    let Some(plan) = plan_from_toml(&ws.root)? else {
        return Ok(());
    };
    for (rel, body) in &plan.vocab_files {
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        ops.push(Op::Create {
            path: rel_str.clone(),
            bytes: body.as_bytes().to_vec(),
        });
        rows.push(Row {
            kind: "migrate",
            id: rel_str.clone(),
            status: Some("create".into()),
            text: format!(
                "convert TOML vocabulary to .vocab (identity={})",
                super::check::short(&plan.before_id)
            ),
            path: Some(rel_str),
            ..Row::default()
        });
    }
    for rel in &plan.toml_paths {
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let old = crate::files::whole(ws.root.join(rel))?;
        ops.push(Op::Remove {
            path: rel_str.clone(),
            expected: digest(&old),
        });
        rows.push(Row {
            kind: "migrate",
            id: rel_str.clone(),
            status: Some("remove".into()),
            text: "replaced by .writfold/vocabulary/*.vocab".into(),
            path: Some(rel_str),
            ..Row::default()
        });
    }
    plan_gitattributes(ws, ops, rows)
}

fn plan_gitattributes(ws: &Workspace, ops: &mut Vec<Op>, rows: &mut Vec<Row>) -> Result<()> {
    let rel = ".gitattributes";
    let file = ws.root.join(rel);
    if !file.exists() {
        ops.push(Op::Create {
            path: rel.to_owned(),
            bytes: format!("{GITATTR_LINE}\n").into_bytes(),
        });
        rows.push(Row {
            kind: "migrate",
            id: rel.to_owned(),
            status: Some("create".into()),
            text: "mark *.vocab as Alloy for Git forge highlighting".into(),
            path: Some(rel.to_owned()),
            ..Row::default()
        });
        return Ok(());
    }
    let old = crate::files::whole(&file)?;
    let text = String::from_utf8(old.clone())
        .map_err(|_| KbError::Refused(".gitattributes is not valid UTF-8".into()))?;
    if !text.lines().any(|l| l.trim() == GITATTR_LINE) {
        let mut updated = text;
        if !updated.is_empty() && !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push_str(GITATTR_LINE);
        updated.push('\n');
        ops.push(Op::Replace {
            path: rel.to_owned(),
            expected: digest(&old),
            bytes: updated.into_bytes(),
        });
        rows.push(Row {
            kind: "migrate",
            id: rel.to_owned(),
            status: Some("update".into()),
            text: "mark *.vocab as Alloy for Git forge highlighting".into(),
            path: Some(rel.to_owned()),
            ..Row::default()
        });
    }
    Ok(())
}
