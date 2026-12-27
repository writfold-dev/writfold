//! Phase A extraction of `runs/<id>/writfold-run.json` into `run_sidecars` (#1781).

/// Whether `path` is `runs/<id>/writfold-run.json`.
pub(super) fn is_run_sidecar(path: &str) -> bool {
    let mut parts = path.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some("runs"), Some(run), Some(file), None)
            if !run.is_empty() && file == crate::layout::SIDECAR
    )
}

/// Extract the sidecar's `state` word and readability for `run_sidecars` (#1781).
pub(super) fn parse_sidecar_state(bytes: &Result<Vec<u8>, String>) -> (Option<String>, i64) {
    let Ok(raw) = bytes else {
        return (None, 1);
    };
    let Ok(text) = std::str::from_utf8(raw) else {
        return (None, 1);
    };
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(map)) => match map.get("state") {
            None => (None, 0),
            Some(serde_json::Value::String(word)) => (Some(word.clone()), 0),
            Some(_) => (None, 1),
        },
        _ => (None, 1),
    }
}
