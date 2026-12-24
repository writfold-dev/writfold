//! The subject a statement or a reader names (#1215): a waiver and a
//! withdrawal name it by the text values; a reader may also give files.
use super::about::{Flags, Loaded, Value, Values, check_text, load, names, refused, split};
use super::def::Definition;
use crate::error::Result;
use std::collections::BTreeMap;
use std::path::Path;

/// The subject a statement is about: the text values of `d`, all of them
/// and no file. `None` for a gate that declares nothing; empty for one of
/// files alone, which has one subject. `verb` is `waive` or `withdraw`.
pub fn stated(d: &Definition, given: &[String], verb: &str) -> Result<Option<Values>> {
    let given = split(given)?;
    for (name, _) in &given {
        if d.about_files.contains(name) {
            return Err(refused(format!(
                "--about {name}: a statement names a subject by its text values, never a file"
            )));
        }
        if !d.about.contains(name) {
            return Err(refused(format!(
                "gate {} declares no about named {name}",
                d.id
            )));
        }
    }
    if verb == "withdraw" && d.about.is_empty() {
        return Err(refused(format!(
            "gate {} declares no text value in about: it has no subject to withdraw",
            d.id
        )));
    }
    let value = |name: &String| given.iter().find(|(n, _)| n == name).map(|(_, v)| v);
    if d.about.iter().any(|name| value(name).is_none()) {
        let what = match verb {
            "waive" => format!("a waiver of {}", d.id),
            _ => format!("gate {verb} {}", d.id),
        };
        let flags: String = (d.about.iter())
            .map(|n| format!(" --about {n}=VALUE"))
            .collect();
        return Err(refused(format!("{what} names what it is about:{flags}")));
    }
    if !d.declares_about() {
        return Ok(None);
    }
    let mut values = Values::new();
    for name in &d.about {
        let text = check_text(name, value(name).map_or("", String::as_str))?;
        values.insert(name.clone(), Value::Text(text));
    }
    Ok(Some(values))
}

/// The subject a reader named for one gate.
#[derive(Clone, Debug, Default)]
pub struct Named {
    /// Its text values.
    pub values: Values,
    /// The files the reader gave, by name, with their digests now.
    pub offered: Vec<(String, String)>,
}

/// What a reader named, per gate it is about.
#[derive(Clone, Debug, Default)]
pub struct Asked(BTreeMap<String, Named>);

/// `a`, `a and b`, `a, b and c`.
fn listed(words: &[&String]) -> String {
    let mut words: Vec<&str> = words.iter().map(|w| w.as_str()).collect();
    let last = words.pop().unwrap_or_default();
    match words.is_empty() {
        true => last.to_owned(),
        false => format!("{} and {last}", words.join(", ")),
    }
}

/// The flags as `d` takes them: `None` when none of its names is given. A
/// reader that names some of a subject names all of it: otherwise what it
/// gave would be taken and then not used.
fn named_by(
    d: &Definition,
    given: &Flags,
    loaded: &BTreeMap<String, Loaded>,
) -> Result<Option<Named>> {
    let value = |name: &String| given.iter().find(|(n, _)| n == name).map(|(_, v)| v);
    if !names(d).any(|n| value(n).is_some()) {
        return Ok(None);
    }
    let missing: Vec<&String> = d.about.iter().filter(|n| value(n).is_none()).collect();
    if !missing.is_empty() {
        return Err(refused(format!(
            "gate {} is about {}: name {} too",
            d.id,
            listed(&d.about.iter().collect::<Vec<_>>()),
            listed(&missing)
        )));
    }
    let mut named = Named::default();
    for name in &d.about {
        let text = check_text(name, value(name).map_or("", String::as_str))?;
        named.values.insert(name.clone(), Value::Text(text));
    }
    for name in &d.about_files {
        if let Some(file) = loaded.get(name) {
            named.offered.push((name.clone(), file.digest.clone()));
        }
    }
    Ok(Some(named))
}

impl Asked {
    /// Resolve a reader's flags against the gates it judges; a name none of
    /// them declares is refused, as `whose` names them. A file is read once.
    pub fn read<'a>(
        given: &[String],
        gates: impl Iterator<Item = &'a Definition> + Clone,
        whose: &str,
        (cwd, top): (&Path, &Path),
    ) -> Result<Self> {
        let given = split(given)?;
        let mut loaded = BTreeMap::new();
        for (name, value) in &given {
            if !gates.clone().any(|d| names(d).any(|n| n == name)) {
                return Err(refused(format!("{whose} declares about {name}")));
            }
            if gates.clone().any(|d| d.about_files.contains(name)) {
                loaded.insert(name.clone(), load(name, value, cwd, top)?);
            }
        }
        let mut out = BTreeMap::new();
        for d in gates {
            if let Some(named) = named_by(d, &given, &loaded)? {
                out.insert(d.id.clone(), named);
            }
        }
        Ok(Self(out))
    }

    /// A reader that names these text values of one gate.
    pub fn one(gate: &str, values: Values) -> Self {
        let named = Named {
            values,
            offered: Vec::new(),
        };
        Self(BTreeMap::from([(gate.to_owned(), named)]))
    }

    pub fn get(&self, gate: &str) -> Option<&Named> {
        self.0.get(gate)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
