//! Keeps `docs/guide/` honest: every fenced `toml` block there is read by
//! the parser that reads the real file (a gate definition, a delivery mode,
//! a deny list, the guard configuration, a guard rule, a plan template,
//! the required steps, an attached store or a kind declaration). A block
//! whose preceding line is `<!-- planned -->` sketches a format that is not
//! built; it must be refused today, so the marker cannot outlive the
//! feature it labels.
use std::error::Error;
use std::path::{Path, PathBuf};
use writfold_kb::deliver::config;
use writfold_kb::gate::def::{self, Origin};
use writfold_kb::gate::toml::{self, Value};

#[path = "guide_toml/blocks.rs"]
mod blocks;
use blocks::blocks;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const PAGES: [&str; 21] = [
    "adopting",
    "tour",
    "README",
    "kb-layout",
    "stores",
    "checkers",
    "feeding-back",
    "validation",
    "gates",
    "delivery-modes",
    "run-graph",
    "skills",
    "hooks",
    "assurance",
    "json",
    "policy",
    "agents",
    "research",
    "vocabulary",
    "ontology-ladder",
    "ontology-journey",
];

fn guide() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide")
}

fn string(map: &std::collections::BTreeMap<String, Value>, key: &str) -> Result<String, String> {
    match map.get(key) {
        Some(Value::Str(s)) => Ok(s.clone()),
        _ => Err(format!("{key} must be a string")),
    }
}

/// Parse a gate block in a scratch `.writfold/gates/` directory, creating the
/// `instructions` file it names so the real resolution rules apply.
fn gate(text: &str, map: &std::collections::BTreeMap<String, Value>) -> TestResult {
    let id = string(map, "id")?;
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "writfold-guide-gate-{}-{n}-{id}",
        std::process::id()
    ));
    let dir = root.join(".writfold/gates");
    std::fs::create_dir_all(&dir)?;
    if let Some(Value::Str(name)) = map.get("instructions") {
        std::fs::write(dir.join(name), "guideline\n")?;
    }
    if let Some(Value::List(argv)) = map.get("argv") {
        for script in argv.iter().filter_map(|arg| arg.strip_prefix("{gate}/")) {
            std::fs::write(dir.join(script), "exit 0\n")?;
        }
    }
    // Declared `inputs` exist beside the definition: a file, or a directory
    // holding one.
    if let Some(Value::List(inputs)) = map.get("inputs") {
        for entry in inputs {
            match entry.strip_suffix('/') {
                Some(sub) => {
                    std::fs::create_dir_all(dir.join(sub))?;
                    std::fs::write(dir.join(sub).join("rule.yml"), "level: error\n")?;
                }
                None => std::fs::write(dir.join(entry), "x\n")?,
            }
        }
    }
    let parsed = def::parse(text, &id, Origin::Kb, &dir).map_err(|e| e.to_string());
    std::fs::remove_dir_all(&root)?;
    parsed?;
    Ok(())
}

/// A mode block names gates defined elsewhere in the guide; give the scratch
/// KB attested candidate gates of those names so only the mode is judged.
fn stub_gates(root: &Path, names: &[String]) -> Result<(), String> {
    let dir = root.join(".writfold/gates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for name in names {
        let body = format!(
            "schema = \"writfold-gate/1\"\nid = \"{name}\"\nversion = 1\nclass = \"attested\"\nsubject = \"candidate\"\n"
        );
        std::fs::write(dir.join(format!("{name}.toml")), body).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Read a delivery configuration file the way the product does: from
/// `.writfold/deliveries/<file>` under a KB root.
fn delivery(file: &str, text: &str, read: impl Fn(&Path) -> Result<bool, String>) -> TestResult {
    // Unique per call: tests run in parallel and two of them read a file
    // of the same name (a guide block and the self-check).
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "writfold-guide-toml-{}-{n}-{}",
        std::process::id(),
        file.replace('.', "-")
    ));
    let dir = root.join(config::DIR);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(file), text)?;
    let result = read(&root);
    std::fs::remove_dir_all(&root)?;
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{file} was not read").into()),
        Err(why) => Err(why.into()),
    }
}

/// Read a tool, skill or agent profile the way `kb lint` does, in a scratch
/// root holding the `instructions_file` it names.
fn manifest(
    kind: writfold_kb::agents::DefKind,
    text: &str,
    map: &std::collections::BTreeMap<String, Value>,
) -> TestResult {
    let id = string(map, "id")?;
    let root =
        std::env::temp_dir().join(format!("writfold-guide-agent-{}-{id}", std::process::id()));
    if let Ok(file) = string(map, "instructions_file") {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
        std::fs::write(path, "Instructions.\n")?;
    }
    std::fs::create_dir_all(&root)?;
    let read = writfold_kb::agents::manifest::check(kind, text, &id, "guide", &root);
    std::fs::remove_dir_all(&root)?;
    read.map(|_| ())
        .map_err(|r| format!("{:?}", r.diagnostics.first().map(|d| &d.message)).into())
}

/// A guard rule, the guard site file or a harness binding (#183, #184).
fn guard_file(
    schema: &str,
    text: &str,
    map: &std::collections::BTreeMap<String, Value>,
) -> TestResult {
    use writfold_kb::guard::{binding, posture, rules};
    let why = |r: writfold_core::diag::Report| writfold_kb::defs::why(&r);
    match schema {
        "writfold-guard-site/1" => posture::check(text, posture::FILE)
            .map(|_| ())
            .map_err(why)?,
        "writfold-harness/1" => {
            let id = string(map, "id")?;
            let path = format!("{}/{id}.toml", binding::DIR);
            binding::check(text, &id, &path).map(|_| ()).map_err(why)?
        }
        _ => {
            let id = string(map, "id")?;
            let path = format!("{}/{id}.toml", rules::DIR);
            rules::parse(text, &id, &path).map(|_| ()).map_err(why)?
        }
    }
    Ok(())
}

/// A vocabulary definition (#279), read by the reader `kb lint` uses; its
/// name is the file's stem, as the block's own name key says.
fn vocabulary(
    schema: &str,
    text: &str,
    map: &std::collections::BTreeMap<String, Value>,
) -> TestResult {
    use writfold_kb::vocab::{decl, decl_life};
    let why = |r: writfold_core::diag::Report| writfold_kb::defs::why(&r);
    match schema {
        "writfold-asset-kind/1" => {
            let name = string(map, "kind")?;
            decl::kind(text, &name, "guide").map(|_| ()).map_err(why)?
        }
        "writfold-relation/1" => {
            let name = string(map, "relation")?;
            decl::relation(text, &name, "guide")
                .map(|_| ())
                .map_err(why)?
        }
        _ => {
            let name = string(map, "lifecycle")?;
            decl_life::lifecycle(text, &name, "guide")
                .map(|_| ())
                .map_err(why)?
        }
    }
    Ok(())
}

fn store(text: &str, map: &std::collections::BTreeMap<String, Value>) -> TestResult {
    let name = string(map, "name")?;
    let path = format!(".writfold/stores/{name}.toml");
    writfold_kb::store::check::check(text, &name, &path)
        .map(|_| ())
        .map_err(|r| writfold_kb::defs::why(&r).into())
}

/// Accept the block with the real parser for its `schema`, or say why not.
fn accept(text: &str) -> TestResult {
    // The flat keys before the first `[table]`, which only the vocabulary
    // schemas have; their readers take the whole text.
    let flat = text.find("\n[").map_or(text, |at| &text[..=at]);
    let map = toml::parse(flat)?;
    match string(&map, "schema")?.as_str() {
        "writfold-gate/1" => gate(text, &map),
        "writfold-delivery-mode/1" => {
            let name = string(&map, "mode")?;
            if !config::is_name(&name) {
                return Err(format!("mode {name:?} is not a name").into());
            }
            let gates = match map.get("gates") {
                Some(Value::List(gates)) => gates.clone(),
                _ => Vec::new(),
            };
            delivery(&format!("{name}.toml"), text, |root| {
                stub_gates(root, &gates)?;
                config::mode(root, &name)
                    .map(|mode| mode.source != "built-in")
                    .map_err(|e| e.to_string())
            })
        }
        "writfold-deny/1" => {
            let audience = string(&map, "audience")?;
            if !config::is_name(&audience) {
                return Err(format!("audience {audience:?} is not a name").into());
            }
            delivery(&format!("deny-{audience}.toml"), text, |root| {
                config::deny(root, &audience)
                    .map(|deny| deny.path.is_some())
                    .map_err(|e| e.to_string())
            })
        }
        "writfold-prose-rules/1" => {
            let name = string(&map, "name")?;
            writfold_kb::deliver::prose::check(&name, &format!("prose-{name}.toml"), text)
                .map(|_| ())
                .map_err(|r| format!("{r:?}").into())
        }
        "writfold-vale-profile/1" => {
            let name = string(&map, "name")?;
            writfold_kb::deliver::vale_profile::check(&name, &format!("vale-{name}.toml"), text)
                .map(|_| ())
                .map_err(|r| format!("{r:?}").into())
        }
        "writfold-guard/1" => delivery("guard.toml", text, |root| {
            config::guard(root)
                .map(|guard| guard.is_some())
                .map_err(|e| e.to_string())
        }),
        schema @ ("writfold-guard-rule/1" | "writfold-guard-site/1" | "writfold-harness/1") => {
            guard_file(schema, text, &map)
        }
        "writfold-links/1" => writfold_kb::history::links::check(text, "links.toml")
            .map(|_| ())
            .map_err(|r| format!("{r:?}").into()),
        "writfold-run-policy/1" => Ok(writfold_kb::runs::policy::parse_policy(text).map(|_| ())?),
        "writfold-plan/1" => {
            let name = string(&map, "name")?;
            writfold_kb::plan::template::parse(text.as_bytes(), Some(&name))?;
            Ok(())
        }
        "writfold-source/1" => {
            let kind = string(&map, "kind")?;
            writfold_kb::stale::kinds::parse(text, &kind)?;
            Ok(())
        }
        "writfold-store/1" => store(text, &map),
        "writfold-plan-required/1" => {
            writfold_kb::plan::required::parse(text.as_bytes())?;
            Ok(())
        }
        "writfold-tool/1" => manifest(writfold_kb::agents::DefKind::Tool, text, &map),
        "writfold-skill/1" => manifest(writfold_kb::agents::DefKind::Skill, text, &map),
        "writfold-agent-profile/1" => manifest(writfold_kb::agents::DefKind::Agent, text, &map),
        schema @ ("writfold-asset-kind/1" | "writfold-relation/1" | "writfold-lifecycle/1") => {
            vocabulary(schema, text, &map)
        }
        other => Err(format!("no parser reads schema {other:?}").into()),
    }
}

#[test]
fn every_guide_toml_block_is_read_by_the_real_parser() -> TestResult {
    let (mut built, mut planned) = (0, 0);
    for page in PAGES {
        let text = std::fs::read_to_string(guide().join(format!("{page}.md")))?;
        for block in blocks(page, &text) {
            let result = accept(&block.text);
            if block.planned {
                planned += 1;
                assert!(
                    result.is_err(),
                    "{}: marked planned, but today's parser accepts it; remove the marker",
                    block.at
                );
            } else {
                built += 1;
                if let Err(why) = result {
                    return Err(format!("{}: {why}", block.at).into());
                }
            }
        }
    }
    // The last planned block was built in v0.6.0-dev.1; the marker is pinned below.
    assert!(built >= 5, "only {built} built toml blocks were checked");
    assert_eq!(planned, 0, "a planned block is back: check it is refused");
    Ok(())
}

#[test]
fn every_guide_page_opens_with_a_status_line() -> TestResult {
    for page in PAGES {
        let text = std::fs::read_to_string(guide().join(format!("{page}.md")))?;
        let status = text.lines().find(|l| l.starts_with("> **Status:**"));
        let Some(status) = status else {
            return Err(format!("{page}.md has no status line").into());
        };
        assert!(
            status.contains("built in v") || status.contains("planned"),
            "{page}.md: the status line must say built in a version, or planned"
        );
    }
    Ok(())
}

#[test]
fn the_block_check_refuses_what_the_product_refuses() {
    // A misspelt key, an escaping path, an unknown schema and an unknown mode key.
    let gate = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"attested\"\nscope = [\"**\"]\n";
    assert!(accept(gate).is_ok());
    let with = accept(&format!("{gate}instructions = \"unit.md\"\n"));
    assert!(with.is_ok(), "{with:?}");
    assert!(accept(&format!("{gate}instructions = \"../escape.md\"\n")).is_err());
    assert!(accept(&format!("{gate}colour = \"blue\"\n")).is_err());
    assert!(accept("schema = \"writfold-plan/1\"\nname = \"change\"\n").is_err());
    let plan = "schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"implement: unit\"]\n";
    assert!(accept(plan).is_ok());
    assert!(accept(&plan.replace("unit", "use=review")).is_ok());
    assert!(accept(&plan.replace("unit", "use=Review")).is_err());
    assert!(accept(&plan.replace("unit", "deliver:pr-comment")).is_ok());
    assert!(accept(&plan.replace("unit", "deliver:Bad")).is_err());
    let required = "schema = \"writfold-plan-required/1\"\nend = [\"reflect\"]\n";
    assert!(accept(required).is_ok());
    assert!(accept(&format!("{required}at = \"end\"\n")).is_err());
    let mode = "schema = \"writfold-delivery-mode/1\"\nmode = \"commit-message\"\n";
    assert!(accept(mode).is_ok());
    assert!(accept(&format!("{mode}bogus = \"x\"\n")).is_err());
    let source = "schema = \"writfold-source/1\"\nkind = \"web\"\nfreshness = \"ttl\"\n";
    assert!(accept(source).is_ok());
    assert!(accept(&format!("{source}default_ttl = \"7d\"\n")).is_ok());
    assert!(accept(&source.replace("\"ttl\"", "\"immutable\"")).is_ok());
    assert!(accept(&format!("{source}default_ttl = \"7\"\n")).is_err());
    assert!(accept(&source.replace("web", "code")).is_err());
    let rule = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"gates.met\"]\naction = \"deny\"\n";
    assert!(accept(rule).is_ok());
    assert!(accept(&rule.replace("\"deny\"", "\"warn\"")).is_err());
    let page = "<!-- planned -->\n```toml\na = 1\n```\n\ntext\n```toml\nb = 2\n```\n";
    let found = blocks("x", page);
    assert_eq!(found.len(), 2);
    assert!(found[0].planned && !found[1].planned);
    assert_eq!(found[1].text, "b = 2\n");
}
