//! Step 0 (#1863): Ten realistic Starlark repo-inspection tasks with stub
//! `read`, `search`, `kb`, plus negative scripts checking exact line-numbered
//! errors for every forbidden tool so a model's second attempt succeeds.
use crate::compose::bounds::Bounds;
use crate::compose::guest::{EvalOutcome, LookRequest, LookResponse, eval_script};
use serde_json::{Value as Json, json};

fn repo_stub(req: LookRequest) -> LookResponse {
    match req.tool.as_str() {
        "search" => {
            if let Some(paths) = req.args["paths"].as_str() {
                let list = match paths {
                    "docs/rfcs/*.md" => json!(["docs/rfcs/rfc1.md", "docs/rfcs/rfc2.md"]),
                    "crates/*/Cargo.toml" => json!(["crates/a/Cargo.toml", "crates/b/Cargo.toml"]),
                    "src/*.rs" => json!(["src/lib.rs", "src/parse.rs", "src/util.rs"]),
                    _ => json!([]),
                };
                let bytes = list.to_string().len();
                return LookResponse::Ok { value: list, bytes };
            }
            let pat = req.args["pattern"].as_str().unwrap_or("");
            let hits = match pat {
                "parse_header(" => json!([
                    {"path": "src/lib.rs", "line": 4, "text": "    parse_header(buf);"},
                    {"path": "src/parse.rs", "line": 1, "text": "pub fn parse_header(b: &[u8]) {}"},
                    {"path": "src/parse.rs", "line": 9, "text": "    parse_header(next);"},
                ]),
                "TODO" => json!([
                    {"path": "src/util.rs", "line": 3, "text": "// TODO: bound retries"},
                ]),
                "unwrap(" => json!([
                    {"path": "src/lib.rs", "line": 7, "text": "    x.unwrap();"},
                    {"path": "src/util.rs", "line": 20, "text": "    // in #[cfg(test)]"},
                ]),
                _ => json!([]),
            };
            let bytes = hits.to_string().len();
            LookResponse::Ok { value: hits, bytes }
        }
        "read" => {
            let path = req.args["path"].as_str().unwrap_or("");
            let body = match path {
                "src/lib.rs" => {
                    "pub fn alpha() {}\npub fn beta() {}\nfn main() {\n    parse_header(buf);\n}\nfn bad() {\n    x.unwrap();\n}\n"
                }
                "src/parse.rs" => {
                    "pub fn parse_header(b: &[u8]) {}\n#[derive(Debug)]\npub enum ParseErr {\n    Empty,\n    TooLong,\n}\nfn go() {\n    parse_header(next);\n}\n"
                }
                "src/util.rs" => {
                    "pub fn helper() {}\n// TODO: bound retries\n#[cfg(test)]\nmod tests {\n    fn t() { x.unwrap(); }\n}\n"
                }
                "docs/rfcs/rfc1.md" => "---\nrfc: \"rfc1\"\nstatus: accepted\n---\n# RFC 1\n",
                "docs/rfcs/rfc2.md" => "---\nrfc: \"rfc2\"\nstatus: draft\n---\n# RFC 2\n",
                "crates/a/Cargo.toml" => "[package]\nname = \"a\"\n[dependencies]\nserde = \"1\"\n",
                "crates/b/Cargo.toml" => {
                    "[package]\nname = \"b\"\n[dependencies]\nopenssl = \"0.10\"\n"
                }
                "checklist.txt" => "DEC-001\nDEC-002\n",
                _ => return LookResponse::Error(format!("not found: {path}")),
            };
            LookResponse::Ok {
                value: json!(body),
                bytes: body.len(),
            }
        }
        "kb" => {
            let line = req.args["line"].as_str().unwrap_or("");
            let body = match line {
                "find header" => "DEC-001 header format\nDEC-002 retry cap\n",
                "status DEC-001" => "id: DEC-001\nstatus: accepted\n",
                "status DEC-002" => "id: DEC-002\nstatus: open\n",
                _ => "none\n",
            };
            LookResponse::Ok {
                value: json!(body),
                bytes: body.len(),
            }
        }
        other => LookResponse::Error(format!("unsupported stub tool {other}")),
    }
}

fn run_task(script: &str) -> Result<(usize, Json), String> {
    let out = eval_script(script, Bounds::default(), repo_stub);
    match out {
        EvalOutcome::Done { looks, result, .. } => Ok((looks, result)),
        other => Err(format!("task failed: {other:?}")),
    }
}

#[test]
fn ten_model_written_starlark_tasks_pass_on_first_attempt() -> Result<(), String> {
    first_five_tasks()?;
    second_five_tasks()?;
    Ok(())
}

fn first_five_tasks() -> Result<(), String> {
    // Task 1: Count callers of `parse_header(` per file (RFC example style).
    let (l1, r1) = run_task(
        r#"
def main():
    hits = search(pattern="parse_header(", path="src/")
    counts = {}
    for hit in hits:
        counts[hit.path] = counts.get(hit.path, 0) + 1
    return counts
main()
"#,
    )?;
    assert_eq!(l1, 1);
    assert_eq!(r1, json!({"src/lib.rs": 1, "src/parse.rs": 2}));

    // Task 2: Check YAML frontmatter status across RFC files.
    let (l2, r2) = run_task(
        r#"
def main():
    files = search(paths="docs/rfcs/*.md")
    statuses = {}
    for p in files:
        for line in read(p).split("\n"):
            if line.startswith("status:"):
                statuses[p] = line.split(":", 1)[1].strip()
    return statuses
main()
"#,
    )?;
    assert_eq!(l2, 3);
    assert_eq!(
        r2,
        json!({"docs/rfcs/rfc1.md": "accepted", "docs/rfcs/rfc2.md": "draft"})
    );

    // Task 3: Cross-reference KB search results with checklist file.
    let (l3, r3) = run_task(
        r#"
def main():
    found = [l.split(" ")[0] for l in kb("find header").split("\n") if l.strip()]
    wanted = [l.strip() for l in read("checklist.txt").split("\n") if l.strip()]
    return {"all_present": all([w in found for w in wanted]), "count": len(wanted)}
main()
"#,
    )?;
    assert_eq!(l3, 2);
    assert_eq!(r3, json!({"all_present": true, "count": 2}));

    // Task 4: Audit Cargo.toml files for forbidden `openssl` dependency.
    let (l4, r4) = run_task(
        r#"
def main():
    bad = []
    for p in search(paths="crates/*/Cargo.toml"):
        if "openssl" in read(p):
            bad.append(p)
    return bad
main()
"#,
    )?;
    assert_eq!(l4, 3);
    assert_eq!(r4, json!(["crates/b/Cargo.toml"]));

    // Task 5: Scan Rust files for `unwrap(` outside `#[cfg(test)]`.
    let (l5, r5) = run_task(
        r##"
def main():
    prod = []
    for p in search(paths="src/*.rs"):
        in_test = False
        for i, line in enumerate(read(p).split("\n")):
            if "#[cfg(test)]" in line:
                in_test = True
            if not in_test and "unwrap(" in line:
                prod.append("%s:%d" % (p, i + 1))
    return prod
main()
"##,
    )?;
    assert_eq!(l5, 4);
    assert_eq!(r5, json!(["src/lib.rs:7"]));
    Ok(())
}

fn second_five_tasks() -> Result<(), String> {
    // Task 6: Count lines per Rust source file and report max.
    let (l6, r6) = run_task(
        r#"
def main():
    sizes = {}
    for p in search(paths="src/*.rs"):
        sizes[p] = len(read(p).strip().split("\n"))
    return sizes
main()
"#,
    )?;
    assert_eq!(l6, 4);
    assert_eq!(
        r6,
        json!({"src/lib.rs": 8, "src/parse.rs": 9, "src/util.rs": 6})
    );

    // Task 7: Extract `pub fn` names across source files.
    let (l7, r7) = run_task(
        r#"
def main():
    fns = []
    for p in search(paths="src/*.rs"):
        for line in read(p).split("\n"):
            if line.startswith("pub fn "):
                name = line[len("pub fn "):].split("(")[0]
                fns.append(name)
    return sorted(fns)
main()
"#,
    )?;
    assert_eq!(l7, 4);
    assert_eq!(r7, json!(["alpha", "beta", "helper", "parse_header"]));

    // Task 8: Collect TODO comments with file and line numbers.
    let (l8, r8) = run_task(
        r#"
[{"path": h.path, "line": h.line, "text": h.text} for h in search(pattern="TODO")]
"#,
    )?;
    assert_eq!(l8, 1);
    assert_eq!(
        r8,
        json!([{"path": "src/util.rs", "line": 3, "text": "// TODO: bound retries"}])
    );

    // Task 9: Check KB status of every ID listed in checklist.txt.
    let (l9, r9) = run_task(
        r#"
def main():
    out = {}
    for cid in [l.strip() for l in read("checklist.txt").split("\n") if l.strip()]:
        for row in kb("status " + cid).split("\n"):
            if row.startswith("status:"):
                out[cid] = row.split(":", 1)[1].strip()
    return out
main()
"#,
    )?;
    assert_eq!(l9, 3);
    assert_eq!(r9, json!({"DEC-001": "accepted", "DEC-002": "open"}));

    // Task 10: Aggregate enum variants from `src/parse.rs`.
    let (l10, r10) = run_task(
        r#"
def main():
    variants = []
    in_enum = False
    for line in read("src/parse.rs").split("\n"):
        if line.startswith("pub enum "):
            in_enum = True
            continue
        if in_enum:
            if line.startswith("}"):
                in_enum = False
            elif line.strip().endswith(","):
                variants.append(line.strip().rstrip(","))
    return sorted(variants)
main()
"#,
    )?;
    assert_eq!(l10, 1);
    assert_eq!(r10, json!(["Empty", "TooLong"]));
    Ok(())
}

#[test]
fn forbidden_tools_return_clear_line_numbered_errors() {
    let forbidden = [
        ("edit", "x = 1\nedit('a.rs', before='a', after='b')"),
        ("run", "x = 1\nrun('ls')"),
        ("mail", "x = 1\nmail('main/c0', 'hi')"),
        ("publish", "x = 1\npublish('c1', 'route')"),
        ("report", "x = 1\nreport('bug')"),
        ("skill", "x = 1\nskill('rust')"),
        ("web", "x = 1\nweb('https://example.org')"),
        ("spawn", "x = 1\nspawn('child')"),
        ("ask", "x = 1\nask('ok?')"),
        ("commit", "x = 1\ncommit('msg', ['a.rs'])"),
        ("merge", "x = 1\nmerge('change:1')"),
        ("worktree", "x = 1\nworktree('wt')"),
        ("task", "x = 1\ntask(1)"),
        ("compose", "x = 1\ncompose('1+1')"),
    ];
    for (name, script) in forbidden {
        let out = eval_script(script, Bounds::default(), repo_stub);
        assert!(
            matches!(
                out,
                EvalOutcome::Error {
                    line: 2,
                    ref message,
                    ..
                } if message.contains("line 2:")
                    && message.contains(name)
                    && message.contains("not offered in compose")
                    && message.contains("next:")
            ),
            "forbidden tool `{name}` must report line 2 with actionable error, got {out:?}"
        );
    }
}
