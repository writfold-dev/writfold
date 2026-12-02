//! The vocabulary directories, read: each of the three is listed, and
//! each `.toml` in it is read by the reader of its schema. A directory is
//! read whole when it was listed and every file in it parsed; that is the
//! `whole` of the `search` words a place hands the kernel. A KB without
//! `.writfold/vocabulary/` is looked at once (one `stat`) and no file is
//! read. Tested IO.
use super::{DIR, KINDS, Kind, LIFECYCLES, Lifecycle, RELATIONS, Relation};
use super::{KIND_SCHEMA, LIFECYCLE_SCHEMA, RELATION_SCHEMA};
use crate::defs::Problem;
use crate::gate::discover::{Lister, classify, list, unlisted};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_core::diag::Report;

/// One file of a directory: read, or the problem that it did not.
#[derive(Clone, Debug)]
pub struct Parsed<T> {
    pub stem: String,
    /// As rows show it: `.writfold/vocabulary/kinds/service.toml`.
    pub shown: String,
    /// SHA-256 of the file's bytes, in hex; `unreadable` when it was not.
    pub digest: String,
    /// The file's text, empty when it could not be read as text.
    pub text: String,
    pub value: Result<T, Problem>,
}

/// One directory: what was listed, and what each file said.
#[derive(Clone, Debug)]
pub struct Group<T> {
    pub dir: &'static str,
    pub schema: &'static str,
    /// Why the directory could not be listed in full.
    pub unlisted: Option<Problem>,
    pub files: Vec<Parsed<T>>,
}

impl<T> Group<T> {
    /// Listed in full and every file parsed: "none" may be said of it.
    pub fn whole(&self) -> bool {
        self.unlisted.is_none() && self.files.iter().all(|f| f.value.is_ok())
    }

    /// A file is there, read or not.
    pub fn found(&self) -> bool {
        !self.files.is_empty()
    }

    /// The declaration named `stem`, when its file read.
    pub fn get(&self, stem: &str) -> Option<&T> {
        let file = self.files.iter().find(|f| f.stem == stem)?;
        file.value.as_ref().ok()
    }

    /// Every declaration that read, in file-name order.
    pub fn read(&self) -> impl Iterator<Item = &T> {
        self.files.iter().filter_map(|f| f.value.as_ref().ok())
    }

    /// Every problem of the directory: its listing, then its files.
    pub fn problems(&self) -> Vec<&Problem> {
        let files = self.files.iter().filter_map(|f| f.value.as_ref().err());
        self.unlisted.iter().chain(files).collect()
    }
}

/// The three directories.
#[derive(Clone, Debug)]
pub struct Vocabulary {
    pub kinds: Group<Kind>,
    pub relations: Group<Relation>,
    pub lifecycles: Group<Lifecycle>,
}

impl Vocabulary {
    /// Every problem, kinds first.
    pub fn problems(&self) -> Vec<&Problem> {
        let mut all = self.kinds.problems();
        all.extend(self.relations.problems());
        all.extend(self.lifecycles.problems());
        all
    }

    /// The faults of every definition that did not read, as one report.
    pub fn report(&self) -> Report {
        let mut report = Report::default();
        for problem in self.problems() {
            report.extend(problem.report.clone());
        }
        report
    }

    /// `<schema>\t<name>\t<file digest>`, one line per file, sorted.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.extend(self.kinds.files.iter().map(|f| line(KIND_SCHEMA, f)));
        out.extend(
            self.relations
                .files
                .iter()
                .map(|f| line(RELATION_SCHEMA, f)),
        );
        out.extend(
            self.lifecycles
                .files
                .iter()
                .map(|f| line(LIFECYCLE_SCHEMA, f)),
        );
        out.sort();
        out
    }

    /// The identity of the vocabulary: SHA-256 over [`Vocabulary::lines`].
    pub fn identity(&self) -> String {
        let mut material = self.lines().join("\n");
        material.push('\n');
        crate::index::hex(&Sha256::digest(material.as_bytes()))
    }
}

fn line<T>(schema: &str, file: &Parsed<T>) -> String {
    format!("{schema}\t{}\t{}", file.stem, file.digest)
}

type Reader<T> = fn(&str, &str, &str) -> Result<T, Report>;

fn group<T>(
    root: &Path,
    (dir, schema): (&'static str, &'static str),
    reader: Reader<T>,
    lister: Lister,
) -> Group<T> {
    let (_, mut names, why) = classify(&root.join(dir), lister);
    names.retain(|n| n.ends_with(".toml") && !n.starts_with('.'));
    names.sort();
    let unlisted = why.map(|why| unlisted(dir, dir, &why));
    let mut files = Vec::new();
    for name in names {
        let stem = name.trim_end_matches(".toml").to_owned();
        let shown = format!("{dir}/{name}");
        let (digest, text, value) = match std::fs::read(root.join(&shown)) {
            Err(e) => {
                let why = format!("cannot be read: {e}");
                let problem = Problem::whole(&shown, &shown, "file.unreadable", why);
                ("unreadable".to_owned(), String::new(), Err(problem))
            }
            Ok(bytes) => {
                let digest = crate::index::hex(&Sha256::digest(&bytes));
                let text = String::from_utf8_lossy(&bytes).into_owned();
                (digest, text, parse(&bytes, (&stem, &shown), reader))
            }
        };
        files.push(Parsed {
            stem,
            shown,
            digest,
            text,
            value,
        });
    }
    Group {
        dir,
        schema,
        unlisted,
        files,
    }
}

fn parse<T>(bytes: &[u8], (stem, shown): (&str, &str), reader: Reader<T>) -> Result<T, Problem> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        let why = "is not UTF-8 text".to_owned();
        return Err(Problem::whole(shown, shown, "file.unreadable", why));
    };
    reader(text, stem, shown).map_err(|report| Problem {
        path: shown.to_owned(),
        report,
    })
}

/// Whether `.writfold/vocabulary` is there to be read (one `stat`).
fn present(root: &Path) -> bool {
    match std::fs::symlink_metadata(root.join(DIR)) {
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        Ok(_) => true,
    }
}

/// The KB's vocabulary, or `None` when nothing is declared: no
/// directory, or no file in any of the three.
pub fn load(root: &Path) -> Option<Vocabulary> {
    load_with(root, list)
}

/// [`load`] with the directory lister given (a test lister fails).
pub fn load_with(root: &Path, lister: Lister) -> Option<Vocabulary> {
    if !present(root) {
        return None;
    }
    let found = Vocabulary {
        kinds: group(root, (KINDS, KIND_SCHEMA), super::decl::kind, lister),
        relations: group(
            root,
            (RELATIONS, RELATION_SCHEMA),
            super::decl::relation,
            lister,
        ),
        lifecycles: group(
            root,
            (LIFECYCLES, LIFECYCLE_SCHEMA),
            super::decl_life::lifecycle,
            lister,
        ),
    };
    let declared = found.kinds.found()
        || found.relations.found()
        || found.lifecycles.found()
        || !found.problems().is_empty();
    declared.then_some(found)
}
