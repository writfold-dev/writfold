//! A resealed /1 receipt can still be selected for ordinary admission.
//! Only an exact account of the judged command may supply a witness.
use super::fixture::{SPLICE, again, execute, gate, looping, run_dir};
use super::support::{TestResult, World};
use super::wire::{began, filings, read, witnessed};
use serde_json::{Value, json};
use std::fs;
use writfold_kb::gate::receipt::{SCHEMA, canonical};
use writfold_kb::write::atomic::digest;

fn run(w: &World) -> TestResult<(String, Value)> {
    execute(w, gate(&w.code), 2)?;
    let path = filings(w)?.pop().ok_or("missing filing")?;
    let receipt = read(&w.kb.join(&path), SCHEMA)?;
    Ok((path, receipt))
}

fn reseal(w: &World, path: &str, mut receipt: Value, expected: u8) -> TestResult {
    receipt.as_object_mut().ok_or("receipt")?.remove("digest");
    receipt["digest"] = json!(format!("sha256:{}", digest(canonical(&receipt).as_bytes())));
    fs::write(w.kb.join(path), serde_json::to_vec(&receipt)?)?;
    execute(w, again(&w.code), expected)?;
    // The ordinary judgment still selects that exact filing as failed.
    let item = began(w, &run_dir(w).join("plan").join(SPLICE), path)?;
    assert!(item.get("witness").is_none(), "{item}");
    Ok(())
}

#[test]
fn removing_unknown_exit_cannot_turn_an_unknown_into_a_witnessed_failure() -> TestResult {
    let w = looping()?;
    let definition = w.kb.join(".writfold/gates/fixed.toml");
    let text = fs::read_to_string(&definition)? + "unknown_exit = [1]\n";
    fs::write(definition, text)?;
    let (path, mut receipt) = run(&w)?;
    assert_eq!(receipt["result"]["outcome"], "unknown");
    receipt["command"]
        .as_object_mut()
        .ok_or("command")?
        .remove("unknown_exit");
    receipt["result"]["outcome"] = json!("fail");
    // Policy moved since plan set, but the new definition is the one judged.
    reseal(&w, &path, receipt, 2)
}

#[test]
fn command_fields_must_match_even_when_the_outcome_is_unchanged() -> TestResult {
    for (name, value) in [
        ("argv", json!(["false"])),
        ("workdir", json!("src")),
        ("timeout_seconds", json!(1)),
        ("unknown_exit", json!([127])),
    ] {
        let w = looping()?;
        let (path, mut receipt) = run(&w)?;
        receipt["command"][name] = value;
        reseal(&w, &path, receipt, 0)?;
    }
    Ok(())
}

#[test]
fn deleting_the_retained_inventory_and_log_does_not_erase_the_declaration() -> TestResult {
    let w = looping()?;
    let (path, mut receipt) = run(&w)?;
    receipt.as_object_mut().ok_or("receipt")?.remove("retained");
    receipt["result"]
        .as_object_mut()
        .ok_or("result")?
        .remove("evidence_missing");
    let file = w.kb.join(&path);
    let stem = file.file_stem().ok_or("stem")?;
    fs::remove_file(run_dir(&w).join("evidence").join(stem).join("log"))?;
    reseal(&w, &path, receipt, 0)
}

#[test]
fn retention_counts_each_declared_name_exactly_once() -> TestResult {
    for case in ["duplicate", "overlap", "extra", "substitute", "unpaired"] {
        let w = looping()?;
        let (path, mut receipt) = run(&w)?;
        let log = receipt["retained"][0].clone();
        match case {
            "duplicate" => receipt["retained"] = json!([log, log]),
            "overlap" => receipt["result"]["evidence_missing"] = json!(["log"]),
            "extra" => receipt["result"]["evidence_missing"] = json!(["other"]),
            "substitute" => {
                receipt["retained"] = json!([]);
                receipt["result"]["evidence_missing"] = json!(["other"]);
            }
            _ => {
                receipt["result"]
                    .as_object_mut()
                    .ok_or("result")?
                    .remove("evidence_missing");
            }
        }
        reseal(&w, &path, receipt, 0)?;
    }
    Ok(())
}

#[test]
fn explicit_missing_names_complete_but_cannot_be_dropped_from_the_inventory() -> TestResult {
    for drop_missing in [false, true] {
        let w = looping()?;
        let definition = w.kb.join(".writfold/gates/fixed.toml");
        let text = fs::read_to_string(&definition)?.replace(r#"["log"]"#, r#"["report", "log"]"#);
        fs::write(definition, text)?;
        let (path, mut receipt) = run(&w)?;
        assert_eq!(receipt["result"]["evidence_missing"], json!(["report"]));
        if drop_missing {
            receipt["result"]["evidence_missing"] = json!([]);
            reseal(&w, &path, receipt, 2)?;
        } else {
            execute(&w, again(&w.code), 2)?;
            let item = began(&w, &run_dir(&w).join("plan").join(SPLICE), &path)?;
            witnessed(&item, &receipt)?;
        }
    }
    Ok(())
}
