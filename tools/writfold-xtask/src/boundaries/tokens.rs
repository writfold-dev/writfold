//! Paths inside token streams `syn` does not parse: macro arguments,
//! `macro_rules!` bodies and attribute arguments. A run of `a::b::{c, d}`
//! is read as one path per leaf; `$crate` reads as `crate`.
use super::refs::Collector;
use proc_macro2::{Delimiter, TokenStream, TokenTree};

pub fn scan(collector: &mut Collector<'_>, tokens: TokenStream, strings: bool) {
    let tokens: Vec<_> = tokens.into_iter().collect();
    let mut index = 0;
    while index < tokens.len() {
        match &tokens[index] {
            TokenTree::Ident(_) => index = path(collector, &tokens, index, &[]),
            TokenTree::Group(group) => {
                scan(collector, group.stream(), strings);
                index += 1;
            }
            TokenTree::Literal(literal) => {
                if strings {
                    quoted(collector, literal);
                }
                index += 1;
            }
            TokenTree::Punct(_) => index += 1,
        }
    }
}

fn separator(tokens: &[TokenTree], at: usize) -> bool {
    let colon =
        |index: usize| matches!(tokens.get(index), Some(TokenTree::Punct(p)) if p.as_char() == ':');
    colon(at) && colon(at + 1)
}

/// Read the path that starts at `index`; returns where it ends.
fn path(
    collector: &mut Collector<'_>,
    tokens: &[TokenTree],
    mut index: usize,
    prefix: &[String],
) -> usize {
    let mut segments = prefix.to_vec();
    let mut line = 0;
    while let Some(TokenTree::Ident(name)) = tokens.get(index) {
        line = name.span().start().line;
        segments.push(name.to_string());
        index += 1;
        if !separator(tokens, index) {
            break;
        }
        index += 2;
        match tokens.get(index) {
            Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
                branches(collector, group.stream(), &segments);
                return index + 1;
            }
            Some(TokenTree::Punct(star)) if star.as_char() == '*' => {
                line = star.span().start().line;
                segments.push("*".to_owned());
                index += 1;
                break;
            }
            _ => {}
        }
    }
    collector.push(segments, line);
    index
}

fn branches(collector: &mut Collector<'_>, tokens: TokenStream, prefix: &[String]) {
    let tokens: Vec<_> = tokens.into_iter().collect();
    let mut index = 0;
    while index < tokens.len() {
        match &tokens[index] {
            TokenTree::Ident(_) => {
                index = path(collector, &tokens, index, prefix);
                // Skip `as name` up to the next branch.
                while index < tokens.len()
                    && !matches!(&tokens[index], TokenTree::Punct(p) if p.as_char() == ',')
                {
                    index += 1;
                }
            }
            _ => index += 1,
        }
    }
}

fn quoted(collector: &mut Collector<'_>, literal: &proc_macro2::Literal) {
    let text = literal.to_string();
    let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else {
        return;
    };
    if inner.starts_with("crate::") || inner.starts_with("super::") {
        let segments = inner.split("::").map(str::to_owned).collect();
        collector.push(segments, literal.span().start().line);
    }
}
