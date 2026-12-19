use super::*;

#[test]
fn tools_map_by_their_last_word_and_unknown_names_ask_for_nothing() {
    for (tool, want) in [
        ("repo.read", Some("read")),
        ("read", Some("read")),
        ("git.diff", Some("read")),
        ("repo.edit", Some("write")),
        ("ci.run", Some("shell")),
        ("web.fetch", Some("network")),
        ("deliver", Some("deliver")),
        ("custom.thing", None),
        ("", None),
    ] {
        assert_eq!(effect_of(tool), want, "{tool}");
    }
    let asks = asks_of(&["repo.read".into(), "custom.thing".into(), "ci.run".into()]);
    assert!(asks.read && asks.shell);
    assert!(!asks.write && !asks.network && !asks.spawn && !asks.plan);
    let none = asks_of(&[]);
    assert!(!none.read && !none.shell && !none.kb);
}
