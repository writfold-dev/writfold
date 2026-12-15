//! A missing binding only removes the witness, never the selected filing.
use super::fixture::{SPLICE, URL, again, execute, gate, looping, run_dir, setup};
use super::support::{TestResult, World, git};
use super::wire::{began, command, filings, repository_key, witnessed};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use writfold_kb::write::atomic::digest;

fn run(w: &World) -> TestResult<String> {
    execute(w, gate(&w.code), 2)?;
    Ok(filings(w)?.pop().ok_or("missing receipt")?)
}

fn without_witness(w: &World, evidence: &str) -> TestResult {
    execute(w, again(&w.code), 0)?;
    let item = began(w, &run_dir(w).join("plan").join(SPLICE), evidence)?;
    assert!(item.get("witness").is_none(), "{item}");
    Ok(())
}

fn link(path: &Path) -> TestResult {
    let target = path.with_extension("original");
    fs::rename(path, &target)?;
    symlink(target, path)?;
    Ok(())
}

#[test]
fn duplicate_escaped_key_does_not_fall_back_to_an_older_filing() -> TestResult {
    let w = looping()?;
    run(&w)?;
    let evidence = run(&w)?;
    let file = w.kb.join(&evidence);
    let raw = fs::read_to_string(&file)?;
    let duplicate = raw.replacen("\"repo\":", r#""r\u0065po":"shadow", "repo":"#, 1);
    assert_ne!(raw, duplicate);
    fs::write(file, duplicate)?;
    without_witness(&w, &evidence)
}

#[test]
fn malformed_key_is_ignored_under_the_full_digest() -> TestResult {
    let w = looping()?;
    let evidence = run(&w)?;
    let file = w.kb.join(&evidence);
    let mut receipt = command(&file)?;
    receipt.as_object_mut().ok_or("receipt")?.remove("digest");
    receipt["subject"]["repository_key"] = serde_json::json!([URL]);
    receipt["digest"] = format!("sha256:{}", digest(&serde_json::to_vec(&receipt)?)).into();
    fs::write(file, serde_json::to_vec(&receipt)?)?;
    without_witness(&w, &evidence)
}

#[test]
fn links_cannot_supply_a_witness() -> TestResult {
    for source in ["receipt", "retained", "declaration", "definition", "input"] {
        let w = looping()?;
        let evidence = run(&w)?;
        let file = w.kb.join(&evidence);
        let linked = match source {
            "receipt" => file,
            "retained" => run_dir(&w)
                .join("evidence")
                .join(file.file_stem().ok_or("stem")?),
            "declaration" => w.kb.join(".writfold/repos/demo-service.toml"),
            "definition" => w.kb.join(".writfold/gates/fixed.toml"),
            _ => w.kb.join(".writfold/gates/rules.txt"),
        };
        link(&linked)?;
        without_witness(&w, &evidence)?;
    }
    Ok(())
}

#[test]
fn competing_remote_and_unsupported_config_cannot_supply_keys() -> TestResult {
    for kind in ["competing", "second-url", "include", "conditional"] {
        let w = setup()?;
        match kind {
            "competing" => {
                fs::write(
                    w.kb.join(".writfold/repos/other.toml"),
                    format!("schema = \"writfold-repo/1\"\nname = \"other\"\nurl = \"{URL}\"\n"),
                )?;
            }
            "second-url" => {
                git(&w.code, &["remote", "set-url", "--add", "origin", "other"])?;
            }
            "include" => {
                git(&w.code, &["config", "include.path", "absent"])?;
            }
            _ => {
                git(
                    &w.code,
                    &["config", "includeIf.onbranch:other.path", "absent"],
                )?;
            }
        }
        let receipt = command(&w.kb.join(run(&w)?))?;
        assert!(receipt["subject"].get("repository_key").is_none(), "{kind}");
    }
    Ok(())
}

const LOCAL: &str = "/tmp/demo-service.git";
const MIRROR: &str = "git@example.invalid:org/demo-service.git";

fn declare(w: &World, name: &str, primary: &str, mirror: &str) -> TestResult {
    fs::write(
        w.kb.join(format!(".writfold/repos/{name}.toml")),
        format!(
            "schema = \"writfold-repo/1\"\nname = \"{name}\"\nurl = \"{primary}\"\nmirrors = [\"{mirror}\"]\n"
        ),
    )?;
    Ok(())
}

#[test]
fn a_local_primary_is_not_an_identity_even_via_a_network_mirror() -> TestResult {
    for remote in [LOCAL, MIRROR] {
        let w = looping()?;
        declare(&w, "demo-service", LOCAL, MIRROR)?;
        git(&w.code, &["remote", "set-url", "origin", remote])?;
        let evidence = run(&w)?;
        let receipt = command(&w.kb.join(&evidence))?;
        assert!(
            receipt["subject"].get("repository_key").is_none(),
            "{remote}"
        );
        without_witness(&w, &evidence)?;
    }
    Ok(())
}

#[test]
fn a_matching_local_mirror_cannot_bind_at_capture_or_judgment() -> TestResult {
    let w = looping()?;
    declare(&w, "demo-service", URL, LOCAL)?;
    git(&w.code, &["remote", "set-url", "origin", LOCAL])?;
    let receipt = command(&w.kb.join(run(&w)?))?;
    assert!(receipt["subject"].get("repository_key").is_none());
    git(&w.code, &["remote", "set-url", "origin", URL])?;
    let evidence = run(&w)?;
    repository_key(&command(&w.kb.join(&evidence))?)?;
    git(&w.code, &["remote", "set-url", "origin", LOCAL])?;
    without_witness(&w, &evidence)
}

#[test]
fn a_competing_local_match_is_not_filtered_out() -> TestResult {
    let w = setup()?;
    declare(&w, "other", LOCAL, MIRROR)?;
    git(&w.code, &["remote", "add", "backup", LOCAL])?;
    let receipt = command(&w.kb.join(run(&w)?))?;
    assert!(receipt["subject"].get("repository_key").is_none());
    Ok(())
}

#[test]
fn alias_and_mirror_bind_the_canonical_name_and_primary_url() -> TestResult {
    let w = looping()?;
    declare(&w, "other", LOCAL, "../other.git")?;
    let alias = format!(
        "schema = \"writfold-repo/1\"\nname = \"org/demo\"\naliases = [\"demo-service\"]\nurl = \"{URL}\"\nmirrors = [\"{MIRROR}\"]\n"
    );
    fs::write(w.kb.join(".writfold/repos/demo-service.toml"), alias)?;
    git(&w.code, &["remote", "set-url", "origin", MIRROR])?;
    let evidence = run(&w)?;
    let receipt = command(&w.kb.join(&evidence))?;
    let identity = format!(r#"["repository","org/demo","{URL}"]"#);
    assert_eq!(
        repository_key(&receipt)?,
        format!("sha256:{}", digest(identity.as_bytes()))
    );
    git(&w.code, &["remote", "set-url", "origin", URL])?;
    execute(&w, again(&w.code), 0)?;
    let item = began(&w, &run_dir(&w).join("plan").join(SPLICE), &evidence)?;
    witnessed(&item, &receipt)
}

#[test]
fn an_observed_command_gets_no_key() -> TestResult {
    let w = setup()?;
    let definition = w.kb.join(".writfold/gates/fixed.toml");
    let text = fs::read_to_string(&definition)?.replace("mechanical", "observed");
    fs::write(definition, text)?;
    let receipt = command(&w.kb.join(run(&w)?))?;
    assert_eq!(receipt["class"], "observed");
    assert!(receipt["subject"].get("repository_key").is_none());
    Ok(())
}

#[test]
fn checked_unknown_still_witnesses_the_judged_exit() -> TestResult {
    let w = looping()?;
    let definition = w.kb.join(".writfold/gates/fixed.toml");
    let text = fs::read_to_string(&definition)? + "unknown_exit = [1]\n";
    fs::write(definition, text)?;
    let evidence = run(&w)?;
    let receipt = super::wire::read(&w.kb.join(&evidence), "writfold-gate-receipt/1")?;
    assert_eq!(receipt["result"]["outcome"], "unknown");
    // The changed definition is intentionally not repinned. `again` still
    // reports policy drift, but witnesses the definition it actually judged.
    let text = execute(&w, again(&w.code), 2)?;
    assert!(text.contains("!policy-moved"), "{text}");
    let event = super::wire::read(
        &run_dir(&w).join("plan").join(SPLICE),
        "writfold-plan-event/1",
    )?;
    let item = &event["until"][0];
    assert_eq!(item["standing"], "unknown");
    assert_eq!(item["evidence"], evidence);
    witnessed(item, &receipt)
}
