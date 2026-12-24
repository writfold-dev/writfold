//! `boundaries.toml`, read by a small strict reader: the two table kinds,
//! arrays of strings, and one `against` row per line, so that a row can be
//! lowered in place. Anything else is refused.
use std::collections::BTreeMap;

pub struct Row {
    pub from: String,
    pub to: String,
    pub sites: usize,
    /// Line in the file, from 1.
    pub line: usize,
}

#[derive(Default)]
pub struct Plan {
    /// Lowest first.
    pub order: Vec<String>,
    /// Component to its modules; empty when every module is its own.
    pub components: BTreeMap<String, Vec<String>>,
    pub against: Vec<Row>,
    pub line: usize,
}

pub fn read(text: &str) -> Result<BTreeMap<String, Plan>, String> {
    let mut plans: BTreeMap<String, Plan> = BTreeMap::new();
    let mut table: Option<(String, bool)> = None;
    let mut lines = text.lines().enumerate();
    while let Some((index, raw)) = lines.next() {
        let at = index + 1;
        let fail = |what: &str| format!("boundaries.toml:{at}: {what}");
        let line = bare(raw);
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            table = Some(open(&mut plans, header, at).map_err(fail)?);
            continue;
        }
        let (name, component) = table.clone().ok_or_else(|| fail("key outside a table"))?;
        let plan = plans.get_mut(&name).ok_or_else(|| fail("unknown table"))?;
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| fail("expected key = value"))?;
        let (key, mut value) = (key.trim(), value.trim().to_owned());
        if key == "against" && !component {
            if value == "[]" {
                continue;
            }
            if value != "[" {
                return Err(fail("write `against = [`, then one row per line"));
            }
            rows(&mut lines, &mut plan.against)?;
            continue;
        }
        while !value.ends_with(']') {
            let (_, more) = lines.next().ok_or_else(|| fail("unterminated array"))?;
            value.push_str(bare(more));
        }
        let words = strings(&value).ok_or_else(|| fail("expected an array of strings"))?;
        if component {
            if plan.components.insert(key.to_owned(), words).is_some() {
                return Err(fail("component listed twice"));
            }
        } else if key == "order" && plan.order.is_empty() {
            plan.order = words;
        } else {
            return Err(fail("expected `order` or `against`"));
        }
    }
    Ok(plans)
}

/// A table header after its `[`: the crate, and whether it lists components.
fn open(
    plans: &mut BTreeMap<String, Plan>,
    header: &str,
    line: usize,
) -> Result<(String, bool), &'static str> {
    let header = header
        .strip_suffix(']')
        .and_then(|h| h.strip_prefix("crate."))
        .ok_or("expected [crate.NAME] or [crate.NAME.component]")?;
    let (name, component) = match header.strip_suffix(".component") {
        Some(name) => (name, true),
        None => (header, false),
    };
    if component && !plans.contains_key(name) {
        return Err("[crate.NAME] comes before its components");
    }
    let plan = Plan {
        line,
        ..Plan::default()
    };
    if !component && plans.insert(name.to_owned(), plan).is_some() {
        return Err("this crate has a table already");
    }
    Ok((name.to_owned(), component))
}

/// The rows of one `against` array, up to its closing line.
fn rows<'a>(
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
    against: &mut Vec<Row>,
) -> Result<(), String> {
    for (index, raw) in lines {
        let line = bare(raw);
        if line == "]" {
            return Ok(());
        }
        if !line.is_empty() {
            let at = index + 1;
            against.push(row(line, at).ok_or_else(|| {
                format!("boundaries.toml:{at}: expected {{ from = \"a\", to = \"b\", sites = 1 }},")
            })?);
        }
    }
    Err("boundaries.toml: `against` has no closing `]`".to_owned())
}

/// The line without its comment and outer space.
fn bare(line: &str) -> &str {
    let mut quoted = false;
    let end = line.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == '#' && !quoted
    });
    line[..end.map_or(line.len(), |(index, _)| index)].trim()
}

fn string(text: &str) -> Option<String> {
    let inner = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains(['"', '\\'])).then(|| inner.to_owned())
}

fn strings(text: &str) -> Option<Vec<String>> {
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    inner
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(string)
        .collect()
}

fn row(line: &str, at: usize) -> Option<Row> {
    let inner = line.strip_suffix(',').unwrap_or(line);
    let inner = inner.strip_prefix('{')?.strip_suffix('}')?;
    let mut fields = inner.split(',').map(|field| field.split_once('='));
    let mut field = |name: &str| {
        let (key, value) = fields.next()??;
        (key.trim() == name).then(|| value.trim())
    };
    let row = Row {
        from: string(field("from")?)?,
        to: string(field("to")?)?,
        sites: field("sites")?.parse().ok()?,
        line: at,
    };
    fields.next().is_none().then_some(row)
}

/// The file with the listed counts brought down to `found`: rows lowered or
/// removed, never raised or added.
pub fn lowered(
    text: &str,
    plans: &BTreeMap<String, Plan>,
    found: impl Fn(&str, &str, &str) -> Option<usize>,
) -> (String, usize) {
    let mut changes = BTreeMap::new();
    for (name, plan) in plans {
        for row in &plan.against {
            // `None`: the crate was not measured, so its rows stay.
            let Some(count) = found(name, &row.from, &row.to) else {
                continue;
            };
            if count < row.sites {
                let line = (count > 0).then(|| {
                    format!(
                        "  {{ from = \"{}\", to = \"{}\", sites = {count} }},",
                        row.from, row.to
                    )
                });
                changes.insert(row.line, line);
            }
        }
    }
    let mut out = String::new();
    for (index, line) in text.lines().enumerate() {
        match changes.get(&(index + 1)) {
            Some(Some(new)) => out.push_str(new),
            Some(None) => continue,
            None => out.push_str(line),
        }
        out.push('\n');
    }
    (out, changes.len())
}
