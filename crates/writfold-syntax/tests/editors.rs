//! The editor files under `editors/` (#1816): the words each colours are
//! the words of the table in `writfold-syntax`, no more and no fewer.
use std::collections::BTreeSet;
use std::path::Path;
use writfold_syntax::words::{DECLARATION, FORMULA, INSIDE, TYPES, VALUES};

type Words = BTreeSet<String>;

fn read(path: &str) -> Result<String, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Ok(std::fs::read_to_string(root.join(path))?)
}

fn words(list: &str) -> Words {
    list.split_whitespace().map(str::to_owned).collect()
}

fn table() -> [Words; 5] {
    [DECLARATION, FORMULA, INSIDE, TYPES, VALUES].map(words)
}

/// The words of each pattern that lists words, from its `(?:a|b)`: the
/// line `"match": …` of a pattern whose name, on the line above, says it
/// lists words.
fn grammar_groups(grammar: &str) -> Vec<Words> {
    let listing = [
        "\"name\": \"keyword.",
        "\"name\": \"support.",
        "\"name\": \"constant.language",
    ];
    let lines: Vec<&str> = grammar.lines().map(str::trim).collect();
    let mut out = Vec::new();
    for pair in lines.windows(2) {
        let [name, rule] = pair else { continue };
        if listing.iter().any(|k| name.starts_with(k))
            && let Some((_, after)) = rule.split_once(")(?:")
            && let Some((list, _)) = after.split_once(')')
        {
            out.push(list.split('|').map(str::to_owned).collect());
        }
    }
    out
}

#[test]
fn the_text_mate_grammar_lists_the_table() -> Result<(), Box<dyn std::error::Error>> {
    let groups = grammar_groups(&read("editors/vscode/vocab.tmLanguage.json")?);
    assert_eq!(groups, table());
    Ok(())
}

#[test]
fn the_vim_syntax_lists_the_table() -> Result<(), Box<dyn std::error::Error>> {
    let syntax = read("editors/vim/syntax/vocab.vim")?;
    let groups: Vec<Words> = (syntax.lines())
        .filter_map(|l| l.strip_prefix("syntax keyword "))
        .filter_map(|l| l.split_once(' '))
        .map(|(_, list)| words(list))
        .collect();
    assert_eq!(groups, table());
    Ok(())
}
