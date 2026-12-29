//! The arguments of a `run` call (#536, #547): the reach ladder. `{"write":
//! bool | [folder…], "read": [folder…], "network": bool, "outside": bool,
//! "why": text, "timeout_s": n}`, all optional. Malformed arguments are
//! refused, never read as the default: `{"write": "yes"}` is not a request
//! to stay read-only. Each rung above the agent's standing needs a `why`.
use std::time::Duration;

pub const DEFAULT_TIMEOUT_S: u64 = 120;
/// The longest a call may ask for.
pub const MOST_TIMEOUT_S: u64 = 3600;
/// The longest `why`: one sentence, shown as the agent's words.
const WHY_CHARS: usize = 300;

/// What the call asked for.
#[derive(Debug, Eq, PartialEq)]
pub struct Asked {
    /// The work tree is writable.
    pub write: bool,
    pub network: bool,
    pub outside: bool,
    pub background: bool,
    pub wake: bool,
    /// Folders beyond the work tree, read-only.
    pub read: Vec<String>,
    /// Folders beyond the work tree, writable.
    pub folders: Vec<String>,
    pub why: Option<String>,
    pub timeout: Duration,
}

impl Asked {
    /// Whether the call names folders beyond the tree.
    pub fn names_folders(&self) -> bool {
        !self.read.is_empty() || !self.folders.is_empty()
    }
}

fn nothing() -> Asked {
    Asked {
        write: false,
        network: false,
        outside: false,
        background: false,
        wake: false,
        read: Vec::new(),
        folders: Vec::new(),
        why: None,
        timeout: Duration::from_secs(DEFAULT_TIMEOUT_S),
    }
}

fn folders(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Vec<String>, String> {
    let wrong = || format!("error: \"{key}\" must be a list of folders");
    let Some(items) = object.get(key).filter(|value| !value.is_null()) else {
        return Ok(Vec::new());
    };
    let list = items.as_array().ok_or_else(wrong)?;
    list.iter()
        .map(|item| match item.as_str() {
            Some(text) if !text.is_empty() && !text.contains('\0') => Ok(text.to_owned()),
            _ => Err(wrong()),
        })
        .collect()
}

pub fn parse(args: &str) -> Result<Asked, String> {
    if args.trim().is_empty() {
        return Ok(nothing());
    }
    let value: serde_json::Value = serde_json::from_str(args)
        .map_err(|why| format!("error: the arguments are not JSON: {why}"))?;
    let Some(object) = value.as_object() else {
        return Err("error: the arguments are not an object".into());
    };
    if let Some(key) = object.keys().find(|key| {
        !matches!(
            key.as_str(),
            "write" | "read" | "network" | "outside" | "why" | "timeout_s" | "background" | "wake"
        )
    }) {
        return Err(format!("error: unknown argument \"{key}\""));
    }
    let flag = |key: &str| match object.get(key) {
        None | Some(serde_json::Value::Null) => Ok(false),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("error: \"{key}\" must be true or false")),
    };
    let background = flag("background")?;
    let wake = flag("wake")?;
    if wake && !background {
        return Err("error: \"wake\": true requires \"background\": true".into());
    }
    if background && object.get("timeout_s").is_some_and(|v| !v.is_null()) {
        return Err(
            "error: \"timeout_s\" cannot be used with \"background\": true; next: drop \"timeout_s\" or run in the foreground"
                .into(),
        );
    }
    let timeout = match object.get("timeout_s").filter(|value| !value.is_null()) {
        None => DEFAULT_TIMEOUT_S,
        Some(value) => value
            .as_u64()
            .ok_or("error: \"timeout_s\" must be a whole number of seconds")?
            .clamp(1, MOST_TIMEOUT_S),
    };
    let (write, dirs) = match object.get("write") {
        Some(serde_json::Value::Array(_)) => (false, folders(object, "write")?),
        _ => (flag("write")?, Vec::new()),
    };
    let why = match object.get("why").filter(|value| !value.is_null()) {
        None => None,
        Some(value) => {
            let text = value.as_str().map(str::trim).unwrap_or_default();
            if text.is_empty() || text.chars().count() > WHY_CHARS || text.contains('\n') {
                return Err(format!(
                    "error: \"why\" must be one sentence of at most {WHY_CHARS} characters"
                ));
            }
            Some(text.to_owned())
        }
    };
    Ok(Asked {
        write,
        network: flag("network")?,
        outside: flag("outside")?,
        background,
        wake,
        read: folders(object, "read")?,
        folders: dirs,
        why,
        timeout: Duration::from_secs(timeout),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent's folder cannot change within a session: a session yes to a
    /// run takes the agent for the folder (#1351). A call that could name one
    /// would need the folder itself compared.
    #[test]
    fn a_command_names_no_folder_to_start_in() {
        for key in ["cwd", "dir", "folder", "workdir"] {
            let args = format!("{{\"{key}\": \"/tmp\"}}");
            assert!(parse(&args).is_err(), "{args}");
        }
    }

    #[test]
    fn missing_arguments_are_the_default_and_malformed_ones_are_refused() {
        let default = parse("").map(|asked| (asked.write, asked.network));
        assert_eq!(default, Ok((false, false)));
        assert_eq!(parse("{}"), parse(""));
        let both = parse(r#"{"write": true, "network": false, "timeout_s": 5}"#);
        assert_eq!(both.map(|a| (a.write, a.timeout.as_secs())), Ok((true, 5)));
        for bad in [
            r#"{"write": "yes"}"#,
            r#"{"network": 1}"#,
            r#"{"timeout_s": "5"}"#,
            r#"{"timeout_s": -1}"#,
            r#"{"writ": true}"#,
            r#"{"outside": "yes"}"#,
            r#"{"read": "~/.cargo"}"#,
            r#"{"read": [1]}"#,
            r#"{"write": [""]}"#,
            r#"{"why": ""}"#,
            r#"{"why": "a\nb"}"#,
            r#"[true]"#,
            "write",
        ] {
            assert!(parse(bad).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn the_ladder_is_read_from_its_arguments() {
        let asked = parse(
            r#"{"network": true, "read": ["~/.config/gh"], "write": ["~/.cargo/registry"], "outside": null, "why": "fetch crates"}"#,
        );
        assert!(asked.is_ok(), "{asked:?}");
        let asked = asked.unwrap_or_else(|_| nothing());
        assert!(asked.network && !asked.write && !asked.outside);
        assert_eq!(asked.read, ["~/.config/gh"]);
        assert_eq!(asked.folders, ["~/.cargo/registry"]);
        assert_eq!(asked.why.as_deref(), Some("fetch crates"));
        assert!(asked.names_folders());
    }
}
