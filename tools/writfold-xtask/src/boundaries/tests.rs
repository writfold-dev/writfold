//! Small planted crates: the check must say each of these, and only these.
use super::{Member, Outcome, check, list};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

type Done = Result<(), Box<dyn std::error::Error>>;

struct Planted(PathBuf);

impl Drop for Planted {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `low` may not use `high`; `high` uses `low`.
const LIST: &str = "[crate.writfold-kb]\norder = [\"bottom\", \"top\"]\nagainst = []\n\
    [crate.writfold-kb.component]\nbottom = [\"low\"]\ntop = [\"high\", \"crate\"]\n";

const BASE: &[(&str, &str)] = &[
    ("lib.rs", "mod low;\nmod high;\n"),
    ("low.rs", "pub fn a() {}\n"),
    (
        "high.rs",
        "pub struct Thing;\npub fn b() { crate::low::a() }\n",
    ),
];

fn planted(name: &str, list: &str, files: &[(&str, &str)]) -> std::io::Result<Planted> {
    // Tests run side by side and share names.
    static PLANTED: AtomicUsize = AtomicUsize::new(0);
    let number = PLANTED.fetch_add(1, Ordering::Relaxed);
    let place = format!("writfold-boundaries-{}-{number}-{name}", std::process::id());
    let root = Planted(std::env::temp_dir().join(place));
    let src = root.0.join("crates/writfold-kb/src");
    fs::create_dir_all(&src)?;
    fs::write(root.0.join("boundaries.toml"), list)?;
    for (path, text) in BASE.iter().chain(files) {
        let path = src.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
    }
    Ok(root)
}

fn judged(planted: &Planted) -> Result<Outcome, String> {
    let member = Member {
        name: "writfold-kb".to_owned(),
        directory: planted.0.join("crates/writfold-kb"),
    };
    check(&planted.0, &[member], true)
}

fn findings(name: &str, list: &str, files: &[(&str, &str)]) -> Result<Vec<String>, String> {
    let root = planted(name, list, files).map_err(|error| error.to_string())?;
    let outcome = judged(&root)?;
    Ok(outcome
        .diagnostics
        .iter()
        .map(|d| {
            let text = |key: &str| d[key].as_str().unwrap_or_default();
            format!(
                "{}:{} {} {}",
                text("path"),
                d["line"],
                text("rule"),
                text("message")
            )
        })
        .collect())
}

/// `low.rs` as given must be refused for `low -> high`, on `line`.
fn upward(name: &str, low: &str, line: usize, files: &[(&str, &str)]) -> Done {
    let mut all = vec![("low.rs", low)];
    all.extend_from_slice(files);
    let found = findings(name, LIST, &all)?;
    let place = format!("low.rs:{line} boundary writfold-kb: low -> high");
    match found.as_slice() {
        [only] if only.contains(&place) => Ok(()),
        _ => Err(format!("{name}: {found:?}").into()),
    }
}

#[test]
fn a_reference_against_the_order_is_named_however_it_is_written() -> Done {
    let root = "mod low;\nmod high;\n";
    for (name, low, line) in [
        ("plain", "pub fn a() {\n crate::high::b()\n}\n", 2),
        ("group", "use crate::{\n high::{self, Thing as T},\n};\n", 2),
        ("renamed", "\nuse crate::high as other;\n", 2),
        ("super", "use super::high::Thing;\n", 1),
        (
            "inline",
            "mod in_ {\n use super::super::high::Thing;\n}\n",
            2,
        ),
        ("self", "use self::super::high::Thing;\n", 1),
        (
            "macro",
            "pub fn a() { println!(\"{}\", crate::high::b()) }\n",
            1,
        ),
        (
            "dollar",
            "macro_rules! m {\n () => { $crate::high::b() };\n}\n",
            2,
        ),
        (
            "braces",
            "macro_rules! m {\n () => { use crate::{high::Thing}; };\n}\n",
            2,
        ),
        (
            "serde",
            "struct S {\n #[serde(with = \"crate::high\")]\n f: u8,\n}\n",
            2,
        ),
        ("qualified", "fn a(_: <u8 as crate::high::T>::A) {}\n", 1),
        (
            "any",
            "#[cfg(any(test, unix))]\nuse crate::high::Thing;\n",
            2,
        ),
        ("not", "#[cfg(not(test))]\nuse crate::high::Thing;\n", 2),
    ] {
        let mut low = low.to_owned();
        if name == "any" || name == "not" {
            low.push('\n');
        }
        upward(name, &low, line, &[("lib.rs", root)])?;
    }
    Ok(())
}

#[test]
fn a_re_export_does_not_hide_the_module() -> Done {
    let named = "use crate::Thing;\n";
    let at_root = "mod low;\nmod high;\npub use high::Thing;\n";
    upward("root", named, 1, &[("lib.rs", at_root)])?;
    let renamed = "mod low;\nmod high;\npub use self::high::Thing as Other;\n";
    upward("as", "use crate::Other;\n", 1, &[("lib.rs", renamed)])?;
    let glob = "mod low;\nmod high;\npub use high::*;\n";
    upward("glob", named, 1, &[("lib.rs", glob)])?;
    let twice = "mod low;\nmod high;\nmod front;\npub use front::Thing;\n";
    let front = ("front.rs", "pub use crate::high::Thing;\n");
    let list = LIST.replace("\"low\"", "\"low\", \"front\"");
    let found = findings(
        "through",
        &list,
        &[("lib.rs", twice), front, ("low.rs", named)],
    )?;
    assert!(
        found
            .iter()
            .any(|f| f.contains("low -> high") && f.contains("re-exported by front")),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn what_would_hide_the_modules_is_refused() -> Done {
    for (name, low) in [
        ("glob", "use super::*;\n"),
        ("alias", "use crate as root;\n"),
        ("super-alias", "use super as root;\n"),
        ("extern", "extern crate self as me;\n"),
    ] {
        let found = findings(name, LIST, &[("low.rs", low)])?;
        assert!(
            found.len() == 1 && found[0].contains("low.rs:1 boundary-refused"),
            "{name}: {found:?}"
        );
    }
    let found = findings("unreached", LIST, &[("stray.rs", "")])?;
    assert!(
        found[0].contains("stray.rs:1 boundary-refused"),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn test_code_changes_nothing() -> Done {
    let low = "#[cfg(test)]\nuse crate::high::Thing;\n\
        #[cfg(all(test, unix))]\nmod one { use crate::high::Thing; }\n\
        #[cfg(test)]\nmod tests;\n\
        #[test]\nfn t() { crate::high::b() }\n\
        #[cfg(kani)]\nmod proofs { use super::super::high::Thing; }\n\
        fn a() { #[cfg(test)] crate::high::b(); }\n\
        /// [`crate::high::b`]\nfn d() { let _ = \"crate::high\"; }\n";
    let tests = ("low/tests.rs", "use crate::high::Thing;\n");
    let found = findings("tests", LIST, &[("low.rs", low), tests])?;
    assert!(found.is_empty(), "{found:?}");
    // A file is test code by its `cfg`, not by its name.
    let named = ("low/test_names.rs", "use crate::high::Thing;\n");
    let low = "mod test_names;\n";
    let found = findings("name", LIST, &[("low.rs", low), named])?;
    assert!(found[0].contains("low -> high"), "{found:?}");
    Ok(())
}

#[test]
fn a_new_module_is_claimed_by_somebody() -> Done {
    let lib = ("lib.rs", "mod low;\nmod high;\nmod fresh;\n");
    let found = findings("fresh", LIST, &[lib, ("fresh.rs", "")])?;
    assert!(
        found.len() == 1 && found[0].contains("new module `fresh` is claimed by no component"),
        "{found:?}"
    );
    let gone = LIST.replace("\"low\"", "\"low\", \"gone\"");
    let found = findings("gone", &gone, &[])?;
    assert!(
        found[0].contains("`gone` is claimed and is no module"),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn the_list_only_shrinks() -> Done {
    let row = |sites: usize| {
        let row =
            format!("against = [\n  {{ from = \"low\", to = \"high\", sites = {sites} }},\n]");
        LIST.replace("against = []", &row)
    };
    let one = [("low.rs", "use crate::high::Thing;\n")];
    assert!(findings("listed", &row(1), &one)?.is_empty());
    let two = [("low.rs", "use crate::high::{Thing, b};\n")];
    let grown = findings("grown", &row(1), &two)?;
    assert!(
        grown.len() == 1 && grown[0].contains("2 references, 1 listed"),
        "{grown:?}"
    );
    for (name, listed, files) in [("removed", 1, &[][..]), ("smaller", 3, &two[..])] {
        let found = findings(name, &row(listed), files)?;
        assert!(
            found.len() == 1 && found[0].contains("boundaries.toml:4 boundary-stale"),
            "{name}: {found:?}"
        );
    }
    // Lowering brings the list to the code and never past it.
    for (name, listed, files, after) in [
        ("lower", 3, &two[..], row(2)),
        (
            "drop",
            1,
            &[][..],
            row(1).replace("  { from = \"low\", to = \"high\", sites = 1 },\n", ""),
        ),
        ("raise", 1, &two[..], row(1)),
    ] {
        let list = row(listed);
        let root = planted(name, &list, files)?;
        let outcome = judged(&root)?;
        let plans = list::read(&list)?;
        let (lowered, _) = list::lowered(&list, &plans, |name, from, to| {
            let key = (name.to_owned(), from.to_owned(), to.to_owned());
            Some(outcome.against.get(&key).copied().unwrap_or(0))
        });
        assert_eq!(lowered, after, "{name}");
    }
    Ok(())
}

#[test]
fn the_list_is_read_strictly() {
    for wrong in [
        "order = []\n",
        "[crate.a]\nother = []\n",
        "[crate.a]\nagainst = [\n{ from = \"a\", to = \"b\" },\n]\n",
        "[crate.a]\norder = [a]\n",
        "[crate.a.component]\n",
    ] {
        assert!(list::read(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn the_report_counts_the_cycle() -> Done {
    let low = ("low.rs", "pub fn a() { crate::high::b() }\n");
    let root = planted("cycle", LIST, &[low])?;
    let summary = judged(&root)?.summaries.join("\n");
    let wanted = "2 modules, 2 edges, 2 references; largest cycle 2 modules, 3 lines; \
        against the order 1 edges, 1 references";
    assert!(summary.contains(wanted), "{summary}");
    Ok(())
}

#[test]
fn a_git_started_outside_the_one_place_is_refused() -> Done {
    for (name, planted_code) in [
        (
            "kb",
            "pub fn a() { let _ = std::process::Command::new(\"git\"); }\n",
        ),
        (
            "full",
            "pub fn a() { let _ = Command::new(\"/usr/bin/git\").arg(\"x\"); }\n",
        ),
        (
            "looked-up",
            "pub fn a(d: &std::path::Path) { d.join(\"git\"); }\n",
        ),
    ] {
        let found = findings(name, LIST, &[("low.rs", planted_code)])?;
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        assert!(
            found.iter().all(|one| one.contains("low.rs:1")),
            "{found:?}"
        );
    }
    let test_code = "pub fn a() {}\n#[cfg(test)]\nmod t { fn b() { Command::new(\"git\"); } }\n";
    assert_eq!(
        findings("test-code", LIST, &[("low.rs", test_code)])?,
        [""; 0]
    );
    Ok(())
}

#[test]
fn a_rename_outside_the_one_place_is_refused() -> Done {
    for (name, planted_code) in [
        (
            "plain",
            "pub fn a() { let _ = std::fs::rename(\"a\", \"b\"); }\n",
        ),
        (
            "short",
            "pub fn a() { let _ = fs::hard_link(\"a\", \"b\"); }\n",
        ),
        (
            "handed-on",
            "pub fn a(r: std::io::Result<()>) { r.and_then(|()| std::fs::rename(\"a\", \"b\")); }\n",
        ),
    ] {
        let found = findings(name, LIST, &[("low.rs", planted_code)])?;
        assert_eq!(found.len(), 1, "{name}: {found:?}");
    }
    let test_code =
        "pub fn a() {}\n#[cfg(test)]\nmod t { fn b() { std::fs::rename(\"a\", \"b\"); } }\n";
    assert_eq!(
        findings("rename-in-a-test", LIST, &[("low.rs", test_code)])?,
        [""; 0]
    );
    Ok(())
}
