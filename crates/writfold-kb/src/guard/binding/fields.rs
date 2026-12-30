//! Parsing `file_read_lines` (#371) and `file_read_text` (#1591) entries of a
//! harness binding file.
use super::super::event::Kind;
use crate::defs::Check;
use crate::defs::toml::Spanned;

/// `file_read_lines`: each entry `tool: first returned total`, for a tool
/// bound under `file_read`.
pub(super) fn extents(
    c: &mut Check<'_>,
    tools: &[(String, Kind, String)],
) -> Option<Vec<(String, [String; 3])>> {
    let empty = Spanned {
        value: Vec::new(),
        span: Default::default(),
    };
    let items = c.list("file_read_lines").or(empty)?;
    let mut out = Vec::new();
    let mut ok = true;
    for item in items.value {
        let parsed = item.str().split_once(':').and_then(|(t, f)| {
            let fields: Vec<String> = f.split_whitespace().map(str::to_owned).collect();
            let fields: [String; 3] = fields.try_into().ok()?;
            Some((t.trim().to_owned(), fields))
        });
        match parsed {
            Some((tool, fields)) if !tool.is_empty() => {
                if !tools
                    .iter()
                    .any(|(t, k, _)| *t == tool && *k == Kind::FileRead)
                {
                    let why = format!("tool {tool:?} is not bound under file_read");
                    c.error("value.unknown", Some(item.span), why)
                        .label("not a read tool");
                    ok = false;
                } else if out.iter().any(|(t, _): &(String, [String; 3])| *t == tool) {
                    let why = format!("tool {tool:?} is given line counts twice");
                    c.error("value.twice", Some(item.span), why)
                        .label("given again");
                    ok = false;
                } else {
                    out.push((tool, fields));
                }
            }
            _ => {
                let why = format!("{:?} is not `tool: first returned total`", item.str());
                c.error("value.form", Some(item.span), why).help(
                    "write it as file_read_lines = [\"view: file.startLine file.numLines file.totalLines\"]"
                        .into(),
                );
                ok = false;
            }
        }
    }
    ok.then_some(out)
}

/// `file_read_text`: each entry `tool: field value`, for a tool bound under
/// `file_read` (#1591).
pub(super) fn texts(
    c: &mut Check<'_>,
    tools: &[(String, Kind, String)],
) -> Option<Vec<(String, String, String)>> {
    let empty = Spanned {
        value: Vec::new(),
        span: Default::default(),
    };
    let items = c.list("file_read_text").or(empty)?;
    let mut out: Vec<(String, String, String)> = Vec::new();
    let mut ok = true;
    for item in items.value {
        let parsed = item.str().split_once(':').and_then(|(t, rest)| {
            let parts: Vec<String> = rest.split_whitespace().map(str::to_owned).collect();
            let [field, value]: [String; 2] = parts.try_into().ok()?;
            Some((t.trim().to_owned(), field, value))
        });
        match parsed {
            Some((tool, field, value)) if !tool.is_empty() => {
                if !tools
                    .iter()
                    .any(|(t, k, _)| *t == tool && *k == Kind::FileRead)
                {
                    let why = format!("tool {tool:?} is not bound under file_read");
                    c.error("value.unknown", Some(item.span), why)
                        .label("not a read tool");
                    ok = false;
                } else if out.iter().any(|(t, _, _)| *t == tool) {
                    let why = format!("tool {tool:?} is given file_read_text twice");
                    c.error("value.twice", Some(item.span), why)
                        .label("given again");
                    ok = false;
                } else {
                    out.push((tool, field, value));
                }
            }
            _ => {
                let why = format!("{:?} is not `tool: field value`", item.str());
                c.error("value.form", Some(item.span), why)
                    .help("write it as file_read_text = [\"view: type text\"]".into());
                ok = false;
            }
        }
    }
    ok.then_some(out)
}
