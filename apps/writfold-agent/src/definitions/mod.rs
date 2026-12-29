//! One table of model-visible tool definitions (#1742, RFC
//! `docs/rfcs/2026-12-26-the-surface-a-model-sees.md`): printed and held
//! against `tests/golden/definitions.txt`, and rendered directly by `/tools`.
pub mod table;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
#[cfg(test)]
use std::fmt::Write as _;
use table::TABLE;
use writfold_harness_view::{report, scene::Fact};

/// Print the canonical definitions table held against `tests/golden/definitions.txt`.
#[cfg(test)]
pub fn printed() -> String {
    let mut out = String::from(
        "Model-visible tool definitions: one line per tool and form of its arguments.\n\
         Operation is the calculus act; bound is required for multi-operation forms.\n\
         Review diffs of this file as changes to the surface a model sees (#1742).\n\n",
    );
    let _ = writeln!(
        out,
        "{:<10} | {:<48} | {:<14} | {:<26} | bound",
        "tool", "form", "operation", "cells"
    );
    let _ = writeln!(
        out,
        "{:-<10}-+-{:-<48}-+-{:-<14}-+-{:-<26}-+-{:-<20}",
        "", "", "", "", ""
    );
    for row in TABLE {
        let bound = row.bound.unwrap_or("-");
        let _ = writeln!(
            out,
            "{:<10} | {:<48} | {:<14} | {:<26} | {}",
            row.tool, row.form, row.operation, row.cells, bound
        );
    }
    out
}

/// Operator-facing lines for `/tools`, printed directly from [`TABLE`].
pub fn report_facts() -> Vec<Fact> {
    let mut seen = BTreeSet::new();
    let mut facts = Vec::new();
    for row in TABLE {
        if !seen.insert(row.tool) {
            continue;
        }
        let ops: Vec<&str> = TABLE
            .iter()
            .filter(|r| r.tool == row.tool)
            .map(|r| r.operation)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        facts.push(report::fact(
            row.tool,
            format!("[{}] {}", ops.join(", "), row.summary),
        ));
    }
    facts
}
