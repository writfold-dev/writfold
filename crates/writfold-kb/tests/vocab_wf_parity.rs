//! Generated parity of the sema with the proved checker (#336): random
//! small vocabularies (a few kinds, relations and lifecycles, some in a
//! namespace, with parents, lifecycles, ends, bounds and `[needs]` keys
//! that may name nothing, loop or cross), written as files, read by the
//! shipped readers and judged by `sema::of_vocabulary`. Each is held to
//! what `writfold_core::ontology::check` says of it (`sema::faults`):
//!
//! - the report has an error exactly when the checker found a fault;
//! - the error codes are the codes of the faults
//!   (`fixtures/vocabulary-wf/codes.toml`), but a broken chain, which is
//!   said once as the loop (`ref.cycle`) or not at all when it ends at an
//!   undeclared parent (`ref.undefined`);
//! - a lifecycle conflict is said once per kind (not when either lifecycle
//!   names nothing: that name is said), and a pair of bounds the wrong way
//!   round once per field.
//!
//! The minimal case where the sema before the checker disagreed is
//! `fixtures/vocabulary-wf/life-conflict-far`. Tested, not proved: the
//! checker is proved (`wf_check_implements`); reading and rendering are not.
use std::collections::BTreeSet;
use std::path::Path;
use writfold_core::ontology::Fault;
use writfold_kb::vocab::sema;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n.max(1) as u64)).unwrap_or(0)
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len())]
    }
}

const KINDS: [&str; 6] = ["a", "b", "c", "d", "ns/e", "ns/a"];
const LIVES: [&str; 3] = ["l1", "l2", "ns/l1"];
const STATES: [&str; 3] = ["s1", "s2", "s3"];

/// A reference to a name of `pool`, short or qualified, or one of `missing`.
fn reference(r: &mut Rng, pool: &[&str], missing: &[&str]) -> String {
    if r.chance(5) {
        return r.pick(missing).to_owned();
    }
    let name = r.pick(pool);
    match name.split_once('/') {
        Some((_, short)) if r.chance(50) => short.to_owned(),
        _ => name.to_owned(),
    }
}

fn kind(r: &mut Rng, qname: &str) -> String {
    let short = qname.rsplit('/').next().unwrap_or(qname);
    let mut out =
        format!("schema = \"writfold-asset-kind/1\"\nkind = \"{short}\"\ndescription = \"k\"\n");
    if r.chance(35) {
        out += &format!("is_a = \"{}\"\n", reference(r, &KINDS, &["zz", "ns/zz"]));
    }
    if r.chance(30) {
        out += &format!("lifecycle = \"{}\"\n", reference(r, &LIVES, &["lx"]));
    }
    for i in 0..r.below(3) {
        out += &format!("\n[field.f{i}]\ntype = \"integer\"\n");
        let lo = r.below(6);
        let hi = if r.chance(10) && lo > 0 {
            lo - 1
        } else {
            lo + r.below(4)
        };
        for (bound, n) in [("minimum", lo), ("maximum", hi)] {
            if r.chance(70) {
                out += &format!("{bound} = {n}\n");
            }
        }
    }
    out
}

fn relation(r: &mut Rng, name: &str) -> String {
    let mut out =
        format!("schema = \"writfold-relation/1\"\nrelation = \"{name}\"\ndescription = \"r\"\n");
    for key in ["from", "to"] {
        if r.chance(70) {
            let mut ends = BTreeSet::new();
            for _ in 0..=r.below(2) {
                ends.insert(reference(r, &KINDS, &["zz", "yy"]));
            }
            let list: Vec<String> = ends.iter().map(|e| format!("\"{e}\"")).collect();
            out += &format!("{key} = [{}]\n", list.join(", "));
        }
    }
    if r.chance(40) {
        out += &format!("lifecycle = \"{}\"\n", reference(r, &LIVES, &["lx"]));
    }
    out
}

/// A relation that says its ends as `pairs` (#941), a kind possibly on
/// both sides, or said both short and qualified.
fn paired(r: &mut Rng, name: &str) -> String {
    let mut pairs = BTreeSet::new();
    for _ in 0..=r.below(2) {
        let from = reference(r, &KINDS, &["zz", "yy"]);
        let to = reference(r, &KINDS, &["zz", "yy"]);
        pairs.insert(format!("\"{from} -> {to}\""));
    }
    let list: Vec<String> = pairs.into_iter().collect();
    let mut out = format!(
        "schema = \"writfold-relation/1\"\nrelation = \"{name}\"\ndescription = \"r\"\npairs = [{}]\n",
        list.join(", ")
    );
    if r.chance(40) {
        out += &format!("lifecycle = \"{}\"\n", reference(r, &LIVES, &["lx"]));
    }
    out
}

fn lifecycle(r: &mut Rng, qname: &str) -> String {
    let short = qname.rsplit('/').next().unwrap_or(qname);
    let finals = r.chance(50);
    let mut edges = Vec::new();
    for a in STATES {
        for b in STATES {
            if a != b && !(finals && a == "s3") && r.chance(30) {
                edges.push(format!("\"{a} -> {b}\""));
            }
        }
    }
    let mut out = format!(
        "schema = \"writfold-lifecycle/1\"\nlifecycle = \"{short}\"\nstates = [\"s1\", \"s2\", \"s3\"]\nedges = [{}]\n",
        edges.join(", ")
    );
    if finals {
        out += "final = [\"s3\"]\n";
    }
    if r.chance(30) {
        let (a, b) = (r.pick(&STATES), r.pick(&STATES));
        if a != b {
            out += &format!("\n[needs]\n\"{a} -> {b}\" = [\"gate:x\"]\n");
        }
    }
    out
}

fn some<'a>(r: &mut Rng, pool: &[&'a str], percent: usize) -> Vec<&'a str> {
    pool.iter().copied().filter(|_| r.chance(percent)).collect()
}

fn write(root: &Path, r: &mut Rng) -> TestResult {
    let v = root.join(".writfold/vocabulary");
    let put = |path: String, text: String| -> TestResult {
        let file = v.join(path);
        std::fs::create_dir_all(file.parent().ok_or("no parent")?)?;
        std::fs::write(file, text)?;
        Ok(())
    };
    for q in some(r, &KINDS, 60) {
        let text = kind(r, q);
        put(format!("kinds/{q}.toml"), text)?;
    }
    for name in some(r, &["r1", "r2"], 50) {
        let text = match r.chance(40) {
            true => paired(r, name),
            false => relation(r, name),
        };
        put(format!("relations/{name}.toml"), text)?;
    }
    for q in some(r, &LIVES, 90) {
        let text = lifecycle(r, q);
        put(format!("lifecycles/{q}.toml"), text)?;
    }
    std::fs::create_dir_all(&v)?;
    Ok(())
}

/// Each `Fault` constructor's code, from `codes.toml`.
fn codes() -> TestResult<Vec<(String, String)>> {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vocabulary-wf/codes.toml");
    let text = std::fs::read_to_string(file)?;
    let body = text.split("[consequence]").next().unwrap_or("");
    Ok(body
        .lines()
        .filter_map(|l| l.split_once(" = "))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().trim_matches('"').to_owned()))
        .collect())
}

/// The constructor name, as `codes.toml` writes it: `KindTwice` → `kindTwice`.
fn ctor(f: &Fault) -> String {
    let debug = format!("{f:?}");
    let name = debug.split('(').next().unwrap_or("");
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_ascii_lowercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

fn judge(root: &Path, table: &[(String, String)]) -> TestResult<Option<String>> {
    let Some(v) = writfold_kb::vocab::load::load_toml(root) else {
        return Ok(None);
    };
    if !v.problems().is_empty() {
        return Ok(None);
    }
    let report = sema::of_vocabulary(&v);
    let faults = sema::faults(&v);
    let errors: Vec<&writfold_sources::diag::Diagnostic> =
        report.diagnostics.iter().filter(|d| d.is_error()).collect();
    let got: BTreeSet<&str> = errors.iter().map(|d| d.code).collect();
    let code = |f: &Fault| {
        table
            .iter()
            .find(|(k, _)| *k == ctor(f))
            .map(|(_, c)| c.clone())
    };
    // A conflict with a lifecycle that names nothing is said as that name.
    let unresolved = |x: usize| {
        faults
            .iter()
            .any(|f| matches!(f, Fault::KindLifeUndeclared(k, _) if *k == x))
    };
    let said = |f: &&Fault| match f {
        Fault::ChainBroken(_) => false,
        Fault::LifeConflict(k, a) => !unresolved(*k) && !unresolved(*a),
        _ => true,
    };
    let mut want: BTreeSet<String> = BTreeSet::new();
    for f in faults.iter().filter(said) {
        want.insert(code(f).ok_or_else(|| format!("no code for {f:?}"))?);
    }
    let broken = faults.iter().any(|f| matches!(f, Fault::ChainBroken(_)));
    let mut wrong = Vec::new();
    if errors.is_empty() != faults.is_empty() {
        wrong.push(format!(
            "errors {} but faults {}",
            errors.len(),
            faults.len()
        ));
    }
    for w in &want {
        if !got.contains(w.as_str()) {
            wrong.push(format!("fault code {w} not reported"));
        }
    }
    for g in &got {
        let cycle = *g == "ref.cycle" && broken;
        if !want.contains(*g) && !cycle {
            wrong.push(format!("reported {g}, which no fault says"));
        }
    }
    if broken && !got.contains("ref.cycle") && !got.contains("ref.undefined") {
        wrong.push("a broken chain said neither as a loop nor as an undefined parent".into());
    }
    let conflicts: BTreeSet<usize> = faults
        .iter()
        .filter_map(|f| match f {
            Fault::LifeConflict(k, a) if !unresolved(*k) && !unresolved(*a) => Some(*k),
            _ => None,
        })
        .collect();
    let bounds = faults
        .iter()
        .filter(|f| matches!(f, Fault::BoundsInverted(..)))
        .count();
    let said = errors.iter().filter(|d| d.code == "value.conflict").count();
    if said != conflicts.len() + bounds {
        wrong.push(format!(
            "{said} value.conflict, {} conflicting kinds and {bounds} bounds",
            conflicts.len()
        ));
    }
    Ok((!wrong.is_empty()).then(|| format!("{wrong:?} for {faults:?}")))
}

fn scratch() -> std::io::Result<writfold_runtime::testdir::Dir> {
    writfold_runtime::testdir::Dir::new("wf-parity")
}

#[test]
fn generated_vocabularies_are_reported_as_the_checker_judges_them() -> TestResult {
    let table = codes()?;
    let base = scratch()?;
    let mut r = Rng(0x5851_f42d_4c95_7f2d);
    let (mut judged, mut faulty, mut clean) = (0, 0, 0);
    for i in 0..300 {
        let root = base.join(format!("v{i}"));
        write(&root, &mut r)?;
        let Some(v) = writfold_kb::vocab::load::load_toml(&root) else {
            continue;
        };
        judged += 1;
        if sema::faults(&v).is_empty() {
            clean += 1;
        } else {
            faulty += 1;
        }
        if let Some(wrong) = judge(&root, &table)? {
            return Err(format!("{}: {wrong}", root.display()).into());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    assert!(
        judged >= 250 && faulty >= 50 && clean >= 20,
        "{judged} judged, {faulty} faulty, {clean} clean"
    );
    Ok(())
}

#[test]
fn a_kind_conflicts_with_a_grandparent_its_parent_agrees_with() -> TestResult {
    let case = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vocabulary-wf/life-conflict-far");
    let scratch = scratch()?;
    let root = scratch.join("far");
    for dir in ["kinds", "lifecycles"] {
        let to = root.join(".writfold/vocabulary").join(dir);
        std::fs::create_dir_all(&to)?;
        for entry in std::fs::read_dir(case.join(dir))? {
            let entry = entry?;
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    let v = writfold_kb::vocab::load::load_toml(&root).ok_or("no vocabulary")?;
    let report = sema::of_vocabulary(&v);
    let mut at: Vec<&str> = report
        .diagnostics
        .iter()
        .filter(|d| d.code == "value.conflict")
        .map(|d| d.file.as_str())
        .collect();
    at.sort_unstable();
    let v = ".writfold/vocabulary/kinds";
    assert_eq!(at, [format!("{v}/b.toml"), format!("{v}/c.toml")]);
    Ok(())
}
