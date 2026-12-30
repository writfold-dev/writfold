//! Checked reader, canonical meaning, and formatter for `.vocab` files (#1815).
//!
//! Six-step pipeline (`docs/rfcs/2026-12-26-a-surface-for-the-vocabulary.md`):
//! 1. `lex` — bytes to tokens with spans (untrusted).
//! 2. `tiles` — independent full-coverage verification of spans and trivia (trusted).
//! 3. `parse_module` — 3-token lookahead recursive descent into lossless CST (untrusted).
//! 4. `shaped` — zero-search grammar predicate on CST (trusted).
//! 5. `unparse` — emit tokens from CST and compare 1:1 with step 1 (trusted).
//! 6. `meaning` — canonical spelling-independent normal form (trusted).

pub mod ast;
pub mod fmt;
mod fmt_formula;
pub mod lex;
pub mod meaning;
mod parse;
mod parse_decls;
mod parse_formula;
mod parse_type;
pub mod shaped;
mod tiles;
pub mod unparse;
mod unparse_formula;
pub mod words;

use ast::{Diag, Module, TokVal, Token};
use writfold_sources::diag::Span;

/// Read and verify a `.vocab` file through all 5 syntactic check steps.
pub fn read(src: &str) -> Result<Module, Diag> {
    let (tokens, comments) = lex::lex(src)?;
    lex::tiles(src, &tokens)?;
    let module = parse::parse_module(&tokens, comments)?;
    verify_tree(&module, &tokens)?;
    Ok(module)
}

/// Verify steps 4 (`shaped`) and 5 (`unparse == tokens`) for a proposed CST.
pub fn verify_tree(module: &Module, tokens: &[Token]) -> Result<(), Diag> {
    if let Err(why) = shaped::shaped(module) {
        return Err(Diag::new(
            "reader.shaped",
            Span::new(0, 0),
            format!("parsed tree failed grammar shape check: {why}"),
            "invalid parse tree",
        ));
    }
    let emitted = unparse::unparse(module);
    for (idx, (got, want)) in emitted.iter().zip(tokens.iter()).enumerate() {
        if got != &want.val {
            return Err(Diag::new(
                "reader.unparse",
                want.span,
                format!(
                    "reader mismatch at token {idx}: unparsed {got:?}, file has {:?}",
                    want.val
                ),
                "first differing token",
            ));
        }
    }
    if emitted.len() != tokens.len() {
        let span = tokens
            .get(emitted.len())
            .map_or(Span::new(0, 0), |t| t.span);
        return Err(Diag::new(
            "reader.unparse",
            span,
            format!(
                "reader mismatch: unparsed {} token(s), file has {}",
                emitted.len(),
                tokens.len()
            ),
            "token count mismatch",
        ));
    }
    Ok(())
}

/// Format a `.vocab` file and self-check `fmt_keeps_meaning` before returning.
pub fn format(src: &str) -> Result<String, Diag> {
    let before = read(src)?;
    let rendered = fmt::render(&before);
    let after = read(&rendered).map_err(|e| {
        Diag::new(
            "fmt.bug",
            e.span,
            format!("formatter output failed to re-read: {}", e.message),
            "internal formatter error",
        )
    })?;
    if meaning::meaning(&before) != meaning::meaning(&after) {
        return Err(Diag::new(
            "fmt.bug",
            Span::new(0, 0),
            "formatter changed vocabulary meaning; refusing to write",
            "meaning mismatch",
        ));
    }
    Ok(rendered)
}

/// Helper for tests verifying token equality against an expected `TokVal` list.
pub fn token_values(tokens: &[Token]) -> Vec<TokVal> {
    tokens.iter().map(|t| t.val.clone()).collect()
}
