//! Claims inside text (#189): `min_citations` keeps `claims.cited-fresh`
//! from passing a draft with too few tokens, and `claims.accounted` needs
//! every prose block cited, tagged or excused; a bare block is named at its
//! line, a misspelt tag is a finding, an empty draft is unknown, and a mode
//! without the new keys behaves as before.
#[path = "delivery_round/helpers.rs"]
mod helpers;
mod support;

use helpers::{check, prepare};
use support::{NOW, TestResult, World};

const CITED: &str =
    "schema = \"writfold-delivery-mode/1\"\nmode = \"notes\"\nchecks = [\"claims.cited-fresh\"]\n";
const ACCOUNTED: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"brief\"\nchecks = [\"claims.accounted\"]\nstatus_tags = [\"inferred\", \"open\"]\n";

fn world(files: &[(&str, &str)]) -> TestResult<World> {
    helpers::kb(files)
}

/// The check's output and exit for a fresh candidate of `mode` holding `text`.
fn judged(w: &World, mode: &str, text: &str) -> TestResult<(String, u8)> {
    let id = prepare(w, mode, text, NOW + 60)?;
    check(w, &id, NOW + 120)
}

#[test]
fn a_draft_with_no_tokens_fails_only_under_a_minimum() -> TestResult {
    let text = "Batching is live in staging.\n";
    let w = world(&[("notes.toml", CITED)])?;
    let (out, _) = judged(&w, "notes", text)?;
    assert!(
        out.contains("claims.cited-fresh") && !out.contains("too-few"),
        "{out}"
    );
    let floored = format!("{CITED}min_citations = 1\n");
    let w = world(&[("notes.toml", &floored)])?;
    let (out, exit) = judged(&w, "notes", text)?;
    assert_ne!(exit, 0, "{out}");
    assert!(
        out.contains("too-few") && out.contains("min_citations = 1"),
        "{out}"
    );
    Ok(())
}

#[test]
fn a_bare_block_fails_naming_its_line_and_a_tag_accounts_for_it() -> TestResult {
    let w = world(&[("brief.toml", ACCOUNTED)])?;
    let (out, exit) = judged(
        &w,
        "brief",
        "# Brief\n\nBatching is live in staging.\n\nThe flush is next. [open]\n",
    )?;
    assert_ne!(exit, 0, "{out}");
    assert!(
        out.contains("line 3 bare") && out.contains("end it with one of [inferred], [open]"),
        "{out}"
    );
    let (out, _) = judged(
        &w,
        "brief",
        "Batching is live in staging. [inferred]\n\n- The flush is next. [open]\n",
    )?;
    assert!(
        !out.contains("[failed]") && !out.contains(" bare "),
        "{out}"
    );
    Ok(())
}

#[test]
fn a_misspelt_tag_is_a_finding_and_an_empty_draft_is_unknown() -> TestResult {
    let w = world(&[("brief.toml", ACCOUNTED)])?;
    let (out, exit) = judged(&w, "brief", "Batching is live in staging. [infered]\n")?;
    assert_ne!(exit, 0, "{out}");
    assert!(out.contains("did you mean [inferred]"), "{out}");
    let (out, _) = judged(&w, "brief", "# Only a heading\n\n```\ncode\n```\n")?;
    assert!(out.contains("0 blocks") && out.contains("unknown"), "{out}");
    Ok(())
}

#[test]
fn the_new_keys_need_their_checks() -> TestResult {
    let root = std::path::Path::new("/nonexistent");
    let bad = "schema = \"writfold-delivery-mode/1\"\nmode = \"x\"\nchecks = [\"paragraphs.bounded\"]\nmin_citations = 2\nstatus_tags = [\"open\"]\n";
    let Err(report) =
        writfold_kb::deliver::config::check_file(root, "x", ".writfold/deliveries/x.toml", bad)
    else {
        return Err("accepted".into());
    };
    let said: String = report
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        said.contains("min_citations") && said.contains("status_tags"),
        "{said}"
    );
    Ok(())
}

const EXCUSING: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"brief\"\nchecks = [\"claims.accounted\"]\nstatus_tags = [\"inferred\"]\nexcuse = \"claims-reviewed\"\n";
const REVIEWED: &str = "schema = \"writfold-gate/1\"\nid = \"claims-reviewed\"\nversion = 1\nclass = \"checklist\"\nscope = [\"**\"]\nitems_from = \"candidate\"\nunits = \"blocks\"\n";

/// Record `item` of the excuse checklist as not applicable.
fn excuse(w: &World, item: &str) -> TestResult<(String, u8)> {
    use writfold_core::checklist::Outcome;
    use writfold_kb::gate::{GateVerb, checklist::Cover};
    let verb = GateVerb::Cover(Cover {
        gate: "claims-reviewed".into(),
        item: item.into(),
        outcome: Outcome::NotApplicable,
        references: Vec::new(),
        reason: Some("a transition: it makes no checkable claim".into()),
        note: None,
        by: "reviewer".into(),
        run: Some(helpers::RUN.into()),
        repo: Some(w.code.clone()),
    });
    let mut request = w.request(writfold_kb::Verb::Gate(verb));
    request.now = Some(NOW + 90);
    Ok(match writfold_kb::run(&request) {
        Ok(out) => (out.text, out.exit),
        Err(e) => (e.to_string(), e.exit_code()),
    })
}

/// #221: a bare block names the command that excuses it; a reviewer's row
/// about its bytes excuses it; edited, it is bare again; a cited or tagged
/// block takes no excuse, and an excuse is never a citation.
#[test]
fn an_excused_block_is_bare_again_once_edited() -> TestResult {
    let w = world(&[("brief.toml", EXCUSING)])?;
    std::fs::create_dir_all(w.kb.join(".writfold/gates"))?;
    std::fs::write(w.kb.join(".writfold/gates/claims-reviewed.toml"), REVIEWED)?;
    let text = "Batching is live in staging. [inferred]\n\nWith that settled, on to the flush.\n";
    let (out, exit) = judged(&w, "brief", text)?;
    assert_ne!(exit, 0, "{out}");
    let item = writfold_kb::gate::checklist::blocks::name("With that settled, on to the flush.");
    let next = format!(
        "next: if it makes no checkable claim, writfold kb gate cover claims-reviewed {item} not-applicable --reason TEXT"
    );
    assert!(out.contains(&next), "{out}");
    // Only a block's name, and only not-applicable.
    let (refused, code) = excuse(&w, "errors")?;
    assert_eq!(code, 3, "{refused}");
    let (wrote, code) = excuse(&w, &item)?;
    assert_eq!(code, 0, "{wrote}");
    let (out, _) = judged(&w, "brief", text)?;
    assert!(out.contains("1 tagged, 1 excused, 0 bare"), "{out}");
    assert!(!out.contains("[failed]"), "{out}");
    // Edited: another name, so the row excuses nothing.
    let edited = text.replace("on to the flush", "on to the flush, which is slow");
    let (out, exit) = judged(&w, "brief", &edited)?;
    assert_ne!(exit, 0, "{out}");
    let renamed = writfold_kb::gate::checklist::blocks::name(
        "With that settled, on to the flush, which is slow.",
    );
    assert!(
        out.contains("line 3 bare") && out.contains(&renamed),
        "{out}"
    );
    // A row for a tagged block's text changes nothing: it was judged.
    let tagged =
        writfold_kb::gate::checklist::blocks::name("Batching is live in staging. [inferred]");
    assert_eq!(excuse(&w, &tagged)?.1, 0);
    let (out, _) = judged(&w, "brief", text)?;
    assert!(out.contains("1 tagged, 1 excused"), "{out}");
    Ok(())
}

#[test]
fn excuse_needs_claims_accounted_and_a_block_checklist() -> TestResult {
    let bad = "schema = \"writfold-delivery-mode/1\"\nmode = \"notes\"\nchecks = [\"claims.cited-fresh\"]\nexcuse = \"claims-reviewed\"\n";
    let w = world(&[("notes.toml", bad)])?;
    let refused = format!("{:?}", judged(&w, "notes", "Text.\n").err());
    assert!(
        refused.contains("`excuse` needs claims.accounted in checks"),
        "{refused}"
    );
    let w = world(&[("brief.toml", EXCUSING)])?;
    std::fs::create_dir_all(w.kb.join(".writfold/gates"))?;
    let plain = "schema = \"writfold-gate/1\"\nid = \"claims-reviewed\"\nversion = 1\nclass = \"checklist\"\nscope = [\"**\"]\nitems = [\"errors: errors handled\"]\n";
    std::fs::write(w.kb.join(".writfold/gates/claims-reviewed.toml"), plain)?;
    let (out, exit) = judged(&w, "brief", "Text.\n")?;
    assert_ne!(exit, 0, "{out}");
    assert!(
        out.contains("not a checklist with items_from = \"candidate\""),
        "{out}"
    );
    Ok(())
}
