//! The `deliver` site (#475): a candidate is checked by the verb's own
//! evaluation. The comparison with `kb deliver check` over the same bytes
//! is in `writfold-kb`'s `deliver_site`; here, that the policy asks it and
//! an undecided site never passes.
use super::*;

#[test]
fn a_candidate_that_cannot_be_checked_is_never_passed() -> TestResult {
    let (_dir, at) = kb("deliver-none")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let call = call(1, "deliver", Kind::Deliver, "no-such-candidate");
    let out = ask(&mut policy, Site::Deliver, &call);
    assert_eq!(out.decision, Decision::Deny, "{}", out.reason);
    assert!(
        out.reason.contains("no-such-candidate") && out.reason.contains("never passes"),
        "{}",
        out.reason
    );
    Ok(())
}
