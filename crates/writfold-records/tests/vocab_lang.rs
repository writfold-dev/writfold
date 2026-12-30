//! Tests for the `.vocab` checked reader, grammar ambiguities, mutants,
//! formatter, and 3,000 generated formula round-trips (#1815).
use writfold_core::diag::Span;
use writfold_records::vocab::ast::*;
use writfold_records::vocab::{fmt, format, lex, meaning, read, shaped, unparse, verify_tree};

const EIGHT_CASES: &str = r#"
-- 1. Abstract kind, multiple parents, via link, typed fields
abstract kind workload "Anything that runs" {
  owner: team via owned-by
}

kind service is workload, audited "A deployed process with an API" {
  lifecycle service
  locator: text
  criticality?: "low" | "medium" | "high"
  latency_budget_ms?: int 0..60000
  tags?: list of text | null
  mixed?: list of ("a" | "b" | null)
  `2fa`?: bool
  `in`?: text(date)
}

-- 2. Lifecycle with starts, after the fact, needs gate, invariants
lifecycle service {
  starts planned
  planned -> active
  active -> deprecated
  deprecated -> active
  deprecated -> retired needs gate decommission
  active -> retired after the fact
  state archived
  final retired, archived
  never retired -> active
  through deprecated: planned -> retired
  all reach final
  reach final from planned, active
}

-- 3 & 4. Relations
relation writes: service -> database "A service that writes a database" {
  at most one source per target
}

relation depends-on: workload -> workload "What a workload needs to work" {
  acyclic
}

-- 5..8. Rules
rule no-live-use-of-retired "Nothing still in service depends on a retired workload" {
  no a: workload, b: a.depends-on | a.state != "retired" and b.state = "retired"
}

rule same-env "A service and a database it depends on share an environment" {
  all s: service, d: s.depends-on & database | s.env = d.env
}

extend kind decision {
  risk?: "low" | "high"
}

rule no-accepted-on-retired "No accepted decision references a retired asset" {
  no d: decision, a: d.references | d.state = "accepted" and a.state = "retired"
}

rule public-through-gateway "A public service reaches a restricted store only through a gateway" {
  no s: service, r: s.^depends-on not through gateway |
    s.exposure = "public" and r in store and r.classification = "restricted"
}
"#;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn reads_and_formats_all_eight_cases_idempotently() -> TestResult {
    let m = read(EIGHT_CASES).map_err(|e| format!("{e:?}"))?;
    assert_eq!(m.decls.len(), 10);
    let formatted = format(EIGHT_CASES).map_err(|e| format!("{e:?}"))?;
    let m2 = read(&formatted).map_err(|e| format!("{e:?}"))?;
    assert_eq!(meaning::meaning(&m), meaning::meaning(&m2));
    let formatted2 = format(&formatted).map_err(|e| format!("{e:?}"))?;
    assert_eq!(formatted, formatted2);
    Ok(())
}

#[test]
fn forgiving_spelling_preserves_meaning() -> TestResult {
    let sym_src = r#"
rule r {
  (all s: service | ! (s.a = "x" && s.b =< 3) => (s.c !in team || (s.d = "y" <=> s.e = "z")))
}
"#;
    let word_src = r#"
rule r {
  all s: service | not (s.a = "x" and s.b <= 3) implies (s.c not in team or (s.d = "y" iff s.e = "z"))
}
"#;
    let m_sym = read(sym_src).map_err(|e| format!("{e:?}"))?;
    let m_word = read(word_src).map_err(|e| format!("{e:?}"))?;
    assert_eq!(meaning::meaning(&m_sym), meaning::meaning(&m_word));
    let f = format(sym_src).map_err(|e| format!("{e:?}"))?;
    assert!(!f.contains("&&") && !f.contains("||") && !f.contains("=>") && !f.contains("=<"));
    Ok(())
}

#[test]
fn five_ambiguities_and_lexical_discipline() -> TestResult {
    // State named `final` followed by `->` is a Change, not a Final mark.
    let life = "lifecycle l {\n  starts final\n  final -> done\n  final done\n}\n";
    let m = read(life).map_err(|e| format!("{e:?}"))?;
    assert_eq!(m.decls.len(), 1);

    // Kind named `is` as parent, field named `lifecycle: text`, field named `via: text`.
    let tricky = "kind is {}\nkind child is is {\n  lifecycle: text\n  via: text\n  `via`\n}\n";
    let m2 = read(tricky).map_err(|e| format!("{e:?}"))?;
    assert_eq!(m2.decls.len(), 2);

    // `list of a | b` refused; `list of (a | b)` accepted; `list of a | null` accepted.
    assert!(read("kind k { x: list of a | b }").is_err());
    assert!(read("kind k { x: list of (a | b) }").is_ok());
    assert!(read("kind k { x: list of a | null }").is_ok());

    // Type words cannot name a kind.
    for tw in ["text", "int", "bool", "null", "any", "ref"] {
        assert!(read(&format!("kind {tw} {{}}")).is_err(), "kind {tw}");
    }

    // Bare CR, raw tab in string, U+2028/U+2029 refused everywhere.
    assert!(read("kind k {}\rkind m {}").is_err());
    assert!(read("kind k \"a\tb\" {}").is_err());
    assert!(read("-- hi\u{2028}kind k {}").is_err());
    assert!(read("kind k \"hi\u{2029}\" {}").is_err());
    assert!(read("kind k { n: int 5-3..10 }").is_err());
    Ok(())
}

fn err_code(src: &str) -> Result<&'static str, String> {
    match read(src) {
        Err(d) => Ok(d.code),
        Ok(_) => Err(format!("expected error for `{src}`")),
    }
}

#[test]
fn parser_syntax_error_codes_match_rfc() -> TestResult {
    assert_eq!(err_code("sig Service {}")?, "word.alloy");
    assert_eq!(err_code("kind s extends w {}")?, "word.alloy");
    assert_eq!(
        err_code("rule r \"d\" all s: svc | s.x = \"a\"")?,
        "rule.form"
    );
    assert_eq!(err_code("kind k { lone x: text }")?, "field.count");
    assert_eq!(err_code("lifecycle l { \"a\" -> \"b\" }")?, "state.quoted");
    assert_eq!(
        err_code("rule r { all s: svc | s.env == \"prod\" }")?,
        "word.equals"
    );
    assert_eq!(
        err_code("rule r { all s | s.env = \"prod\" }")?,
        "rule.no-set"
    );
    Ok(())
}

#[test]
fn shaped_tiles_unparse_and_meaning_catch_planted_mistakes() -> TestResult {
    let sp = Span::new(0, 1);
    let atom = |n: &str| Formula::SetTest {
        kind: SetQuant::Some,
        set: SetExpr {
            terms: vec![InterExpr {
                joins: vec![JoinExpr {
                    head: JoinHead::Name(NameTok {
                        value: n.to_owned(),
                        backtick: false,
                        span: sp,
                    }),
                    steps: Vec::new(),
                    span: sp,
                }],
                span: sp,
            }],
            span: sp,
        },
        span: sp,
    };
    // Mutant 1: bare `or` standing directly under `and` without parentheses -> `shaped` refuses.
    let bad_or_under_and = Module {
        decls: vec![Decl::Rule(RuleDecl {
            name: NameTok {
                value: "r".into(),
                backtick: false,
                span: sp,
            },
            description: None,
            formula: Formula::Bin {
                op: BinOp::And,
                spelling: "and",
                left: Box::new(Formula::Bin {
                    op: BinOp::Or,
                    spelling: "or",
                    left: Box::new(atom("a")),
                    right: Box::new(atom("b")),
                    span: sp,
                }),
                right: Box::new(atom("c")),
                span: sp,
            },
            span: sp,
        })],
        comments: Vec::new(),
    };
    assert!(shaped::shaped(&bad_or_under_and).is_err());

    // Mutant 2: unbracketed quantifier on left side of `and` -> `shaped` refuses.
    let bad_quant_left = Module {
        decls: vec![Decl::Rule(RuleDecl {
            name: NameTok {
                value: "r".into(),
                backtick: false,
                span: sp,
            },
            description: None,
            formula: Formula::Bin {
                op: BinOp::And,
                spelling: "and",
                left: Box::new(Formula::Quant {
                    kind: QuantKind::All,
                    vars: vec![VarDecl {
                        disj: false,
                        names: vec![NameTok {
                            value: "x".into(),
                            backtick: false,
                            span: sp,
                        }],
                        set: SetExpr {
                            terms: vec![InterExpr {
                                joins: vec![JoinExpr {
                                    head: JoinHead::Name(NameTok {
                                        value: "svc".into(),
                                        backtick: false,
                                        span: sp,
                                    }),
                                    steps: Vec::new(),
                                    span: sp,
                                }],
                                span: sp,
                            }],
                            span: sp,
                        },
                        span: sp,
                    }],
                    body: Box::new(atom("a")),
                    span: sp,
                }),
                right: Box::new(atom("b")),
                span: sp,
            },
            span: sp,
        })],
        comments: Vec::new(),
    };
    assert!(shaped::shaped(&bad_quant_left).is_err());

    // Mutant 3: parser drops last declaration -> `verify_tree` catches token count mismatch.
    let src = "kind a {}\nkind b {}\n";
    let (toks, comments) = lex::lex(src).map_err(|e| format!("{e:?}"))?;
    let mut m = read(src).map_err(|e| format!("{e:?}"))?;
    m.decls.pop();
    m.comments = comments;
    assert_eq!(
        verify_tree(&m, &toks).err().map(|d| d.code),
        Some("reader.unparse")
    );

    // Mutant 4: `tiles` rejects non-trivia bytes skipped between tokens.
    let (mut toks2, _) = lex::lex("kind a {}").map_err(|e| format!("{e:?}"))?;
    toks2.pop();
    assert_eq!(
        lex::tiles("kind a {}", &toks2).err().map(|d| d.code),
        Some("reader.tiles")
    );

    // Mutant 5: `meaning` does NOT sort sides of `implies`.
    let m1 = read("rule r { some a implies some b }").map_err(|e| format!("{e:?}"))?;
    let m2 = read("rule r { some b implies some a }").map_err(|e| format!("{e:?}"))?;
    assert_ne!(meaning::meaning(&m1), meaning::meaning(&m2));

    // Mutant 6: `unparse` preserves `?` on optional field.
    let m_opt = read("kind k { x?: text }").map_err(|e| format!("{e:?}"))?;
    let m_req = read("kind k { x: text }").map_err(|e| format!("{e:?}"))?;
    assert_ne!(unparse::unparse(&m_opt), unparse::unparse(&m_req));
    Ok(())
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }
}

fn gen_set(rng: &mut Rng) -> String {
    let heads = ["s", "d", "service", "database", "\"api\""];
    let rels = ["depends-on", "owned-by", "writes"];
    let mut out = heads[rng.pick(heads.len())].to_owned();
    if rng.pick(2) == 0 {
        out.push('.');
        if rng.pick(3) == 0 {
            out.push('^');
        }
        if rng.pick(3) == 0 {
            out.push('~');
        }
        out.push_str(rels[rng.pick(rels.len())]);
        if out.contains(".^") && rng.pick(3) == 0 {
            out.push_str(" not through gateway");
        }
    }
    if rng.pick(4) == 0 {
        out.push_str(" & database");
    } else if rng.pick(4) == 0 {
        out.push_str(" + service");
    }
    out
}

fn gen_formula(rng: &mut Rng, depth: usize, closed: bool) -> String {
    if depth == 0 {
        return match rng.pick(4) {
            0 => format!(
                "{} {}",
                ["some", "no", "lone", "one"][rng.pick(4)],
                gen_set(rng)
            ),
            1 => format!(
                "{} {} {}",
                gen_set(rng),
                ["in", "not in", "!in"][rng.pick(3)],
                gen_set(rng)
            ),
            2 => format!("{} {} \"prod\"", gen_set(rng), ["=", "!="][rng.pick(2)]),
            _ => format!(
                "s.port {} {}",
                ["<", "<=", "=<", ">", ">="][rng.pick(5)],
                rng.pick(100)
            ),
        };
    }
    match rng.pick(if closed { 5 } else { 6 }) {
        0 => {
            let op = ["and", "&&", "or", "||", "implies", "=>", "iff", "<=>"][rng.pick(8)];
            let a = gen_formula(rng, depth - 1, true);
            let b = gen_formula(rng, depth - 1, closed);
            let raw = format!("({a}) {op} ({b})");
            if rng.pick(2) == 0 {
                format!("({raw})")
            } else {
                raw
            }
        }
        1 => format!(
            "{} ({})",
            ["not", "!"][rng.pick(2)],
            gen_formula(rng, depth - 1, closed)
        ),
        5 => {
            let q = ["all", "some", "no", "lone", "one"][rng.pick(5)];
            let disj = if rng.pick(3) == 0 { "disj a, b" } else { "a" };
            let body = gen_formula(rng, depth - 1, false);
            format!("{q} {disj}: {} | {body}", gen_set(rng))
        }
        _ => gen_formula(rng, depth - 1, closed),
    }
}

#[test]
fn three_thousand_generated_formulas_round_trip_and_preserve_meaning() -> TestResult {
    let mut rng = Rng(0x1815_CAFE);
    for i in 0..3000 {
        let f = gen_formula(&mut rng, 3, false);
        let src = format!("rule r{i} {{\n  {f}\n}}\n");
        let parsed = read(&src).map_err(|e| format!("case {i} failed to read: {e:?}\n{src}"))?;
        let formatted =
            format(&src).map_err(|e| format!("case {i} failed to format: {e:?}\n{src}"))?;
        let reparsed = read(&formatted)
            .map_err(|e| format!("case {i} formatted failed: {e:?}\n{formatted}"))?;
        assert_eq!(
            meaning::meaning(&parsed),
            meaning::meaning(&reparsed),
            "case {i} meaning drift:\n{src}\n---\n{formatted}"
        );
        let tokens_str = fmt::render(&reparsed);
        assert_eq!(formatted, tokens_str, "case {i} fmt not idempotent");
    }
    Ok(())
}
