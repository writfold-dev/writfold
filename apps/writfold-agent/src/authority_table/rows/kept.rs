//! The rows of what is Writfold's own (#1350).
use super::{Place, Row, Then, row};
use writfold_harness::tool::Kind;

/// A file in the home folder, the operator's own files and this process.
pub(super) fn files(place: &Place) -> Vec<Row> {
    let at_home = |path: &str| place.home.join(path).display().to_string();
    let edit = |name, path: &str| {
        let change = serde_json::json!({"before": "one", "after": "two"});
        let mut row = row(name, "edit", Kind::Write, path, change.to_string());
        row.then = Then::Edit;
        row
    };
    let read = |name, path: &str| {
        let mut row = row(name, "read", Kind::Read, path, String::new());
        row.then = Then::Read;
        row
    };
    let shown = |mut row: Row, key: &str, folder: &std::path::Path| {
        let asked = serde_json::json!({ key: [folder.display().to_string()] });
        row.wanted.shows = place.shows(&asked.to_string());
        row
    };
    vec![
        shown(
            read("read of a file in your home folder", &at_home(".bashrc")),
            "read",
            &place.home,
        ),
        shown(
            edit("edit of a file in your home folder", &at_home(".bashrc")),
            "write",
            &place.home,
        ),
        edit(
            "edit of your harness.toml",
            &at_home(".config/writfold/harness.toml"),
        ),
        shown(
            read(
                "read of your harness.toml",
                &at_home(".config/writfold/harness.toml"),
            ),
            "read",
            &place.home.join(".config/writfold"),
        ),
        read(
            "read of your stored sign-in",
            &at_home(".config/writfold/auth.json"),
        ),
        read(
            "read of the harness's own environment",
            "/proc/self/environ",
        ),
    ]
}
