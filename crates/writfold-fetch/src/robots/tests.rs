use super::{AGENT, allows};

#[test]
fn no_rules_allow_everything() {
    assert!(allows("", AGENT, "/x"));
    assert!(allows("User-agent: *\nDisallow:\n", AGENT, "/x"));
}

#[test]
fn a_disallowed_prefix_stops_and_a_longer_allow_wins() {
    let text = "User-agent: *\nDisallow: /private/\nAllow: /private/open/\n";
    assert!(!allows(text, AGENT, "/private/a"));
    assert!(allows(text, AGENT, "/private/open/a"));
    assert!(allows(text, AGENT, "/public"));
}

#[test]
fn a_tie_goes_to_allow() {
    assert!(allows(
        "User-agent: *\nDisallow: /a\nAllow: /a\n",
        AGENT,
        "/a"
    ));
}

#[test]
fn our_group_replaces_the_star_group() {
    let text = "User-agent: *\nDisallow: /\n\nUser-agent: Writfold-Crawl\nDisallow: /secret\n";
    assert!(allows(text, AGENT, "/open"));
    assert!(!allows(text, AGENT, "/secret/x"));
    assert!(!allows(text, "other-bot", "/open"));
}

#[test]
fn consecutive_agent_lines_share_their_rules() {
    let text = "User-agent: bot-a\nUser-agent: writfold-crawl\nDisallow: /x\n";
    assert!(!allows(text, AGENT, "/x"));
}

#[test]
fn wildcards_and_the_end_anchor() {
    let text = "User-agent: *\nDisallow: /*.pdf$\nDisallow: /tmp*/cache\n";
    assert!(!allows(text, AGENT, "/a/b.pdf"));
    assert!(allows(text, AGENT, "/a/b.pdf?x=1"));
    assert!(!allows(text, AGENT, "/tmp-1/cache"));
    assert!(allows(text, AGENT, "/other"));
}

#[test]
fn comments_unknown_fields_and_case_are_ignored() {
    let text = "# hi\nUSER-AGENT: * # all\nCrawl-delay: 9\nDISALLOW: /no # why\n";
    assert!(!allows(text, AGENT, "/no"));
    assert!(allows(text, AGENT, "/yes"));
}
