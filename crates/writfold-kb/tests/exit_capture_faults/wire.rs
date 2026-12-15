//! Read the actual files before retry or repair. The /1 wire check hashes
//! the full JSON object (sorted keys), not a projection of known fields.
use super::fixture::{RUN, SPLICE, run_dir};
use super::support::{TestResult, World};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use writfold_kb::gate::{def, receipt};
use writfold_kb::plan::{event, fold, pin, template};
use writfold_kb::write::atomic::digest;

pub fn read(path: &Path, schema: &str) -> TestResult<Value> {
    let mut value: Value = serde_json::from_slice(&fs::read(path)?)?;
    assert_eq!(value["schema"], schema);
    assert_eq!(value["run"], RUN);
    let claimed = value
        .as_object_mut()
        .ok_or("not an object")?
        .remove("digest")
        .ok_or("no digest")?;
    assert_eq!(
        claimed,
        format!("sha256:{}", digest(&serde_json::to_vec(&value)?)),
        "{path:?}"
    );
    value["digest"] = claimed;
    Ok(value)
}

/// In sequence order, after the production reader has checked all retained
/// files. An invalid filing counts as a failure, not as an absent receipt.
pub fn filings(w: &World) -> TestResult<Vec<String>> {
    let mut files = Vec::new();
    for item in receipt::filed(&w.kb, &format!("runs/{RUN}"), RUN) {
        let r = item.parsed?;
        assert_eq!(r.gate, "fixed");
        assert_eq!(r.repo, "demo-service");
        assert_eq!(r.exit_code, Some(1));
        assert_eq!(r.retained.len(), 1);
        assert_eq!(
            r.definition,
            def::find_repository(&w.kb, Some(&w.code), "fixed")?.digest
        );
        files.push((r.seq, item.path));
    }
    files.sort();
    Ok(files.into_iter().map(|(_, path)| path).collect())
}

pub fn command(path: &Path) -> TestResult<Value> {
    let value = read(path, "writfold-gate-receipt/1")?;
    assert_eq!(value["subject"]["repo"], "demo-service");
    assert_eq!(value["result"]["outcome"], "fail");
    assert_eq!(value["definition"]["scope"], json!(["src/**"]));
    assert_eq!(value["premises"][0]["record"], "HBR-101");
    assert_eq!(value["premises"][1]["record"], "HBR-99");
    assert_eq!(
        value["retained"],
        json!([{
            "name":"log", "bytes":6, "digest":format!("sha256:{}", digest(b"audit\n"))
        }])
    );
    Ok(value)
}

pub fn repository_key(receipt: &Value) -> TestResult<&str> {
    let key = receipt["subject"]["repository_key"]
        .as_str()
        .ok_or("missing subject.repository_key")?;
    let hex = key.strip_prefix("sha256:").ok_or("not a SHA-256 key")?;
    assert!(hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
    Ok(key)
}

fn snapshot(w: &World) -> TestResult<PathBuf> {
    let prep = fs::read(w.kb.join(".writfold/plans/prep.toml"))?;
    Ok(run_dir(w)
        .join("plan/templates")
        .join(format!("{}.toml", digest(&prep))))
}

pub fn helpers(w: &World, pinned: bool, snapped: bool, spliced: bool) -> TestResult {
    let dir = format!("runs/{RUN}");
    let (pins, invalid) = pin::read(&w.kb, &dir, RUN);
    assert!(invalid.is_empty(), "{invalid:?}");
    assert_eq!(pins.len(), 1 + usize::from(pinned));
    let (definition, _) = pin::gate_in_force(&pins, "fixed", None).ok_or("no fixed pin")?;
    assert_eq!(
        definition,
        def::find_repository(&w.kb, Some(&w.code), "fixed")?.digest
    );
    assert_eq!(pin::leftover(&w.kb, &pins), pinned && !spliced);
    if pinned {
        let last = pins.last().ok_or("no use pin")?;
        assert_eq!(last.covers, [SPLICE]);
        assert_eq!(last.kind, "use");
        assert!(last.gates.is_empty(), "the repeat names no new gate");
    }
    let path = snapshot(w)?;
    assert_eq!(path.try_exists()?, snapped);
    if snapped {
        assert_eq!(
            fs::read(path)?,
            fs::read(w.kb.join(".writfold/plans/prep.toml"))?
        );
    }
    let graph = fold::read(&w.kb, &dir, RUN);
    assert!(graph.invalid.is_empty(), "{:?}", graph.invalid);
    assert_eq!(graph.splices.len(), 1 + usize::from(spliced));
    assert_eq!(run_dir(w).join("plan").join(SPLICE).try_exists()?, spliced);
    Ok(())
}

/// Parse by the final name even for a staged event. No reader should have
/// to augment a legacy item, or fill in its pin by looking at today's file.
pub fn began(w: &World, path: &Path, evidence: &str) -> TestResult<Value> {
    let value = read(path, "writfold-plan-event/1")?;
    let event::Event::Splice(s) = event::parse(&value.to_string(), RUN, SPLICE)? else {
        return Err("not a splice".into());
    };
    assert!(s.again);
    let [include] = s.includes.as_slice() else {
        return Err("expected one include".into());
    };
    assert_eq!(include.name, "prep");
    assert_eq!(include.digest, template::digest(&fs::read(snapshot(w)?)?));
    let [item] = s.until.as_slice() else {
        return Err("expected one until item".into());
    };
    assert_eq!(item.gate, "fixed");
    assert_eq!(item.standing, "failed");
    assert_eq!(item.evidence.as_deref(), Some(evidence));
    Ok(value["until"][0].clone())
}

pub fn witnessed(item: &Value, receipt: &Value) -> TestResult {
    let witness = item.get("witness").ok_or("missing until[].witness")?;
    assert_eq!(
        witness,
        &json!({
            "receipt": receipt["digest"], "repository_key": repository_key(receipt)?,
            "definition": receipt["definition"]["digest"],
            "scope": ["src/**"], "premises": ["HBR-99", "HBR-101"]
        })
    );
    Ok(())
}

/// Exercise the actual dev.79 readers before the new writer exists. Only
/// in-memory parser inputs are extended here, never a file or a kill sample.
pub fn v1_readers(mut receipt: Value, mut splice: Value, evidence: &str) -> TestResult {
    fn seal(value: &mut Value) -> TestResult {
        value
            .as_object_mut()
            .ok_or("missing object")?
            .remove("digest");
        value["digest"] = json!(format!("sha256:{}", digest(&serde_json::to_vec(value)?)));
        Ok(())
    }
    let name = evidence.rsplit('/').next().ok_or("no filename")?;
    let key = format!("sha256:{}", digest(b"fixture repository"));
    receipt["subject"]["repository_key"] = json!(key);
    seal(&mut receipt)?;
    let checked = receipt::parse(&receipt.to_string(), RUN, name)?;
    assert_eq!(checked.repo, "demo-service");
    assert_eq!(checked.exit_code, Some(1));
    splice["until"][0]["witness"] = json!({
        "receipt": receipt["digest"], "repository_key": key,
        "definition": checked.definition, "scope": checked.patterns,
        "premises": ["HBR-99", "HBR-101"]
    });
    seal(&mut splice)?;
    let event::Event::Splice(s) = event::parse(&splice.to_string(), RUN, SPLICE)? else {
        return Err("not a splice".into());
    };
    let item = s.until.first().ok_or("lost the legacy item")?;
    assert_eq!(item.gate, "fixed");
    assert_eq!(item.standing, "failed");
    assert_eq!(item.evidence.as_deref(), Some(evidence));
    // The new fields are optional, not outside the old digest.
    receipt["subject"]
        .as_object_mut()
        .ok_or("subject")?
        .remove("repository_key");
    splice["until"][0]
        .as_object_mut()
        .ok_or("item")?
        .remove("witness");
    assert!(receipt::parse(&receipt.to_string(), RUN, name).is_err());
    assert!(event::parse(&splice.to_string(), RUN, SPLICE).is_err());
    Ok(())
}
