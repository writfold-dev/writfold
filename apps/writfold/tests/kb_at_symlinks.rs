//! Git stores a link's target text as a blob. Even when it is also a valid
//! KB record, `--at` must not read it as one (#139, #422).
mod own_home;
mod second_clone;

use second_clone::{Base, Result, put};
use serde_json::Value;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

const PAIR: &str = "inventory/relationships/disputes__proposal%2Fdecision%2Fbatch__proposal%2Fdecision%2Fsingle.json";
const BATCH_FILE: &str = "proposals/decision/batch/proposal.md";
const BATCH: &str = "proposal/decision/batch";
const SINGLE: &str = "proposal/decision/single";

fn guide(name: &str) -> Result<Base> {
    let base = Base::new(name)?;
    let root = &base.0;
    base.git(root, &["init", "-q"])?;
    put(
        &root.join("inventory/assets/ledger.json"),
        r#"{"id":"ledger","kind":"service"}"#,
    )?;
    for name in ["batch", "single"] {
        put(
            &root.join(format!("proposals/decision/{name}/proposal.md")),
            &format!(
                "---\nid: decision/{name}\nkind: decision\ntitle: {name}\nstatus: accepted\naccepted_author: operator/typed\n\
                 target_source: ledger\n---\n\n## Why\n\nUse {name} writes.\n"
            ),
        )?;
    }
    put(
        &root.join(PAIR),
        r#"{"type":"disputes","from":"proposal/decision/batch","to":"proposal/decision/single","status":"explicit"}"#,
    )?;
    fs::set_permissions(root.join(PAIR), fs::Permissions::from_mode(0o755))?;
    base.git(root, &["add", "inventory", "proposals"])?;
    base.git(root, &["commit", "-qm", "regular files"])?;
    Ok(base)
}

fn replace(base: &Base, path: &str, target: &str) -> Result {
    let file = base.0.join(path);
    fs::remove_file(&file)?;
    symlink(target, file)?;
    base.git(&base.0, &["add", path])?;
    base.git(&base.0, &["commit", "-qm", "symlink"])?;
    Ok(())
}

fn answer(base: &Base, args: &[&str]) -> Result<Value> {
    let (text, exit) = base.kb(&base.0, &[args, &["--json"]].concat())?;
    assert_eq!(exit, 2, "{args:?}: {text}");
    Ok(serde_json::from_str(&text)?)
}

fn incomplete(result: &Value) {
    let trailer = &result["trailer"];
    assert_eq!(trailer["coverage"], "partial", "{result}");
    assert_eq!(trailer["unreadable"], 1, "{result}");
    assert_eq!(trailer["records_total"], 4, "{result}");
    assert!(trailer["counts"].get("conflicts").is_none(), "{result}");
    assert!(!result.to_string().contains("declared"), "{result}");
}

#[test]
fn link_text_cannot_declare_a_dispute_even_with_the_same_blob_id() -> Result {
    let base = guide("at-link-pair")?;
    let dispute = fs::read_to_string(base.0.join(PAIR))?;
    replace(&base, PAIR, &dispute)?;
    for verb in ["why", "context"] {
        let live = answer(&base, &[verb, SINGLE])?;
        let at = answer(&base, &[verb, SINGLE, "--at", "HEAD"])?;
        for result in [&live, &at] {
            incomplete(result);
            assert_eq!(result["trailer"]["counts"]["conflict_cut"], 1, "{result}");
            assert!(result["notes"].to_string().contains(PAIR), "{result}");
        }
        let regular = answer(&base, &[verb, SINGLE, "--at", "HEAD~1"])?;
        assert_eq!(regular["trailer"]["coverage"], "complete", "{regular}");
        assert_eq!(regular["trailer"]["counts"]["conflicts"], 1, "{regular}");
    }
    Ok(())
}

#[test]
fn link_text_cannot_supply_an_accepted_decision_or_dispute_endpoint() -> Result {
    let base = guide("at-link-decision")?;
    let decision = fs::read_to_string(base.0.join(BATCH_FILE))?;
    replace(&base, BATCH_FILE, &decision)?;
    for verb in ["context", "status"] {
        let result = answer(&base, &[verb, BATCH, "--at", "HEAD"])?;
        incomplete(&result);
        assert_eq!(result["trailer"]["answer"], "unknown", "{result}");
        assert!(!result.to_string().contains("accepted"), "{result}");
    }
    let other = answer(&base, &["why", SINGLE, "--at", "HEAD"])?;
    incomplete(&other);
    assert_eq!(other["trailer"]["counts"]["conflict_unknown"], 1, "{other}");
    Ok(())
}

#[test]
fn historical_link_to_a_real_relationship_is_not_followed() -> Result {
    let base = guide("at-link-existing")?;
    let target = base.0.join("outside");
    fs::copy(base.0.join(PAIR), &target)?;
    replace(&base, PAIR, target.to_str().ok_or("target path")?)?;
    let result = answer(&base, &["why", SINGLE, "--at", "HEAD"])?;
    incomplete(&result);
    assert_eq!(result["trailer"]["counts"]["conflict_cut"], 1, "{result}");
    Ok(())
}
