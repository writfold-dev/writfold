//! `stale --json` gives a tool what it needs to fetch an aged citation
//! again: each `cite` row carries its token's kind and fields, the fields as
//! a `writfold-checker/1` request carries them (#1617).
mod checker;
mod own_home;

use checker::{Result, kb, put, world};
use serde_json::{Value, json};
use std::fs;

const WEB: &str = "⟦cite kind=web url=https://example.org/limits seen=2026-01-01T00:00Z ttl=1d⟧";
const SRC: &str =
    "⟦cite kind=src depot=main path=lib/a.c L=3-9 want=changed seen=2026-01-01T00:00Z ttl=1d⟧";
const ASSET: &str = "{\"id\": \"demo\", \"kind\": \"service\", \"name\": \"Demo\", \"verified_at\": \"2026-01-01\", \"ttl\": \"1d\"}\n";

fn rows(text: &str) -> Result<Vec<Value>> {
    let body: Value = serde_json::from_str(text)?;
    Ok(body["rows"].as_array().cloned().unwrap_or_default())
}

/// Where to look again, from `token` alone.
fn locators(rows: &[Value]) -> Vec<String> {
    let mut found: Vec<String> = rows
        .iter()
        .filter_map(|row| row.get("token"))
        .filter_map(|token| {
            let field = |key: &str| token["fields"][key].as_str();
            match token["kind"].as_str()? {
                "web" => Some(field("url")?.to_owned()),
                "src" => Some(format!(
                    "{}:{}:{}",
                    field("depot")?,
                    field("path")?,
                    field("L")?
                )),
                _ => None,
            }
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_cite_row_carries_its_token() -> Result {
    let w = world("token", &[WEB, SRC], true)?;
    put(&w.kb().join("inventory/assets/demo.json"), ASSET)?;
    // Keep what the checker is sent.
    let file = w.bin().join("writfold-check-acme-src");
    let real = w.bin().join("real-checker");
    fs::rename(&file, &real)?;
    let log = w.0.join("sent");
    put(
        &file,
        &format!(
            "#!/bin/sh\ntee -a '{}' | '{}'\n",
            log.display(),
            real.display()
        ),
    )?;
    fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;

    let both = ["https://example.org/limits", "main:lib/a.c:3-9"];
    for (args, wanted) in [
        (&["stale", "--json"][..], &both[..]),
        (&["stale", "--cached", "--json"], &both[..]),
        // Offline, a checked kind with no expired verdict has no row.
        (&["stale", "--offline", "--json"], &both[..1]),
    ] {
        let (text, _) = kb(&w, args, &[])?;
        let rows = rows(&text)?;
        for row in &rows {
            assert_eq!(row["kind"] == "cite", row.get("token").is_some(), "{row}");
        }
        assert!(rows.iter().any(|row| row["kind"] != "cite"), "{text}");
        assert_eq!(locators(&rows), wanted, "{args:?}: {text}");
    }

    let sent = fs::read_to_string(&log)?;
    let check = sent
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|request| request["op"] == "check")
        .ok_or("no check request")?;
    let (text, _) = kb(&w, &["stale", "--cached", "--json"], &[])?;
    let row = rows(&text)?
        .into_iter()
        .find(|row| row["token"]["kind"] == "src")
        .ok_or("no src row")?;
    assert_eq!(
        row["token"],
        json!({"kind": "src", "fields": check["fields"]})
    );
    Ok(())
}
