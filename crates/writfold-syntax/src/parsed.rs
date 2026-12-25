//! The languages a tree-sitter grammar reads.
use crate::{Class, Language, Span};
use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};
use streaming_iterator::StreamingIterator;
use tree_sitter::{ParseOptions, Parser, Query, QueryCursor, QueryCursorOptions};

/// How long one text may be worked on.
const PATIENCE: Duration = Duration::from_millis(250);

/// A grammar, its compiled query and each capture's class.
struct Grammar {
    language: tree_sitter::Language,
    query: Query,
    classes: Vec<Option<Class>>,
}

/// The queries that go in front of the grammars' own, so that they win.
const PARAMETERS: &str = "(parameter pattern: (identifier) @variable.parameter)
(closure_parameters (identifier) @variable.parameter)
(self) @variable.builtin
[\"=\" \"==\" \"!=\" \"+\" \"-\" \"*\" \"/\" \"+=\" \"-=\" \"->\" \"=>\" \"&&\" \"||\" \"<=\" \">=\"] @operator
((identifier) @constant (#match? @constant \"^[A-Z][A-Z0-9_]+$\"))";

const PYTHON: &str = "(parameters (identifier) @variable.parameter)
(typed_parameter (identifier) @variable.parameter)
(default_parameter name: (identifier) @variable.parameter)
((identifier) @constant (#match? @constant \"^[A-Z][A-Z0-9_]+$\"))";

fn source(language: Language) -> Option<(tree_sitter::Language, Vec<&'static str>)> {
    let c = tree_sitter_c::HIGHLIGHT_QUERY;
    let js = tree_sitter_javascript::HIGHLIGHT_QUERY;
    let typed = tree_sitter_typescript::HIGHLIGHTS_QUERY;
    Some(match language {
        Language::Rust => (
            tree_sitter_rust::LANGUAGE.into(),
            vec![PARAMETERS, tree_sitter_rust::HIGHLIGHTS_QUERY],
        ),
        Language::Python => (
            tree_sitter_python::LANGUAGE.into(),
            vec![PYTHON, tree_sitter_python::HIGHLIGHTS_QUERY],
        ),
        Language::JavaScript => (
            tree_sitter_javascript::LANGUAGE.into(),
            vec![tree_sitter_javascript::JSX_HIGHLIGHT_QUERY, js],
        ),
        Language::TypeScript => (
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            vec![typed, js],
        ),
        Language::Tsx => (
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            vec![tree_sitter_javascript::JSX_HIGHLIGHT_QUERY, typed, js],
        ),
        Language::Go => (
            tree_sitter_go::LANGUAGE.into(),
            vec![tree_sitter_go::HIGHLIGHTS_QUERY],
        ),
        Language::C => (tree_sitter_c::LANGUAGE.into(), vec![c]),
        Language::Cpp => (
            tree_sitter_cpp::LANGUAGE.into(),
            vec![tree_sitter_cpp::HIGHLIGHT_QUERY, c],
        ),
        Language::Java => (
            tree_sitter_java::LANGUAGE.into(),
            vec![tree_sitter_java::HIGHLIGHTS_QUERY],
        ),
        Language::Shell => (
            tree_sitter_bash::LANGUAGE.into(),
            vec![tree_sitter_bash::HIGHLIGHT_QUERY],
        ),
        Language::Json => (
            tree_sitter_json::LANGUAGE.into(),
            vec![tree_sitter_json::HIGHLIGHTS_QUERY],
        ),
        Language::Toml => (
            tree_sitter_toml_ng::LANGUAGE.into(),
            vec![tree_sitter_toml_ng::HIGHLIGHTS_QUERY],
        ),
        Language::Yaml => (
            tree_sitter_yaml::LANGUAGE.into(),
            vec![tree_sitter_yaml::HIGHLIGHTS_QUERY],
        ),
        Language::Html => (
            tree_sitter_html::LANGUAGE.into(),
            vec![tree_sitter_html::HIGHLIGHTS_QUERY],
        ),
        Language::Css => (
            tree_sitter_css::LANGUAGE.into(),
            vec![tree_sitter_css::HIGHLIGHTS_QUERY],
        ),
        Language::Sql | Language::Markdown | Language::Lean => return None,
    })
}

/// What a capture's name is drawn as.
fn class(name: &str) -> Option<Class> {
    if name == "variable.parameter" || name == "variable.builtin" {
        return Some(Class::Variable);
    }
    Some(match name.split('.').next().unwrap_or_default() {
        "comment" => Class::Comment,
        "keyword" | "operator" | "tag" | "conditional" | "repeat" | "include" => Class::Keyword,
        "function" | "method" | "attribute" => Class::Function,
        "string" | "character" => Class::String,
        "number" | "float" | "boolean" | "constant" | "escape" => Class::Number,
        "type" | "constructor" => Class::Type,
        _ => return None,
    })
}

fn build(language: Language) -> Option<Grammar> {
    let (language, parts) = source(language)?;
    let query = Query::new(&language, &parts.join("\n")).ok()?;
    let classes = (query.capture_names().iter())
        .map(|name| class(name))
        .collect();
    Some(Grammar {
        language,
        query,
        classes,
    })
}

/// Each grammar, built the first time it is asked for.
fn grammar(language: Language) -> Option<&'static Grammar> {
    static BUILT: [OnceLock<Option<Grammar>>; 18] = [const { OnceLock::new() }; 18];
    let slot = BUILT.get(language as usize)?;
    slot.get_or_init(|| build(language)).as_ref()
}

/// The captures of `text`: where each starts and ends, its pattern's place
/// and its class. None when the parse or the query ran out of time.
fn captures(text: &str, grammar: &Grammar) -> Option<Vec<(usize, usize, usize, Class)>> {
    let deadline = Instant::now().checked_add(PATIENCE)?;
    let mut parser = Parser::new();
    parser.set_language(&grammar.language).ok()?;
    let bytes = text.as_bytes();
    let mut late = |_: &tree_sitter::ParseState| Instant::now() > deadline;
    let tree = parser.parse_with_options(
        &mut |at, _| bytes.get(at..).unwrap_or_default(),
        None,
        Some(ParseOptions::new().progress_callback(&mut late)),
    )?;
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(256);
    let mut out_of_time = false;
    let mut late = |_: &tree_sitter::QueryCursorState| {
        out_of_time = Instant::now() > deadline;
        out_of_time
    };
    let mut found = Vec::new();
    let mut matches = cursor.captures_with_options(
        &grammar.query,
        tree.root_node(),
        bytes,
        QueryCursorOptions::new().progress_callback(&mut late),
    );
    while let Some((matched, index)) = matches.next() {
        let Some(capture) = matched.captures.get(*index) else {
            continue;
        };
        let at = usize::try_from(capture.index).ok()?;
        if let Some(Some(class)) = grammar.classes.get(at) {
            let range = capture.node.byte_range();
            found.push((range.start, range.end, matched.pattern_index, *class));
        }
    }
    drop(matches);
    (!out_of_time).then_some(found)
}

pub(crate) fn spans(text: &str, language: Language) -> Vec<Span> {
    let Some(mut found) = grammar(language).and_then(|grammar| captures(text, grammar)) else {
        return Vec::new();
    };
    // Painted over one another: the longer first, then the later pattern, so
    // that the innermost word and the first pattern that spoke of it win.
    found.sort_by_key(|(start, end, pattern, _)| {
        (
            std::cmp::Reverse(end.saturating_sub(*start)),
            std::cmp::Reverse(*pattern),
        )
    });
    let mut painted: Vec<Option<Class>> = vec![None; text.len()];
    for (start, end, _, class) in found {
        if let Some(run) = painted.get_mut(start..end) {
            run.fill(Some(class));
        }
    }
    runs(&painted)
}

/// The runs of one class in a byte-by-byte painting.
pub(crate) fn runs(painted: &[Option<Class>]) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for (at, class) in painted.iter().enumerate() {
        let Some(class) = *class else {
            continue;
        };
        match out.last_mut() {
            Some(last) if last.end == at && last.class == class => {
                last.end = at.saturating_add(1);
            }
            _ => out.push(Span {
                start: at,
                end: at.saturating_add(1),
                class,
            }),
        }
    }
    out
}
