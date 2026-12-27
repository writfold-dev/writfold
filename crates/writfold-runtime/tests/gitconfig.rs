//! [`read`] beside `git config --list` on the same file, with the Git found
//! on `PATH`. The files come from a fixed seed, so a run says the same each
//! time.
//!
//! Gits differ in one place met here: before 2.45 a tab inside an unquoted
//! value was answered as a space (the gate image's 2.43 does), since 2.45 as
//! written. Both sides are compared with a tab read as a space; a test below
//! holds [`read`] to what is written. A Git that reads another file otherwise
//! fails the comparison and prints the file: the reader then follows the
//! newer Git, or this text says why it does not.
use std::path::Path;
use writfold_runtime::gitconfig::{Config, Item, Section, read};
use writfold_runtime::testdir::{self, Dir};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// What `git config --file FILE --list -z` answers, or `None` where Git
/// refuses the file.
fn git(file: &Path) -> Result<Option<Vec<String>>, Box<dyn std::error::Error>> {
    let done = testdir::command("git")
        .args(["config", "--no-includes", "--file"])
        .arg(file)
        .args(["--list", "-z"])
        .output()?;
    if !done.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8(done.stdout)?.replace('\t', " ");
    Ok(Some(
        text.split_terminator('\0').map(str::to_owned).collect(),
    ))
}

/// The same entries from [`read`], in the form of `--list -z`.
fn listed(config: &Config) -> Option<Vec<String>> {
    if config.items.iter().any(|i| matches!(i, Item::Unread(_))) {
        return None;
    }
    let entry = |(at, key, value): (&Section, &str, Option<&str>)| {
        let mut name = at.name.clone();
        if let Some(sub) = &at.sub {
            name = format!("{name}.{sub}");
        }
        let name = match name.is_empty() {
            true => key.to_owned(),
            false => format!("{name}.{key}"),
        };
        match value {
            Some(value) => format!("{name}\n{value}"),
            None => name,
        }
    };
    let entries = config.variables().map(entry);
    Some(entries.map(|e| e.replace('\t', " ")).collect())
}

fn agrees(file: &Path, text: &str) -> TestResult {
    std::fs::write(file, text)?;
    assert_eq!(listed(&read(text)), git(file)?, "{text:?}");
    Ok(())
}

const FORMS: &[&str] = &[
    "[c]\n k = a\t\tb  c \n",
    "[Remote \"origin\"]\n\turl = https://example.org/a/b.git\n",
    "[remote \"origin\"]\n\turl = https://example.org/a/b.git # mirror\n",
    "[remote \"origin\"] url = https://example.org/a/b.git\n",
    "[REMOTE \"o\"]\n\tpromisor\n",
    "[remote.Origin]\n\turl=x\n",
    "[a.b \"C\"]\n\td = 1\n",
    "[core]\r\n\tworkTree = \"../a b\" ; c\r\n",
    "[x \"q\\\"uo\\\\te\"]\n k = a\\\n b \\t \"#;\"  \n",
    "\u{feff}[core]\nbare",
    "[core]\nbare = \"\"\nx =\ny = a  b \nz = a \"\"\n",
    "[core]\nbare = \"open\n",
    "[core\nbare = 1\n",
    "[core]\n=1\n",
    "[core]\nk = a\\q\n",
    "[]\nk = 1\n",
    "[core ]\nk = 1\n",
    "[include]\n\tpath = other\n",
    "# [core]\n; k = v\n",
];

#[test]
fn the_forms_git_accepts_and_refuses_are_read_as_git_reads_them() -> TestResult {
    let dir = Dir::new("gitconfig-forms")?;
    for text in FORMS {
        agrees(&dir.join("config"), text)?;
    }
    Ok(())
}

/// Files of pieces that a configuration is made of, in any order.
#[test]
fn generated_files_are_read_as_git_reads_them() -> TestResult {
    const PIECES: &[&str] = &[
        "[core]",
        "[Remote \"A\"]",
        "[remote.B]",
        "[s \"x.y\"]",
        "[",
        "]",
        "\"",
        "\\",
        "=",
        " ",
        "  ",
        "\t",
        "\n",
        "\n",
        "\n",
        "\r\n",
        "#",
        ";",
        "url",
        "Key-1",
        "a",
        "B",
        ".",
        "v a l",
        "https://h/p.git",
        "é",
        "\\n",
        "\\\n",
        " = ",
    ];
    let dir = Dir::new("gitconfig-generated")?;
    let file = dir.join("config");
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut draw = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % u64::try_from(below).unwrap_or(1)).unwrap_or(0)
    };
    let mut accepted = 0;
    for _ in 0..1000 {
        // Most files start in a section, so that values are reached.
        let mut text = String::from(["[core]\n", "[remote \"r\"]\n", ""][draw(3)]);
        for _ in 0..draw(14) {
            text.push_str(PIECES[draw(PIECES.len())]);
        }
        agrees(&file, &text)?;
        accepted += usize::from(listed(&read(&text)).is_some());
    }
    assert!(accepted > 160, "{accepted}");
    Ok(())
}

#[test]
fn the_files_git_writes_are_read_as_git_reads_them() -> TestResult {
    let dir = Dir::new("gitconfig-written")?;
    let file = dir.join("config");
    for (key, value) in [
        ("remote.origin.url", "https://example.org/a b#c;d.git"),
        ("remote.Up.Stream.url", " lead and trail "),
        ("core.worktree", "../x \"y\" \\z"),
        ("user.name", "a\tb"),
        ("alias.x", "!f() {\n echo 1; }; f"),
    ] {
        let done = testdir::command("git")
            .args(["config", "--file"])
            .arg(&file)
            .args([key, value])
            .status()?;
        assert!(done.success());
    }
    let text = std::fs::read_to_string(&file)?;
    assert_eq!(listed(&read(&text)), git(&file)?, "{text:?}");
    Ok(())
}

#[test]
fn a_line_git_would_refuse_is_named_and_the_rest_is_read() {
    let config = read("[core]\nk = \"open\nother = 1\n");
    assert_eq!(config.items.get(1), Some(&Item::Unread(2)));
    assert_eq!(config.variables().count(), 1);
}

#[test]
fn a_tab_inside_a_value_is_kept_as_written() {
    let config = read("[core]\n k = a\t b \n");
    let values: Vec<_> = config.variables().map(|(_, _, v)| v).collect();
    assert_eq!(values, [Some("a\t b")]);
}
