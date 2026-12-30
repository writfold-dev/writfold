//! Markdown front matter grammar (`docs/writfold/vocabulary-grammar.md`, L0b)
//! held to the strict reader (`writfold_sources::frontmatter`) (#1765).
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use writfold_sources::frontmatter::{check_frontmatter, parse_frontmatter};

#[expect(dead_code, reason = "shared vocab_grammar EBNF helper")]
#[path = "vocab_grammar/ebnf.rs"]
mod ebnf;
#[path = "vocab_grammar/ebnf_parse.rs"]
mod ebnf_parse;
#[path = "vocab_grammar/ebnf_sample.rs"]
mod ebnf_sample;

use ebnf::{E, Grammar};
use ebnf_sample::Rng;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ebnf_blocks(page: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<String> = None;
    let mut before = "";
    for line in page.lines() {
        match open.take() {
            Some(b) if line.trim_end() == "```" => {
                out.push(b);
                before = "";
            }
            Some(mut b) => {
                b.push_str(line);
                b.push('\n');
                open = Some(b);
            }
            None if line.trim_end() == "```ebnf" && before != "<!-- planned -->" => {
                open = Some(String::new());
            }
            None if !line.trim().is_empty() => before = line.trim(),
            None => {}
        }
    }
    out
}

fn collect_md(dir: &Path, out: &mut Vec<PathBuf>) -> TestResult {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_md(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn every_fixture_markdown_frontmatter_reads_strictly() -> TestResult {
    let mut files = Vec::new();
    collect_md(&root().join("fixtures"), &mut files)?;
    files.sort();
    let mut checked_count = 0usize;
    for path in files {
        let text = std::fs::read_to_string(&path)?;
        let checked = check_frontmatter(&text);
        if path.ends_with("dup-keys.md") {
            assert!(
                checked.faults.iter().any(|f| f.code == "key.twice"),
                "expected dup-keys.md to report key.twice"
            );
            assert!(parse_frontmatter(&text).is_err());
            continue;
        }
        assert!(
            checked.faults.is_empty(),
            "{} failed strict front matter check: {:?}",
            path.display(),
            checked.faults
        );
        if checked.present {
            checked_count += 1;
            let parsed = parse_frontmatter(&text)?;
            assert!(
                !checked.keys.is_empty() || parsed.entries().count() == 0,
                "{}: key mismatch",
                path.display()
            );
        }
    }
    assert!(checked_count >= 20, "expected >=20 fixture frontmatters");
    Ok(())
}

#[test]
fn strict_faults_report_code_line_col_and_help() {
    let dup = "---\nid: dec-1\nid: dec-2\n---\n";
    let res = check_frontmatter(dup);
    assert_eq!(res.faults.len(), 1);
    assert_eq!(res.faults[0].code, "key.twice");
    assert_eq!((res.faults[0].line, res.faults[0].col), (3, 1));
    assert!(parse_frontmatter(dup).is_err());

    let unclosed_list = "---\nid: dec-1\ntags: [a, b\n---\n";
    let res = check_frontmatter(unclosed_list);
    assert_eq!(res.faults.len(), 1);
    assert_eq!(res.faults[0].code, "syntax.expected");
    assert_eq!((res.faults[0].line, res.faults[0].col), (3, 7));
    assert!(res.faults[0].help.contains(']'));
    assert!(parse_frontmatter(unclosed_list).is_err());

    let no_colon = "---\nid: dec-1\n  dangling line\n---\n";
    let res = check_frontmatter(no_colon);
    assert_eq!(res.faults.len(), 1);
    assert_eq!(res.faults[0].code, "syntax.expected");
    assert_eq!((res.faults[0].line, res.faults[0].col), (3, 3));
    assert!(parse_frontmatter(no_colon).is_err());

    let unclosed_fence = "---\nid: dec-1\nbody without close\n";
    let res = check_frontmatter(unclosed_fence);
    assert!(res.faults.iter().any(|f| {
        f.code == "syntax.expected" && (f.line, f.col) == (1, 1) && f.message.contains("closed")
    }));
    assert!(parse_frontmatter(unclosed_fence).is_err());
}

#[test]
fn page_ebnf_and_reader_agree_on_generated_inputs() -> TestResult {
    let page = std::fs::read_to_string(root().join("docs/writfold/vocabulary-grammar.md"))?;
    let grammar = Grammar::new(&ebnf_blocks(&page))?;
    let mut rng = Rng(0x1765_0001);
    let mut accepted = 0usize;
    let root_rule = E::Ref("FrontMatter".into());
    for _ in 0..120 {
        let sample = grammar.sample(&root_rule, &mut rng, 0);
        // Side condition: keys are distinct and no body line is a bare `---` fence.
        let mut keys = HashSet::new();
        let mut has_dup = false;
        let mut early_fence = false;
        for (i, line) in sample.lines().enumerate() {
            if i == 0 {
                continue;
            }
            if line.trim() == "---" {
                if i + 1 < sample.lines().count() {
                    early_fence = true;
                }
                break;
            }
            if let Some((k, _)) = line.split_once(':') {
                let k = k.trim_end_matches([' ', '\t']);
                if !keys.insert(k.to_owned()) {
                    has_dup = true;
                }
            }
        }
        if early_fence {
            continue;
        }
        let checked = check_frontmatter(&sample);
        if has_dup {
            assert!(
                checked.faults.iter().any(|f| f.code == "key.twice"),
                "expected key.twice on:\n{sample}"
            );
            assert!(parse_frontmatter(&sample).is_err());
        } else {
            assert!(
                checked.faults.is_empty(),
                "unexpected faults {:?} on EBNF sample:\n{sample}",
                checked.faults
            );
            assert!(
                parse_frontmatter(&sample).is_ok(),
                "parse failed:\n{sample}"
            );
            accepted += 1;
        }
    }
    assert!(accepted >= 50, "expected >=50 distinct-key EBNF samples");
    Ok(())
}
