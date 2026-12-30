//! A skill is loaded by its bytes in the harness (#724, RFC
//! 2026-12-19-skill-load-witness): the ledger line carries the digest the
//! load returned, an edited skill is owed again and loaded again, a name-only
//! line does not meet, a partial read does not, a whole read does, a cut
//! drops the credit and the rows put back are the current bytes, and one
//! actor's load is not another's.
use super::skills::with_skills;
use super::*;
use writfold_core::extent::Lines;
use writfold_harness::tool::{Outcome, Receipt, Status};

const GUIDE: &str =
    "schema = \"writfold-skill/1\"\nid = \"guide\"\ninstructions_file = \"docs/guide.md\"\n";
const GUIDE_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"guide-first\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"lib/**\"]\nrequire = [\"saw:skill:guide\"]\naction = \"deny\"\n";
const AT: i64 = 1_800_000_000;

/// The fixture with `guide`, declared by a file, owed before `lib/` is read.
fn fixture(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, CorePolicy, PathBuf)> {
    let (dir, at) = with_skills(name)?;
    std::fs::remove_file(at.join(".writfold/guards/review-first.toml"))?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join(".writfold/skills/guide.toml"), GUIDE)?;
    std::fs::write(at.join(".writfold/guards/guide-first.toml"), GUIDE_FIRST)?;
    std::fs::write(at.join("docs/guide.md"), "one\ntwo\nthree\n")?;
    let policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    Ok((dir, policy, at))
}

fn lib(n: u64) -> Call {
    call(n, "read", Kind::Read, "lib/b.rs")
}

fn lines(policy: &CorePolicy) -> TestResult<Vec<Value>> {
    let path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger path")?;
    Ok(std::fs::read_to_string(path)?
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect())
}

fn as_agent(policy: &mut CorePolicy, agent: u32, asked: &Call) -> Verdict {
    let mut asked = asked.clone();
    asked.agent = AgentId(agent);
    policy.consult(Asked {
        site: Site::PreTool,
        agent: AgentId(agent),
        call: Some(&asked),
        outcome: None,
        said: None,
    })
}

fn cut(policy: &mut CorePolicy, site: Site) -> Verdict {
    policy.consult(Asked {
        site,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    })
}

/// A read of `docs/guide.md` returned: `Some(first, returned)` of 3 lines.
fn read_guide(policy: &mut CorePolicy, window: (u64, u64)) -> Verdict {
    let read = call(50, "read", Kind::Read, "docs/guide.md");
    let whole = window.1 == 3;
    let done = Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "one\ntwo\nthree\n".into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: match whole {
                true => Coverage::Whole,
                false => Coverage::Partial { left: 1 },
            },
            lines: Some(Lines {
                first: window.0,
                returned: window.1,
                total: 3,
            }),
        },
    };
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&read),
        outcome: Some(&done),
        said: None,
    })
}

#[test]
fn the_host_s_load_line_carries_the_digest_it_returned() -> TestResult {
    let (_dir, mut policy, _) = fixture("sb-digest")?;
    let first = ask(&mut policy, Site::PreTool, &lib(1));
    assert_eq!(first.decision, Decision::Deny);
    let want = format!(
        "sha256:{}",
        writfold_kb::write::atomic::digest(b"one\ntwo\nthree\n")
    );
    let seen = lines(&policy)?;
    let load = seen
        .iter()
        .find(|l| l["kind"] == "skill")
        .ok_or("no load")?;
    assert_eq!(load["digest"], want.as_str());
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lib(2)).decision,
        Decision::Pass
    );
    Ok(())
}

#[test]
fn an_edited_skill_is_owed_again_and_the_row_is_replaced() -> TestResult {
    let (_dir, mut policy, at) = fixture("sb-stale")?;
    ask(&mut policy, Site::PreTool, &lib(1));
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lib(2)).decision,
        Decision::Pass
    );
    std::fs::write(at.join("docs/guide.md"), "changed\n")?;
    let again = ask(&mut policy, Site::PreTool, &lib(3));
    assert_eq!(again.decision, Decision::Deny);
    assert!(
        again.reason.contains("owes the skill guide"),
        "{}",
        again.reason
    );
    assert!(again.injected[0].text.starts_with("changed\n"));
    let rows: Vec<_> = (policy.required.iter())
        .filter(|row| row.source == "skill:guide")
        .collect();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].text.starts_with("changed\n"));
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lib(4)).decision,
        Decision::Pass
    );
    Ok(())
}

#[test]
fn a_name_only_line_does_not_meet() -> TestResult {
    let (_dir, mut policy, _) = fixture("sb-name")?;
    let load = call(1, "skill", Kind::Skill, "guide");
    let event = site_event::of(&policy, 0, &load, None);
    let mut event = event;
    event.event = "post-tool";
    let path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger path")?;
    std::fs::create_dir_all(path.parent().ok_or("no dir")?)?;
    ledger::append(&path, &ledger::line(&event, AT, VIA, &at_of(&policy)))?;
    let denied = ask(&mut policy, Site::PreTool, &lib(2));
    assert_eq!(denied.decision, Decision::Deny, "{}", denied.reason);
    assert!(denied.reason.contains("owes the skill guide"));
    Ok(())
}

fn at_of(policy: &CorePolicy) -> PathBuf {
    policy.cwd.clone()
}

#[test]
fn a_partial_read_does_not_meet_and_a_whole_read_does() -> TestResult {
    let (_dir, mut policy, _) = fixture("sb-read")?;
    read_guide(&mut policy, (1, 2));
    let denied = ask(&mut policy, Site::PreTool, &lib(2));
    assert_eq!(denied.decision, Decision::Deny);
    let (_dir2, mut whole, _) = fixture("sb-read-whole")?;
    read_guide(&mut whole, (1, 3));
    let passed = ask(&mut whole, Site::PreTool, &lib(2));
    assert_eq!(passed.decision, Decision::Pass, "{}", passed.reason);
    assert!(passed.injected.is_empty(), "the host loaded nothing");
    Ok(())
}

#[test]
fn a_load_before_a_cut_does_not_meet_and_the_rows_put_back_are_current() -> TestResult {
    let (_dir, mut policy, at) = fixture("sb-cut")?;
    ask(&mut policy, Site::PreTool, &lib(1));
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lib(2)).decision,
        Decision::Pass
    );
    cut(&mut policy, Site::PreCompact);
    let owed = ask(&mut policy, Site::PreTool, &lib(3));
    assert_eq!(owed.decision, Decision::Deny, "a load before the cut");
    std::fs::write(at.join("docs/guide.md"), "after the cut\n")?;
    let back = cut(&mut policy, Site::PostCompact);
    let row = (back.injected.iter())
        .find(|row| row.source == "skill:guide")
        .ok_or("the skill row was not put back")?;
    assert!(row.text.starts_with("after the cut\n"), "{}", row.text);
    let seen = lines(&policy)?;
    let at_cut = seen
        .iter()
        .rposition(|l| l["event"] == "cut")
        .ok_or("no cut")?;
    let last = seen
        .iter()
        .rposition(|l| l["kind"] == "skill")
        .ok_or("no load")?;
    assert!(last > at_cut, "the load line follows the cut line");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lib(4)).decision,
        Decision::Pass
    );
    Ok(())
}

#[test]
fn one_actors_load_does_not_meet_for_another() -> TestResult {
    let (_dir, mut policy, _) = fixture("sb-actor")?;
    ask(&mut policy, Site::PreTool, &lib(1));
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lib(2)).decision,
        Decision::Pass
    );
    let other = as_agent(&mut policy, 1, &lib(3));
    assert_eq!(other.decision, Decision::Deny, "{}", other.reason);
    Ok(())
}

/// An edit of a skill's inline `instructions` mid-session cannot leave a
/// stale load standing: the definition file is pinned at session start, so
/// the next call is refused outright ("dispatch stops") and the cached table
/// is never judged on other bytes. An `instructions_file` is not pinned and
/// is read fresh (`an_edited_skill_is_owed_again_and_the_row_is_replaced`).
#[test]
fn an_inline_edit_mid_session_stops_dispatch_rather_than_leave_a_stale_load() -> TestResult {
    let (_dir, at) = with_skills("sb-inline")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    ask(&mut policy, Site::PreTool, &lib(1));
    assert_eq!(
        ask(&mut policy, Site::PreTool, &lib(2)).decision,
        Decision::Pass
    );
    std::fs::write(
        at.join(".writfold/skills/notes.toml"),
        "schema = \"writfold-skill/1\"\nid = \"notes\"\ninstructions = \"Keep better notes.\\n\"\n",
    )?;
    let after = ask(&mut policy, Site::PreTool, &lib(3));
    assert_eq!(after.decision, Decision::Deny);
    assert!(after.reason.contains("no longer holds"), "{}", after.reason);
    Ok(())
}
