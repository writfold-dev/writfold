//! Bundled candidates (#188): several named parts under one digest, each
//! checked, each routed. A candidate prepared without `--part` is one part
//! named `body` with the files and digest it always had.
#[path = "delivery_round/helpers.rs"]
mod helpers;
mod support;

use helpers::{CLEAN, RUN, check, deliver, file, ids, payload_path, posted, status};
use std::path::PathBuf;
use support::{NOW, TestResult, World};
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::deliver::candidate::{Prepare, sha};
use writfold_kb::deliver::parts;

const PR: &str =
    "schema = \"writfold-delivery-mode/1\"\nmode = \"pr\"\nchecks = [\"paragraphs.bounded\"]\n";
const DOC: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"doc\"\nchecks = [\"paragraphs.bounded\"]\nchecks.diagram = [\"length.bounded\"]\nmax_lines = 3\n";
const TITLE: &str = "Batch the ledger writes\n";
const DIAGRAM: &str = "a --> b\nb --> c\nc --> d\nd --> e\n";

fn world(mode: &str, text: &str) -> TestResult<World> {
    helpers::kb(&[(mode, text)])
}

fn bundle(w: &World, mode: &str, named: &[(&str, &str)], at: i64) -> TestResult<String> {
    let before = ids(w);
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for (name, text) in named {
        files.push(((*name).into(), file(w, &format!("{name}-{at}.md"), text)?));
    }
    let verb = DeliverVerb::Prepare(Prepare {
        mode: mode.into(),
        from: PathBuf::new(),
        audience: None,
        destination: Some("harbor#42".into()),
        run: Some(RUN.into()),
        invocation: None,
        parts: files,
    });
    let (out, exit) = deliver(w, verb, at)?;
    assert_eq!(exit, 0, "{out}");
    ids(w)
        .into_iter()
        .find(|id| !before.contains(id))
        .ok_or_else(|| format!("no new candidate\n{out}").into())
}

fn matching(w: &World, parts: &[(&str, &str)], at: i64) -> TestResult<(String, u8)> {
    let mut named: Vec<(String, PathBuf)> = Vec::new();
    for (name, text) in parts {
        named.push(((*name).into(), file(w, &format!("m-{name}-{at}.md"), text)?));
    }
    let verb = DeliverVerb::Match {
        from: PathBuf::new(),
        parts: named,
        mode: Some("pr".into()),
        run: Some(RUN.into()),
    };
    deliver(w, verb, at)
}

#[test]
fn a_bundle_files_its_parts_and_records_them_in_order() -> TestResult {
    let w = world("pr.toml", PR)?;
    let id = bundle(&w, "pr", &[("title", TITLE), ("body", CLEAN)], NOW + 60)?;
    for (name, text) in [("title", TITLE), ("body", CLEAN)] {
        let kept = std::fs::read_to_string(payload_path(&w, &id, &format!("parts/{name}")))?;
        assert_eq!(kept, text);
    }
    assert!(!payload_path(&w, &id, "candidate.md").exists());
    let manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
        payload_path(&w, &id, "delivery.json"),
    )?)?;
    let listed: Vec<(&str, &str, u64)> = manifest["parts"]
        .as_array()
        .ok_or("no parts")?
        .iter()
        .map(|p| {
            Ok((
                p["name"].as_str().ok_or("name")?,
                p["digest"].as_str().ok_or("digest")?,
                p["length"].as_u64().ok_or("length")?,
            ))
        })
        .collect::<Result<_, Box<dyn std::error::Error>>>()?;
    assert_eq!(listed[0].0, "title");
    assert_eq!(listed[1].0, "body");
    assert_eq!(listed[0].1, sha(TITLE.as_bytes()));
    assert_eq!(listed[1].2, CLEAN.len() as u64);
    // The candidate's digest is over the canonical encoding of the parts.
    let whole = parts::encode(&[("title", TITLE.as_bytes()), ("body", CLEAN.as_bytes())]);
    assert_eq!(manifest["candidate"]["digest"], sha(&whole));
    assert!(whole.starts_with(b"writfold-parts/1\npart 5 title 24\n"));
    // Order is part of the bytes.
    let swapped = parts::encode(&[("body", CLEAN.as_bytes()), ("title", TITLE.as_bytes())]);
    assert_ne!(sha(&whole), sha(&swapped));
    Ok(())
}

#[test]
fn a_candidate_without_part_is_exactly_what_it_was() -> TestResult {
    let w = world("pr.toml", PR)?;
    let id = helpers::prepare(&w, "pr", CLEAN, NOW + 60)?;
    let dir = payload_path(&w, &id, "");
    let mut names: Vec<String> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["candidate.md", "delivery.json"]);
    let text = std::fs::read_to_string(dir.join("delivery.json"))?;
    assert!(!text.contains("\"parts\""), "{text}");
    assert!(text.contains("\"file\": \"candidate.md\""), "{text}");
    assert!(text.contains(&sha(CLEAN.as_bytes())), "{text}");
    let (out, _) = check(&w, &id, NOW + 120)?;
    assert!(out.contains("paragraphs.bounded"), "{out}");
    assert!(!out.contains("paragraphs.bounded@"), "{out}");
    Ok(())
}

#[test]
fn a_route_passes_only_when_every_part_it_names_is_the_candidates() -> TestResult {
    let w = world("pr.toml", PR)?;
    let id = bundle(&w, "pr", &[("title", TITLE), ("body", CLEAN)], NOW + 60)?;
    check(&w, &id, NOW + 120)?;
    let (out, exit) = matching(&w, &[("title", TITLE), ("body", CLEAN)], NOW + 180)?;
    assert_eq!(exit, 0, "{out}");
    // One part differs: denied, and the part is named.
    let (out, exit) = matching(
        &w,
        &[("title", "Another title\n"), ("body", CLEAN)],
        NOW + 240,
    )?;
    assert_ne!(exit, 0, "{out}");
    assert!(out.contains("part title differs from candidate"), "{out}");
    assert!(!out.contains("part body"), "{out}");
    // One part cannot be read: denied, named.
    let verb = DeliverVerb::Match {
        from: PathBuf::new(),
        parts: vec![
            ("title".into(), file(&w, "t.md", TITLE)?),
            ("body".into(), w.base.join("no-such-file.md")),
        ],
        mode: Some("pr".into()),
        run: Some(RUN.into()),
    };
    let (out, exit) = deliver(&w, verb, NOW + 300)?;
    assert_ne!(exit, 0, "{out}");
    assert!(out.contains("part body could not be read"), "{out}");
    // A part the candidate does not have: denied, named.
    let (out, exit) = matching(&w, &[("title", TITLE), ("labels", "x\n")], NOW + 360)?;
    assert_ne!(exit, 0, "{out}");
    assert!(
        out.contains("part labels is not a part of candidate")
            && out.contains("it has: title, body"),
        "{out}"
    );
    // Plain bytes are never a bundle's.
    Ok(())
}

#[test]
fn a_part_edited_after_its_check_makes_the_candidate_stale() -> TestResult {
    let w = world("pr.toml", PR)?;
    let id = bundle(&w, "pr", &[("title", TITLE), ("body", CLEAN)], NOW + 60)?;
    let (out, exit) = check(&w, &id, NOW + 120)?;
    assert_eq!(exit, 0, "{out}");
    let (out, exit) = status(&w, false)?;
    assert_eq!(exit, 0, "{out}");
    assert!(
        out.contains("paragraphs.bounded@title") && out.contains("paragraphs.bounded@body"),
        "{out}"
    );
    std::fs::write(payload_path(&w, &id, "parts/title"), "A different title\n")?;
    let (out, exit) = status(&w, false)?;
    assert_ne!(exit, 0, "{out}");
    let stale: Vec<&str> = out.lines().filter(|l| l.contains("stale")).collect();
    assert!(
        stale.iter().any(|l| l.contains("paragraphs.bounded@title")),
        "{out}"
    );
    assert!(
        !stale.iter().any(|l| l.contains("paragraphs.bounded@body")),
        "{out}"
    );
    assert!(out.contains("edited"), "{out}");
    // Checking again makes it ready; the old digest no longer stands.
    check(&w, &id, NOW + 180)?;
    assert_eq!(status(&w, false)?.1, 0);
    Ok(())
}

#[test]
fn a_document_is_not_ready_until_its_diagram_passes_its_own_check() -> TestResult {
    let w = world("doc.toml", DOC)?;
    let id = bundle(&w, "doc", &[("doc", CLEAN), ("diagram", DIAGRAM)], NOW + 60)?;
    check(&w, &id, NOW + 120)?;
    let (out, exit) = status(&w, false)?;
    assert_ne!(exit, 0, "{out}");
    assert!(out.contains("length.bounded@diagram"), "{out}");
    // The document's own part is judged by `checks`, not the diagram's list.
    assert!(out.contains("paragraphs.bounded@doc"), "{out}");
    assert!(!out.contains("length.bounded@doc"), "{out}");
    assert!(!out.contains("paragraphs.bounded@diagram"), "{out}");
    std::fs::write(payload_path(&w, &id, "parts/diagram"), "a --> b\n")?;
    check(&w, &id, NOW + 180)?;
    assert_eq!(status(&w, false)?.1, 0);
    Ok(())
}

#[test]
fn deliver_payload_and_posted_read_parts() -> TestResult {
    let w = world("pr.toml", PR)?;
    let id = bundle(&w, "pr", &[("title", TITLE), ("body", CLEAN)], NOW + 60)?;
    check(&w, &id, NOW + 120)?;
    let payload = |part: Option<&str>| DeliverVerb::Payload {
        candidate: Some(id.clone()),
        to: None,
        part: part.map(str::to_owned),
        run: Some(RUN.into()),
        mode: None,
    };
    assert_eq!(deliver(&w, payload(Some("title")), NOW + 130)?.0, TITLE);
    let request = w.request(writfold_kb::Verb::Deliver(payload(None)));
    let error = writfold_kb::run(&request)
        .err()
        .ok_or("a bundle gave a payload")?;
    assert!(
        error
            .to_string()
            .contains("has parts title, body: name one with --part"),
        "{error}"
    );
    assert_eq!(posted(&w, &id, NOW + 150)?.1, 0);
    let post = std::fs::read_dir(payload_path(&w, &id, "posts"))?
        .flatten()
        .next()
        .ok_or("no post record")?;
    let record = std::fs::read_to_string(post.path())?;
    assert!(
        record.contains("\"parts\"") && record.contains(&sha(TITLE.as_bytes())),
        "{record}"
    );
    Ok(())
}

#[test]
fn a_mode_and_a_route_name_their_parts() -> TestResult {
    let bad = "schema = \"writfold-delivery-mode/1\"\nmode = \"pr\"\nchecks.title = [\"nope\"]\n";
    let w = world("pr.toml", bad)?;
    let modes = |w: &World| {
        let verb = DeliverVerb::Modes {
            mode: Some("pr".into()),
        };
        deliver(w, verb, NOW).map(|(out, _)| out)
    };
    let out = modes(&w)?;
    assert!(out.contains("nope is not a built-in check"), "{out}");
    // Only `checks.<part>` is a dotted key; the invocation check is the
    // whole candidate's.
    let dotted = PR.to_owned() + "checks.title = [\"invocation.bound\"]\n";
    let out = modes(&world("pr.toml", &dotted)?)?;
    assert!(
        out.contains("invocation.bound judges the whole candidate"),
        "{out}"
    );
    let other = PR.to_owned() + "paragraph.words = 3\n";
    let out = modes(&world("pr.toml", &other)?)?;
    assert!(out.contains("dotted keys are not used"), "{out}");
    let route = "schema = \"writfold-guard/1\"\ncommands = []\ntools = []\nroutes = [\"gh pr create: mode=pr part.title=--title,-t part.body=--body,-b part.body.file=--body-file,-F\"]\n";
    let w = helpers::kb(&[("pr.toml", PR), ("guard.toml", route)])?;
    let guard = writfold_kb::deliver::config::guard(&w.kb)?.ok_or("no guard")?;
    let r = &guard.routes[0];
    let each: Vec<(&str, &[String], &[String])> = r
        .parts
        .iter()
        .map(|p| (p.name.as_str(), p.body.as_slice(), p.file.as_slice()))
        .collect();
    assert_eq!(each[0].0, "title");
    assert_eq!(each[1].0, "body");
    assert_eq!(each[1].1, ["--body", "-b"]);
    assert_eq!(each[1].2, ["--body-file", "-F"]);
    let mixed = route.replace("part.title=--title,-t", "part.title=--title body=--b");
    let w = helpers::kb(&[("pr.toml", PR), ("guard.toml", &mixed)])?;
    assert!(writfold_kb::deliver::config::guard(&w.kb).is_err());
    Ok(())
}
