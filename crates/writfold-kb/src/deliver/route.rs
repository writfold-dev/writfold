//! A guard route (`guard.toml` `routes`): a posting command or tool named
//! with its delivery mode and where its body is.
//!
//! `"<command words or tool name>: key=value …"`, the form a deny rule and
//! a plan step already use. `mode` (optional) names a delivery mode that
//! must load; `body` lists flags whose value is the text; `file` flags
//! whose value is a path; `field` the key of a tool's input that holds the
//! text, which makes the route a tool route. Under a route, a body the
//! guard cannot read is denied.
//!
//! A route for a bundled candidate (#188) names each part it posts:
//! `part.<name>=<flags>` for the flags whose value is that part's text and
//! `part.<name>.file=<flags>` for those whose value is a path, as in
//! `gh pr create: mode=pr part.title=--title,-t part.body=--body,-b
//! part.body.file=--body-file,-F`. It takes no `body=`, `file=`, `field=`
//! or `flags=`.
use crate::defs::{Check, Spanned, Text};
use crate::guard::rule_words::tool_pattern;
use std::path::Path;

/// One route.
#[derive(Clone, Debug, Default)]
pub struct Route {
    /// The command's words, or the tool's name as one word.
    pub words: Vec<String>,
    pub mode: Option<String>,
    pub body: Vec<String>,
    pub file: Vec<String>,
    /// A tool route's input key.
    pub field: Option<String>,
    /// With a positional `file=@N`, the flags that take a value (#187).
    pub flags: Vec<String>,
    /// The parts a route for a bundled candidate posts (#188).
    pub parts: Vec<RoutePart>,
}

/// One part of a route: where its text is in the call.
#[derive(Clone, Debug, Default)]
pub struct RoutePart {
    pub name: String,
    pub body: Vec<String>,
    pub file: Vec<String>,
}

/// The part `name` of `route`, added when new.
fn part_of<'r>(route: &'r mut Route, name: &str) -> &'r mut RoutePart {
    let at = match route.parts.iter().position(|p| p.name == name) {
        Some(at) => at,
        None => {
            route.parts.push(RoutePart {
                name: name.to_owned(),
                ..RoutePart::default()
            });
            route.parts.len() - 1
        }
    };
    &mut route.parts[at]
}

/// `part.<name>` or `part.<name>.file`: the part's name and whether the
/// flags name files.
fn part_key(key: &str) -> Option<(&str, bool)> {
    let rest = key.strip_prefix("part.")?;
    let (name, file) = match rest.strip_suffix(".file") {
        Some(name) => (name, true),
        None => (rest, false),
    };
    super::parts::is_name(name).then_some((name, file))
}

impl Route {
    pub fn name(&self) -> String {
        self.words.join(" ")
    }

    pub fn is_tool(&self) -> bool {
        self.field.is_some()
    }
}

fn split(list: &str) -> Vec<String> {
    list.split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `file=@N` is one positional (`@1` … `@9`, `@last`) and nothing else;
/// `flags=` only goes with it.
fn positional_ok(route: &Route) -> bool {
    let at: Vec<&String> = route.file.iter().filter(|f| f.starts_with('@')).collect();
    let well =
        |f: &str| f == "@last" || f.len() == 2 && f[1..].chars().all(|c| ('1'..='9').contains(&c));
    match at.as_slice() {
        [] => route.flags.is_empty(),
        [one] => route.file.len() == 1 && route.body.is_empty() && well(one),
        _ => false,
    }
}

/// Read one route entry, reporting each fault at its place; `taken` are
/// the words of `commands` and `tools`.
pub fn read(
    c: &mut Check<'_>,
    entry: &Spanned<Text>,
    taken: &[String],
    root: Option<&Path>,
) -> Option<Route> {
    let Some((name, rest)) = entry.str().split_once(": ") else {
        let why = format!("route {:?} is not \"command: key=value …\"", entry.str());
        c.error("value.form", Some(entry.span), why)
            .label("no `: ` after the command or tool");
        return None;
    };
    let mut route = Route {
        words: name.split_whitespace().map(str::to_owned).collect(),
        ..Route::default()
    };
    let mut ok = !route.words.is_empty();
    for pair in rest.split_whitespace() {
        let at = entry.sub(entry.str().find(pair).unwrap_or(0), pair.len());
        match pair.split_once('=') {
            Some(("mode", m)) => route.mode = Some(m.to_owned()),
            Some(("body", v)) => route.body = split(v),
            Some(("file", v)) => route.file = split(v),
            Some(("field", v)) if !v.is_empty() => route.field = Some(v.to_owned()),
            Some(("flags", v)) => route.flags = split(v),
            Some((k, v)) if part_key(k).is_some() && !split(v).is_empty() => {
                let (name, file) = part_key(k).unwrap_or_default();
                let part = part_of(&mut route, name);
                match file {
                    true => part.file = split(v),
                    false => part.body = split(v),
                }
            }
            _ => {
                let why =
                    format!("{pair:?} is not mode=, body=, file=, flags=, field= or part.NAME=");
                c.error("value.form", Some(at), why)
                    .label("not a route key");
                ok = false;
            }
        }
    }
    let conflict = |why: &str| (why.to_owned(), "conflicting");
    let bare = route.body.is_empty() && route.file.is_empty();
    let fault = match (&route.field, bare && route.parts.is_empty()) {
        _ if !route.parts.is_empty()
            && !(bare && route.field.is_none() && route.flags.is_empty()) =>
        {
            Some(conflict(
                "a route with part.NAME= takes no body=, file=, field= or flags=",
            ))
        }
        (Some(_), false) => Some(conflict("a tool route (field=) takes no body= or file=")),
        (None, true) => Some(conflict("a route needs body=, file= or field=")),
        _ if !positional_ok(&route) => Some(conflict(
            "a positional body is one file=@1, @2 … or @last, alone; flags= goes with it only",
        )),
        _ if taken.contains(&route.name()) => Some(conflict(
            "this command or tool is also listed under commands or tools",
        )),
        _ => None,
    };
    if let Some((why, label)) = fault {
        c.error("value.conflict", Some(entry.span), why)
            .label(label);
        ok = false;
    }
    if route.is_tool() && !tool_pattern(&route.name()) {
        let why = format!("tool route {:?} may hold one `*`, at its end", route.name());
        c.error("value.form", Some(entry.span), why)
            .label("a `*` before the end");
        ok = false;
    }
    if let (Some(mode), Some(root)) = (&route.mode, root)
        && let Err(e) = super::mode::mode(root, mode)
    {
        let why = format!("route mode {mode} does not load: {e}");
        c.error("ref.undefined", Some(entry.span), why)
            .label("no such delivery mode");
        ok = false;
    }
    ok.then_some(route)
}
