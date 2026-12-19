use super::parse;

const GOOD: &str = "# a crawl\nschema = \"writfold-crawl/1\"\nsource = \"web\"\ndefault_ttl = \"30d\"\nallow = [\"https://Example.org\", \"http://a.test:8080\"]\n\n[seed.a]\nurl = \"HTTPS://example.org:443/spec/v2#x\"\nttl = \"7d\"\n\n[seed.b]\nurl = \"http://a.test:8080/p\"\n";

#[test]
fn a_config_is_read_with_normalised_urls() {
    let cfg = parse(GOOD).ok();
    let seeds = cfg
        .as_ref()
        .map(|c| c.seeds.iter().map(|s| s.url.as_str()).collect::<Vec<_>>());
    assert_eq!(
        seeds,
        Some(vec!["https://example.org/spec/v2", "http://a.test:8080/p"])
    );
    assert_eq!(cfg.map(|c| c.default_ttl), Some(Some("30d".to_owned())));
}

#[test]
fn bad_configs_are_refused() {
    let head = "schema = \"writfold-crawl/1\"\nallow = [\"https://example.org\"]\n";
    for bad in [
        "allow = [\"https://example.org\"]\n[seed.a]\nurl = \"https://example.org/\"\n".to_owned(),
        format!("{head}[seed.a]\nurl = \"https://other.test/\"\n"),
        "schema = \"writfold-crawl/1\"\n[seed.a]\nurl = \"https://example.org/\"\n".to_owned(),
        format!("{head}[seed.a]\nurl = \"https://example.org/\"\nttl = \"3w\"\n"),
        format!("{head}[seed.a]\nurl = \"https://u:p@example.org/\"\n"),
        format!("{head}colour = \"red\"\n[seed.a]\nurl = \"https://example.org/\"\n"),
        head.to_owned(),
    ] {
        assert!(parse(&bad).is_err(), "{bad}");
    }
}

#[test]
fn a_credential_is_never_echoed() {
    let bad = "schema = \"writfold-crawl/1\"\nallow = [\"https://example.org\"]\n[seed.a]\nurl = \"https://me:hunter2@example.org/\"\n";
    assert!(!parse(bad).err().unwrap_or_default().contains("hunter2"));
}

#[test]
fn a_fault_names_the_line_and_never_the_credential() {
    for bad in [
        "schema = \"writfold-crawl/1\"\nurl = https://me:hunter2@example.org/\n",
        "schema = \"writfold-crawl/1\"\nallow = [\"https://me:hunter2@example.org\"]\n",
        "schema = \"writfold-crawl/1\"\nallow = [\"https://example.org\"]\n[seed.a]\nurl = \"https://me:hunter2@example.org/\"\n",
    ] {
        let why = parse(bad).err().unwrap_or_default();
        assert!(why.starts_with("crawl.toml:"), "{why}");
        assert!(!why.contains("hunter2"), "{why}");
    }
}
