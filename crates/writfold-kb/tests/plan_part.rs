//! #1812: a `plan set` or `plan use` stopped between files leaves a plan part
//! (a pin whose `covers` splices are not all on disk). No part reads as a
//! whole plan in `plan status`, `brief`, `plan advance`, `plan skip`,
//! unrelated `plan use`, or `kb lint --records`; retrying the same command
//! heals it.
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::plan::PlanVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn run_verb(w: &World, verb: Verb) -> TestResult<(String, u8)> {
    let mut req = w.request(verb);
    req.now = Some(NOW);
    w.run(&req)
}

fn plan_set(w: &World, name: &str) -> writfold_kb::error::Result<writfold_kb::emit::Output> {
    let mut req = w.request(Verb::Plan(PlanVerb::Set {
        template: Some(name.into()),
        from: None,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    }));
    req.now = Some(NOW);
    writfold_kb::run(&req)
}

fn plan_use(w: &World, name: &str) -> writfold_kb::error::Result<writfold_kb::emit::Output> {
    let mut req = w.request(Verb::Plan(PlanVerb::Use {
        template: name.into(),
        again: false,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    }));
    req.now = Some(NOW);
    writfold_kb::run(&req)
}

/// Ordered list of files created under `runs/<RUN>/{policy,plan}` in the exact
/// order the write protocol publishes them: pin, template snapshots, splices.
fn plan_files_in_write_order(kb: &Path) -> TestResult<Vec<PathBuf>> {
    let run_dir = kb.join(format!("runs/{RUN}"));
    let mut out = Vec::new();
    for rel in ["policy", "plan/templates", "plan"] {
        let dir = run_dir.join(rel);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for n in names {
            out.push(PathBuf::from(format!("runs/{RUN}/{rel}/{n}")));
        }
    }
    Ok(out)
}

fn assert_part_refused_everywhere(w: &World, missing_splices: &[&str]) -> TestResult {
    // plan status
    let (st, exit) = run_verb(
        w,
        Verb::Plan(PlanVerb::Status {
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            gates: false,
        }),
    )?;
    assert_eq!(exit, 2, "plan status should flag plan-part:\n{st}");
    assert!(st.contains("coverage=partial"), "{st}");
    assert!(st.contains("reason=plan-part"), "{st}");
    assert!(st.contains("next:"), "{st}");
    for m in missing_splices {
        assert!(st.contains(m), "missing {m} in plan status:\n{st}");
    }
    // brief
    let (br, bexit) = run_verb(
        w,
        Verb::Brief {
            project: None,
            all: true,
        },
    )?;
    assert_eq!(bexit, 2, "brief should flag plan-part:\n{br}");
    assert!(
        br.contains("coverage=partial") && br.contains("reason=plan-part"),
        "{br}"
    );
    for m in missing_splices {
        assert!(br.contains(m), "missing {m} in brief:\n{br}");
    }
    // plan advance & plan skip & unrelated plan use are refused
    let adv = writfold_kb::run(&w.request(Verb::Plan(PlanVerb::Advance {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    })));
    assert!(adv.is_err_and(|e| e.to_string().contains("plan-part")));
    let skip = writfold_kb::run(&w.request(Verb::Plan(PlanVerb::Skip {
        reason: "skip".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    })));
    assert!(skip.is_err_and(|e| e.to_string().contains("plan-part")));
    assert!(plan_use(w, "other").is_err_and(|e| e.to_string().contains("plan-part")));
    // kb lint --records reports it
    let mut lint_req = w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: true,
        rename: None,
    });
    lint_req.now = Some(NOW);
    let lint_out = writfold_kb::run(&lint_req)?;
    assert_eq!(
        lint_out.exit, 2,
        "kb lint --records should fail on plan-part:\n{}",
        lint_out.text
    );
    let msgs: String = lint_out
        .shown
        .iter()
        .flat_map(|r| r.diagnostics.iter())
        .map(|d| d.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(msgs.contains("plan-part"), "{msgs}");
    for m in missing_splices {
        assert!(msgs.contains(m), "missing {m} in lint:\n{msgs}");
    }
    Ok(())
}

fn setup_required_templates(kb: &Path) -> TestResult {
    for t in ["research", "work", "reflect", "other"] {
        put(
            &kb.join(format!(".writfold/plans/{t}.toml")),
            &format!(
                "schema = \"writfold-plan/1\"\nname = \"{t}\"\ndescription = \"{t}\"\nsteps = [\"{t}:\"]\n"
            ),
        )?;
    }
    put(
        &kb.join(".writfold/plans/required.toml"),
        "schema = \"writfold-plan-required/1\"\nstart = [\"research\"]\nend = [\"reflect\"]\nunskippable = [\"research\", \"reflect\"]\n",
    )?;
    Ok(())
}

#[test]
fn plan_set_stopped_after_each_file_never_reads_whole_and_heals() -> TestResult {
    let full = world(&[])?;
    setup_required_templates(&full.kb)?;
    assert_eq!(plan_set(&full, "work")?.exit, 0);
    let created = plan_files_in_write_order(&full.kb)?;
    // 1 pin + 3 snapshots + 3 splices = 7 files.
    assert_eq!(created.len(), 7, "{created:?}");
    let all_splices = [
        "splice-research.1.json",
        "splice-work.2.json",
        "splice-reflect.3.json",
    ];
    for keep in 1..created.len() {
        let w = world(&[])?;
        setup_required_templates(&w.kb)?;
        for rel in &created[..keep] {
            let dst = w.kb.join(rel);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::copy(full.kb.join(rel), dst)?;
        }
        let missing: Vec<&str> = all_splices
            .iter()
            .copied()
            .filter(|s| !w.kb.join(format!("runs/{RUN}/plan/{s}")).is_file())
            .collect();
        assert!(!missing.is_empty(), "keep={keep}");
        assert_part_refused_everywhere(&w, &missing)?;
        // Setting another template on a part is refused.
        assert!(plan_set(&w, "other").is_err());
        // Healing with the same `plan set work` succeeds and yields a whole plan.
        assert_eq!(plan_set(&w, "work")?.exit, 0);
        let (st, exit) = run_verb(
            &w,
            Verb::Plan(PlanVerb::Status {
                run: Some(RUN.into()),
                repo: Some(w.code.clone()),
                gates: false,
            }),
        )?;
        assert_eq!(exit, 0, "after heal keep={keep}:\n{st}");
        assert!(
            st.contains("coverage=complete") && !st.contains("plan-part"),
            "{st}"
        );
        assert!(
            st.contains("research#1/research")
                && st.contains("work#2/work")
                && st.contains("reflect#3/reflect"),
            "{st}"
        );
        let (lint, lexit) = run_verb(
            &w,
            Verb::Lint {
                paths: Vec::new(),
                repo: None,
                deny_warnings: false,
                records: true,
                rename: None,
            },
        )?;
        assert_eq!(lexit, 0, "lint after heal keep={keep}:\n{lint}");
    }
    Ok(())
}

fn setup_include_templates(kb: &Path) -> TestResult {
    put(
        &kb.join(".writfold/plans/base.toml"),
        "schema = \"writfold-plan/1\"\nname = \"base\"\nsteps = [\"start:\"]\n",
    )?;
    put(
        &kb.join(".writfold/plans/inc.toml"),
        "schema = \"writfold-plan/1\"\nname = \"inc\"\nsteps = [\"inner:\"]\n",
    )?;
    put(
        &kb.join(".writfold/plans/extra.toml"),
        "schema = \"writfold-plan/1\"\nname = \"extra\"\nsteps = [\"wrap: use=inc\"]\n",
    )?;
    put(
        &kb.join(".writfold/plans/other.toml"),
        "schema = \"writfold-plan/1\"\nname = \"other\"\nsteps = [\"other:\"]\n",
    )?;
    Ok(())
}

#[test]
fn plan_use_with_includes_stopped_after_each_file_never_reads_whole_and_heals() -> TestResult {
    let full = world(&[])?;
    setup_include_templates(&full.kb)?;
    assert_eq!(plan_set(&full, "base")?.exit, 0);
    let before = plan_files_in_write_order(&full.kb)?;
    assert_eq!(plan_use(&full, "extra")?.exit, 0);
    let after = plan_files_in_write_order(&full.kb)?;
    let added: Vec<PathBuf> = after.into_iter().filter(|p| !before.contains(p)).collect();
    // 1 pin + 2 snapshots (extra, inc) + 1 splice = 4 files.
    assert_eq!(added.len(), 4, "{added:?}");
    let splice_name = added
        .last()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .ok_or("splice name")?;
    for keep in 1..added.len() {
        let w = world(&[])?;
        setup_include_templates(&w.kb)?;
        assert_eq!(plan_set(&w, "base")?.exit, 0);
        for rel in &added[..keep] {
            let dst = w.kb.join(rel);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::copy(full.kb.join(rel), dst)?;
        }
        assert_part_refused_everywhere(&w, &[splice_name])?;
        assert_eq!(plan_use(&w, "extra")?.exit, 0);
        let (st, exit) = run_verb(
            &w,
            Verb::Plan(PlanVerb::Status {
                run: Some(RUN.into()),
                repo: Some(w.code.clone()),
                gates: false,
            }),
        )?;
        assert_eq!(exit, 0, "after heal keep={keep}:\n{st}");
        assert!(
            st.contains("coverage=complete") && st.contains("inc#1/inner"),
            "{st}"
        );
    }
    Ok(())
}
