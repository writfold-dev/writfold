//! A kind as the page writes it ([`super::print`]): its lifecycle, then a
//! field a line, the required ones first, each group by key. What the
//! type of a field cannot say is a comment above its line. Tested IO.
use super::print_words::{missing, name, set, text, type_word};
use super::{Allowed, FieldDecl, FieldType, Kind};
use std::collections::{BTreeMap, BTreeSet};

/// What the kinds above a kind say of a key.
#[derive(Default)]
pub struct Above {
    /// The key is required by this kind above, the nearest.
    pub required: BTreeMap<String, String>,
    /// The keys a kind above types.
    pub typed: BTreeSet<String>,
}

/// The references of one kind, qualified.
pub struct Refs {
    pub parents: Vec<String>,
    pub lifecycle: Option<String>,
    /// The kinds each field's `to` names, by key.
    pub to: BTreeMap<String, Vec<String>>,
}

fn int_range(f: &FieldDecl) -> String {
    match (&f.minimum, &f.maximum) {
        (None, None) => "int".to_owned(),
        (Some(a), None) => format!("int {}..", a.value),
        (None, Some(b)) => format!("int ..{}", b.value),
        (Some(a), Some(b)) => format!("int {}..{}", a.value, b.value),
    }
}

/// The values of an `enum` as alternatives, in the order written.
fn values(
    f: &FieldDecl,
    allowed: &[crate::defs::Spanned<Allowed>],
    lost: &mut Vec<String>,
) -> String {
    let element = f.element();
    let one = |a: &crate::defs::Spanned<Allowed>| match &a.value {
        Allowed::Text(t) => (text(t), element == FieldType::String),
        Allowed::Int(n) => (n.to_string(), element == FieldType::Integer),
    };
    let all: Vec<(String, bool)> = allowed.iter().map(one).collect();
    if all.iter().any(|(_, fits)| !fits) {
        lost.push(format!("values of another type than `{}`", element.word()));
    }
    let all: Vec<String> = all.into_iter().map(|(v, _)| v).collect();
    all.join(" | ")
}

/// The alternatives of one value, or of one item of a list; `lost` gets
/// what the key's table says and they do not.
fn element(f: &FieldDecl, to: &[String], lost: &mut Vec<String>) -> String {
    let ty = f.element();
    let listed =
        (f.allowed.as_deref()).filter(|_| matches!(ty, FieldType::String | FieldType::Integer));
    if f.allowed.is_some() && listed.is_none() {
        lost.push(format!("`enum` on a `{}`", ty.word()));
    }
    if let Some(format) = &f.format
        && (listed.is_some() || ty != FieldType::String)
    {
        lost.push(format!(
            "format = \"{}\" beside this type",
            format.value.word()
        ));
    }
    if (f.minimum.is_some() || f.maximum.is_some())
        && (listed.is_some() || ty != FieldType::Integer)
    {
        lost.push(format!("the range {} beside this type", int_range(f)));
    }
    if f.to.is_some() && ty != FieldType::Ref {
        lost.push("`to` on a field that is no `ref`".to_owned());
    }
    match (listed, ty) {
        (Some(allowed), _) => values(f, allowed, lost),
        (None, FieldType::String) => match &f.format {
            Some(format) => format!("text({})", format.value.word()),
            None => "text".to_owned(),
        },
        (None, FieldType::Integer) => int_range(f),
        (None, FieldType::Boolean) => "bool".to_owned(),
        (None, FieldType::Ref) if f.to.is_some() => set(to.iter().map(String::as_str), " | "),
        (None, FieldType::Ref | FieldType::List) => "ref".to_owned(),
    }
}

/// The type of a field as the page writes it, and what it cannot say.
fn field_type(f: &FieldDecl, to: &[String]) -> (String, Vec<String>) {
    let mut lost = Vec::new();
    let mut out = element(f, to, &mut lost);
    let list = f.ty.value == FieldType::List;
    if list {
        // `list of` takes one alternative; several stand in brackets.
        let several = match f.element() {
            FieldType::String | FieldType::Integer => {
                f.allowed.as_ref().is_some_and(|a| a.len() > 1)
            }
            FieldType::Ref => f.to.is_some() && to.len() > 1,
            FieldType::Boolean | FieldType::List => false,
        };
        out = match several {
            true => format!("list of ({out})"),
            false => format!("list of {out}"),
        };
    } else if f.items.is_some() {
        lost.push("`items` on a field that is no list".to_owned());
    }
    if f.nullable.is_some() {
        out.push_str(" | null");
    }
    (out, lost)
}

/// A key alone: required here, its type the parent's. `lifecycle` and
/// `via` alone would be read as the words they are, so they stand in
/// backticks.
fn alone(key: &str) -> String {
    match key {
        "lifecycle" | "via" => format!("`{key}`"),
        _ => name(key),
    }
}

/// The line of one key, with the comments above it.
fn member(key: &str, kind: &Kind, refs: &Refs, above: &Above) -> Vec<String> {
    let required = kind.required.iter().any(|k| k == key);
    let optional = if required { "" } else { "?" };
    let Some(f) = kind.fields.iter().find(|f| f.key.value == key) else {
        // Required, and no table here: the parent's type, or nobody's.
        return vec![match above.typed.contains(key) {
            true => format!("  {}", alone(key)),
            false => format!("  {}: any", name(key)),
        }];
    };
    let (ty, lost) = field_type(f, refs.to.get(key).map_or(&[], Vec::as_slice));
    let mut out: Vec<String> = lost.iter().map(|l| format!("  {}", missing(l))).collect();
    let mut line = format!("  {}{optional}: {ty}", name(key));
    if let Some(via) = &f.via {
        line.push_str(&format!(" via {}", name(&via.value)));
    }
    if !required && let Some(from) = above.required.get(key) {
        line.push_str(&format!(" -- required by {from}"));
    }
    out.push(line);
    out
}

/// One kind's declaration.
pub fn kind(qname: &str, kind: &Kind, refs: &Refs, above: &Above) -> String {
    let mut out = Vec::new();
    let short = qname.rsplit('/').next().unwrap_or(qname);
    if type_word(short) {
        out.push(missing(&format!("a kind named `{short}`, which is a type")));
    }
    let described = if kind.description.is_empty() {
        String::new()
    } else {
        format!(" {}", text(&kind.description))
    };
    let is = match refs.parents.is_empty() {
        true => String::new(),
        false => {
            let listed: Vec<String> = refs.parents.iter().map(|p| name(p)).collect();
            format!(" is {}", listed.join(", "))
        }
    };
    let mut body: Vec<String> = Vec::new();
    body.extend(
        refs.lifecycle
            .iter()
            .map(|l| format!("  lifecycle {}", name(l))),
    );
    let required: BTreeSet<&str> = kind.required.iter().map(String::as_str).collect();
    let fields = kind.fields.iter().map(|f| f.key.value.as_str());
    let optional: BTreeSet<&str> = fields.filter(|k| !required.contains(k)).collect();
    for key in required.iter().chain(&optional) {
        body.extend(member(key, kind, refs, above));
    }
    let prefix = if kind.is_extend {
        "extend kind"
    } else if kind.is_abstract {
        "abstract kind"
    } else {
        "kind"
    };
    let head = format!("{prefix} {}{is}{described} {{", name(qname));
    match body.is_empty() {
        true => out.push(format!("{head} }}")),
        false => {
            out.push(head);
            out.append(&mut body);
            out.push("}".to_owned());
        }
    }
    out.join("\n")
}
