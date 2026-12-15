use super::{PATH, Test, body, current, file, parse, scratch, sha};
use crate::gate::retain::{MAX_FILE, MAX_FILES, MAX_TOTAL};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn rejected(root: &Path, receipt: Value) -> Test {
    let at = file(root, PATH, receipt)?;
    // Still readable for ordinary judgment, not a valid prospective binding.
    parse(&fs::read_to_string(root.join(PATH))?, "r", "fixed-one.json")?;
    let (source, obs) = current(root, at);
    assert_eq!(source.reason, Some("retained-invalid"));
    assert!(obs.is_none());
    Ok(())
}

#[test]
fn retained_and_missing_must_be_one_valid_inventory_even_with_matching_pins() -> Test {
    scratch("inventory", |root| {
        let dir = root.join("runs/r/evidence/fixed-one");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("log"), b"log")?;
        let log = json!({"name":"log", "bytes":3, "digest":sha(b"log")});
        let mut receipt = body();
        receipt["retained"] = json!([log]);
        receipt["result"]["evidence_missing"] = json!(["report"]);
        assert!(
            current(root, file(root, PATH, receipt.clone())?)
                .1
                .is_some()
        );
        receipt["retained"] = json!([]);
        assert!(
            current(root, file(root, PATH, receipt.clone())?)
                .1
                .is_some()
        );
        let many: Vec<_> = (0..=MAX_FILES).map(|n| n.to_string()).collect();
        for (kept, missing) in [
            (json!([log, log]), json!([])),
            (json!([log]), json!(["log"])),
            (json!([]), json!(["report", "report"])),
            (json!([]), json!(["../report"])),
            (json!([]), json!(many)),
            (json!([]), json!([])),
        ] {
            receipt["retained"] = kept;
            receipt["result"]["evidence_missing"] = missing;
            rejected(root, receipt.clone())?;
        }
        let mut unpaired = body();
        unpaired["retained"] = json!([log]);
        rejected(root, unpaired)?;
        let mut unpaired = body();
        unpaired["result"]["evidence_missing"] = json!(["log"]);
        rejected(root, unpaired)
    })
}

#[test]
fn intact_files_over_the_writers_caps_cannot_bind() -> Test {
    scratch("retention-caps", |root| {
        let dir = root.join("runs/r/evidence/fixed-one");
        fs::create_dir_all(&dir)?;
        for (bytes, count) in [(MAX_FILE + 1, 1), (MAX_FILE, MAX_TOTAL / MAX_FILE + 1)] {
            let contents = vec![0; usize::try_from(bytes)?];
            let digest = sha(&contents);
            let mut rows = Vec::new();
            for n in 0..count {
                let name = n.to_string();
                fs::write(dir.join(&name), &contents)?;
                rows.push(json!({"name":name, "bytes":bytes, "digest":digest}));
            }
            let mut receipt = body();
            receipt["retained"] = json!(rows);
            receipt["result"]["evidence_missing"] = json!([]);
            rejected(root, receipt)?;
        }
        Ok(())
    })
}
