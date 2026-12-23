//! The definition graph (#766): what names what, with where each name is
//! written, the words that name a whole kind, the files it could not read,
//! and a chain per reached definition that `walk::chain` accepts. The
//! graph agrees with `kb lint`'s forward checks on a fixture KB.
use writfold_kb::defs::graph::{Graph, Handoff, NodeKind};
use writfold_kb::defs::graph_reach::reach;
use writfold_kb::defs::lint::{File, files};
use writfold_kb::gate::def::Origin;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn put(dir: &Dir, path: &str, text: &str) -> TestResult {
    let at = dir.path().join(path);
    if let Some(parent) = at.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(at, text)?;
    Ok(())
}

fn gate(id: &str, subject: &str) -> String {
    let argv = match subject {
        "candidate" => "[\"sh\", \"-c\", \"true\", \"x\", \"{{candidate}}\"]",
        _ => "[\"true\"]",
    };
    let scope = match subject {
        "candidate" => "",
        _ => "scope = [\"src/**\"]\n",
    };
    format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 30\n{scope}subject = \"{subject}\"\n"
    )
}

fn rule(id: &str, require: &str, extra: &str) -> String {
    format!(
        "schema = \"writfold-guard-rule/1\"\nid = \"{id}\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [{require}]\naction = \"deny\"\n{extra}"
    )
}

fn skill(id: &str, extra: &str) -> String {
    format!("schema = \"writfold-skill/1\"\nid = \"{id}\"\n{extra}instructions = \"Do it.\"\n")
}

fn agent(id: &str, extra: &str) -> String {
    format!(
        "schema = \"writfold-agent-profile/2\"\nid = \"{id}\"\n{extra}model = \"m\"\ninstructions = \"Do it.\"\n"
    )
}

fn kb() -> Result<Dir, Box<dyn std::error::Error>> {
    let d = Dir::new("def-graph")?;
    put(
        &d,
        ".writfold/tools/git.diff.toml",
        "schema = \"writfold-tool/1\"\nid = \"git.diff\"\n",
    )?;
    put(
        &d,
        ".writfold/skills/verify-claims.toml",
        &skill("verify-claims", "tools = [\"git.diff\"]\n"),
    )?;
    put(
        &d,
        ".writfold/skills/verify-links.toml",
        &skill("verify-links", ""),
    )?;
    put(
        &d,
        ".writfold/skills/orphan.toml",
        &skill("orphan", "tools = [\"nowhere\"]\n"),
    )?;
    put(
        &d,
        ".writfold/agents/reviewer.toml",
        &agent("reviewer", "skills = [\"verify-claims\"]\n"),
    )?;
    put(&d, ".writfold/gates/unit.toml", &gate("unit", "repository"))?;
    put(&d, ".writfold/gates/lint.toml", &gate("lint", "repository"))?;
    put(&d, ".writfold/gates/cand.toml", &gate("cand", "candidate"))?;
    put(
        &d,
        ".writfold/gates/alone.toml",
        &gate("alone", "repository"),
    )?;
    put(
        &d,
        ".writfold/guards/commit.toml",
        &rule(
            "commit",
            "\"gates.met\", \"saw:skill:verify-*\", \"delivery.ready\"",
            "",
        ),
    )?;
    put(
        &d,
        ".writfold/guards/spawn.toml",
        &rule(
            "spawn",
            "\"invocation.prepared:reviewr\"",
            "spawns = [\"rev*\"]\n",
        ),
    )?;
    put(
        &d,
        ".writfold/runs.toml",
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gate:alone\"]\n",
    )?;
    Ok(d)
}

fn graph(d: &Dir, handoff: &Handoff) -> (Graph, Vec<File>) {
    let all = files(d.path(), Origin::Kb, "");
    let mut all = all;
    all.extend(writfold_kb::defs::lint_runs::file(d.path()));
    (Graph::build(&all, handoff), all)
}

fn idx(g: &Graph, kind: NodeKind, id: &str) -> usize {
    g.find(kind, id).unwrap_or(usize::MAX)
}

#[test]
fn whole_kind_words_are_edges() -> TestResult {
    let d = kb()?;
    let (g, _) = graph(&d, &Handoff::Absent);
    let commit = idx(&g, NodeKind::Rule, "commit");
    let to: Vec<&str> = (g.edges.iter())
        .filter(|e| e.from == commit && e.key == "require")
        .filter_map(|e| e.to)
        .map(|t| g.nodes[t].id.as_str())
        .collect();
    // gates.met: the repository gates only; delivery.ready: every mode.
    assert!(
        to.contains(&"unit") && to.contains(&"lint") && !to.contains(&"cand"),
        "{to:?}"
    );
    assert!(
        to.contains(&"pr-comment") && to.contains(&"slack-summary"),
        "{to:?}"
    );
    // saw:skill:verify-*: each skill it takes.
    assert!(
        to.contains(&"verify-claims") && to.contains(&"verify-links") && !to.contains(&"orphan")
    );
    assert!(
        (g.edges.iter())
            .filter(|e| e.from == commit)
            .all(|e| e.whole)
    );
    let spawn = idx(&g, NodeKind::Rule, "spawn");
    let to: Vec<&str> = g
        .edges
        .iter()
        .filter(|e| e.from == spawn && e.key == "spawns")
        .filter_map(|e| e.to)
        .map(|t| g.nodes[t].id.as_str())
        .collect();
    assert_eq!(to, ["reviewer"]);
    Ok(())
}

#[test]
fn an_undefined_name_is_an_edge_with_its_place() -> TestResult {
    let d = kb()?;
    let (g, _) = graph(&d, &Handoff::Absent);
    let bad: Vec<_> = g.unresolved().collect();
    let tool = bad
        .iter()
        .find(|e| e.want.1 == "nowhere")
        .ok_or("no edge")?;
    assert_eq!(tool.want.0, NodeKind::Tool);
    assert_eq!(tool.at.file, ".writfold/skills/orphan.toml");
    assert_eq!((tool.at.line, tool.at.col), (3, 10));
    let prepared = bad
        .iter()
        .find(|e| e.want.1 == "reviewr")
        .ok_or("no edge")?;
    assert_eq!(prepared.want.0, NodeKind::Agent);
    Ok(())
}

#[test]
fn reached_definitions_have_chains_walk_accepts() -> TestResult {
    let d = kb()?;
    put(
        &d,
        ".writfold/handoff.toml",
        "schema = \"writfold-handoff/1\"\nrequired = [\"lint\"]\n",
    )?;
    let text = std::fs::read_to_string(d.path().join(".writfold/handoff.toml"))?;
    let (g, _) = graph(&d, &Handoff::Text(text));
    let found = g.reached();
    let pairs = g.pairs();
    let mut reached = Vec::new();
    for (i, r) in found.iter().enumerate() {
        if let Some(r) = r {
            assert!(writfold_core::walk::chain(&pairs, r.start, &r.path, i));
            reached.push(g.nodes[i].id.as_str());
        }
    }
    assert!(
        reached.contains(&"alone") && reached.contains(&"lint") && reached.contains(&"git.diff")
    );
    // `reviewer` is named by a spawns pattern; nothing names `orphan`.
    assert!(reached.contains(&"reviewer"));
    assert!(!reached.contains(&"orphan"));
    assert!(g.whole(), "{:?}", g.unread);
    Ok(())
}

#[test]
fn a_file_that_did_not_parse_is_unread_and_the_graph_says_so() -> TestResult {
    let d = kb()?;
    put(
        &d,
        ".writfold/gates/broken.toml",
        "schema = \"writfold-gate/1\"\nid = \n",
    )?;
    let (g, _) = graph(&d, &Handoff::Unreadable);
    assert!(!g.whole());
    assert!(
        g.unread.contains(&".writfold/gates/broken.toml".to_owned()),
        "{:?}",
        g.unread
    );
    assert!(g.unread.contains(&".writfold/handoff.toml".to_owned()));
    Ok(())
}

#[test]
fn the_graph_finds_every_undefined_name_lint_reports() -> TestResult {
    let d = kb()?;
    put(
        &d,
        ".writfold/agents/writer.toml",
        &agent("writer", "skills = [\"ghost\"]\nneeds = [\"nogate\"]\n"),
    )?;
    let (g, all) = graph(&d, &Handoff::Absent);
    let report = writfold_kb::defs::lint_refs::check(&all, false);
    let mut seen = 0;
    for diag in report
        .diagnostics
        .iter()
        .filter(|d| d.code == "ref.undefined")
    {
        let line = diag.at.map_or(0, |a| a.line);
        let hit = g
            .unresolved()
            .any(|e| e.at.file == diag.file && e.at.line == line);
        assert!(hit, "{} line {line} is not an unresolved edge", diag.file);
        seen += 1;
    }
    assert!(seen >= 2, "{seen}");
    Ok(())
}

/// A small deterministic generator for graphs.
fn next(seed: &mut u64) -> usize {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    usize::try_from(*seed >> 33).unwrap_or(0)
}

#[test]
fn reachability_agrees_with_a_reference_search_on_generated_graphs() {
    let mut seed = 7u64;
    for _ in 0..300 {
        let n = 1 + next(&mut seed) % 9;
        let edges: Vec<(usize, usize)> = (0..next(&mut seed) % 20)
            .map(|_| (next(&mut seed) % n, next(&mut seed) % n))
            .collect();
        let starts: Vec<usize> = (0..next(&mut seed) % 3)
            .map(|_| next(&mut seed) % n)
            .collect();
        // Reference: repeat until nothing is added.
        let mut want = vec![false; n];
        for &s in &starts {
            want[s] = true;
        }
        loop {
            let before = want.clone();
            for &(a, b) in &edges {
                if want[a] {
                    want[b] = true;
                }
            }
            if before == want {
                break;
            }
        }
        let got = reach(n, &edges, &starts);
        for i in 0..n {
            assert_eq!(got[i].is_some(), want[i], "{edges:?} {starts:?} node {i}");
            if let Some(r) = &got[i] {
                assert!(starts.contains(&r.start));
                assert!(writfold_core::walk::chain(&edges, r.start, &r.path, i));
            }
        }
    }
}
