//! #376: actual local objects, private KB records and commands, not a mock verdict.
#[path = "handoff_receive/faults.rs"]
mod faults;
#[path = "guard_status/helpers.rs"]
mod helpers;
mod support;

use helpers::{RUN, UNIT, put};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use support::{TestResult, World, git, world};
use writfold_kb::gate::receipt;
use writfold_kb::handoff::receive::Receive;
use writfold_kb::{Request, Verb};

const MAIN: &str = "refs/heads/main";

fn gate(id: &str, script: &str) -> String {
    UNIT.replace("\"unit\"", &format!("\"{id}\""))
        .replace("[\"true\"]", &format!(r#"["sh", "-c", "{script}"]"#))
}

fn setup(ids: &[&str]) -> TestResult<World> {
    let w = world(&[])?;
    helpers::current(&w)?;
    put(
        &w.code.join(".writfold/handoff.toml"),
        &format!("schema = \"writfold-handoff/1\"\nrequired = {ids:?}\n"),
    )?;
    put(
        &w.code.join(".writfold/gates/unit.toml"),
        &gate("unit", &format!("pwd > {}/ran", w.base.display())),
    )?;
    Ok(w)
}

fn commit(code: &Path) -> TestResult<String> {
    git(code, &["add", "-A"])?;
    git(code, &["commit", "-qm", "fixture", "--allow-empty"])?;
    git(code, &["rev-parse", "HEAD"])
}

fn update(w: &World) -> TestResult<Receive> {
    let old = commit(&w.code)?;
    git(&w.code, &["checkout", "-qb", "candidate"])?;
    let candidate = commit(&w.code)?;
    Ok(Receive {
        protected: MAIN.into(),
        old,
        candidate,
        repo: Some(w.code.clone()),
        project: None,
        objects: None,
        base: None,
    })
}

fn request(w: &World, r: &Receive) -> Request {
    w.request(Verb::HandoffReceive(r.clone()))
}

fn runs(kb: &Path) -> TestResult<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for entry in fs::read_dir(kb.join("runs"))? {
        let entry = entry?;
        if entry.file_name() != RUN {
            dirs.push(entry.path());
        }
    }
    Ok(dirs)
}

fn refused(w: &World, r: &Receive) -> TestResult<String> {
    let err = writfold_kb::run(&request(w, r))
        .err()
        .ok_or("judged invalid update")?;
    assert_eq!(err.exit_code(), 3, "{r:?}: {err}");
    assert!(runs(&w.kb)?.is_empty(), "opened a run: {r:?}");
    assert!(!w.base.join("ran").exists(), "executed gate: {r:?}");
    Ok(err.to_string())
}

#[test]
fn exact_protected_update_or_no_execution_and_no_run() -> TestResult {
    let w = setup(&["unit"])?;
    let r = update(&w)?;
    git(&w.code, &["tag", "alias", MAIN])?;
    git(&w.code, &["symbolic-ref", "refs/heads/indirect", MAIN])?;
    git(&w.code, &["tag", "-am", "tagged", "tagged", "HEAD"])?;
    for protected in [
        "main",
        "HEAD",
        "refs/heads/missing",
        "refs/heads/main^0",
        "refs/heads/main@{0}",
        "refs/heads/*",
        "refs/heads/indirect",
        "refs/tags/tagged",
    ] {
        refused(
            &w,
            &Receive {
                protected: protected.into(),
                ..r.clone()
            },
        )?;
    }
    let zeros = "0".repeat(40);
    for old in [&zeros, &r.candidate, "HEAD", "alias"] {
        refused(
            &w,
            &Receive {
                old: old.into(),
                ..r.clone()
            },
        )?;
    }
    let tree = git(&w.code, &["rev-parse", "HEAD^{tree}"])?;
    let tag = git(&w.code, &["rev-parse", "refs/tags/tagged"])?;
    for candidate in [
        &zeros,
        &tree,
        &tag,
        &"f".repeat(40),
        &"a".repeat(64),
        &r.old,
        "alias",
        MAIN,
        "HEAD",
        "HEAD~1",
        "1234",
    ] {
        let why = refused(
            &w,
            &Receive {
                candidate: candidate.into(),
                ..r.clone()
            },
        )?;
        if candidate == r.old {
            assert!(why.contains("received=no: policy is the candidate"));
        }
    }
    for project in ["..", ".", "/tmp/out", "a/b", "../outside", ".git", ""] {
        refused(
            &w,
            &Receive {
                project: Some(project.into()),
                ..r.clone()
            },
        )?;
    }
    Ok(())
}

#[test]
fn the_whole_policy_binds_before_any_gate_without_fallbacks() -> TestResult {
    for case in [
        "missing",
        "malformed",
        "input",
        "symlink",
        "attested",
        "premise",
        "input-link",
        "workdir",
    ] {
        let w = setup(&["unit", "other"])?;
        let path = w.code.join(".writfold/gates/other.toml");
        let other = gate("other", "true");
        helpers::definition(&w, "other", &other)?;
        match case {
            "missing" => (),
            "malformed" => put(&path, "schema = 0")?,
            "input" => put(&path, &format!("{other}inputs = [\"missing\"]\n"))?,
            "symlink" => symlink("unit.toml", &path)?,
            "premise" => put(&path, &format!("{other}premises = [\"MISSING-99\"]\n"))?,
            "input-link" => {
                put(&path, &format!("{other}inputs = [\"nested/file\"]\n"))?;
                put(&w.base.join("file"), "outside")?;
                symlink(&w.base, w.code.join(".writfold/gates/nested"))?;
            }
            "attested" => put(&path, &helpers::REVIEW.replace("review", "other"))?,
            _ => put(&path, &format!("{other}workdir = \"outside\"\n"))?,
        }
        let mut r = update(&w)?;
        if case == "symlink" {
            fs::remove_file(&path)?;
        }
        put(&path, &other)?;
        put(&w.code.join(".writfold/gates/missing"), "candidate")?;
        symlink(&w.base, w.code.join("outside"))?;
        r.candidate = commit(&w.code)?;
        let why = refused(&w, &r)?;
        assert!(
            why.contains(if matches!(case, "symlink" | "input-link") {
                "symlink"
            } else {
                "other"
            }),
            "{case}: {why}"
        );
    }
    Ok(())
}

#[test]
fn each_gate_sees_the_original_policy_not_candidate_or_prior_gate_files() -> TestResult {
    let w = setup(&["unit", "other"])?;
    let dir = w.code.join(".writfold/gates");
    let first = "cd .writfold/gates && test ! -e added && echo pass > config && echo 'exit 0' > test.sh && echo bogus > other.toml";
    put(&dir.join("unit.toml"), &gate("unit", first))?;
    let other = UNIT
        .replace("unit", "other")
        .replace("[\"true\"]", r#"["sh", "{gate}/test.sh"]"#);
    put(
        &dir.join("other.toml"),
        &format!("{other}inputs = [\"config\"]\n"),
    )?;
    put(&dir.join("config"), "fail\n")?;
    let marker = w.base.join("observed");
    put(
        &dir.join("test.sh"),
        &format!(
            "cat .writfold/gates/config > {}\ngrep -q pass .writfold/gates/config\n",
            marker.display()
        ),
    )?;
    let mut r = update(&w)?;
    helpers::definition(&w, "other", &gate("other", "true"))?;
    put(&dir.join("config"), "pass\n")?;
    put(&dir.join("added"), "extra")?;
    put(&dir.join("other.toml"), &gate("other", "true"))?;
    put(
        &w.code.join(".gitattributes"),
        ".writfold/gates/config text eol=crlf\n",
    )?;
    r.candidate = commit(&w.code)?;
    let (text, exit) = w.run(&request(&w, &r))?;
    assert_eq!(exit, 2, "{text}");
    assert_eq!(fs::read_to_string(marker)?, "fail\n");
    assert!(
        text.contains("unit [accepted]") && text.contains("other [refused] not-passed"),
        "{text}"
    );
    assert!(text.contains("handoff=refused received=no"), "{text}");
    assert_eq!(git(&w.code, &["rev-parse", MAIN])?, r.old);
    Ok(())
}

#[test]
fn disposable_checkout_replaces_even_a_dangling_link_and_keeps_new_run_isolated() -> TestResult {
    let w = setup(&["unit", "other"])?;
    let pointer = w.kb.join(".git/writfold/current-run");
    let first = format!(
        "pwd > {}/ran && echo {RUN} > {}",
        w.base.display(),
        pointer.display()
    );
    put(
        &w.code.join(".writfold/gates/unit.toml"),
        &gate("unit", &first),
    )?;
    put(
        &w.code.join(".writfold/gates/other.toml"),
        &gate("other", "test -f .writfold/handoff.toml"),
    )?;
    let mut r = update(&w)?;
    fs::remove_dir_all(w.code.join(".writfold"))?;
    let outside = w.base.join("not-created");
    symlink(&outside, w.code.join(".writfold"))?;
    r.candidate = commit(&w.code)?;
    let mut req = request(&w, &r);
    req.json = true;
    let out = writfold_kb::run(&req)?;
    assert_eq!(out.exit, 0, "{}", out.text);
    let answer: serde_json::Value = serde_json::from_str(&out.text)?;
    assert_eq!(answer["trailer"]["received"], "yes");
    assert_eq!(
        answer["trailer"]["origins"],
        serde_json::json!({"required":"approved", "definitions":"approved", "procedure":"own", "evidence":"own"})
    );
    assert!(!outside.exists());
    assert_eq!(fs::read_to_string(pointer)?.trim(), RUN);
    let fresh = runs(&w.kb)?;
    assert_eq!(fresh.len(), 1);
    let run = fresh.first().ok_or("missing run")?;
    let id = run.file_name().ok_or("run")?.to_str().ok_or("id")?;
    assert!(out.text.contains(id));
    let receipts = fs::read_dir(run.join("gates"))?.collect::<Result<Vec<_>, _>>()?;
    assert_eq!(receipts.len(), 2);
    for entry in receipts {
        let name = entry.file_name();
        let parsed = receipt::parse(
            &fs::read_to_string(entry.path())?,
            id,
            name.to_str().ok_or("name")?,
        )?;
        assert_eq!(parsed.commit, r.candidate);
        assert_eq!(parsed.run, id);
    }
    let top = fs::read_to_string(w.base.join("ran"))?;
    assert!(!Path::new(top.trim()).parent().ok_or("scratch")?.exists());
    Ok(())
}

#[test]
fn protected_and_candidate_pins_use_the_receivers_object_format() -> TestResult {
    let w = setup(&["unit"])?;
    let code = w.base.join("sha256");
    fs::create_dir(&code)?;
    git(&code, &["init", "-q", "--object-format=sha256"])?;
    fs::rename(w.code.join(".writfold"), code.join(".writfold"))?;
    let old = commit(&code)?;
    git(&code, &["checkout", "-qb", "new"])?;
    let candidate = commit(&code)?;
    let mut r = Receive {
        protected: MAIN.into(),
        old,
        candidate: candidate.chars().take(40).collect(),
        repo: Some(code),
        project: None,
        objects: None,
        base: None,
    };
    refused(&w, &r)?;
    r.candidate = candidate;
    let (text, exit) = w.run(&request(&w, &r))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains(&r.old) && text.contains(&r.candidate));
    Ok(())
}

#[test]
fn the_receivers_base_is_handed_to_the_gates_that_declare_one_and_recorded() -> TestResult {
    let w = setup(&["unit"])?;
    let script = format!("echo $0 > {}/base", w.base.display());
    put(
        &w.code.join(".writfold/gates/unit.toml"),
        &UNIT
            .replace("version = 1\n", "version = 1\nbase = \"refs/heads/main\"\n")
            .replace(
                "[\"true\"]",
                &format!(r#"["sh", "-c", "{script}", "{{base}}"]"#),
            ),
    )?;
    let r = update(&w)?;
    let r = Receive {
        base: Some(r.old.clone()),
        ..r
    };
    let out = writfold_kb::run(&request(&w, &r))?;
    assert!(out.text.contains("received=yes"), "{}", out.text);
    assert!(
        out.text
            .contains(&format!("base: {}@{}", r.old, &r.old[..12])),
        "{}",
        out.text
    );
    let ran = fs::read_to_string(w.base.join("base"))?;
    assert_eq!(
        ran.trim(),
        r.old,
        "the command was handed the receiver's base"
    );
    Ok(())
}

/// #1215: `handoff receive` is not given what a gate is about, so it does
/// not run such a gate and the update is not accepted, though every other
/// required gate passed.
#[test]
fn a_required_gate_about_something_named_is_not_run_and_not_accepted() -> TestResult {
    let w = setup(&["unit", "other"])?;
    for about in ["about = [\"pr\"]", "about_files = [\"pr\"]"] {
        let other = gate("other", "true")
            .replace("argv =", &format!("{about}\nargv ="))
            .replace("\"true\"]", "\"true\", \"{about.pr}\"]");
        put(&w.code.join(".writfold/gates/other.toml"), &other)?;
        let r = update(&w)?;
        let (text, exit) = w.run(&request(&w, &r))?;
        assert_eq!(exit, 2, "{text}");
        assert!(text.contains("received=no"), "{text}");
        assert!(
            text.contains("about-not-here: gate other is about something the caller names"),
            "{text}"
        );
        git(&w.code, &["checkout", "-q", "main"])?;
        git(&w.code, &["branch", "-qD", "candidate"])?;
    }
    Ok(())
}
