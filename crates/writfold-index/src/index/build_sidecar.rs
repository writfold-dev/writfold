//! Phase A extraction of `runs/<id>/writfold-run.json` and
//! `runs/<YYYY-MM>/<id>/writfold-run.json` into `run_sidecars` (#1781, #1825).

/// Whether `path` is a run's `writfold-run.json` sidecar.
pub(super) fn is_run_sidecar(path: &str) -> bool {
    crate::layout::split_run_path(path).is_some_and(|rp| rp.rest == crate::layout::SIDECAR)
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
