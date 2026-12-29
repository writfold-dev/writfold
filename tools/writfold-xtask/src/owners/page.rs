//! Generates `docs/writfold/owners.md` from `owners.toml` (#1695).
use super::parse::{Concept, Mark, Second};

pub const PAGE: &str = "docs/writfold/owners.md";

pub fn render(concepts: &[Concept]) -> String {
    let mut out = String::new();
    out.push_str("# Concept owners\n\n");
    out.push_str(
        "> Generated from [`owners.toml`](../../owners.toml) by \
         `cargo run -q -p writfold-xtask -- owners --page`. Do not edit by hand.\n\n",
    );
    out.push_str("| Concept | Owner | Seconds | Against |\n");
    out.push_str("|---|---|---:|---:|\n");
    for c in concepts {
        let against_sites: usize = c.against.iter().map(|a| a.sites).sum();
        out.push_str(&format!(
            "| `{}` | `{}` | {} | {} |\n",
            c.name,
            c.owner,
            c.second.len(),
            against_sites
        ));
    }
    for c in concepts {
        render_concept(&mut out, c);
    }
    out
}

fn render_concept(out: &mut String, c: &Concept) {
    out.push_str(&format!("\n## `{}`\n\n", c.name));
    out.push_str(&format!("- **What:** {}\n", c.what));
    out.push_str(&format!("- **Owner:** `{}`\n", c.owner));
    if !c.scope.is_empty() {
        let scoped: Vec<String> = c.scope.iter().map(|s| format!("`{s}`")).collect();
        out.push_str(&format!("- **Scope:** {}\n", scoped.join(", ")));
    }
    if !c.evidence.is_empty() {
        out.push_str(&format!("- **Evidence:** `{}`\n", c.evidence));
    }
    if !c.marks.is_empty() {
        let ms: Vec<String> = c
            .marks
            .iter()
            .map(|m| match m {
                Mark::Path(p) => format!("path `{p}`"),
                Mark::Literal(l) => format!("literal `\"{l}\"`"),
                Mark::Item(i) => format!("item `{i}`"),
            })
            .collect();
        out.push_str(&format!("- **Marks:** {}\n", ms.join(", ")));
    }
    if !c.second.is_empty() {
        out.push_str("- **Second implementations:**\n");
        for s in &c.second {
            match s {
                Second::Held {
                    module,
                    held_by,
                    why,
                    ..
                } => out.push_str(&format!("  - `{module}` — held by `{held_by}` ({why})\n")),
                Second::Apart { module, apart, .. } => {
                    out.push_str(&format!("  - `{module}` — apart ({apart})\n"))
                }
            }
        }
    }
    if !c.callers.is_empty() {
        out.push_str("- **Callers:**\n");
        for caller in &c.callers {
            let own = if caller.own.is_empty() {
                "none".to_owned()
            } else {
                caller.own.join(", ")
            };
            match &caller.why {
                Some(why) => {
                    out.push_str(&format!("  - `{}` — own: {} ({why})\n", caller.module, own))
                }
                None => out.push_str(&format!("  - `{}` — own: {}\n", caller.module, own)),
            }
        }
    }
    if !c.against.is_empty() {
        out.push_str("- **Still against:**\n");
        for a in &c.against {
            out.push_str(&format!("  - `{}` ({} sites)\n", a.module, a.sites));
        }
    }
}
