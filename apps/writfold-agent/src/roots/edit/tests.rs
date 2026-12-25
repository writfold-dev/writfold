use super::*;

/// Files the reader takes, with what a hand may write around the list.
fn files() -> Vec<String> {
    let head = "schema = \"writfold-harness/1\"\n";
    let bodies = [
        "",
        "# mine\n",
        "[effects]\nnetwork = \"ask\"\n",
        "[model]\n",
        "[model]\nid = \"big\"\neffort = \"high\"\n",
        "[model]\n# who may help\nchildren = []\n",
        "[model]\nchildren = [\n  # none yet\n]\n",
        "[model]\nchildren = [ { id = \"a\" } ]\n",
        "[model]\nchildren = [{ id = \"a\" }, { id = \"b\", note = \"x # ] {\" }] # two\n",
        "[model]\nchildren = [ # the list\n  # first\n  { id = \"a\", efforts = [\"low\"] }, # cheap\n\n  { id = \"b\" }\n]\nstrict = true\n\n[screen]\n",
        "[model]\nchildren = [\n  { id = \"a\" },\n]\n# after\n",
    ];
    let mut all = Vec::new();
    for body in bodies {
        let file = format!("{head}{body}");
        all.push(file.replace('\n', "\r\n"));
        all.push(file.trim_end().to_owned());
        all.push(file);
    }
    all
}

/// The lines that are not the ones the edit may make.
fn others(text: &str) -> Vec<&str> {
    let made = ["children = [", "]", "[model]"];
    (text.lines())
        .filter(|line| !made.contains(line) && !line.contains("\"added\""))
        .collect()
}

#[test]
fn allowing_and_then_disallowing_leaves_every_other_line() -> Result<(), String> {
    for file in files() {
        let with = allow(&file, "added", true)?;
        let said = super::super::parse(&with)?.children.unwrap_or_default();
        assert_eq!(
            said.first().map(|one| one.id.as_str()),
            Some("added"),
            "{with}"
        );
        // Every line of the file is still there, in order.
        let mut rest = with.lines();
        for line in file.lines() {
            let one_line_list = line.starts_with("children = [") && line.contains(']');
            assert!(
                one_line_list || rest.any(|kept| kept == line),
                "{line:?} of {file:?} is gone from {with:?}"
            );
        }
        let back = allow(&with, "added", false)?;
        match file.contains("children") {
            true => assert_eq!(back.trim_end(), file.trim_end(), "{with:?}"),
            false => assert_eq!(others(&back), others(&file), "{with:?}"),
        }
    }
    Ok(())
}

#[test]
fn disallowing_a_listed_model_keeps_the_comments_of_its_line() -> Result<(), String> {
    let file = "schema = \"writfold-harness/1\"\n[model]\nchildren = [\n  # first\n  { id = \"a\" }, # cheap\n  { id = \"b\" },\n]\n";
    let out = allow(file, "a", false)?;
    assert_eq!(
        out,
        "schema = \"writfold-harness/1\"\n[model]\nchildren = [\n  # first\n  # cheap\n  { id = \"b\" },\n]\n"
    );
    assert_eq!(
        allow(&out, "b", false)?,
        "schema = \"writfold-harness/1\"\n[model]\nchildren = [\n  # first\n  # cheap\n]\n"
    );
    Ok(())
}

#[test]
fn a_file_it_cannot_read_is_not_touched() {
    for file in ["schema = 1", "[model]\nchildren = [", "what"] {
        assert!(allow(file, "a", true).is_err(), "{file}");
    }
    let file = "schema = \"writfold-harness/1\"\n";
    assert!(allow(file, "a b", true).is_err());
    assert!(allow(file, "a\"]", true).is_err());
}

#[test]
fn a_kept_origin_joins_the_list_and_every_other_byte_stays() -> Result<(), String> {
    let schema = "schema = \"writfold-harness/1\"\n";
    let has = |text: &str| -> Result<Vec<String>, String> {
        Ok(super::super::parse(text)?
            .web_allow
            .map_or_else(Vec::new, |(list, _)| list))
    };
    let new = keep_web(schema, "https://docs.rs")?;
    assert_eq!(
        new,
        format!("{schema}\n[web]\nallow = [\"https://docs.rs\"]\n")
    );
    assert_eq!(keep_web(&new, "https://docs.rs")?, new);
    let held = format!("{schema}[web]\n# mine\nallow = [\"https://a.example\"]\n[screen]\n");
    let out = keep_web(&held, "https://b.example")?;
    assert_eq!(
        out,
        held.replace("allow = [", "allow = [\"https://b.example\", ")
    );
    assert_eq!(has(&out)?, ["https://b.example", "https://a.example"]);
    let empty = format!("{schema}[web]\nallow = []\n");
    assert_eq!(
        has(&keep_web(&empty, "https://c.example")?)?,
        ["https://c.example"]
    );
    let bare = format!("{schema}[web]\n");
    assert_eq!(
        has(&keep_web(&bare, "https://c.example")?)?,
        ["https://c.example"]
    );
    assert!(keep_web(schema, "https://a\"b").is_err());
    assert!(keep_web("nonsense", "https://c.example").is_err());
    Ok(())
}
