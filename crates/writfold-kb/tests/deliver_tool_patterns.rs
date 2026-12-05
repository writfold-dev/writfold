//! Tool-name patterns in the delivery guard (#397, RFC
//! 2026-12-04-rule-scope-words-and-patterns): a tool route or a `tools`
//! entry ending in `*` takes every tool whose name begins with the rest, so
//! one route over a server's family refuses the member whose input does not
//! fit it; a name without `*` decides as before; a pattern in
//! `local_tools`, or a `*` before the end, is refused when the file loads.
#[path = "delivery_round/helpers.rs"]
mod helpers;
mod support;

use helpers::{CLEAN, check, hook, prepare};
use serde_json::json;
use support::{NOW, TestResult};

const GUARD: &str = "schema = \"writfold-guard/1\"\ntools = [\"mcp__chat__*\"]\nroutes = [\n  \"mcp__forge__*: mode=pr-comment field=body\",\n]\nlocal_tools = [\"Edit\"]\n";
const PR: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"pr-comment\"\nchecks = [\"paragraphs.bounded\"]\n";

fn world(guard: &str) -> TestResult<support::World> {
    helpers::kb(&[("guard.toml", guard), ("pr-comment.toml", PR)])
}

#[test]
fn one_route_over_a_family_judges_every_member() -> TestResult {
    let w = world(GUARD)?;
    let id = prepare(&w, "pr-comment", CLEAN, NOW + 60)?;
    check(&w, &id, NOW + 120)?;
    for tool in ["mcp__forge__post", "mcp__forge__reply"] {
        let ok = hook(&w, tool, json!({"body": CLEAN}));
        assert!(helpers::denied(&ok)?.is_none(), "{tool}: {ok:?}");
        let other = hook(&w, tool, json!({"body": "anything at all"}));
        let reason = helpers::denied(&other)?.ok_or("other text passed")?;
        assert!(reason.contains(tool), "the member is named: {reason}");
    }
    let unfit = hook(&w, "mcp__forge__react", json!({"emoji": "+1"}));
    let reason = helpers::denied(&unfit)?.ok_or("a member without the field passed")?;
    assert!(
        reason.contains("the tool input has no string at body"),
        "{reason}"
    );
    let stranger = hook(&w, "mcp__forgery", json!({"body": "anything at all"}));
    assert!(helpers::denied(&stranger)?.is_none(), "{stranger:?}");
    Ok(())
}

#[test]
fn a_listed_family_is_guarded_as_a_whole() -> TestResult {
    let w = world(GUARD)?;
    let blocked = prepare(&w, "pr-comment", &"word ".repeat(200), NOW + 60)?;
    check(&w, &blocked, NOW + 120)?;
    let member = hook(&w, "mcp__chat__send", json!({"text": "x"}));
    assert!(helpers::denied(&member)?.is_some(), "{member:?}");
    let stranger = hook(&w, "mcp__chatter", json!({"text": "x"}));
    assert!(helpers::denied(&stranger)?.is_none(), "{stranger:?}");
    Ok(())
}

#[test]
fn a_pattern_in_a_pass_list_or_before_the_end_is_refused() -> TestResult {
    for (text, says) in [
        (
            "schema = \"writfold-guard/1\"\nlocal_tools = [\"mcp__forge__*\"]\n",
            "`local_tools` names tools one by one",
        ),
        (
            "schema = \"writfold-guard/1\"\ntools = [\"mcp__*__post\"]\n",
            "may hold one `*`, at its end",
        ),
        (
            "schema = \"writfold-guard/1\"\nroutes = [\"mcp__*__post: mode=pr-comment field=body\"]\n",
            "may hold one `*`, at its end",
        ),
    ] {
        let w = world(text)?;
        let out = hook(&w, "mcp__forge__post", json!({"body": "x"}));
        assert!(
            out.stderr.contains(says) || out.stdout.contains(says),
            "{text}: {out:?}"
        );
    }
    Ok(())
}
