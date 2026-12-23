//! References in instruction text (#749): the reader's corpus, and
//! `text.ref-undefined` and `text.path-missing` in a skill's inline
//! instructions, a skill's file, a profile's file and a gate's file.
use writfold_kb::defs::graph::{Graph, Handoff, NodeKind, Via};
use writfold_kb::defs::lint::files;
use writfold_kb::defs::md_refs::{Form, read};
use writfold_kb::defs::text_lint;
use writfold_kb::gate::def::Origin;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn forms(text: &str) -> Vec<(Form, String)> {
    read(text).into_iter().map(|f| (f.form, f.target)).collect()
}

fn skill(id: &str) -> (Form, String) {
    (Form::Skill, id.to_owned())
}

#[test]
fn a_span_that_is_one_of_the_forms_is_a_reference() {
    let got =
        forms("See `skill:a`, `agent:b`, `gate:c`, `deliver:d`, `flow:f.row` and `path:src/x.rs`.");
    let want = [
        skill("a"),
        (Form::Agent, "b".into()),
        (Form::Gate, "c".into()),
        (Form::Deliver, "d".into()),
        (Form::Flow, "f.row".into()),
        (Form::Path, "src/x.rs".into()),
    ];
    assert_eq!(got, want);
}

#[test]
fn a_span_with_more_text_or_nested_backticks_is_not() {
    assert!(forms("`skill:a and more`").is_empty());
    assert!(forms("`skill:`").is_empty());
    assert!(forms("`skill:a b`").is_empty());
    assert!(forms("`` `skill:a` ``").is_empty());
    assert_eq!(forms("`` skill:a ``"), [skill("a")]);
    assert!(forms("\\`skill:a\\`").is_empty());
}

#[test]
fn fenced_and_indented_blocks_are_not_read() {
    assert!(forms("```\n`skill:a`\n```\n").is_empty());
    assert!(forms("~~~sh\n`skill:a` [x](y.md)\n~~~\n").is_empty());
    assert!(forms("text\n\n    `skill:a`\n    [x](y.md)\n").is_empty());
    assert_eq!(forms("```\nx\n```\n`skill:a`\n"), [skill("a")]);
    // an indented line that continues a list item is read
    assert_eq!(forms("- item\n    `skill:a`\n"), [skill("a")]);
}

#[test]
fn links_inline_and_by_reference_with_relative_targets() {
    let got = forms(
        "[a](docs/a.md#top) and [b](b.md?x=1) and ![i](img/i.png \"title\")\n\n[ref]: ../c.md\n",
    );
    let links: Vec<&str> = got.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(links, ["docs/a.md", "b.md", "img/i.png", "../c.md"]);
    assert!(
        forms("[a](https://x.org/a) [b](/abs) [c](#frag) [d](mailto:x@y.z) <https://x.org>")
            .is_empty()
    );
}

#[test]
fn a_span_inside_a_link_and_a_link_in_a_list_are_both_read() {
    let got = forms("- see [`skill:a`](docs/a.md)\n- also [x](x.md)\n");
    assert_eq!(
        got,
        [
            skill("a"),
            (Form::Link, "docs/a.md".into()),
            (Form::Link, "x.md".into())
        ]
    );
}

fn put(dir: &Dir, path: &str, text: &str) -> TestResult {
    let at = dir.path().join(path);
    std::fs::create_dir_all(at.parent().ok_or("no parent")?)?;
    std::fs::write(at, text)?;
    Ok(())
}

fn skill_with(id: &str, instructions: &str) -> String {
    format!("schema = \"writfold-skill/1\"\nid = \"{id}\"\ninstructions = \"{instructions}\"\n")
}

fn warnings(d: &Dir, repo: bool) -> Vec<(String, String, String)> {
    let all = files(d.path(), Origin::Kb, "");
    let graph = Graph::build(&all, &Handoff::Absent);
    let found = text_lint::check(&all, &graph, repo);
    let mut out = Vec::new();
    for (_, r) in &found.reports {
        for x in &r.diagnostics {
            out.push((x.code.to_owned(), x.file.clone(), x.message.clone()));
        }
    }
    out
}

fn kb() -> Result<Dir, Box<dyn std::error::Error>> {
    let d = Dir::new("text-refs")?;
    put(
        &d,
        ".writfold/skills/diagrams.toml",
        &skill_with("diagrams", "Draw."),
    )?;
    put(
        &d,
        ".writfold/gates/unit.toml",
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n",
    )?;
    Ok(d)
}

#[test]
fn inline_instructions_name_undefined_things() -> TestResult {
    let d = kb()?;
    put(
        &d,
        ".writfold/skills/review.toml",
        &skill_with(
            "review",
            "Use `skill:diagram`, `skill:diagrams`, `gate:unit`, `gate:nope`, `deliver:pr-comment`, `agent:ghost`, `path:scripts/gone.sh` and `path:../out`.",
        ),
    )?;
    let got = warnings(&d, true);
    let msgs: Vec<&str> = got.iter().map(|(_, _, m)| m.as_str()).collect();
    assert_eq!(
        msgs,
        [
            "no skill diagram is defined",
            "no gate nope is defined",
            "no agent ghost is defined",
            "scripts/gone.sh does not exist",
            "../out leaves the root",
        ]
    );
    assert!(
        got.iter()
            .all(|(_, f, _)| f == ".writfold/skills/review.toml")
    );
    Ok(())
}

#[test]
fn a_skill_file_a_profile_file_and_a_gate_file_are_read_with_their_places() -> TestResult {
    let d = kb()?;
    put(
        &d,
        "docs/review.md",
        "# Review\n\nRun `gate:nope` then read [the guide](guide.md) and [more](../missing/m.md).\n",
    )?;
    put(&d, "docs/guide.md", "ok\n")?;
    put(
        &d,
        ".writfold/skills/review.toml",
        "schema = \"writfold-skill/1\"\nid = \"review\"\ninstructions_file = \"docs/review.md\"\n",
    )?;
    put(&d, "docs/agent.md", "Needs `skill:ghost`.\n")?;
    put(
        &d,
        ".writfold/agents/boss.toml",
        "schema = \"writfold-agent-profile/2\"\nid = \"boss\"\nmodel = \"m\"\ninstructions_file = \"docs/agent.md\"\n",
    )?;
    put(
        &d,
        ".writfold/gates/doc.toml",
        "schema = \"writfold-gate/1\"\nid = \"doc\"\nversion = 1\nclass = \"attested\"\nscope = [\"src/**\"]\ninstructions = \"doc/do.md\"\n",
    )?;
    put(&d, ".writfold/gates/doc/do.md", "Check `agent:nobody`.\n")?;
    let got = warnings(&d, true);
    let files: Vec<(&str, &str)> = got
        .iter()
        .map(|(c, f, _)| (c.as_str(), f.as_str()))
        .collect();
    assert!(
        files.contains(&("text.ref-undefined", "docs/review.md")),
        "{got:?}"
    );
    assert!(
        files.contains(&("text.path-missing", "docs/review.md")),
        "{got:?}"
    );
    assert!(
        files.contains(&("text.ref-undefined", "docs/agent.md")),
        "{got:?}"
    );
    assert!(
        files.contains(&("text.ref-undefined", ".writfold/gates/doc/do.md")),
        "{got:?}"
    );
    assert!(!got.iter().any(|(_, _, m)| m.contains("guide.md")));
    Ok(())
}

#[test]
fn a_kb_text_with_no_repository_does_not_name_what_a_repository_may_define() -> TestResult {
    let d = kb()?;
    put(
        &d,
        ".writfold/skills/review.toml",
        &skill_with(
            "review",
            "`skill:elsewhere` `gate:elsewhere` `deliver:nowhere`",
        ),
    )?;
    let got = warnings(&d, false);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].2.contains("deliver"), "{got:?}");
    assert_eq!(warnings(&d, true).len(), 3);
    Ok(())
}

#[test]
fn a_definition_that_did_not_parse_is_not_reported_again() -> TestResult {
    let d = kb()?;
    put(
        &d,
        ".writfold/skills/broken.toml",
        "schema = \"writfold-skill/1\"\nid = \n",
    )?;
    put(
        &d,
        ".writfold/skills/review.toml",
        &skill_with("review", "`skill:broken` `skill:other`"),
    )?;
    let got = warnings(&d, true);
    // `other` has no file, but a skill file did not parse, so no absence is claimed.
    assert!(got.is_empty(), "{got:?}");
    Ok(())
}

#[test]
fn text_references_are_edges_of_kind_text() -> TestResult {
    let d = kb()?;
    put(
        &d,
        ".writfold/skills/review.toml",
        &skill_with("review", "`skill:diagrams`"),
    )?;
    let all = files(d.path(), Origin::Kb, "");
    let g = Graph::build(&all, &Handoff::Absent);
    let to = g.find(NodeKind::Skill, "diagrams").ok_or("no node")?;
    let edge = g.named_by(to).next().ok_or("no edge")?;
    assert_eq!(edge.via, Via::Text);
    assert_eq!(g.nodes[edge.from].id, "review");
    Ok(())
}
