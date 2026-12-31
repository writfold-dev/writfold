//! Version and installer-manifest parsing for background self-update (#1381).
use writfold_core::native::update::Version;

/// Release information stamped into `install.sh`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub version_str: String,
    pub version: Version,
    pub core_sha256: String,
    pub agent_sha256: String,
}

/// Parse `MAJOR.MINOR.PATCH` or `MAJOR.MINOR.PATCH-dev.N[.P]` (optional leading `v`).
pub fn parse_version(raw: &str) -> Option<Version> {
    let text = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let (core, pre) = match text.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (text, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let (is_dev, dev, dev_patch) = match pre {
        None => (false, 0, 0),
        Some(rest) => {
            let nums = rest.strip_prefix("dev.")?;
            let mut dp = nums.split('.');
            let d = dp.next()?.parse::<u32>().ok()?;
            let p = match dp.next() {
                Some(seg) => seg.parse::<u32>().ok()?,
                None => 0,
            };
            if dp.next().is_some() {
                return None;
            }
            (true, d, p)
        }
    };
    Some(Version {
        major,
        minor,
        patch,
        is_dev,
        dev,
        dev_patch,
    })
}

/// Extract stamped version and pair SHA-256 lines from `install.sh`.
pub fn parse_manifest(script: &str) -> Option<Manifest> {
    let version_str = extract_var(script, "WRITFOLD_DEFAULT_VERSION")?;
    let version = parse_version(&version_str)?;
    let core_sha256 = extract_var(script, "WRITFOLD_DEFAULT_SHA256")?;
    let agent_sha256 = extract_var(script, "WRITFOLD_DEFAULT_AGENT_SHA256")?;
    if !is_sha256(&core_sha256) || !is_sha256(&agent_sha256) {
        return None;
    }
    Some(Manifest {
        version_str,
        version,
        core_sha256,
        agent_sha256,
    })
}

fn extract_var(script: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=\"");
    for line in script.lines() {
        if let Some(rest) = line.strip_prefix(&prefix)
            && let Some(val) = rest.strip_suffix('"')
            && !val.is_empty()
        {
            return Some(val.to_owned());
        }
    }
    None
}

fn is_sha256(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stable_and_dev_versions() {
        assert_eq!(
            parse_version("0.7.0"),
            Some(Version {
                major: 0,
                minor: 7,
                patch: 0,
                is_dev: false,
                dev: 0,
                dev_patch: 0
            })
        );
        assert_eq!(
            parse_version("v0.7.0-dev.12.1"),
            Some(Version {
                major: 0,
                minor: 7,
                patch: 0,
                is_dev: true,
                dev: 12,
                dev_patch: 1
            })
        );
        assert_eq!(parse_version("0.7"), None);
        assert_eq!(parse_version("0.7.0-rc.1"), None);
    }

    #[test]
    fn parses_stamped_installer_manifest() {
        let sha_a = "a".repeat(64);
        let sha_b = "b".repeat(64);
        let script = format!(
            "#!/bin/sh\nWRITFOLD_DEFAULT_VERSION=\"0.7.0-dev.12\"\n\
             WRITFOLD_DEFAULT_SHA256=\"{sha_a}\"\n\
             WRITFOLD_DEFAULT_AGENT_SHA256=\"{sha_b}\"\n"
        );
        let parsed = parse_manifest(&script);
        assert!(parsed.is_some());
        if let Some(m) = parsed {
            assert_eq!(m.version_str, "0.7.0-dev.12");
            assert_eq!(m.core_sha256, sha_a);
            assert_eq!(m.agent_sha256, sha_b);
        }
    }
}
