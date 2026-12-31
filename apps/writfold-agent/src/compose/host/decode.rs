//! Argument parsing and worker look-request decoding for `compose` (#1864, #1865).
use super::super::bounds::{DEFAULT_LOOKS, MAX_LOOKS};
use serde_json::Value as Json;
use writfold_harness::event::Named;
use writfold_harness::tool::Kind;

/// Parsed arguments of one `compose` call.
pub struct ComposeArgs {
    pub script: String,
    pub looks: usize,
    pub why: Option<String>,
}

/// Parse and validate `compose` call arguments.
pub fn parse_args(raw: &str) -> Result<ComposeArgs, String> {
    let val: Json =
        serde_json::from_str(raw).map_err(|e| format!("compose: arguments are not JSON: {e}"))?;
    let script = val["script"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "compose: `script` must be a non-empty Starlark string".to_owned())?
        .to_owned();
    let looks = match val.get("looks") {
        None | Some(Json::Null) => DEFAULT_LOOKS,
        Some(n) => {
            let v = n
                .as_u64()
                .ok_or_else(|| "compose: `looks` must be a positive integer".to_owned())?;
            let v = usize::try_from(v).unwrap_or(usize::MAX);
            if v == 0 || v > MAX_LOOKS {
                return Err(format!(
                    "compose: `looks` must be between 1 and {MAX_LOOKS}"
                ));
            }
            v
        }
    };
    let why = val
        .get("why")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(ComposeArgs { script, looks, why })
}

/// Convert a worker look request JSON into a harness [`Named`] call.
pub fn decode_look_named(tool: &str, args: &Json) -> Result<Named, String> {
    match tool {
        "read" => {
            let path = args["path"]
                .as_str()
                .ok_or_else(|| "read: `path` must be a string".to_owned())?;
            let range = args["range"].as_str().unwrap_or("");
            let read_args = if range.is_empty() {
                "plain".to_owned()
            } else {
                format!("{range} plain")
            };
            Ok(Named {
                tool: "read".to_owned(),
                kind: Kind::Read,
                subject: path.to_owned(),
                args: read_args,
            })
        }
        "search" => {
            let subject = match (args.get("pattern"), args.get("paths")) {
                (Some(p), None) => p
                    .as_str()
                    .ok_or_else(|| "search: `pattern` must be a string".to_owned())?
                    .to_owned(),
                (None, Some(p)) => format!(
                    "--paths {}",
                    p.as_str()
                        .ok_or_else(|| "search: `paths` must be a string".to_owned())?
                ),
                _ => return Err("search: give `pattern` or `paths`, and only one".into()),
            };
            let mut rest = serde_json::Map::new();
            for key in ["path", "glob", "limit", "offset", "regex"] {
                if let Some(v) = args.get(key)
                    && !v.is_null()
                {
                    rest.insert(key.to_owned(), v.clone());
                }
            }
            Ok(Named {
                tool: "search".to_owned(),
                kind: Kind::Read,
                subject,
                args: Json::Object(rest).to_string(),
            })
        }
        "kb" => {
            let line = args["line"]
                .as_str()
                .ok_or_else(|| "kb: `line` must be a string".to_owned())?;
            Ok(Named {
                tool: "kb".to_owned(),
                kind: Kind::Kb,
                subject: line.to_owned(),
                args: String::new(),
            })
        }
        other => Err(format!(
            "`{other}` is not offered in compose (only read, search, read-only kb, and edit)"
        )),
    }
}
