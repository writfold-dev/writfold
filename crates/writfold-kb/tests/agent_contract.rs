//! A declaration changes behaviour, not a report of execution (#146).
mod agent_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

use agent_support::{TOOL, invocations, prepare, setup};
use helpers::{RUN, put, set, status};
use support::{TestResult, World};
use writfold_kb::Verb;
use writfold_kb::agents::{AgentVerb, Inspect};
use writfold_kb::execution::verb::ViewVerb;

const PATH: &str = ".writfold/tools/repo.read.toml";
const READ: &str = "contract = \"repo.read/1\"\n";
// Independent SHA-256 fixtures: u64be length then bytes for each value.
const DEFINITION: &str = "sha256:097845b8c425860097a9d55057eca633ed5ce23ff20f7d1aa23cf94bb38a0b14";
const LEGACY: &str = "sha256:48cb46fc65ec25471f74004309e9062854195630af17f303ea2b3fa94cf4efc6";
const CLOSURE: &str = "sha256:803815290b69016d01b26961ab45f85eca0c675423516237f91dd25c8885efd0";

fn inspect(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Agent(AgentVerb::Inspect(Inspect {
        id: "reviewer".into(),
        repo: Some(w.code.clone()),
    }))))
}

#[test]
fn the_compiled_contract_enters_the_closure_invocation_and_live_policy() -> TestResult {
    let w = setup()?;
    let (plain, exit) = inspect(&w)?;
    assert_eq!(exit, 0, "{plain}");
    assert!(plain.contains(LEGACY), "{plain}");
    put(&w, PATH, &format!("{TOOL}{READ}"))?;
    let (extended, exit) = inspect(&w)?;
    assert_eq!(exit, 0, "{extended}");
    assert!(extended.contains(CLOSURE), "{extended}");
    put(
        &w,
        ".writfold/deliveries/review.toml",
        "schema = \"writfold-delivery-mode/1\"\nmode = \"review\"\nchecks = [\"invocation.bound\"]\nagent = \"reviewer\"\n",
    )?;
    put(
        &w,
        ".writfold/plans/claims-review.toml",
        &agent_support::PLAN.replace("pr-comment", "review"),
    )?;
    let (message, exit) = set(&w, "claims-review")?;
    assert_eq!(exit, 0, "{message}");
    let (message, exit) = prepare(&w, "pkg")?;
    assert_eq!(exit, 0, "{message}");
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(w.base.join("pkg/invocation.json"))?)?;
    assert_eq!(record["closure"], CLOSURE);
    let moved = "policy moved since this run pinned it";
    put(
        &w,
        PATH,
        &format!("{TOOL}description = \"new prose\"\n{READ}"),
    )?;
    assert_eq!(inspect(&w)?.0, extended);
    assert!(!status(&w, true)?.0.contains(moved));
    put(&w, PATH, TOOL)?;
    assert_eq!(inspect(&w)?.0, plain);
    let text = status(&w, true)?.0;
    assert!(
        text.contains(moved) && text.contains("agent:reviewer"),
        "{text}"
    );
    Ok(())
}

#[test]
fn view_separates_the_declaration_from_judgments_and_calls() -> TestResult {
    let w = setup()?;
    put(&w, PATH, &format!("{TOOL}{READ}"))?;
    let mut request = w.request(Verb::Agent(AgentVerb::View(ViewVerb {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        question: None,
    })));
    let (text, exit) = w.run(&request)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("declared-effect=read:pinned-blob"), "{text}");
    request.json = true;
    let view: serde_json::Value = serde_json::from_str(&w.run(&request)?.0)?;
    let tool = view["nodes"]
        .as_array()
        .ok_or("no nodes")?
        .iter()
        .find(|n| n["id"] == "tool:kb:repo.read")
        .ok_or("no read tool")?;
    assert_eq!(
        tool["contract"],
        serde_json::json!({
            "name":"repo.read/1", "definition":DEFINITION, "validator":"read-json/1",
            "adapter":"git-path/1", "declared_effect":"read:pinned-blob"
        })
    );
    assert!(tool.get("judgment").is_none());
    assert!(invocations(&w).is_empty());
    Ok(())
}

#[test]
fn unsupported_or_misplaced_contract_never_becomes_name_only() -> TestResult {
    let w = setup()?;
    set(&w, "claims-review")?;
    for bad in [
        "contract = \"repo.read/2\"",
        "contract = \"\"",
        "contract = []",
        "contract = \"repo.read/1\"\nvalidator = \"worker\"",
        "contract = \"repo.read/1\"\nresources = [\"file\"]",
        "contract = \"repo.read/1\"\ncontract = \"repo.read/1\"",
    ] {
        put(&w, PATH, &format!("{TOOL}{bad}\n"))?;
        assert_eq!(inspect(&w)?.1, 3, "{bad}");
        assert_eq!(prepare(&w, "out")?.1, 3, "{bad}");
    }
    put(
        &w,
        ".writfold/tools/git.diff.toml",
        &format!("{TOOL}{READ}").replace("id = \"repo.read\"", "id = \"git.diff\""),
    )?;
    for (path, source) in [
        ("agents/reviewer", agent_support::AGENT),
        ("skills/verify-claims", agent_support::SKILL),
    ] {
        put(
            &w,
            &format!(".writfold/{path}.toml"),
            &source.replace("repo.read", "git.diff"),
        )?;
    }
    assert_eq!(inspect(&w)?.1, 3);
    assert!(invocations(&w).is_empty());
    assert!(!w.base.join("out").exists());
    Ok(())
}
