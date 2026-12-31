//! Golden table, completeness, and property checks for tool definitions (#1742).
#![cfg(test)]
use super::{printed, report_facts, table::TABLE};
use crate::tools::effects;
use std::collections::BTreeSet;
use writfold_harness::{
    id::{AgentId, CallId},
    tool::{Call, Kind},
    wants::{Act, Places, Unread, Wants},
};

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/definitions.txt");

#[test]
fn every_line_matches_the_golden_definitions_table() -> Result<(), String> {
    let now = printed();
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        if let Some(parent) = std::path::Path::new(GOLDEN).parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        return std::fs::write(GOLDEN, now).map_err(|e| e.to_string());
    }
    let kept = std::fs::read_to_string(GOLDEN).map_err(|e| format!("{GOLDEN}: {e}"))?;
    assert_eq!(
        kept, now,
        "definitions table changed; review and re-bless with WRITFOLD_BLESS=1"
    );
    Ok(())
}

#[test]
fn table_holds_all_offered_tools_and_slash_lists_each_once() {
    let mut offered: BTreeSet<String> = crate::provider::tool_definitions()
        .into_iter()
        .filter_map(|v| v["name"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(
        offered.len(),
        23,
        "default [tasks] on=false must offer 23 tools: {offered:?}"
    );
    assert!(
        !offered.contains("task"),
        "task must not be offered when [tasks] on=false"
    );
    offered.insert("task".to_owned());
    let listed: BTreeSet<String> = TABLE.iter().map(|r| r.tool.to_owned()).collect();
    assert_eq!(
        offered, listed,
        "table must match offered tools (+ gated task) exactly"
    );
    assert_eq!(report_facts().len(), 24);
    for row in TABLE {
        if row.operation.contains('+') {
            assert!(
                row.bound.is_some(),
                "multi-op tool {} ({}) must declare a bound",
                row.tool,
                row.form
            );
        }
    }
}

fn allowed_acts(tool: &str) -> Vec<Act> {
    TABLE
        .iter()
        .filter(|r| r.tool == tool)
        .flat_map(|r| r.acts.iter().copied())
        .collect()
}

fn check_within(tool: &str, res: Result<Wants, String>) -> Result<(), String> {
    let Ok(wants) = res else {
        return Ok(());
    };
    let allowed = allowed_acts(tool);
    for want in wants.must.iter().chain(&wants.would) {
        if !allowed.contains(&want.act) {
            return Err(format!(
                "tool `{tool}` declared {:?} which is outside its table lines ({allowed:?})",
                want.act
            ));
        }
    }
    Ok(())
}

fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> Call {
    Call {
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: tool.to_owned(),
        kind,
        subject: subject.to_owned(),
        args: args.to_owned(),
        net: false,
        shows: Vec::new(),
        commit: None,
    }
}

#[test]
fn property_effects_stay_within_definition_table_across_varied_arguments() -> Result<(), String> {
    let places: &dyn Places = &Unread;
    check_file_tools(places)?;
    check_command_and_network_tools(places)?;
    check_kb_and_other_tools(places)
}

fn check_file_tools(places: &dyn Places) -> Result<(), String> {
    for subject in [
        "src/lib.rs",
        "/etc/passwd",
        "agent:1",
        "output:3",
        "",
        "../outside.txt",
    ] {
        check_within(
            "read",
            effects::read(
                AgentId::MAIN,
                &call("read", Kind::Read, subject, "{}"),
                places,
            ),
        )?;
        check_within(
            "edit",
            effects::edit(
                AgentId::MAIN,
                &call("edit", Kind::Write, subject, "{}"),
                places,
            ),
        )?;
        check_within(
            "search",
            effects::search(
                AgentId::MAIN,
                &call(
                    "search",
                    Kind::Read,
                    "pattern",
                    &format!("{{\"path\":{subject:?}}}"),
                ),
                places,
            ),
        )?;
    }
    Ok(())
}

fn check_command_and_network_tools(places: &dyn Places) -> Result<(), String> {
    let resolve: crate::tools::web::address::Resolve =
        std::sync::Arc::new(|_| Ok(vec![std::net::SocketAddr::from(([93, 184, 216, 34], 443))]));
    for (cmd, args) in [
        ("cargo test", "{}"),
        ("git status", r#"{"write":true}"#),
        ("curl https://example.com", r#"{"network":true}"#),
        ("git commit -m x", r#"{"outside":true}"#),
        ("git push origin main", r#"{"outside":true,"network":true}"#),
        ("echo hi", "not json"),
    ] {
        check_within(
            "run",
            effects::run(AgentId::MAIN, &call("run", Kind::Shell, cmd, args), places),
        )?;
    }
    for url in [
        "https://example.com/docs",
        "http://127.0.0.1:8080/a",
        "ftp://bad",
        "not-a-url",
    ] {
        check_within(
            "web",
            effects::web(&call("web", Kind::Web, url, "{}"), &[], &resolve),
        )?;
    }
    Ok(())
}

fn check_kb_and_other_tools(places: &dyn Places) -> Result<(), String> {
    for verb in [
        "find foo",
        "status",
        "record note a",
        "gate run unit",
        "gate verify r1",
        "stale",
        "check --record",
        "",
    ] {
        let c = call("kb", Kind::Kb, verb, "{}");
        check_within("kb", effects::kb(&c, &[("c1".into(), true)]))?;
    }
    check_within(
        "commit",
        Ok(effects::commit(&call("commit", Kind::Commit, "a.rs", "{}"))),
    )?;
    check_within(
        "worktree",
        Ok(effects::worktree(
            AgentId::MAIN,
            &call("worktree", Kind::Worktree, "wt", "{}"),
            places,
        )),
    )?;
    check_within(
        "push",
        Ok(effects::push(&call("push", Kind::Push, "main", "{}"))),
    )?;
    check_within(
        "forward",
        Ok(effects::commit(&call(
            "forward",
            Kind::Forward,
            "main",
            "{}",
        ))),
    )?;
    check_within(
        "merge",
        Ok(effects::commit(&call("merge", Kind::Forward, "main", "{}"))),
    )?;
    check_within("skill", Ok(Wants::one(Act::Read)))?;
    check_within("adopt", Ok(Wants::one(Act::Write)))?;
    check_within("deliver", Ok(Wants::one(Act::Deliver)))?;
    check_within("publish", Ok(Wants::one(Act::Publish)))?;
    check_within("report", Ok(Wants::one(Act::Report)))
}
