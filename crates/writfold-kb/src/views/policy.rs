//! `kb policy` (policy spec 2.5): the policy as it is now, read from the
//! definition files of the KB root and the repository in view, and the
//! current run's pin beside it. Read-only; no command or checker is run.
//! `identity` is the SHA-256 over the sorted `<gate>\t<definition digest>`
//! lines, each declared store's rule, and the required file's digest: one
//! value two clones can compare.
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::gate::def::Definition;
use crate::guard::rules::{Event, Require};
use crate::session::Session;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::Path;

fn more(label: &'static str, text: String, path: Option<String>) -> More {
    More {
        label,
        text,
        line: path.as_ref().map(|_| 1),
        path,
        ..More::default()
    }
}

fn short(d: &str) -> &str {
    let d = d.strip_prefix("sha256:").unwrap_or(d);
    d.get(..12).unwrap_or(d)
}

/// `items=3 (precedents: supported|none-found; …)`.
fn items(d: &Definition) -> String {
    let Some(spec) = &d.checklist else {
        return String::new();
    };
    let each: Vec<String> = (spec.items.iter())
        .map(|i| {
            let mut words = vec!["supported"];
            if i.none {
                words.push("none-found");
            }
            if i.na {
                words.push("not-applicable");
            }
            format!("{}: {}", i.id, words.join("|"))
        })
        .collect();
    format!(" items={} ({})", spec.items.len(), each.join("; "))
}

fn gate_row(d: &Definition, pin: Option<More>) -> Row {
    let accept = d
        .accept
        .as_ref()
        .map_or_else(String::new, |a| format!(" accept={}", a.join(",")));
    let scope = match d.scope.is_empty() {
        true => String::new(),
        false => format!(" scope={}", d.scope.join(",")),
    };
    let mut row = Row {
        kind: "gate",
        id: d.id.clone(),
        text: format!(
            "{}{accept}{}{scope} @{}",
            d.class,
            items(d),
            short(&d.digest)
        ),
        path: Some(d.path.clone()),
        line: Some(1),
        section: Some("policy"),
        ..Row::default()
    };
    if let Some(i) = &d.instructions {
        let at = Path::new(&d.path).parent().map(|p| p.join(&i.path));
        let at = at.map(|p| p.to_string_lossy().into_owned());
        row.more.push(more("read", "instructions".into(), at));
    }
    row.more.extend(pin);
    row
}

fn guard_rows(root: &Path, cwd: &Path) -> Vec<Row> {
    let (rules, _) = crate::guard::rules::all(root, cwd);
    (rules.iter())
        .map(|r| {
            let event = match r.event {
                Event::PreToolUse => "pre-tool-use",
                Event::Stop => "stop",
            };
            let what: Vec<String> = (r.commands.iter().map(|c| c.join(" ")))
                .chain(r.tools.iter().cloned())
                .collect();
            let paths = match r.paths.is_empty() {
                true => String::new(),
                false => format!(" paths={}", r.paths.join(",")),
            };
            let require: Vec<String> = (r.require.iter()).map(Require::name).collect();
            Row {
                kind: "guard",
                id: r.id.clone(),
                text: format!(
                    "{event} {}{}{paths} requires {} (a guard, not enforcement)",
                    what.join(","),
                    r.words.shown(),
                    require.join(" ")
                ),
                path: Some(r.path.clone()),
                line: Some(1),
                section: Some("policy"),
                ..Row::default()
            }
        })
        .collect()
}

fn count(dir: &Path) -> usize {
    let (_, names, _) = crate::gate::discover::classify(dir, crate::gate::discover::list);
    names.iter().filter(|n| n.ends_with(".toml")).count()
}

/// The plans, guards and deliveries directories that cannot be listed in
/// full (#63): each a `file.unlisted` problem, and the answer partial. The
/// gates directories are reported by the inventory (#56).
fn unlisted_dirs(root: &Path, top: Option<&Path>, answer: &mut Answer) {
    let mut report = answer.report.take().unwrap_or_default();
    for (base, prefix) in
        std::iter::once((root, String::new())).chain(top.map(|t| (t, format!("{}/", t.display()))))
    {
        for dir in ["plans", "guards", "flows", "deliveries"] {
            let rel = format!(".writfold/{dir}");
            let (_, _, why) =
                crate::gate::discover::classify(&base.join(&rel), crate::gate::discover::list);
            if let Some(why) = why {
                let shown = format!("{prefix}{rel}");
                report.extend(crate::gate::discover::unlisted(&rel, &shown, &why).report);
                answer.partial = true;
                answer.flagged = true;
            }
        }
    }
    answer.report = (!report.diagnostics.is_empty()).then_some(report);
}

/// The `required` row: the plan template's start, end and unskippable nodes.
fn required_row(required: &crate::plan::required::Required) -> Option<Row> {
    let source = required.source.as_ref()?;
    let text = format!(
        "start={} end={} unskippable={}",
        required.start.join(","),
        required.end.join(","),
        required.unskippable.join(",")
    );
    Some(Row {
        kind: "required",
        id: "required".into(),
        text,
        path: Some(source.clone()),
        line: Some(1),
        section: Some("policy"),
        ..Row::default()
    })
}

/// The policy identity: a digest of the sorted lines and the required digest.
fn identity(mut lines: Vec<String>, required_digest: Option<&str>) -> String {
    lines.sort();
    let mut material = lines.join("\n");
    material.push('\n');
    material.push_str(required_digest.unwrap_or("absent"));
    format!(
        "sha256:{}",
        crate::hex::hex(&Sha256::digest(material.as_bytes()))
    )
}

/// One identity line per flow file (#721): a flow changes the policy.
fn flow_lines(root: &Path, top: Option<&Path>, lines: &mut Vec<String>) {
    for base in std::iter::once(root).chain(top) {
        let dir = base.join(crate::guard::flow::DIR);
        let (_, names, _) = crate::gate::discover::classify(&dir, crate::gate::discover::list);
        for name in names.iter().filter(|n| n.ends_with(".toml")) {
            // One that does not read is told apart from an empty one.
            let digest = writfold_runtime::fs::read_file(&dir.join(name)).map_or_else(
                |_| "unreadable".to_owned(),
                |bytes| crate::hex::hex(&Sha256::digest(&bytes)),
            );
            lines.push(format!("flow:{name}\t{digest}"));
        }
    }
}

/// The `kb policy` answer.
pub fn policy(session: &Session<'_>, cwd: &Path) -> Result<Answer> {
    let root = &session.ws.root;
    let top = crate::defs::files::enclosing(root, cwd);
    let mut answer = Answer::default();
    // Listed whether or not a policy is configured.
    report_settings_row(root, &mut answer.rows);
    let found = crate::gate::def::inventory(root, top.as_deref(), crate::gate::def::list);
    if found.complete() && !crate::gate::policy::configured(root, top.as_deref()) {
        answer.unknown = Some("no-policy");
        answer
            .notes
            .push(crate::gate::policy::NONE_CONFIGURED.into());
        return Ok(answer);
    }
    let repo = top.as_deref().map(|t| (t, ""));
    let required = crate::plan::required::find(root, repo).unwrap_or_default();
    let pin = super::policy_pin::current(session, cwd);
    answer.rows.extend(required_row(&required));
    // An unreadable gate directory leaves the inventory partial (#56), and
    // a definition that does not parse is reported, never dropped.
    reported(&found, &mut answer);
    unlisted_dirs(root, top.as_deref(), &mut answer);
    let read = found.complete() && found.problems.is_empty();
    let defs = found.definitions;
    let mut lines: Vec<String> = Vec::new();
    for d in &defs {
        lines.push(format!("{}\t{}", d.id, d.digest));
        answer.rows.push(gate_row(d, pin.line(&d.id, &d.digest)));
    }
    answer.rows.extend(guard_rows(root, cwd));
    // The delivery modes, as `deliver modes` shows them, and the guard's routes.
    let modes = crate::deliver::modes::names(root);
    answer
        .rows
        .extend(modes.iter().map(|m| crate::deliver::modes::row(root, m)));
    answer.rows.extend(route_rows(root));
    flow_lines(root, top.as_deref(), &mut lines);
    let stores = store_lines(root, &mut lines)?;
    site_line(root, &mut lines, &mut answer.rows);
    run_policy_line(root, &mut lines, &mut answer.rows);
    // A declared vocabulary joins the identity as one line (#276); a KB
    // without one keeps the identity it had.
    if let Some(vocabulary) = crate::vocab::load(root) {
        lines.push(format!("vocabulary:\t{}", vocabulary.identity()));
    }
    let identity = identity(lines, required.digest.as_deref());
    // What the policy leaves open (#394): rows, and two words for the trailer.
    let (places, whole) = super::policy_open::places(root, cwd, &defs, read);
    let (open_rows, open_words) = super::policy_open::rows(&places, whole);
    answer.rows.extend(open_rows);
    let dirs = |d: &str| {
        count(&root.join(".writfold").join(d))
            + top
                .as_ref()
                .map_or(0, |t| count(&t.join(".writfold").join(d)))
    };
    answer.counts = vec![
        ("gates", defs.len()),
        (
            "templates",
            dirs("plans").saturating_sub(usize::from(required.source.is_some())),
        ),
        ("guards", dirs("guards")),
        ("modes", dirs("deliveries")),
        ("stores", stores),
    ];
    // A KB with no flow keeps the counts it had (#721).
    let flows = dirs("flows");
    if flows > 0 {
        answer.counts.push(("flows", flows));
    }
    super::policy_would_owe::append(&mut answer, session, &defs, required.source.as_deref());
    if let Some(why) = pin.unread {
        answer.partial = true;
        answer.notes.push(format!("current run policy: {why}"));
    }
    answer.words.push(("policy", pin.word.into()));
    answer.words.push(("identity", identity));
    // A number in JSON when known, the word `unknown` when not.
    for (name, word) in &open_words {
        let value = word
            .parse::<u64>()
            .map_or_else(|_| json!(word), |n| json!(n));
        answer.trailer_json.push((name, value));
    }
    answer.words.extend(open_words);
    answer.flagged = answer.flagged || pin.word == "moved";
    Ok(answer)
}

/// One row per guard route (`.writfold/deliveries/guard.toml`).
fn route_rows(root: &Path) -> Vec<Row> {
    let Ok(Some(g)) = crate::deliver::config::guard(root) else {
        return Vec::new();
    };
    g.routes
        .iter()
        .map(|r| {
            let place = match &r.field {
                Some(f) => format!("field={f}"),
                None => format!("body={} file={}", r.body.join(","), r.file.join(",")),
            };
            Row {
                kind: "route",
                id: r.name(),
                text: format!("mode={} {place}", r.mode.as_deref().unwrap_or("any")),
                path: Some(g.path.clone()),
                line: Some(1),
                section: Some("policy"),
                ..Row::default()
            }
        })
        .collect()
}

/// A declared URL as the identity holds it: its key, so that the identity
/// moves only when the repository it resolves to can.
fn written_url(url: &str) -> String {
    writfold_records::repo_url::key(url).unwrap_or_else(|| url.trim().to_owned())
}

/// Declared stores change what counts as evidence: each joins the
/// identity as one line (a KB without stores keeps the identity it had).
/// The number of stores.
fn store_lines(root: &Path, lines: &mut Vec<String>) -> Result<usize> {
    let stores = crate::store::read(root)?;
    for store in stores.iter() {
        let rule = match store.freshness {
            crate::store::Freshness::Pinned => "pinned",
            crate::store::Freshness::Head => "head",
        };
        let url = written_url(&store.url);
        let recorded = (store.recorded_max_age.as_deref())
            .map(|age| format!("\trecorded={age}"))
            .unwrap_or_default();
        lines.push(format!("store:{}\t{rule}\t{url}{recorded}", store.name));
    }
    // Declared repositories decide what a citation is judged at (#197); a
    // KB without them keeps the identity it had.
    for d in crate::declared::read(root)? {
        let urls: Vec<String> = d.urls().map(written_url).collect();
        let reference = d.reference.as_deref().unwrap_or("default");
        lines.push(format!(
            "repo:{}\t{}\t{reference}\t{}",
            d.name,
            urls.join(","),
            d.aliases.join(",")
        ));
    }
    Ok(stores.iter().count())
}

/// The guard site file (#184) decides what an undecided event gets: it
/// joins the identity as one line and is listed; a KB without it keeps the
/// identity it had. One that does not parse is `kb lint`'s to report.
/// The run policy (`.writfold/runs.toml`, #245): its `close_requires`,
/// counted in the identity when the file exists.
fn run_policy_line(root: &Path, lines: &mut Vec<String>, rows: &mut Vec<Row>) {
    let Ok(Some(found)) = crate::runs::policy::read(root) else {
        return;
    };
    let words: Vec<String> = found.close_requires.iter().map(Require::name).collect();
    let joined = words.join(",");
    lines.push(format!("runs:\tclose_requires\t{joined}"));
    rows.push(Row {
        kind: "run-policy",
        id: "runs".into(),
        text: format!(
            "close_requires={} (a close is refused while one is unmet; --incomplete --note closes on the record)",
            if joined.is_empty() { "-" } else { &joined }
        ),
        path: Some(crate::runs::policy::FILE.into()),
        line: Some(u32::try_from(found.line).unwrap_or(1)),
        section: Some("policy"),
        ..Row::default()
    });
}

/// The KB's say over report drafts (`.writfold/reports.toml`, #888), listed
/// when the file exists.
fn report_settings_row(root: &Path, rows: &mut Vec<Row>) {
    if !root.join(crate::report::SETTINGS).is_file() {
        return;
    }
    rows.push(Row {
        kind: "report-settings",
        id: "reports".into(),
        text: "whether this KB takes report drafts".into(),
        path: Some(crate::report::SETTINGS.into()),
        line: Some(1),
        section: Some("policy"),
        ..Row::default()
    });
}

fn site_line(root: &Path, lines: &mut Vec<String>, rows: &mut Vec<Row>) {
    let Ok(Some(site)) = crate::guard::posture::read(root) else {
        return;
    };
    let required = site.required.join(",");
    lines.push(format!("site:\t{}\t{required}", site.posture.name()));
    rows.push(Row {
        kind: "guard-site",
        id: "guards".into(),
        text: format!(
            "posture={} required={} (what an undecided event gets; a guard, not enforcement)",
            site.posture.name(),
            if required.is_empty() { "-" } else { &required }
        ),
        path: Some(crate::guard::posture::FILE.into()),
        line: Some(1),
        section: Some("policy"),
        ..Row::default()
    });
}

/// An unreadable gate directory leaves the inventory partial (#56), and a
/// definition that does not parse is reported, never dropped.
fn reported(found: &crate::gate::def::Inventory, answer: &mut Answer) {
    answer.partial = !found.complete();
    if found.problems.is_empty() {
        return;
    }
    let mut report = writfold_sources::diag::Report::default();
    for (_, problem) in &found.problems {
        report.extend(problem.report.clone());
    }
    answer.report = Some(report);
    answer.flagged = true;
}
