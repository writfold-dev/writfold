//! Data model and concept parser for `owners.toml` (#1695).
use super::toml::{collect_array, collect_table_array, parse_str, parse_str_list, strip_comment};
use std::collections::BTreeMap;

pub use super::toml::lowered;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Mark {
    Path(String),
    Literal(String),
    Item(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Second {
    Held {
        module: String,
        held_by: String,
        why: String,
        line: usize,
    },
    Apart {
        module: String,
        apart: String,
        line: usize,
    },
}

impl Second {
    pub fn module(&self) -> &str {
        match self {
            Second::Held { module, .. } | Second::Apart { module, .. } => module,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Against {
    pub module: String,
    pub sites: usize,
    pub line: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Caller {
    pub module: String,
    pub own: Vec<String>,
    pub why: Option<String>,
    pub line: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Concept {
    pub name: String,
    pub what: String,
    pub owner: String,
    pub scope: Vec<String>,
    pub evidence: String,
    pub marks: Vec<Mark>,
    pub second: Vec<Second>,
    pub against: Vec<Against>,
    pub parts: Vec<String>,
    pub callers: Vec<Caller>,
    pub line: usize,
}

pub fn read(text: &str) -> Result<Vec<Concept>, String> {
    let mut concepts = Vec::new();
    let mut current: Option<Concept> = None;
    let lines: Vec<&str> = text.lines().collect();
    let mut idx = 0_usize;
    while idx < lines.len() {
        let line_no = idx + 1;
        let raw = strip_comment(lines[idx]).trim();
        idx += 1;
        if raw.is_empty() {
            continue;
        }
        if raw == "[[concept]]" {
            if let Some(prev) = current.take() {
                finish(&prev)?;
                concepts.push(prev);
            }
            current = Some(Concept {
                line: line_no,
                ..Concept::default()
            });
            continue;
        }
        let Some(concept) = current.as_mut() else {
            return Err(format!("owners.toml:{line_no}: expected [[concept]]"));
        };
        let Some((key, val)) = raw.split_once('=') else {
            return Err(format!("owners.toml:{line_no}: expected key = value"));
        };
        idx = apply_field(concept, (key.trim(), val.trim()), (&lines, idx, line_no))?;
    }
    if let Some(prev) = current.take() {
        finish(&prev)?;
        concepts.push(prev);
    }
    Ok(concepts)
}

fn apply_field(
    concept: &mut Concept,
    (key, val): (&str, &str),
    (lines, idx, line_no): (&[&str], usize, usize),
) -> Result<usize, String> {
    match key {
        "name" => concept.name = parse_str(val, line_no)?,
        "what" => concept.what = parse_str(val, line_no)?,
        "owner" => concept.owner = parse_str(val, line_no)?,
        "evidence" => concept.evidence = parse_str(val, line_no)?,
        "in" if val.starts_with('"') => concept.scope.push(parse_str(val, line_no)?),
        "in" => {
            let (body, next) = collect_array(val, lines, idx, line_no)?;
            concept.scope = parse_str_list(&body, line_no)?;
            return Ok(next);
        }
        "parts" => {
            let (body, next) = collect_array(val, lines, idx, line_no)?;
            concept.parts = parse_str_list(&body, line_no)?;
            return Ok(next);
        }
        "marks" => {
            let (items, next) = collect_table_array(val, lines, idx, line_no)?;
            for (ln, map) in items {
                concept.marks.push(parse_mark(&map, ln)?);
            }
            return Ok(next);
        }
        "second" => {
            let (items, next) = collect_table_array(val, lines, idx, line_no)?;
            for (ln, map) in items {
                concept.second.push(parse_second(&map, ln)?);
            }
            return Ok(next);
        }
        "against" => {
            let (items, next) = collect_table_array(val, lines, idx, line_no)?;
            for (ln, map) in items {
                concept.against.push(parse_against(&map, ln)?);
            }
            return Ok(next);
        }
        "callers" => {
            let (items, next) = collect_table_array(val, lines, idx, line_no)?;
            for (ln, map) in items {
                concept.callers.push(parse_caller(&map, ln)?);
            }
            return Ok(next);
        }
        other => return Err(format!("owners.toml:{line_no}: unknown key `{other}`")),
    }
    Ok(idx)
}

fn finish(c: &Concept) -> Result<(), String> {
    if c.name.is_empty() || c.what.is_empty() || c.owner.is_empty() {
        return Err(format!(
            "owners.toml:{}: [[concept]] requires name, what, and owner",
            c.line
        ));
    }
    Ok(())
}

fn parse_mark(map: &BTreeMap<String, String>, line: usize) -> Result<Mark, String> {
    if let Some(v) = map.get("path") {
        Ok(Mark::Path(parse_str(v, line)?))
    } else if let Some(v) = map.get("literal") {
        Ok(Mark::Literal(parse_str(v, line)?))
    } else if let Some(v) = map.get("item") {
        Ok(Mark::Item(parse_str(v, line)?))
    } else {
        Err(format!(
            "owners.toml:{line}: mark needs path, literal, or item"
        ))
    }
}

fn parse_second(map: &BTreeMap<String, String>, line: usize) -> Result<Second, String> {
    let module = parse_str(
        map.get("module")
            .ok_or_else(|| format!("owners.toml:{line}: second needs module"))?,
        line,
    )?;
    if let Some(apart) = map.get("apart") {
        return Ok(Second::Apart {
            module,
            apart: parse_str(apart, line)?,
            line,
        });
    }
    let held_by = parse_str(
        map.get("held_by")
            .ok_or_else(|| format!("owners.toml:{line}: second needs held_by or apart"))?,
        line,
    )?;
    let why = parse_str(
        map.get("why")
            .ok_or_else(|| format!("owners.toml:{line}: second with held_by needs why"))?,
        line,
    )?;
    Ok(Second::Held {
        module,
        held_by,
        why,
        line,
    })
}

pub fn parse_against(map: &BTreeMap<String, String>, line: usize) -> Result<Against, String> {
    let module = parse_str(
        map.get("module")
            .ok_or_else(|| format!("owners.toml:{line}: against needs module"))?,
        line,
    )?;
    let sites = map
        .get("sites")
        .ok_or_else(|| format!("owners.toml:{line}: against needs sites"))?
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("owners.toml:{line}: sites must be a non-negative integer"))?;
    Ok(Against {
        module,
        sites,
        line,
    })
}

fn parse_caller(map: &BTreeMap<String, String>, line: usize) -> Result<Caller, String> {
    let module = parse_str(
        map.get("module")
            .ok_or_else(|| format!("owners.toml:{line}: caller needs module"))?,
        line,
    )?;
    let own = match map.get("own") {
        Some(raw) => parse_str_list(raw, line)?,
        None => Vec::new(),
    };
    let why = map.get("why").map(|v| parse_str(v, line)).transpose()?;
    Ok(Caller {
        module,
        own,
        why,
        line,
    })
}
