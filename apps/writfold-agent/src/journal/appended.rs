//! The lines the host writes itself: what a resume or the operator settled
//! of an uncertain call.
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use writfold_harness::id::CallId;

/// Append one line the host wrote itself (#456): a call that resume
/// reconciled to the receipt its gate filed. One whole write.
pub fn append_reconciled(at: &Path, call: CallId, receipt: &str) -> Result<(), String> {
    append(
        at,
        &serde_json::json!({"reconciled": {"call": call.0, "receipt": receipt}}),
    )
}

/// The same for a call whose attempt the operator recorded as failed
/// (#1542). A binary from before this line refuses a journal that holds it.
pub fn append_abandoned(at: &Path, call: CallId) -> Result<(), String> {
    append(at, &serde_json::json!({"abandoned": {"call": call.0}}))
}

/// The operator cleared an uncertain call, having looked (#1555): which
/// call, and who answered.
pub fn append_cleared(at: &Path, call: CallId) -> Result<(), String> {
    let line = serde_json::json!({"cleared": {"call": call.0, "by": "operator"}});
    append(at, &line)
}

fn append(at: &Path, line: &serde_json::Value) -> Result<(), String> {
    let mut stamped = line.clone();
    if let serde_json::Value::Object(map) = &mut stamped
        && !map.contains_key("seq")
    {
        let next = next_seq(at);
        map.insert("seq".to_owned(), serde_json::json!(next));
    }
    let mut bytes = stamped.to_string().into_bytes();
    bytes.push(b'\n');
    let mut file = OpenOptions::new()
        .append(true)
        .open(at)
        .map_err(|why| format!("{}: {why}", at.display()))?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_data())
        .map_err(|why| format!("{}: {why}", at.display()))
}

fn next_seq(at: &Path) -> u64 {
    let Ok(bytes) = std::fs::read(at) else {
        return 1;
    };
    let mut last = 0u64;
    let mut count = 0u64;
    for raw in bytes.split(|byte| *byte == b'\n') {
        if raw.is_empty() {
            continue;
        }
        count = count.saturating_add(1);
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(raw)
            && let Some(seq) = val.get("seq").and_then(serde_json::Value::as_u64)
        {
            last = last.max(seq);
        }
    }
    last.max(count).saturating_add(1)
}
