//! What tells one language from another. Comments, strings, words and how a
//! function, a type and a parameter are known are data here; a language with
//! a shape of its own names its rule in [`crate::rules`].
use crate::{
    engine::{Parameters, Quote, Table, quote},
    language::Language,
    rules, words,
};

const PLAIN: Table = Table {
    rule: rules::code,
    line: &[],
    block: None,
    quotes: &[],
    keywords: "",
    types: "",
    constants: "",
    functions: "",
    names: "",
    operators: "",
    own: "",
    calls: false,
    capitals: false,
    any_case: false,
    parameters: Parameters::None,
    typed_entries: false,
    contextual: "",
    shouting: false,
    typed_calls: false,
};

const DOUBLE: Quote = quote("\"", b"\"", true, false);
const SINGLE: Quote = quote("'", b"'", true, false);
const SLASHES: &[&str] = &["//"];
const STARS: Option<(&str, &[u8], bool)> = Some(("/*", b"*/", false));
const OPERATORS: &str = "=<>+-*/%!&|^~";

const RUST: Table = Table {
    rule: rules::rust,
    line: SLASHES,
    block: Some(("/*", b"*/", true)),
    quotes: &[quote("\"", b"\"", true, true)],
    keywords: "as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return static struct super trait type union unsafe use where while yield",
    types: "bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize",
    constants: "true false",
    functions: "fn",
    names: "struct enum trait type union impl",
    operators: "=+-*/&",
    own: "self",
    calls: true,
    capitals: true,
    parameters: Parameters::Typed,
    shouting: true,
    ..PLAIN
};

const PYTHON: Table = Table {
    rule: rules::python,
    line: &["#"],
    quotes: &[
        quote("\"\"\"", b"\"\"\"", true, true),
        quote("'''", b"'''", true, true),
        DOUBLE,
        SINGLE,
    ],
    keywords: "and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return try while with yield",
    types: "bool bytes dict float frozenset int list object set str tuple",
    constants: "True False None",
    functions: "def",
    names: "class",
    operators: OPERATORS,
    own: "self cls",
    calls: true,
    capitals: true,
    parameters: Parameters::Listed,
    shouting: true,
    typed_calls: true,
    ..PLAIN
};

const JAVASCRIPT: Table = Table {
    rule: rules::script,
    line: SLASHES,
    block: STARS,
    quotes: &[DOUBLE, SINGLE],
    keywords: "as async await break case catch class const continue debugger default delete do else export extends finally for from function get if import in instanceof let new of return set static switch target throw try typeof var void while with yield",
    constants: "true false null undefined NaN Infinity",
    functions: "function",
    names: "class extends",
    operators: OPERATORS,
    own: "this super",
    calls: true,
    capitals: true,
    parameters: Parameters::Listed,
    shouting: true,
    contextual: "as async from get of set target",
    ..PLAIN
};

const TYPESCRIPT: Table = Table {
    keywords: "abstract as asserts async await break case catch class const continue debugger declare default delete do else enum export extends finally for from function get if implements import in infer instanceof interface is keyof let namespace new of override private protected public readonly return satisfies set static switch throw try type typeof var while with yield",
    types: "any bigint boolean never number object string symbol unknown void",
    typed_entries: true,
    names: "class extends interface type enum implements",
    ..JAVASCRIPT
};

const JAVASCRIPT_JSX: Table = Table {
    rule: rules::jsx,
    ..JAVASCRIPT
};

const TSX: Table = Table {
    rule: rules::jsx,
    ..TYPESCRIPT
};

const GO: Table = Table {
    line: SLASHES,
    block: STARS,
    quotes: &[DOUBLE, SINGLE, quote("`", b"`", false, true)],
    keywords: "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var",
    types: "any bool byte comparable complex64 complex128 error float32 float64 int int8 int16 int32 int64 rune string uint uint8 uint16 uint32 uint64 uintptr",
    constants: "true false nil iota",
    functions: "func",
    names: "type",
    operators: OPERATORS,
    calls: true,
    ..PLAIN
};

const C: Table = Table {
    rule: rules::c,
    capitals: true,
    shouting: true,
    line: SLASHES,
    block: STARS,
    quotes: &[DOUBLE, SINGLE],
    keywords: "break case const continue default do else enum extern for goto if inline register restrict return sizeof static struct switch typedef union volatile while",
    types: "bool char double float int long short signed unsigned void size_t ssize_t int8_t int16_t int32_t int64_t uint8_t uint16_t uint32_t uint64_t",
    constants: "true false NULL",
    names: "struct enum union",
    operators: OPERATORS,
    calls: true,
    ..PLAIN
};

const CPP: Table = Table {
    keywords: "alignas alignof auto break case catch class co_await co_return co_yield concept const consteval constexpr constinit continue decltype default delete do dynamic_cast else enum explicit export extern final for friend goto if inline mutable namespace new noexcept operator override private protected public register reinterpret_cast requires return sizeof static static_assert static_cast struct switch template this throw try typedef typeid typename union using virtual volatile while",
    constants: "true false nullptr NULL",
    names: "class struct enum union concept",
    ..C
};

const JAVA: Table = Table {
    line: SLASHES,
    block: STARS,
    quotes: &[quote("\"\"\"", b"\"\"\"", true, true), DOUBLE, SINGLE],
    keywords: "abstract assert break case catch class continue default do else enum extends final finally for if implements import instanceof interface native new package permits private protected public record return sealed static strictfp switch synchronized throw throws transient try var volatile while yield",
    types: "boolean byte char double float int long short void",
    constants: "true false null",
    names: "class interface enum record extends implements new",
    operators: OPERATORS,
    own: "this super",
    calls: true,
    capitals: true,
    shouting: true,
    ..PLAIN
};

const SHELL: Table = Table {
    rule: rules::shell,
    line: &["#"],
    quotes: &[
        Quote {
            holes: true,
            ..quote("\"", b"\"", true, true)
        },
        quote("'", b"'", false, true),
    ],
    keywords: "case declare do done elif else esac export fi for function if in local readonly select then typeset unset until while",
    functions: "function",
    operators: "|&<>",
    ..PLAIN
};

const JSON: Table = Table {
    line: SLASHES,
    block: STARS,
    quotes: &[DOUBLE],
    constants: "true false null",
    ..PLAIN
};

const TOML: Table = Table {
    rule: rules::toml,
    line: &["#"],
    quotes: &[
        quote("\"\"\"", b"\"\"\"", true, true),
        quote("'''", b"'''", false, true),
        DOUBLE,
        quote("'", b"'", false, false),
    ],
    constants: "true false inf nan",
    operators: "=",
    ..PLAIN
};

const YAML: Table = Table {
    rule: rules::yaml,
    line: &["#"],
    quotes: &[
        quote("\"", b"\"", true, true),
        quote("'", b"'", false, true),
    ],
    constants: "true True TRUE false False FALSE null Null NULL yes no on off",
    ..PLAIN
};

const HTML: Table = Table {
    rule: rules::html,
    block: Some(("<!--", b"-->", false)),
    quotes: &[
        quote("\"", b"\"", false, true),
        quote("'", b"'", false, true),
    ],
    ..PLAIN
};

const CSS: Table = Table {
    rule: rules::css,
    block: STARS,
    quotes: &[DOUBLE, SINGLE],
    ..PLAIN
};

const SQL: Table = Table {
    line: &["--"],
    block: STARS,
    quotes: &[quote("'", b"'", false, true), DOUBLE],
    keywords: "add all alter and as asc begin between by case check column commit constraint create cross default delete desc distinct drop else end exists foreign from full group having if in index inner insert intersect into is join key left like limit not null offset on or order outer primary references returning right rollback select set table then transaction trigger union unique update using values view when where window with",
    types: "bigint blob boolean char date decimal double float int integer json numeric real serial smallint text time timestamp uuid varchar",
    constants: "true false",
    operators: OPERATORS,
    calls: true,
    any_case: true,
    ..PLAIN
};

const LEAN: Table = Table {
    line: &["--"],
    block: Some(("/-", b"-/", true)),
    quotes: &[quote("\"", b"\"", true, true)],
    keywords: "abbrev attribute axiom by calc case cases class constructor decreasing_by def deriving do else end example exact extends for from fun have if import in induction inductive instance intro let macro match mutual namespace obtain omega opaque open partial private protected rfl rw section set_option show simp structure syntax termination_by theorem then universe unfold variable where with",
    constants: "true false",
    functions: "def theorem abbrev instance",
    names: "structure inductive class",
    operators: "=<>+-*/|:",
    capitals: true,
    ..PLAIN
};

const VOCAB: Table = Table {
    rule: rules::vocab,
    line: &["--", "//"],
    quotes: &[DOUBLE],
    keywords: words::KEYWORDS,
    types: words::TYPES,
    constants: words::VALUES,
    names: "kind relation lifecycle rule",
    operators: "=<>|&!+^~.->?",
    ..PLAIN
};

const MARKDOWN: Table = Table {
    rule: rules::markdown,
    ..PLAIN
};

pub(crate) fn of(language: Language) -> &'static Table {
    match language {
        Language::Rust => &RUST,
        Language::Python => &PYTHON,
        Language::JavaScript => &JAVASCRIPT_JSX,
        Language::TypeScript => &TYPESCRIPT,
        Language::Tsx => &TSX,
        Language::Go => &GO,
        Language::C => &C,
        Language::Cpp => &CPP,
        Language::Java => &JAVA,
        Language::Shell => &SHELL,
        Language::Json => &JSON,
        Language::Toml => &TOML,
        Language::Yaml => &YAML,
        Language::Html => &HTML,
        Language::Css => &CSS,
        Language::Sql => &SQL,
        Language::Markdown => &MARKDOWN,
        Language::Lean => &LEAN,
        Language::Vocab => &VOCAB,
    }
}
