//! `kb lint`'s reference faults (`ref.undefined`, `ref.wrong-kind`,
//! `ref.cycle`, `file.twice`) on one fixture KB and repository, compared
//! with a golden file. Answered from the definition graph (#766); the
//! golden file is what they were before, so the output is byte for byte
//! the same. Regenerate with `UPDATE_GOLDEN=1`.
use writfold_kb::defs::lint::files;
use writfold_kb::gate::def::Origin;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn put(dir: &Dir, path: &str, text: &str) -> TestResult {
    let at = dir.path().join(path);
    std::fs::create_dir_all(at.parent().ok_or("no parent")?)?;
    std::fs::write(at, text)?;
    Ok(())
}

fn gate(id: &str, candidate: bool, extra: &str) -> String {
    let (argv, scope) = match candidate {
        true => (
            "[\"sh\", \"-c\", \"true\", \"x\", \"{{candidate}}\"]",
            "subject = \"candidate\"\n",
        ),
        false => ("[\"true\"]", "scope = [\"src/**\"]\n"),
    };
    format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 30\n{scope}{extra}"
    )
}

fn plan(name: &str, steps: &[&str]) -> String {
    let list: Vec<String> = steps.iter().map(|s| format!("  \"{s}\",\n")).collect();
    format!(
        "schema = \"writfold-plan/1\"\nname = \"{name}\"\nsteps = [\n{}]\n",
        list.concat()
    )
}

fn rule(id: &str, require: &str) -> String {
    format!(
        "schema = \"writfold-guard-rule/1\"\nid = \"{id}\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [{require}]\naction = \"deny\"\n"
    )
}

fn def(schema: &str, id: &str, extra: &str) -> String {
    format!("schema = \"{schema}\"\nid = \"{id}\"\n{extra}")
}

fn fixture() -> Result<(Dir, Dir), Box<dyn std::error::Error>> {
    let (kb, repo) = (Dir::new("golden-kb")?, Dir::new("golden-repo")?);
    put(&kb, ".writfold/gates/unit.toml", &gate("unit", false, ""))?;
    put(&kb, ".writfold/gates/cand.toml", &gate("cand", true, ""))?;
    put(
        &kb,
        ".writfold/gates/broken.toml",
        "schema = \"writfold-gate/1\"\nid = \n",
    )?;
    let steps = [
        "a: unit nope cand broken deliver:ghost",
        "b: use=missing",
        "c: use=loop-b",
    ];
    put(&kb, ".writfold/plans/main.toml", &plan("main", &steps))?;
    put(
        &kb,
        ".writfold/plans/loop-a.toml",
        &plan("loop-a", &["x: use=loop-b"]),
    )?;
    put(
        &kb,
        ".writfold/plans/loop-b.toml",
        &plan("loop-b", &["y: use=loop-a"]),
    )?;
    put(
        &kb,
        ".writfold/plans/required.toml",
        "schema = \"writfold-plan-required/1\"\nstart = [\"main\", \"gone\"]\n",
    )?;
    put(
        &kb,
        ".writfold/guards/r1.toml",
        &rule(
            "r1",
            "\"gate:unit\", \"gate:nope\", \"gate:cand\", \"gate:unti\"",
        ),
    )?;
    definitions(&kb)?;
    put(&repo, ".writfold/gates/unit.toml", &gate("unit", false, ""))?;
    put(&repo, ".writfold/gates/rg.toml", &gate("rg", false, ""))?;
    put(
        &repo,
        ".writfold/guards/r2.toml",
        &rule("r2", "\"gate:rg\", \"gate:absent\""),
    )?;
    put(
        &repo,
        ".writfold/skills/s1.toml",
        &def("writfold-skill/1", "s1", "instructions = \"x\"\n"),
    )?;
    Ok((kb, repo))
}

fn definitions(kb: &Dir) -> TestResult {
    put(
        kb,
        ".writfold/tools/t1.toml",
        &def("writfold-tool/1", "t1", ""),
    )?;
    put(
        kb,
        ".writfold/skills/s1.toml",
        &def(
            "writfold-skill/1",
            "s1",
            "tools = [\"t1\", \"t2\"]\nneeds = [\"unit\", \"nogate\"]\nplan = \"main\"\ninstructions = \"x\"\n",
        ),
    )?;
    put(
        kb,
        ".writfold/skills/s2.toml",
        &def(
            "writfold-skill/1",
            "s2",
            "tools = [\"s1\"]\nplan = \"nowhere\"\ninstructions = \"x\"\n",
        ),
    )?;
    put(
        kb,
        ".writfold/agents/a1.toml",
        &def(
            "writfold-agent-profile/2",
            "a1",
            "skills = [\"s1\", \"zz\", \"t1\"]\ntools = [\"t1\"]\nmodel = \"m\"\ninstructions = \"x\"\n",
        ),
    )?;
    put(
        kb,
        ".writfold/gates/review.toml",
        &format!(
            "{}evidence_from = [\"errors: agent:ghost\"]\n",
            "schema = \"writfold-gate/1\"\nid = \"review\"\nversion = 1\nclass = \"checklist\"\nscope = [\"src/**\"]\nitems = [\"errors: errors are handled\"]\n"
        ),
    )?;
    Ok(())
}

fn render(report: &writfold_core::diag::Report) -> String {
    let mut out = String::new();
    for d in &report.diagnostics {
        out.push_str(&format!("{d:?}\n"));
    }
    out
}

fn compare(name: &str, got: &str) -> TestResult {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, got)?;
    }
    let want = std::fs::read_to_string(&path)?;
    assert_eq!(got, want, "{name} differs; UPDATE_GOLDEN=1 rewrites it");
    Ok(())
}

#[test]
fn reference_faults_with_a_repository_in_view() -> TestResult {
    let (kb, repo) = fixture()?;
    let mut all = files(kb.path(), Origin::Kb, "");
    all.extend(files(repo.path(), Origin::Repo, "code:"));
    let report = writfold_kb::defs::lint_refs::check(&all, true);
    compare("lint_refs_repo.txt", &render(&report))
}

#[test]
fn reference_faults_without_a_repository() -> TestResult {
    let (kb, _) = fixture()?;
    let all = files(kb.path(), Origin::Kb, "");
    let report = writfold_kb::defs::lint_refs::check(&all, false);
    compare("lint_refs_kb.txt", &render(&report))
}
