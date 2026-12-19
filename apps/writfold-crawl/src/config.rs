//! The crawl config (`crawl.toml`): a flat subset of TOML read by hand, so
//! the crawler needs no parser crate. Lifetimes use the citation grammar
//! (`<N>d`, `<N>h`, `none`) but are this file's own: the crawler never reads
//! a KB.
//!
//! ```toml
//! schema = "writfold-crawl/1"
//! source = "web"
//! default_ttl = "30d"
//! allow = ["https://example.org"]
//!
//! [[seed]]
//! url = "https://example.org/spec/v2"
//! ttl = "7d"
//! ```
use crate::url;
use writfold_sources::instant::ttl;

pub const SCHEMA: &str = "writfold-crawl/1";

pub struct Seed {
    /// The URL key.
    pub url: String,
    pub ttl: Option<String>,
}

pub struct Config {
    pub source: String,
    pub default_ttl: Option<String>,
    pub seeds: Vec<Seed>,
}

enum Value {
    Text(String),
    List(Vec<String>),
}

fn text(raw: &str) -> Result<String, String> {
    let inner = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .ok_or_else(|| format!("{raw:?} is not a quoted string"))?;
    if inner.contains(['"', '\\']) {
        return Err("a string holds no quote or backslash".into());
    }
    Ok(inner.to_owned())
}

fn value(raw: &str) -> Result<Value, String> {
    let raw = raw.trim();
    match raw.strip_prefix('[') {
        Some(rest) => {
            let body = rest.strip_suffix(']').ok_or("an array closes with ]")?;
            let items: Result<Vec<_>, _> = body
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(text)
                .collect();
            Ok(Value::List(items?))
        }
        None => Ok(Value::Text(text(raw)?)),
    }
}

fn single(name: &str, v: Value) -> Result<String, String> {
    match v {
        Value::Text(t) => Ok(t),
        Value::List(_) => Err(format!("{name} is one string")),
    }
}

fn lifetime(name: &str, v: &str) -> Result<(), String> {
    ttl(Some(v))
        .map(|_| ())
        .ok_or_else(|| format!("{name} is <N>d, <N>h or none, not {v:?}"))
}

/// Read and check a config.
pub fn parse(input: &str) -> Result<Config, String> {
    let mut top: Vec<(String, Value)> = Vec::new();
    let mut seeds: Vec<Vec<(String, Value)>> = Vec::new();
    for (n, line) in input.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |why: String| format!("line {}: {why}", n + 1);
        if line == "[[seed]]" {
            seeds.push(Vec::new());
            continue;
        }
        let (name, raw) = line
            .split_once('=')
            .ok_or_else(|| at("expected key = value".into()))?;
        let pair = (name.trim().to_owned(), value(raw).map_err(at)?);
        match seeds.last_mut() {
            Some(seed) => seed.push(pair),
            None => top.push(pair),
        }
    }
    finish(top, seeds)
}

fn finish(top: Vec<(String, Value)>, seeds: Vec<Vec<(String, Value)>>) -> Result<Config, String> {
    let (mut schema, mut source, mut default_ttl, mut allow) = (None, None, None, Vec::new());
    for (name, v) in top {
        match name.as_str() {
            "schema" => schema = Some(single(&name, v)?),
            "source" => source = Some(single(&name, v)?),
            "default_ttl" => default_ttl = Some(single(&name, v)?),
            "allow" => match v {
                Value::List(items) => allow = items,
                Value::Text(_) => return Err("allow is a list of origins".into()),
            },
            _ => return Err(format!("unknown key {name}")),
        }
    }
    if schema.as_deref() != Some(SCHEMA) {
        return Err(format!("schema must be {SCHEMA:?}"));
    }
    if let Some(t) = &default_ttl {
        lifetime("default_ttl", t)?;
    }
    let allowed = origins(&allow)?;
    let seeds = seeds
        .into_iter()
        .map(|s| seed(s, &allowed))
        .collect::<Result<Vec<_>, _>>()?;
    if seeds.is_empty() {
        return Err("no [[seed]]".into());
    }
    let source = source.unwrap_or_else(|| "web".to_owned());
    Ok(Config {
        source,
        default_ttl,
        seeds,
    })
}

fn origins(allow: &[String]) -> Result<Vec<String>, String> {
    if allow.is_empty() {
        return Err("allow lists the origins that may be fetched; it is required".into());
    }
    allow
        .iter()
        .map(|o| url::key(o).map(|k| url::origin(&k).to_owned()))
        .collect()
}

fn seed(pairs: Vec<(String, Value)>, allowed: &[String]) -> Result<Seed, String> {
    let (mut found, mut life) = (None, None);
    for (name, v) in pairs {
        match name.as_str() {
            "url" => found = Some(single(&name, v)?),
            "ttl" => life = Some(single(&name, v)?),
            _ => return Err(format!("unknown seed key {name}")),
        }
    }
    let raw = found.ok_or("a [[seed]] needs a url")?;
    let key = url::key(&raw)?;
    if !allowed.iter().any(|o| o == url::origin(&key)) {
        return Err(format!("{key} is outside the allowlist"));
    }
    if let Some(t) = &life {
        lifetime("ttl", t)?;
    }
    Ok(Seed {
        url: key,
        ttl: life,
    })
}

#[cfg(test)]
mod tests;
