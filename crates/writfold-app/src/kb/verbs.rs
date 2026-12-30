//! One `writfold kb` verb from its name, flags and positionals.
use super::args::Common;
use std::path::Path;
use writfold_kb::Verb;
use writfold_kb::verbs::find::Filter;

/// The typed verb, or why the arguments do not name one.
pub fn verb(
    name: &str,
    common: &Common,
    positional: &[String],
    cwd: &Path,
) -> Result<Verb, String> {
    if let Some(verb) = super::writes::runs_and_writes(name, common, positional) {
        return verb;
    }
    if name == "gate" {
        return super::gate::verb(common, positional);
    }
    if name == "handoff" {
        return super::handoff::verb(common, positional);
    }
    if name == "catalog" {
        return catalog(positional);
    }
    if name == "vocab" {
        return vocab(common, positional);
    }
    if name == "snapshots" {
        return super::snapshots::verb(common, positional, cwd);
    }
    plain(name, common, positional, cwd)
}

/// The verbs that take a plain positional list.
fn plain(name: &str, common: &Common, positional: &[String], cwd: &Path) -> Result<Verb, String> {
    let one = |what: &str| -> Result<String, String> {
        match positional {
            [single] => Ok(single.clone()),
            _ => Err(format!("{name} takes exactly one {what}")),
        }
    };
    let optional = || -> Result<Option<String>, String> {
        match positional {
            [] => Ok(None),
            [single] => Ok(Some(single.clone())),
            _ => Err(format!("{name} takes at most one argument")),
        }
    };
    let text = |what: &str| -> Result<String, String> {
        if positional.is_empty() {
            Err(format!("{name} takes {what}"))
        } else {
            Ok(positional.join(" "))
        }
    };
    Ok(match name {
        "brief" => {
            let project = optional()?;
            if project.is_some() && common.all {
                return Err("brief takes a project or --all, not both".into());
            }
            Verb::Brief {
                project,
                all: common.all,
            }
        }
        "context" => super::walks::narrowed(
            common,
            Verb::Context {
                target: one("target")?,
                depth: common.depth.unwrap_or(2),
            },
        )?,
        "path" => super::walks::path(common, positional)?,
        "why" => Verb::Why {
            text: text("an ID or some text")?,
            sections: Vec::new(),
        },
        "stale" if common.record => Verb::StaleRecord { scope: optional()? },
        "stale" => Verb::Stale {
            scope: optional()?,
            offline: common.offline,
            cached: common.cached,
        },
        "find" if common.switches.iter().any(|s| s == "eval") => eval(common, positional, cwd)?,
        "find" => find(common, positional)?,
        "status" => Verb::Status {
            target: one("ID or project")?,
        },
        "impact" => super::walks::impact(common, one("target")?)?,
        "uses" => Verb::Uses {
            target: one("target")?,
        },
        "timeline" => Verb::Timeline {
            target: one("target")?,
        },
        "repos" => repos(common, positional)?,
        "index" => match one("subcommand (status, rebuild, verify or check)")?.as_str() {
            "status" => Verb::IndexStatus,
            "rebuild" => Verb::IndexRebuild,
            "verify" => Verb::IndexVerify,
            "check" => Verb::IndexCheck,
            other => return Err(format!("unknown index subcommand {other}")),
        },
        other => return Err(format!("unknown verb {other}")),
    })
}

/// `find TEXT`; `find --kind K` with no text lists records.
fn find(common: &Common, positional: &[String]) -> Result<Verb, String> {
    if let Some(expr) = common.values.get("where") {
        return super::find_where::find_where(common, positional, expr);
    }
    if common.values.contains_key("expect") {
        return Err("--expect needs --where".into());
    }
    let context = match common.values.get("context") {
        None => None,
        Some(value) => match value.strip_prefix("project=") {
            Some(p) if !p.trim().is_empty() => Some(p.trim().to_owned()),
            _ => return Err("--context takes project=NAME".into()),
        },
    };
    if common.switches.iter().any(|s| s == "each") {
        if common.limit.is_some() {
            return Err(
                "find --each shows the first five rows of each query; --limit is for one query"
                    .into(),
            );
        }
        if positional.is_empty() {
            return Err("find --each takes one or more queries".into());
        }
        return Ok(Verb::FindEach {
            texts: positional.to_vec(),
            filter: Filter {
                kinds: common.kinds.clone(),
                project: common.project.clone(),
                limit: None,
                context: context.clone(),
            },
            signatures: common.signatures,
        });
    }
    let listing = !common.kinds.is_empty() && !common.signatures;
    if positional.is_empty() && !listing {
        return Err("find takes some text".to_string());
    }
    Ok(Verb::Find {
        text: positional.join(" "),
        filter: Filter {
            kinds: common.kinds.clone(),
            project: common.project.clone(),
            limit: common.limit,
            context,
        },
        signatures: common.signatures,
    })
}

/// `find --eval [FILE]`: FILE from the working directory; no other flag.
fn eval(common: &Common, positional: &[String], cwd: &Path) -> Result<Verb, String> {
    if common.signatures
        || !common.kinds.is_empty()
        || common.project.is_some()
        || common.limit.is_some()
        || common.values.contains_key("context")
        || common.values.contains_key("where")
        || common.values.contains_key("expect")
    {
        return Err("find --eval takes only a query file".into());
    }
    match positional {
        [] => Ok(Verb::FindEval { file: None }),
        [file] => Ok(Verb::FindEval {
            file: Some(cwd.join(file)),
        }),
        _ => Err("find --eval takes at most one file".into()),
    }
}

fn repos(common: &Common, positional: &[String]) -> Result<Verb, String> {
    match positional {
        [] if common.missing && common.need_blobs => {
            Err("repos takes --missing or --need-blobs, not both".into())
        }
        [] => Ok(Verb::Repos {
            missing: common.missing,
            need_blobs: common.need_blobs,
        }),
        _ => Err("repos takes no arguments".into()),
    }
}

/// `catalog diff NAME` and `catalog check [NAME]` (#86).
fn catalog(positional: &[String]) -> Result<Verb, String> {
    use writfold_kb::catalog::CatalogVerb;
    Ok(Verb::Catalog(match positional {
        [d, name] if d == "diff" => CatalogVerb::Diff { name: name.clone() },
        [c] if c == "check" => CatalogVerb::Check { name: None },
        [c, name] if c == "check" => CatalogVerb::Check {
            name: Some(name.clone()),
        },
        _ => return Err("usage: catalog diff NAME | catalog check [NAME]".into()),
    }))
}

/// `vocab`, `vocab fmt`, `vocab check` and `vocab next` (#276, #1759, #1815).
fn vocab(common: &Common, positional: &[String]) -> Result<Verb, String> {
    let since = super::writes::get(common, "since");
    let rule = super::writes::get(common, "rule");
    let given = ["run", "repo"]
        .iter()
        .any(|k| common.values.contains_key(*k));
    let stdout = common.switches.iter().any(|s| s == "stdout");
    let check = common.switches.iter().any(|s| s == "check");
    let toml = common.switches.iter().any(|s| s == "toml");
    let fmt_flags = stdout || check || toml;
    match (positional, since, rule) {
        ([f], None, None) if f == "fmt" && !given => {
            if usize::from(stdout) + usize::from(check) + usize::from(toml) > 1 {
                return Err("vocab fmt takes at most one of --stdout, --check, --toml".into());
            }
            Ok(Verb::VocabFmt { stdout, check, toml })
        }
        _ if fmt_flags => Err("--stdout, --check and --toml go with vocab fmt".into()),
        ([n, id], None, None) if n == "next" => Ok(Verb::VocabNext {
            id: id.clone(),
            run: super::writes::get(common, "run"),
            repo: super::writes::get(common, "repo").map(std::path::PathBuf::from),
        }),
        _ if given => Err("--run and --repo go with vocab next".into()),
        ([], None, None) => Ok(Verb::Vocab {
            check: false,
            rule: None,
        }),
        ([c], None, rule) if c == "check" => Ok(Verb::Vocab { check: true, rule }),
        ([c], Some(since), None) if c == "check" => Ok(Verb::VocabSince { since }),
        ([c], Some(_), Some(_)) if c == "check" => {
            Err("vocab check takes --since or --rule, not both".into())
        }
        _ => Err(
            "usage: vocab | vocab fmt [--stdout|--check|--toml] | vocab help | vocab check [--since REV | --rule NAME] | \
             vocab next ID [--run ID] [--repo DIR]"
                .into(),
        ),
    }
}
