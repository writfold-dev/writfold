//! `status ID --set WORD` on an asset or a relationship whose kind or
//! relation names a lifecycle (#278, law T said of a user's table): a
//! clean edge, a change taken only on the record, nothing out of a final
//! state, and one JSON value edited in place with every other byte kept.
mod support;

use support::vocab::{LIFE, put, put_asset, put_kind, put_relation};
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

const LIFE_PATH: &str = ".writfold/vocabulary/lifecycles/svc.toml";

fn set(target: &str, word: &str, note: Option<&str>, by: Option<&str>) -> Write {
    Write::SetStatus(SetStatus {
        target: target.into(),
        state: word.into(),
        note: note.map(str::to_owned),
        by: by.map(str::to_owned),
        ..SetStatus::default()
    })
}

fn run(w: &World, write: Write) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Write(write)))
}

fn failed(w: &World, write: Write, code: u8) -> TestResult<String> {
    match writfold_kb::run(&w.request(Verb::Write(write))) {
        Err(error) if error.exit_code() == code => Ok(error.to_string()),
        Err(error) => Err(format!("expected exit {code}, got {error}").into()),
        Ok(output) => Err(format!("expected exit {code}, got\n{}", output.text).into()),
    }
}

fn file(w: &World, path: &str) -> TestResult<String> {
    Ok(std::fs::read_to_string(w.kb.join(path))?)
}

/// The fixture with the `service` kind naming lifecycle `svc`.
fn declared() -> TestResult<World> {
    let w = world(&[])?;
    put(&w, LIFE_PATH, LIFE)?;
    put_kind(&w, "service", "lifecycle = \"svc\"\n")?;
    Ok(w)
}

const CHANGE: &str = "\"writfold_change\": {\n    \"from\": \"active\",\n    \"to\": \"retired\",\n    \"at\": \"2026-11-11T00:00:00Z\",\n    \"note\": \"the vendor shut the API down\",\n    \"by\": \"tarek\",\n    \"author\": \"unwitnessed\"\n  }";

#[test]
fn a_kind_that_names_no_lifecycle_is_refused_as_before() -> TestResult {
    let w = world(&[])?;
    let today = "refused: status --set does not write asset records in v1";
    assert_eq!(
        failed(&w, set("harbor-api", "retired", None, None), 3)?,
        today
    );
    // A vocabulary that names no lifecycle for the kind changes nothing.
    put_kind(&w, "service", "")?;
    assert_eq!(
        failed(&w, set("harbor-api", "retired", None, None), 3)?,
        today
    );
    put(&w, LIFE_PATH, LIFE)?;
    assert_eq!(
        failed(&w, set("harbor-api", "retired", None, None), 3)?,
        today
    );
    let today = "refused: status --set does not write relationship records in v1";
    let said = failed(
        &w,
        set("rel:depends-on__harbor-api__harbor-db", "x", None, None),
        3,
    )?;
    assert_eq!(said, today);
    Ok(())
}

#[test]
fn a_clean_edge_changes_one_value_and_nothing_else() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-1", "service", "planned")?;
    let before = file(&w, "inventory/assets/svc-1.json")?;
    let (text, exit) = run(&w, set("svc-1", "active", None, None))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("asset svc-1 [active]"), "{text}");
    assert_eq!(
        file(&w, "inventory/assets/svc-1.json")?,
        before.replacen("\"planned\"", "\"active\"", 1)
    );
    // The same word writes nothing, and says so.
    let (text, exit) = run(&w, set("svc-1", "active", None, None))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("note: already active") && !text.contains("written to the work tree"),
        "{text}"
    );
    assert_eq!(
        file(&w, "inventory/assets/svc-1.json")?,
        before.replacen("\"planned\"", "\"active\"", 1)
    );
    // The index equals a rebuild.
    assert_eq!(w.run(&w.request(Verb::IndexVerify))?.1, 0);
    Ok(())
}

#[test]
fn a_clean_edge_keeps_crlf_tabs_and_key_order() -> TestResult {
    let w = declared()?;
    let odd = "{\r\n\t\"lifecycle\": \"planned\",\r\n\t\"kind\": \"service\",\r\n\t\"id\": \"svc-2\",\r\n\t\"name\": \"x\"\r\n}\r\n";
    put(&w, "inventory/assets/svc-2.json", odd)?;
    let (_, exit) = run(&w, set("svc-2", "active", None, None))?;
    assert_eq!(exit, 0);
    assert_eq!(
        file(&w, "inventory/assets/svc-2.json")?,
        odd.replacen("planned", "active", 1)
    );
    Ok(())
}

#[test]
fn a_past_edge_needs_a_note_and_is_a_change_on_the_record() -> TestResult {
    let w = declared()?;
    let said = failed(&w, set("harbor-api", "retired", None, None), 3)?;
    assert_eq!(
        said,
        "refused: active -> retired is taken only on the record: add --note TEXT [--by WHO] (.writfold/vocabulary/lifecycles/svc.toml:2)"
    );
    let before = file(&w, "inventory/assets/harbor-api.json")?;
    assert_eq!(before, file(&w, "inventory/assets/harbor-api.json")?);
    let (text, exit) = run(
        &w,
        set(
            "harbor-api",
            "retired",
            Some("the vendor shut the API down"),
            Some("tarek"),
        ),
    )?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("asset harbor-api [retired]"), "{text}");
    assert!(
        text.contains(
            "note: lifecycle: active -> retired on the record: the vendor shut the API down"
        ),
        "{text}"
    );
    assert_eq!(
        file(&w, "inventory/assets/harbor-api.json")?,
        before.replacen(
            "\"lifecycle\": \"active\"",
            &format!("\"lifecycle\": \"retired\",\n  {CHANGE}"),
            1
        )
    );
    Ok(())
}

#[test]
fn nothing_leaves_a_final_state_and_unlisted_changes_are_refused() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-3", "service", "retired")?;
    let said = failed(&w, set("svc-3", "active", Some("back"), None), 3)?;
    assert_eq!(
        said,
        "refused: retired -> active is not a change lifecycle svc lists; retired is final, so nothing leaves it (.writfold/vocabulary/lifecycles/svc.toml:2)"
    );
    // A file that lists an edge out of a final state does not read (the
    // reader refuses it, as `kb lint` does): the table is then unknown and
    // nothing is written, never a change out of the final state.
    let odd = LIFE.replace(
        "past = [\"active -> retired\"]",
        "past = [\"active -> retired\", \"retired -> active\"]",
    );
    put(&w, LIFE_PATH, &odd)?;
    let said = failed(&w, set("svc-3", "active", Some("back"), None), 3)?;
    assert!(said.contains("is not declared or did not read"), "{said}");
    assert!(file(&w, "inventory/assets/svc-3.json")?.contains("\"retired\""));
    put(&w, LIFE_PATH, LIFE)?;
    put_asset(&w, "svc-4", "service", "planned")?;
    let said = failed(&w, set("svc-4", "retired", None, None), 3)?;
    assert!(
        said.starts_with("refused: planned -> retired is not a change lifecycle svc lists; from planned: active ("),
        "{said}"
    );
    let said = failed(&w, set("svc-4", "dormant", None, None), 3)?;
    assert!(
        said.contains(
            "state \"dormant\" is not a state of lifecycle svc (planned, active, retired)"
        ),
        "{said}"
    );
    assert!(file(&w, "inventory/assets/svc-4.json")?.contains("\"planned\""));
    Ok(())
}

#[test]
fn a_note_on_a_clean_only_edge_is_a_usage_error() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-5", "service", "planned")?;
    let said = failed(&w, set("svc-5", "active", Some("why"), None), 1)?;
    assert!(
        said.contains("--note and --by go with a change taken on the record"),
        "{said}"
    );
    let said = failed(&w, set("svc-5", "active", None, Some("me")), 1)?;
    assert!(said.contains("--by goes with --note"), "{said}");
    assert!(file(&w, "inventory/assets/svc-5.json")?.contains("\"planned\""));
    Ok(())
}

#[test]
fn an_edge_in_both_lists_is_taken_either_way() -> TestResult {
    let w = declared()?;
    let both = LIFE.replace(
        "past = [\"active -> retired\"]",
        "past = [\"planned -> active\", \"active -> retired\"]",
    );
    put(&w, LIFE_PATH, &both)?;
    put_asset(&w, "svc-6", "service", "planned")?;
    put_asset(&w, "svc-7", "service", "planned")?;
    assert_eq!(run(&w, set("svc-6", "active", None, None))?.1, 0);
    assert!(!file(&w, "inventory/assets/svc-6.json")?.contains("writfold_change"));
    assert_eq!(run(&w, set("svc-7", "active", Some("early"), None))?.1, 0);
    assert!(file(&w, "inventory/assets/svc-7.json")?.contains("\"note\": \"early\""));
    Ok(())
}

#[test]
fn a_managed_record_and_a_record_with_no_state_are_refused() -> TestResult {
    let w = declared()?;
    let managed = "{\"id\": \"svc-8\", \"kind\": \"service\", \"lifecycle\": \"planned\", \"writfold_catalog\": {\"name\": \"x\", \"source\": \"y\"}}\n";
    put(&w, "inventory/assets/svc-8.json", managed)?;
    let said = failed(&w, set("svc-8", "active", None, None), 3)?;
    assert!(said.contains("is managed by a catalog"), "{said}");
    let bare = "{\"id\": \"svc-9\", \"kind\": \"service\"}\n";
    put(&w, "inventory/assets/svc-9.json", bare)?;
    let said = failed(&w, set("svc-9", "active", None, None), 3)?;
    assert!(said.contains("has no lifecycle to change"), "{said}");
    assert_eq!(file(&w, "inventory/assets/svc-9.json")?, bare);
    Ok(())
}

#[test]
fn a_relationships_status_follows_its_relations_lifecycle() -> TestResult {
    let w = world(&[])?;
    put(&w, LIFE_PATH, LIFE)?;
    put_relation(&w, "hosts", "lifecycle = \"svc\"\n")?;
    let rec = "inventory/relationships/hosts__harbor-api__harbor-db.json";
    put(
        &w,
        rec,
        "{\n  \"type\": \"hosts\",\n  \"from\": \"harbor-api\",\n  \"to\": \"harbor-db\",\n  \"status\": \"planned\",\n  \"evidence\": []\n}\n",
    )?;
    let before = file(&w, rec)?;
    let id = "rel:hosts__harbor-api__harbor-db";
    let (text, exit) = run(&w, set(id, "active", None, None))?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(
        file(&w, rec)?,
        before.replacen("\"planned\"", "\"active\"", 1)
    );
    let (_, exit) = run(&w, set(id, "retired", Some("gone"), None))?;
    assert_eq!(exit, 0);
    assert!(file(&w, rec)?.contains("\"writfold_change\": {"));
    assert!(failed(&w, set(id, "active", Some("again"), None), 3)?.contains("final"));
    // A built-in relation names no lifecycle: as before.
    let said = failed(
        &w,
        set("rel:depends-on__harbor-api__harbor-db", "x", None, None),
        3,
    )?;
    assert!(
        said.contains("does not write relationship records in v1"),
        "{said}"
    );
    Ok(())
}

fn head(w: &World) -> TestResult<String> {
    Ok(git(&w.kb, &["rev-parse", "HEAD"])?.trim().to_owned())
}

fn since(w: &World, rev: &str) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::VocabSince { since: rev.into() }))
}

#[test]
fn since_flags_a_hand_edit_and_not_a_recorded_change_or_a_new_record() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-a", "service", "active")?;
    put_asset(&w, "svc-b", "service", "active")?;
    put_asset(&w, "svc-c", "service", "active")?;
    let rev = head(&w)?;
    // A hand edit that leaves the table: active -> planned lists no change.
    let a = file(&w, "inventory/assets/svc-a.json")?.replace("active", "planned");
    std::fs::write(w.kb.join("inventory/assets/svc-a.json"), a)?;
    // A past edge made by hand, with no writfold_change.
    let b = file(&w, "inventory/assets/svc-b.json")?.replace("active", "retired");
    std::fs::write(w.kb.join("inventory/assets/svc-b.json"), b)?;
    // A past edge made by the verb: on the record.
    assert_eq!(run(&w, set("svc-c", "retired", Some("done"), None))?.1, 0);
    // A record born since REV is not judged, whatever its state.
    put_asset(&w, "svc-d", "service", "retired")?;
    let (text, exit) = since(&w, &rev)?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("asset svc-a [planned]") && text.contains("!vocab=off-table"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "active -> planned since {rev}; lifecycle svc lists no such change"
        )),
        "{text}"
    );
    assert!(
        text.contains("lifecycle svc takes it only on the record, and the record has no writfold_change for it"),
        "{text}"
    );
    assert!(text.contains("asset svc-b [retired]"), "{text}");
    assert!(!text.contains("svc-c") && !text.contains("svc-d"), "{text}");
    assert!(text.contains("off-table=2"), "{text}");
    Ok(())
}

#[test]
fn since_sees_a_change_out_of_a_final_state_and_a_rev_that_is_not_local() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-e", "service", "retired")?;
    let rev = head(&w)?;
    let e = file(&w, "inventory/assets/svc-e.json")?.replace("retired", "active");
    std::fs::write(w.kb.join("inventory/assets/svc-e.json"), e)?;
    let (text, exit) = since(&w, &rev)?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("retired is final in lifecycle svc"), "{text}");
    // A REV that is not in this clone: untyped, never "no change".
    let (text, exit) = since(&w, "0123456789abcdef0123456789abcdef01234567")?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("history-not-local") && !text.contains("off-table"),
        "{text}"
    );
    // Nothing changed since HEAD once the edit is committed: nothing flagged.
    put(&w, "NOTES.md", "x\n")?;
    let (text, _) = since(&w, "HEAD")?;
    assert!(text.contains("off-table=0"), "{text}");
    Ok(())
}
