//! The vocabulary directories, read: each of the three is listed, and
//! each `.toml` in it is read by the reader of its schema. A directory is
//! read whole when it was listed and every file in it parsed; that is the
//! `whole` of the `search` words a place hands the kernel. A KB without
//! `.writfold/vocabulary/` is looked at once (one `stat`) and no file is
//! read. Tested IO.
use super::names::{self, Found};
use super::{DIR, KINDS, Kind, LIFECYCLES, Lifecycle, RELATIONS, Relation, RuleDecl};
use super::{KIND_SCHEMA, LIFECYCLE_SCHEMA, RELATION_SCHEMA};
use crate::defs::Problem;
use crate::defs::discover::{Lister, list, unlisted};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_sources::diag::Report;

/// One file of a directory: read, or the problem that it did not.
#[derive(Clone, Debug)]
pub struct Parsed<T> {
    /// The file's name without `.toml`: the short name it declares.
    pub stem: String,
    /// The namespace: the subdirectories under the schema's directory,
    /// joined with `/`; empty for the root namespace (#298).
    pub ns: String,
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
    /// Every namespace that could not be listed in full; `""` is the
    /// directory itself.
    pub unlisted_namespaces: Vec<String>,
    pub files: Vec<Parsed<T>>,
}

impl<T> Parsed<T> {
    /// `infra/service`, or `service` in the root.
    pub fn qname(&self) -> String {
        names::qualify(&self.ns, &self.stem)
    }
}

impl<T> Group<T> {
    /// Listed in full and every file parsed: "none" may be said of it.
    pub fn whole(&self) -> bool {
        self.unlisted.is_none() && self.files.iter().all(|f| f.value.is_ok())
    }

    /// The files that did not read, and `dir` when it did not list.
    pub fn unread_files(&self, dir: &str) -> Vec<String> {
        let files = (self.files.iter()).filter(|f| f.value.is_err());
        let mut out: Vec<String> = files.map(|f| f.shown.clone()).collect();
        out.extend(self.unlisted.as_ref().map(|_| dir.to_owned()));
        out
    }

    /// A file is there, read or not.
    pub fn found(&self) -> bool {
        !self.files.is_empty()
    }

    /// What a reference written in namespace `from` finds among the
    /// files, read or not ([`super::names::find`]).
    pub fn find(&self, from: &str, name: &str) -> Found {
        let known: Vec<String> = self.files.iter().map(Parsed::qname).collect();
        let known = known.iter().map(String::as_str);
        names::find(known, &self.unlisted_namespaces, (from, name))
    }

    /// The declaration a record's `name` finds (a record is in the root
    /// namespace), when it is one and its file read.
    pub fn get(&self, name: &str) -> Option<&T> {
        match self.find("", name) {
            Found::One(i) => self.files.get(i)?.value.as_ref().ok(),
            _ => None,
        }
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

/// A deterministic snapshot of the vocabulary declaration files loaded for
/// a query gate (#1667): sorted `(shown_path, digest)` entries and one
/// combined `sha256:` digest covering both the requested directory set and
/// every file inside it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeclSnapshot {
    pub dirs: Vec<String>,
    pub digest: String,
    pub files: Vec<(String, String)>,
    pub whole: bool,
    pub unread: Vec<String>,
}

/// Snapshot the requested vocabulary directories (`kinds`, `relations`,
/// `lifecycles`) of `vocab` (or an empty snapshot when the KB has no
/// `.writfold/vocabulary/` yet, so adding a file later changes the digest).
pub fn declarations_snapshot(
    vocab: Option<&Vocabulary>,
    kinds: bool,
    relations: bool,
    lifecycles: bool,
) -> DeclSnapshot {
    let mut dirs = Vec::new();
    let mut files: Vec<(String, String)> = Vec::new();
    let mut whole = true;
    let mut unread = Vec::new();
    if kinds {
        dirs.push("kinds".to_owned());
        if let Some(v) = vocab {
            whole = whole && v.kinds.whole();
            unread.extend(v.kinds.unread_files(KINDS));
            for f in &v.kinds.files {
                files.push((f.shown.clone(), format_decl_digest(&f.digest)));
            }
        }
    }
    if relations {
        dirs.push("relations".to_owned());
        if let Some(v) = vocab {
            whole = whole && v.relations.whole();
            unread.extend(v.relations.unread_files(RELATIONS));
            for f in &v.relations.files {
                files.push((f.shown.clone(), format_decl_digest(&f.digest)));
            }
        }
    }
    if lifecycles {
        dirs.push("lifecycles".to_owned());
        if let Some(v) = vocab {
            whole = whole && v.lifecycles.whole();
            unread.extend(v.lifecycles.unread_files(LIFECYCLES));
            for f in &v.lifecycles.files {
                files.push((f.shown.clone(), format_decl_digest(&f.digest)));
            }
        }
    }
    files.sort();
    files.dedup();
    unread.sort();
    unread.dedup();
    let mut hash = Sha256::new();
    hash.update(b"vocab-declarations-v1\n");
    for d in &dirs {
        hash.update(b"dir:");
        hash.update(d.as_bytes());
        hash.update(b"\n");
    }
    for (path, dig) in &files {
        hash.update(path.as_bytes());
        hash.update(b"=");
        hash.update(dig.as_bytes());
        hash.update(b"\n");
    }
    let digest = format!("sha256:{}", crate::hex::hex(&hash.finalize()));
    DeclSnapshot {
        dirs,
        digest,
        files,
        whole,
        unread,
    }
}

fn format_decl_digest(raw: &str) -> String {
    if raw == "unreadable" || raw.starts_with("sha256:") {
        raw.to_owned()
    } else {
        format!("sha256:{raw}")
    }
}

/// The four declaration groups (`kinds`, `relations`, `lifecycles`, `rules`).
#[derive(Clone, Debug)]
pub struct Vocabulary {
    pub kinds: Group<Kind>,
    pub relations: Group<Relation>,
    pub lifecycles: Group<Lifecycle>,
    pub rules: Group<RuleDecl>,
    /// The kinds' `is_a` as the kernel reads it ([`Vocabulary::up`]).
    pub(super) up: std::cell::OnceCell<Vec<writfold_core::vocab::Up>>,
    /// The kinds' multi-parent `is_a` graph ([`Vocabulary::is_a_graph`], #1814).
    pub(super) graph: std::cell::OnceCell<super::chain::KindGraph>,
}

impl Vocabulary {
    /// The definition files that did not read, of the directories asked.
    pub fn unread_files(&self, kinds: bool, relations: bool, lifecycles: bool) -> Vec<String> {
        let mut out = Vec::new();
        if kinds {
            out.extend(self.kinds.unread_files(KINDS));
        }
        if relations {
            out.extend(self.relations.unread_files(RELATIONS));
        }
        if lifecycles {
            out.extend(self.lifecycles.unread_files(LIFECYCLES));
        }
        out.sort();
        out.dedup();
        out
    }

    /// Every problem, deduplicated by file path so a broken `.vocab` file reports once.
    pub fn problems(&self) -> Vec<&Problem> {
        let mut seen = std::collections::BTreeSet::new();
        let mut all = Vec::new();
        for p in self
            .kinds
            .problems()
            .into_iter()
            .chain(self.relations.problems())
            .chain(self.lifecycles.problems())
            .chain(self.rules.problems())
        {
            if seen.insert(p.path.as_str()) {
                all.push(p);
            }
        }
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
        out.extend(self.rules.files.iter().map(|f| line("rule", f)));
        out.sort();
        out
    }

    /// The identity of the vocabulary: SHA-256 over its canonical normal form
    /// (independent of TOML vs `.vocab` file layout, comments, and member order, #1815).
    pub fn identity(&self) -> String {
        super::normal::meaning_identity(self)
    }
}

fn line<T>(schema: &str, file: &Parsed<T>) -> String {
    format!("{schema}\t{}\t{}", file.qname(), file.digest)
}

type Reader<T> = fn(&str, &str, &str) -> Result<T, Report>;

fn group<T>(
    root: &Path,
    (dir, schema): (&'static str, &'static str),
    reader: Reader<T>,
    lister: Lister,
) -> Group<T> {
    let found = super::walk::walk(root, dir, lister);
    let unlisted = found
        .unlisted
        .first()
        .map(|(path, why)| unlisted(path, path, why));
    let unlisted_namespaces = (found.unlisted.iter())
        .map(|(path, _)| {
            let below = path.strip_prefix(dir).unwrap_or(path);
            below.trim_start_matches('/').to_owned()
        })
        .collect();
    let mut files = Vec::new();
    for entry in found.files {
        let (ns, name) = (entry.ns, entry.name);
        let stem = name.trim_end_matches(".toml").to_owned();
        let shown = match ns.is_empty() {
            true => format!("{dir}/{name}"),
            false => format!("{dir}/{ns}/{name}"),
        };
        let (digest, text, value) = match crate::files::bytes(root.join(&shown)) {
            Err(e) => {
                let why = format!("cannot be read: {e}");
                let problem = Problem::whole(&shown, &shown, "file.unreadable", why);
                ("unreadable".to_owned(), String::new(), Err(problem))
            }
            Ok(bytes) => {
                let digest = crate::hex::hex(&Sha256::digest(&bytes));
                let text = String::from_utf8_lossy(&bytes).into_owned();
                (digest, text, parse(&bytes, (&stem, &shown), reader))
            }
        };
        files.push(Parsed {
            stem,
            ns,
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
        unlisted_namespaces,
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

/// The KB's vocabulary (`.writfold/vocabulary/**/*.vocab`), or `None` when
/// nothing is declared. Legacy TOML vocabularies are refused naming `kb vocab fmt` (#1815).
pub fn load(root: &Path) -> Option<Vocabulary> {
    load_with(root, list)
}

/// [`load`] with the directory lister given (a test lister fails).
pub fn load_with(root: &Path, lister: Lister) -> Option<Vocabulary> {
    if !present(root) {
        return None;
    }
    super::load_vocab::load_vocab_with(root, lister)
}

/// Load a legacy TOML vocabulary under `.writfold/vocabulary/{kinds,relations,lifecycles}`
/// (used exclusively by `kb vocab fmt` and `kb migrate` to upgrade to `.vocab`, #1815).
pub fn load_toml(root: &Path) -> Option<Vocabulary> {
    load_toml_with(root, list)
}

/// [`load_toml`] with a custom directory lister.
pub fn load_toml_with(root: &Path, lister: Lister) -> Option<Vocabulary> {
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
        rules: Group {
            dir: DIR,
            schema: "rule",
            unlisted: None,
            unlisted_namespaces: Vec::new(),
            files: Vec::new(),
        },
        up: std::cell::OnceCell::new(),
        graph: std::cell::OnceCell::new(),
    };
    let declared = found.kinds.found()
        || found.relations.found()
        || found.lifecycles.found()
        || !found.problems().is_empty();
    declared.then_some(found)
}
