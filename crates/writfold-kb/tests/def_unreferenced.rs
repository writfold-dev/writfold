//! `def.unreferenced` and `called_by = "person"` (#747): a declared tool,
//! skill, agent profile, gate or delivery mode that no chain of names leads
//! to from a rule, a plan template, the run policy, `handoff.toml`, a route
//! or a definition a person calls; the note when a file did not parse; and
//! the agreement of the backward and the forward reading.
use writfold_kb::defs::graph::{Graph, Handoff, NodeKind};
use writfold_kb::defs::lint::{File, files};
use writfold_kb::defs::lint_unreferenced::check;
use writfold_kb::gate::def::Origin;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn put(dir: &Dir, path: &str, text: &str) -> TestResult {
    let at = dir.path().join(path);
    std::fs::create_dir_all(at.parent().ok_or("no parent")?)?;
    std::fs::write(at, text)?;
    Ok(())
}

fn gate(id: &str, extra: &str) -> String {
    format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\n{extra}version = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n"
    )
}

fn skill(id: &str, extra: &str) -> String {
    format!("schema = \"writfold-skill/1\"\nid = \"{id}\"\n{extra}instructions = \"x\"\n")
}

fn agent(id: &str, extra: &str) -> String {
    format!(
        "schema = \"writfold-agent-profile/2\"\nid = \"{id}\"\n{extra}model = \"m\"\ninstructions = \"x\"\n"
    )
}

fn tool(id: &str, extra: &str) -> String {
    format!("schema = \"writfold-tool/1\"\nid = \"{id}\"\n{extra}")
}

fn mode(id: &str, extra: &str) -> String {
    format!(
        "schema = \"writfold-delivery-mode/1\"\nmode = \"{id}\"\n{extra}checks = [\"paragraphs.bounded\"]\n"
    )
}

fn rule(require: &str) -> String {
    format!(
        "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [{require}]\naction = \"deny\"\n"
    )
}

fn judge(d: &Dir) -> (Vec<(String, String)>, Option<String>, Vec<File>) {
    let all = files(d.path(), Origin::Kb, "");
    let g = Graph::build(&all, &Handoff::Absent);
    let found = check(&all, &g);
    let named = (found.report.diagnostics.iter())
        .map(|x| (x.file.clone(), x.message.clone()))
        .collect();
    (named, found.note, all)
}

fn said(got: &[(String, String)], file: &str, message: &str) -> bool {
    got.iter().any(|(f, m)| f == file && m == message)
}

#[test]
fn each_of_the_five_kinds_is_reported_when_nothing_names_it() -> TestResult {
    let d = Dir::new("unref-kinds")?;
    put(&d, ".writfold/tools/lone.toml", &tool("lone", ""))?;
    put(&d, ".writfold/skills/lone.toml", &skill("lone", ""))?;
    put(&d, ".writfold/agents/lone.toml", &agent("lone", ""))?;
    put(&d, ".writfold/gates/lone.toml", &gate("lone", ""))?;
    put(&d, ".writfold/deliveries/lone.toml", &mode("lone", ""))?;
    let (got, note, _) = judge(&d);
    assert_eq!(got.len(), 5, "{got:?}");
    assert!(said(
        &got,
        ".writfold/tools/lone.toml",
        "tool lone is named by nothing"
    ));
    assert!(said(
        &got,
        ".writfold/skills/lone.toml",
        "skill lone is named by nothing"
    ));
    assert!(said(
        &got,
        ".writfold/agents/lone.toml",
        "agent profile lone is named by nothing"
    ));
    assert!(said(
        &got,
        ".writfold/gates/lone.toml",
        "gate lone is named by nothing"
    ));
    assert!(said(
        &got,
        ".writfold/deliveries/lone.toml",
        "delivery mode lone is named by nothing"
    ));
    assert_eq!(note, None);
    Ok(())
}

#[test]
fn what_a_starting_point_names_is_wired_and_the_built_in_modes_are_never_reported() -> TestResult {
    let d = Dir::new("unref-wired")?;
    put(
        &d,
        ".writfold/guards/r.toml",
        &rule(
            "\"gate:unit\", \"saw:skill:verify\", \"invocation.prepared:rev\", \"delivery.ready:review\"",
        ),
    )?;
    put(&d, ".writfold/gates/unit.toml", &gate("unit", ""))?;
    put(
        &d,
        ".writfold/skills/verify.toml",
        &skill("verify", "tools = [\"t\"]\n"),
    )?;
    put(&d, ".writfold/tools/t.toml", &tool("t", ""))?;
    put(&d, ".writfold/agents/rev.toml", &agent("rev", ""))?;
    put(&d, ".writfold/deliveries/review.toml", &mode("review", ""))?;
    let (got, _, _) = judge(&d);
    assert!(got.is_empty(), "{got:?}");
    Ok(())
}

#[test]
fn a_flow_row_that_requires_a_gate_wires_it() -> TestResult {
    let d = Dir::new("unref-flow")?;
    put(
        &d,
        ".writfold/flows/release.toml",
        "schema = \"writfold-flow/1\"\nid = \"release\"\n\n[[before]]\nid = \"health\"\ncommands = [\"git push\"]\nrequire = [\"gate:unit\"]\n",
    )?;
    put(&d, ".writfold/gates/unit.toml", &gate("unit", ""))?;
    put(&d, ".writfold/gates/other.toml", &gate("other", ""))?;
    let (got, _, _) = judge(&d);
    assert!(
        said(
            &got,
            ".writfold/gates/other.toml",
            "gate other is named by nothing"
        ),
        "{got:?}"
    );
    assert_eq!(got.len(), 1, "{got:?}");
    Ok(())
}

#[test]
fn a_chain_through_an_unreferenced_definition_is_reported_whole() -> TestResult {
    let d = Dir::new("unref-chain")?;
    put(
        &d,
        ".writfold/agents/ghost.toml",
        &agent("ghost", "skills = [\"s\"]\n"),
    )?;
    put(
        &d,
        ".writfold/skills/s.toml",
        &skill("s", "tools = [\"t\"]\nneeds = [\"g\"]\n"),
    )?;
    put(&d, ".writfold/tools/t.toml", &tool("t", ""))?;
    put(&d, ".writfold/gates/g.toml", &gate("g", ""))?;
    let (got, _, _) = judge(&d);
    assert_eq!(got.len(), 4, "{got:?}");
    Ok(())
}

#[test]
fn two_definitions_that_name_only_each_other_are_both_reported() -> TestResult {
    let d = Dir::new("unref-pair")?;
    put(
        &d,
        ".writfold/skills/a.toml",
        "schema = \"writfold-skill/1\"\nid = \"a\"\ninstructions = \"See `skill:b`.\"\n",
    )?;
    put(
        &d,
        ".writfold/skills/b.toml",
        "schema = \"writfold-skill/1\"\nid = \"b\"\ninstructions = \"See `skill:a`.\"\n",
    )?;
    let (got, _, _) = judge(&d);
    assert_eq!(got.len(), 2, "{got:?}");
    Ok(())
}

#[test]
fn text_naming_counts_when_the_namer_is_wired() -> TestResult {
    let d = Dir::new("unref-text")?;
    put(
        &d,
        ".writfold/skills/a.toml",
        "schema = \"writfold-skill/1\"\nid = \"a\"\ncalled_by = \"person\"\ninstructions = \"See `skill:b`.\"\n",
    )?;
    put(&d, ".writfold/skills/b.toml", &skill("b", ""))?;
    let (got, _, _) = judge(&d);
    assert!(got.is_empty(), "{got:?}");
    Ok(())
}

#[test]
fn called_by_person_is_accepted_in_the_five_schemas_and_any_other_value_is_refused() -> TestResult {
    let d = Dir::new("unref-called-by")?;
    let person = "called_by = \"person\"\n";
    put(&d, ".writfold/tools/t.toml", &tool("t", person))?;
    put(&d, ".writfold/skills/s.toml", &skill("s", person))?;
    put(&d, ".writfold/agents/a.toml", &agent("a", person))?;
    put(&d, ".writfold/gates/g.toml", &gate("g", person))?;
    put(&d, ".writfold/deliveries/m.toml", &mode("m", person))?;
    let (got, _, all) = judge(&d);
    assert!(got.is_empty(), "{got:?}");
    assert!(
        all.iter().all(|f| f.report.errors() == 0),
        "a schema refused the key"
    );
    put(
        &d,
        ".writfold/tools/bad.toml",
        &tool("bad", "called_by = \"robot\"\n"),
    )?;
    let all = files(d.path(), Origin::Kb, "");
    let bad = all.iter().find(|f| f.stem == "bad").ok_or("no file")?;
    assert!(
        bad.report
            .diagnostics
            .iter()
            .any(|x| x.code == "value.unknown")
    );
    Ok(())
}

#[test]
fn called_by_is_in_no_digest() -> TestResult {
    let d = Dir::new("unref-digest")?;
    put(&d, ".writfold/skills/s.toml", &skill("s", ""))?;
    put(
        &d,
        ".writfold/agents/a.toml",
        &agent("a", "skills = [\"s\"]\n"),
    )?;
    let before = writfold_kb::agents::inspect::table_at(d.path(), None);
    let a = writfold_kb::agents::inspect::decide(&before, "a").1;
    put(
        &d,
        ".writfold/skills/s.toml",
        &skill("s", "called_by = \"person\"\n"),
    )?;
    let after = writfold_kb::agents::inspect::table_at(d.path(), None);
    let b = writfold_kb::agents::inspect::decide(&after, "a").1;
    assert_eq!(a, b);
    Ok(())
}

#[test]
fn a_file_that_did_not_parse_gives_one_note_and_no_warning() -> TestResult {
    let d = Dir::new("unref-note")?;
    put(&d, ".writfold/tools/lone.toml", &tool("lone", ""))?;
    put(
        &d,
        ".writfold/gates/broken.toml",
        "schema = \"writfold-gate/1\"\nid = \n",
    )?;
    put(
        &d,
        ".writfold/skills/broken.toml",
        "schema = \"writfold-skill/1\"\nid = \n",
    )?;
    let (got, note, _) = judge(&d);
    assert!(got.is_empty(), "{got:?}");
    assert_eq!(
        note.as_deref(),
        Some("def.unreferenced not judged: 2 files did not parse")
    );
    Ok(())
}

#[test]
fn the_backward_reading_agrees_with_the_forward_reading() -> TestResult {
    let d = Dir::new("unref-agree")?;
    put(
        &d,
        ".writfold/guards/r.toml",
        &rule("\"gate:unit\", \"gates.met\", \"delivery.ready\""),
    )?;
    put(&d, ".writfold/gates/unit.toml", &gate("unit", ""))?;
    put(
        &d,
        ".writfold/skills/s.toml",
        &skill("s", "tools = [\"t\", \"zz\"]\n"),
    )?;
    put(&d, ".writfold/tools/t.toml", &tool("t", ""))?;
    let all = files(d.path(), Origin::Kb, "");
    let g = Graph::build(&all, &Handoff::Absent);
    for (i, n) in g.nodes.iter().enumerate() {
        for e in g.named_by(i) {
            // Every edge a definition is named by was written as its name,
            // or as a word that names its whole kind.
            assert!(
                e.whole || (e.want.0 == n.kind && e.want.1 == n.id),
                "{e:?} {n:?}"
            );
        }
    }
    for e in g.unresolved() {
        assert!(g.find(e.want.0, &e.want.1).is_none(), "{e:?}");
    }
    assert!(g.find(NodeKind::Tool, "zz").is_none());
    Ok(())
}
