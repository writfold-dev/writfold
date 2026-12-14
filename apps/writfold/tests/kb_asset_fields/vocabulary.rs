use super::harness::{Kb, Result, asset};
use serde_json::Value;

const COUNT: &str = "[field.count]\ntype = \"integer\"";
const INPUT: &[&str] = &["--field", "count:integer=1"];

#[test]
fn a_field_needs_a_declaration_not_just_a_required_name() -> Result {
    let kb = Kb::new("absent")?;
    let args = asset("widget", INPUT);
    kb.reject(&args, 3, &["widget"])?;
    kb.kind("other", COUNT)?;
    kb.reject(&args, 3, &["widget"])?;
    kb.kind("widget", "required = [\"count\"]")?;
    kb.reject(&args, 3, &["count"])?;
    kb.kind("widget", "[field.count]\ntype = \"decimal\"")?;
    kb.reject(&args, 3, &["widget"])?;
    Ok(())
}

#[test]
fn a_local_field_hit_does_not_excuse_an_unresolved_chain() -> Result {
    let kb = Kb::new("broken")?;
    kb.kind("widget", &format!("is_a = \"parent\"\n{COUNT}"))?;
    let args = asset("widget", INPUT);
    kb.reject(&args, 3, &["widget"])?;
    kb.declare("kinds/parent.toml", "schema = [\n")?;
    kb.reject(&args, 3, &["widget"])?;
    kb.kind("parent", "is_a = \"widget\"")?;
    kb.reject(&args, 3, &["widget"])?;
    kb.kind("parent", "")?;
    kb.run(&args, 0)?;
    Ok(())
}

#[test]
fn two_files_at_the_deciding_scope_are_not_one_kind() -> Result {
    let kb = Kb::new("ambiguous")?;
    kb.kind("widget", COUNT)?;
    // The loader strips all trailing `.toml` suffixes to obtain the stem.
    let second = format!(
        r#"schema = "writfold-asset-kind/1"
kind = "widget"
description = "Second"
{COUNT}
"#
    );
    kb.declare("kinds/widget.toml.toml", &second)?;
    kb.reject(&asset("widget", INPUT), 3, &["widget"])?;
    Ok(())
}

#[test]
fn a_qualified_child_uses_its_own_parent_and_every_constraint() -> Result {
    let kb = Kb::new("qualified")?;
    kb.kind("base", "[field.count]\ntype = \"string\"")?;
    kb.kind(
        "lab/base",
        &format!(
            r#"required = ["mode"]
{COUNT}
minimum = 0
enum = [-1, 0, 2, 3]
[field.mode]
type = "string"
enum = ["A", "B"]"#
        ),
    )?;
    kb.kind(
        "lab/widget",
        &format!("is_a = \"base\"\n{COUNT}\nmaximum = 2"),
    )?;
    kb.kind("other/widget", COUNT)?;
    kb.reject(&asset("widget", INPUT), 3, &["widget"])?;
    for (field, source) in [
        ("count:integer=-1", "base"),
        ("count:integer=1", "base"),
        ("count:integer=3", "widget"),
    ] {
        let args = asset("lab/widget", &["--field=mode:string=A", "--field", field]);
        kb.reject(&args, 3, &["count", &format!("kinds/lab/{source}.toml:")])?;
    }
    let bad = asset(
        "lab/widget",
        &["--field=mode:string=C", "--field=count:integer=2"],
    );
    kb.reject(&bad, 3, &["mode", "kinds/lab/base.toml:"])?;
    let args = [
        "record",
        "--field=mode:string=A",
        "asset",
        "sample",
        "--kind",
        "lab/widget",
        "--name",
        "Sample",
        "--field",
        "count:integer=2",
    ];
    kb.run(&args, 0)?;
    let saved: Value = serde_json::from_str(&kb.read("sample")?)?;
    assert_eq!(saved["count"], 2);
    assert_eq!(saved["mode"], "A");
    Ok(())
}

#[test]
fn a_whole_document_and_a_matching_boolean_do_not_erase_semantic_errors() -> Result {
    let kb = Kb::new("diagnostics")?;
    let invalid = "[field.live]\ntype = \"boolean\"\nminimum = 12\nmaximum = 17";
    kb.kind("base", invalid)?;
    kb.kind("widget", &format!("is_a = \"base\"\n{COUNT}"))?;
    let doc: Value = serde_json::from_str(&kb.run(&["vocab", "--json"], 0)?)?;
    assert_eq!(doc["vocabulary"]["whole"], true);
    let args = asset("base", &["--field=live:boolean=true"]);
    kb.reject(&args, 3, &["kinds/base.toml:"])?;
    // Even an error on an omitted field in an ancestor counts.
    kb.reject(&asset("widget", INPUT), 3, &["kinds/base.toml:"])?;
    kb.kind("base", "[field.live]\ntype = \"boolean\"")?;
    kb.kind(
        "widget",
        &format!("is_a = \"base\"\n{COUNT}\n[field.live]\ntype = \"string\""),
    )?;
    kb.reject(&asset("widget", INPUT), 3, &["kinds/widget.toml:"])?;
    // No supplied fields: keep the existing pending-record verdict.
    kb.run(&asset("widget", &[]), 0)?;
    Ok(())
}

#[test]
fn warnings_and_an_unrelated_invalid_kind_do_not_block_create() -> Result {
    let kb = Kb::new("warning")?;
    // Requiring a built-in with no field declaration warns, but it is present.
    kb.kind("widget", &format!("required = [\"owner\"]\n{COUNT}"))?;
    kb.kind(
        "other/widget",
        "[field.live]\ntype = \"boolean\"\nminimum = 1",
    )?;
    kb.declare("kinds/broken.toml", "bad = [\n")?;
    let args = asset("widget", &["--owner", "team", "--field", "count:integer=1"]);
    kb.run(&args, 0)?;
    let row: Value = serde_json::from_str(&kb.read("sample")?)?;
    assert_eq!(row["count"], 1);
    Ok(())
}
