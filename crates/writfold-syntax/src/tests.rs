use super::*;

const ALL: [Language; 19] = [
    Language::Rust,
    Language::Python,
    Language::JavaScript,
    Language::TypeScript,
    Language::Tsx,
    Language::Go,
    Language::C,
    Language::Cpp,
    Language::Java,
    Language::Shell,
    Language::Json,
    Language::Toml,
    Language::Yaml,
    Language::Html,
    Language::Css,
    Language::Sql,
    Language::Markdown,
    Language::Lean,
    Language::Vocab,
];

/// What [`highlight`] promises of its spans, for any text.
fn holds(text: &str, language: Language) -> bool {
    let mut end = 0;
    highlight(text, language).iter().all(|span| {
        let sorted = span.start >= end && span.start < span.end;
        end = span.end;
        sorted && text.get(span.start..span.end).is_some()
    })
}

/// A sample of each language: a comment, a string or a keyword of its own
/// is found, so its table is its own.
#[test]
fn every_language_colours_its_sample() {
    let samples: [(Language, &str, &str, Class); 19] = [
        (Language::Rust, "fn f() { \"a\" }", "fn", Class::Keyword),
        (
            Language::Python,
            "def f(a):\n    return 1\n",
            "def",
            Class::Keyword,
        ),
        (
            Language::JavaScript,
            "const a = 'b';",
            "const",
            Class::Keyword,
        ),
        (
            Language::TypeScript,
            "const a: string = 'b';",
            "string",
            Class::Type,
        ),
        (
            Language::Tsx,
            "const a = <b>c</b>;",
            "const",
            Class::Keyword,
        ),
        (Language::Go, "func main() {}", "func", Class::Keyword),
        (Language::C, "return 1;", "1", Class::Number),
        (Language::Cpp, "class A {};", "class", Class::Keyword),
        (Language::Java, "class A {}", "class", Class::Keyword),
        (
            Language::Shell,
            "if true; then echo 'a'; fi",
            "if",
            Class::Keyword,
        ),
        (Language::Json, "{\"a\": 1}", "1", Class::Number),
        (Language::Toml, "# c\na = 1\n", "# c", Class::Comment),
        (Language::Yaml, "# c\nab: 1\n", "ab", Class::Keyword),
        (Language::Html, "<a href=\"b\">c</a>", "a", Class::Keyword),
        (
            Language::Css,
            "/* c */ a { b: 1px }",
            "/* c */",
            Class::Comment,
        ),
        (Language::Sql, "SELECT 'a' FROM t", "SELECT", Class::Keyword),
        (Language::Markdown, "# Title\n", "# Title", Class::Keyword),
        (
            Language::Lean,
            "theorem t : True := by trivial",
            "theorem",
            Class::Keyword,
        ),
        (
            Language::Vocab,
            "relation depends-on: a -> b {\n  one target per source\n}",
            "relation",
            Class::Keyword,
        ),
    ];
    for (language, text, word, class) in samples {
        let spans = highlight(text, language);
        let found = spans
            .iter()
            .any(|s| s.class == class && text.get(s.start..s.end) == Some(word));
        assert!(found, "{language:?}: {word} is not {class:?} in {spans:?}");
    }
}

/// Any text made of the pieces that trouble a reader keeps the promise.
#[test]
fn any_text_keeps_the_boundary() {
    const PIECES: [&str; 40] = [
        "a",
        "B",
        "1",
        " ",
        "\t",
        "\n",
        "\r",
        "\0",
        "\u{1b}",
        "é",
        "e\u{301}",
        "界",
        "👩\u{200d}👧",
        "\u{202e}",
        "\"",
        "'",
        "`",
        "```",
        "/*",
        "*/",
        "//",
        "#",
        "--",
        "/-",
        "-/",
        "(",
        ")",
        "{",
        "}",
        "[",
        "]",
        "<",
        ">",
        "=",
        "\\",
        "fn ",
        "def ",
        "select ",
        "<<EOF\n",
        "${",
    ];
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % 1_000_003).unwrap_or(0) % below
    };
    for round in 0..1_500 {
        let text: String = (0..next(120))
            .filter_map(|_| PIECES.get(next(PIECES.len())).copied())
            .collect();
        if let Some(language) = ALL.get(round % ALL.len()) {
            assert!(holds(&text, *language), "{:?}", language);
        }
    }
}

/// Real code broken the ways a half-written or a mangled file is: cut,
/// with bytes turned, nested very deep. Every language gets all of them.
#[test]
fn broken_source_keeps_the_boundary_in_every_language() {
    const SOURCES: [&str; 6] = [
        "#include <a.h>\nint main(void) { /* c */ return \"x\"[0] + 1; }\n",
        "def f(a: int = 1) -> str:\n    \"\"\"d\"\"\"\n    return f'{a!r:>{a}}'\n",
        "fn f<'a>(x: &'a str) -> impl Fn() + 'a { r#\"y\"#; move || {} }\n",
        "<a b='c'><script>let d = `${e}`</script><style>f{g:1}</style></a>\n",
        "a:\n  - &b {c: |\n      d\n  , e: *b}\n[f.g]\nh = \"\"\"\n",
        "cat <<'EOF' | while read -r l; do echo \"${l#*/}\" $((1<<2)); done\nEOF\n",
    ];
    const OPENERS: [&str; 8] = ["(", "[", "{", "<a>", "/*", "\"${", "if x:\n ", "- "];
    let mut seed = 0xD1B5_4A32_D192_ED03_u64;
    let mut next = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % 1_000_003).unwrap_or(0) % below.max(1)
    };
    let started = std::time::Instant::now();
    for language in ALL {
        for source in SOURCES {
            for _ in 0..12 {
                let mut bytes = source.repeat(1 + next(6)).into_bytes();
                for _ in 0..next(6) {
                    let at = next(bytes.len());
                    if let Some(byte) = bytes.get_mut(at) {
                        *byte ^= 1 << next(7);
                    }
                }
                let text = String::from_utf8_lossy(&bytes);
                let mut cut = next(text.len() + 1);
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                let (head, tail) = text.split_at(cut);
                assert!(holds(head, language), "{:?}", language);
                assert!(holds(tail, language), "{:?}", language);
            }
        }
        for opener in OPENERS {
            assert!(holds(&opener.repeat(400), language), "{:?}", language);
            assert!(
                holds(&format!("{}x", opener.repeat(4_000)), language),
                "{:?}",
                language
            );
        }
        // A rule that runs slow stops the test rather than the minute.
        assert!(
            started.elapsed().as_secs() < 60,
            "{language:?} ran out of time"
        );
    }
}

#[test]
fn past_a_bound_there_are_no_spans_and_it_is_said_at_once() {
    let long = "// a\n".repeat(MAX_BYTES);
    assert!(highlight(&long, Language::Rust).is_empty());
    // Time is linear: what would make a lexer go back and forth does not.
    let started = std::time::Instant::now();
    for opener in [
        "(", "/*", "\"", "'", "`", "/", "<a ", "${", "r#", "<<a ", "|\n ", "[](",
    ] {
        let text = opener.repeat(100_000 / opener.len());
        for language in ALL {
            assert!(holds(&text, language), "{:?}", language);
        }
    }
    assert!(started.elapsed().as_secs() < 30);
    let row = format!("let a = \"{}\";", "界".repeat(100_000));
    assert!(holds(&row, Language::Rust), "{:?}", Language::Rust);
}

#[test]
fn a_name_and_a_path_find_their_language() {
    assert_eq!(Language::named("rust,no_run"), Some(Language::Rust));
    assert_eq!(Language::named("text"), None);
    assert_eq!(Language::of_path("a/b.d/c.py"), Some(Language::Python));
    assert_eq!(Language::of_path("a/Cargo.lock"), Some(Language::Toml));
    assert_eq!(Language::of_path("a.d/Makefile"), None);
}

/// The first span of `class` that holds `word`, and what it spans.
fn spanned(text: &str, language: Language, class: Class) -> Vec<&str> {
    (highlight(text, language).iter())
        .filter(|span| span.class == class)
        .filter_map(|span| text.get(span.start..span.end))
        .collect()
}

#[test]
fn an_escape_stands_apart_in_its_string() {
    let text = r#"a("x\ny\u{1f600}z")"#;
    assert_eq!(
        spanned(text, Language::Rust, Class::Number),
        [r"\n", r"\u{1f600}"]
    );
    assert_eq!(
        spanned(text, Language::Rust, Class::String),
        ["\"x", "y", "z\""]
    );
    assert!(spanned(r#"r"\n""#, Language::Python, Class::Number).is_empty());
}

#[test]
fn code_in_a_shell_string_does_not_end_it() {
    for text in [r#""a $(echo "b") c""#, r#""${x:-"y"} z""#] {
        assert_eq!(spanned(text, Language::Shell, Class::String), [text]);
    }
}

/// Go, C++ and Java had no real files to compare: the shapes that trouble a
/// lexer in each, written for it.
#[test]
fn go_cpp_and_java_read_their_own_shapes() {
    let go = "func Map[T any](in []T) rune {\n\tr := '\\''\n\ts := `a \" // no\n\\`\n\treturn r // yes\n}\n";
    assert_eq!(spanned(go, Language::Go, Class::Comment), ["// yes"]);
    assert_eq!(
        spanned(go, Language::Go, Class::Keyword).first(),
        Some(&"func")
    );
    assert!(spanned(go, Language::Go, Class::String).contains(&"`a \" // no\n\\`"));
    assert!(spanned(go, Language::Go, Class::Type).contains(&"rune"));
    let cpp = "#include <vector>\n#define N 1'000\ntemplate <class T> std::vector<std::vector<T>> f() {\n  auto s = R\"(a \" /* no )\"; // yes\n}\n";
    assert_eq!(spanned(cpp, Language::Cpp, Class::Comment), ["// yes"]);
    assert!(spanned(cpp, Language::Cpp, Class::Keyword).contains(&"#include"));
    assert!(spanned(cpp, Language::Cpp, Class::String).contains(&"R\"(a \" /* no )\""));
    let java = "class A<T extends B> {\n  String s = \"\"\"\n    \"q\" // no\n    \"\"\";\n  char c = '\"'; // yes\n}\n";
    assert_eq!(spanned(java, Language::Java, Class::Comment), ["// yes"]);
    assert!(spanned(java, Language::Java, Class::Type).contains(&"String"));
}

/// In the vocabulary language a hyphenated name is one word, a name before
/// `:` is a key and a word in backticks is a name.
#[test]
fn a_vocabulary_name_is_not_taken_apart_into_words() {
    let text = "kind k {\n  of?: int 0..9\n  b: in-use | `in`\n}";
    let classed: Vec<(&str, Class)> = (highlight(text, Language::Vocab).iter())
        .filter_map(|s| Some((text.get(s.start..s.end)?, s.class)))
        .filter(|(_, class)| *class != Class::Keyword)
        .collect();
    let wanted = [
        ("k", Class::Type),
        ("of", Class::Variable),
        ("int", Class::Type),
        ("0", Class::Number),
        ("9", Class::Number),
        ("b", Class::Variable),
    ];
    assert_eq!(classed, wanted);
}
