use super::super::{Boundary, Query, read};
use crate::gate::receipt::{canonical, sha};
use crate::plan::{event, pin, template};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const PARENT: &str = "fix#1/converge";
pub const DETOUR_STEP: &str = "fix#1/converge/other#3/detour";
pub const FIRST: &str = "runs/r/plan/splice-fix.1.json";
pub const PRIOR: &str = "runs/r/plan/splice-fix.1~converge~attempt.2.json";
pub const DETOUR: &str = "runs/r/plan/splice-fix.1~converge~other.3.json";
pub const CURRENT: &str = "runs/r/plan/splice-fix.1~converge~attempt.4.json";
pub const POLICY: &str = "runs/r/policy/pin-1-a.json";

pub fn query(round: u64) -> Query {
    Query {
        run: "r".into(),
        parent: PARENT.into(),
        gate: "fixed".into(),
        round,
    }
}

pub fn pair(root: &Path) -> [Boundary; 2] {
    read(root, &query(3))
}

pub fn invalid(root: &Path) {
    let both = pair(root);
    assert!(both.iter().all(|b| b.reason.is_some()), "{both:?}");
}

pub fn snapshot(root: &Path, name: &str, step: &str) -> Result<Value> {
    let text = format!("schema = \"writfold-plan/1\"\nname = \"{name}\"\nsteps = [\"{step}\"]\n");
    let digest = template::digest(text.as_bytes());
    fs::write(file(root, &digest), text)?;
    Ok(json!({"name": name, "source": name, "digest": digest}))
}

pub fn file(root: &Path, digest: &str) -> PathBuf {
    root.join(format!(
        "runs/r/plan/templates/{}.toml",
        digest.trim_start_matches("sha256:")
    ))
}

pub fn get(root: &Path, path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(root.join(path))?)?)
}

pub fn put(root: &Path, path: &str, mut raw: Value) -> Result {
    raw.as_object_mut().ok_or("object")?.remove("digest");
    raw["run"] = json!("r");
    raw["recorded"] = json!("now");
    if path.starts_with("runs/r/policy/") {
        raw["schema"] = json!(pin::SCHEMA);
    } else {
        raw["schema"] = json!(event::SCHEMA);
        raw["records"] = json!({"entries": 0, "kb": "", "proposals": 0});
    }
    raw["digest"] = json!(sha(canonical(&raw).as_bytes()));
    fs::write(root.join(path), serde_json::to_vec(&raw)?)?;
    Ok(())
}

pub fn splice(parent: &str, ordinal: u64, template: &Value) -> Value {
    json!({"event":"splice", "parent":parent, "ordinal":ordinal, "template":template})
}

pub fn done_path(node: &str) -> String {
    format!("runs/r/plan/done-{}.json", event::encode(node))
}

pub fn done(root: &Path, node: &str) -> Result {
    put(
        root,
        &done_path(node),
        json!({"event":"done", "node":node, "met":[]}),
    )
}

pub fn close_attempt(root: &Path, ordinal: u64, leaf: &str) -> Result {
    let attempt = format!("{PARENT}/attempt#{ordinal}/try");
    let prep = format!("{attempt}/prep#1/inspect");
    done(root, &format!("{prep}/leaf#1/{leaf}"))?;
    done(root, &prep)?;
    done(root, &attempt)
}

pub fn fixture(name: &str, test: impl FnOnce(&Path) -> Result) -> Result {
    let root = std::env::temp_dir().join(format!("exit-history-{name}-{}", std::process::id()));
    fs::create_dir(&root)?;
    fs::create_dir_all(root.join("runs/r/plan/templates"))?;
    fs::create_dir(root.join("runs/r/policy"))?;
    let fix = snapshot(&root, "fix", "converge: fixed guard loop=attempt max=3")?;
    let body = snapshot(&root, "attempt", "try: use=prep")?;
    let prep = snapshot(&root, "prep", "inspect: use=leaf")?;
    let leaf = snapshot(&root, "leaf", "start:")?;
    let other = snapshot(&root, "other", "detour:")?;
    let mut first = splice("", 1, &fix);
    first["includes"] = json!([body, prep, leaf]);
    put(&root, FIRST, first)?;
    close_attempt(&root, 1, "start")?;
    let mut repeat = splice(PARENT, 2, &body);
    repeat["again"] = json!(true);
    repeat["includes"] = json!([prep, leaf]);
    repeat["until"] = json!([{"gate":"guard", "standing":"open"},
        {"gate":"fixed", "standing":"failed", "witness":{"receipt":"a"}}]);
    put(&root, PRIOR, repeat.clone())?;
    close_attempt(&root, 2, "start")?;
    put(&root, DETOUR, splice(PARENT, 3, &other))?;
    done(&root, DETOUR_STEP)?;
    repeat["ordinal"] = json!(4);
    repeat["until"][1]["witness"]["receipt"] = json!("b");
    repeat["includes"][1] = snapshot(&root, "leaf", "changed:")?;
    put(&root, CURRENT, repeat)?;
    assert!(pair(&root).iter().all(|b| b.reason.is_none()));
    let result = test(&root);
    fs::remove_dir_all(root)?;
    result
}
