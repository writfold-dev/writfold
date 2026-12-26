//! Which build wrote the journal (#1587): the version, and the commit where
//! the build was told one, on every `session_start` and `resumed` line. The
//! engine reads neither.
use serde_json::{Map, Value, json};

/// The build that wrote one start or resume.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Build {
    pub version: String,
    pub commit: Option<String>,
}

impl std::fmt::Display for Build {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.version)?;
        match &self.commit {
            Some(commit) => write!(out, " ({})", commit.chars().take(9).collect::<String>()),
            None => Ok(()),
        }
    }
}

/// What a journal of no version is said to be.
pub const NOT_RECORDED: &str = "version not recorded";

/// The body of this build's line. A release is built with its commit in
/// `WRITFOLD_BUILD_COMMIT`; a build from a work tree has none.
pub fn mine() -> Value {
    let mut body = Map::new();
    body.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    let commit = option_env!("WRITFOLD_BUILD_COMMIT").filter(|commit| !commit.is_empty());
    if let Some(commit) = commit {
        body.insert("commit".into(), json!(commit));
    }
    Value::Object(body)
}

/// For a line that starts or resumes a session, what it says of its build:
/// none for a line written before this.
pub fn on_line(raw: &[u8]) -> Option<Option<Build>> {
    let value: Value = serde_json::from_slice(raw).ok()?;
    let applied = value.get("applied")?;
    let body = (applied.get("session_start")).or_else(|| applied.get("resumed"))?;
    Some(body["version"].as_str().map(|version| Build {
        version: version.to_owned(),
        commit: body["commit"].as_str().map(str::to_owned),
    }))
}

/// Each build a journal names, once, in the order first seen.
pub fn said(builds: &[Option<Build>]) -> Vec<String> {
    let mut said: Vec<String> = Vec::new();
    for build in builds {
        let one = build
            .as_ref()
            .map_or_else(|| NOT_RECORDED.to_owned(), Build::to_string);
        if !said.contains(&one) {
            said.push(one);
        }
    }
    if said.is_empty() {
        said.push(NOT_RECORDED.to_owned());
    }
    said
}
