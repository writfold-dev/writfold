//! The arguments of a `run` call (#536): `{"write": bool, "network": bool,
//! "timeout_s": n}`, all optional. Malformed arguments are refused, never
//! read as the default: `{"write": "yes"}` is not a request to stay
//! read-only.
use std::time::Duration;

pub const DEFAULT_TIMEOUT_S: u64 = 120;

/// What the call asked for.
#[derive(Debug, Eq, PartialEq)]
pub struct Asked {
    pub write: bool,
    pub network: bool,
    pub timeout: Duration,
}

pub fn parse(args: &str) -> Result<Asked, String> {
    if args.trim().is_empty() {
        return Ok(Asked {
            write: false,
            network: false,
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_S),
        });
    }
    let value: serde_json::Value = serde_json::from_str(args)
        .map_err(|why| format!("refused: the arguments are not JSON: {why}"))?;
    let Some(object) = value.as_object() else {
        return Err("refused: the arguments are not an object".into());
    };
    if let Some(key) = object
        .keys()
        .find(|key| !matches!(key.as_str(), "write" | "network" | "timeout_s"))
    {
        return Err(format!("refused: unknown argument \"{key}\""));
    }
    let flag = |key: &str| match object.get(key) {
        None => Ok(false),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("refused: \"{key}\" must be true or false")),
    };
    let timeout = match object.get("timeout_s") {
        None => DEFAULT_TIMEOUT_S,
        Some(value) => value
            .as_u64()
            .ok_or("refused: \"timeout_s\" must be a whole number of seconds")?
            .clamp(1, 3600),
    };
    Ok(Asked {
        write: flag("write")?,
        network: flag("network")?,
        timeout: Duration::from_secs(timeout),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
            r#"[true]"#,
            "write",
        ] {
            assert!(parse(bad).is_err(), "{bad} was accepted");
        }
    }
}
