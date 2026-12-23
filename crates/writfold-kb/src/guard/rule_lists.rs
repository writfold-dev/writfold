//! The array keys of a guard rule ([`super::rule_check`]): `require`,
//! `commands`, `repos`, and arrays that may be absent.
use super::rules::Require;
use crate::defs::{Check, Spanned, Text};
use writfold_core::diag::suggest::{did_you_mean, suggest};

/// The requirement names without `gate:<id>`, for suggestions.
const NAMED: [&str; 10] = [
    "run.current",
    "gates.met",
    "step.met",
    "step.settled",
    "plan.fresh",
    "kb.published",
    "sites.whole",
    "run.closed-when-done",
    "tasks.ended",
    "never",
];

pub fn strings(c: &mut Check<'_>, key: &str) -> Option<Vec<Spanned<Text>>> {
    c.list(key)
        .or(Spanned {
            value: Vec::new(),
            span: Default::default(),
        })
        .map(|l| l.value)
}

/// The `require` key: one or more requirements, each once.
pub fn requirements(c: &mut Check<'_>) -> Option<Vec<Require>> {
    let names = c.need_list("require", "a guard rule", "require = [\"gates.met\"]")?;
    let mut out = Vec::new();
    let mut ok = true;
    for (n, name) in names.iter().enumerate() {
        if names[..n].iter().any(|x| x.str() == name.str()) {
            let why = format!("`require` names {} twice", name.str());
            c.error("value.twice", Some(name.span), why)
                .label("named again");
            ok = false;
            continue;
        }
        match Require::parse(name.str()) {
            Some(r) => out.push(r),
            None => {
                let found = suggest(name.str(), &NAMED);
                let why = format!("unknown requirement {:?}", name.str());
                let d = c.error("value.unknown", Some(name.span), why);
                d.label("not a requirement");
                if let Some(help) = did_you_mean(&found, '"') {
                    d.help(help);
                }
                d.note("a rule may require run.current, kb.published, sites.whole, run.closed-when-done, tasks.ended, never, invocation.prepared:<profile>, delivery.ready, delivery.ready:<mode>, gates.met, step.met, step.settled, plan.fresh, gate:<id>, saw:file.read:<glob>, saw:file.read.whole:<glob>, saw:shell:<words>, saw:skill:<name>, saw:spawn:<type> or saw:tool:<name>".into());
                ok = false;
            }
        }
    }
    ok.then_some(out)
}

pub fn commands(c: &mut Check<'_>) -> Option<Vec<Vec<String>>> {
    let commands = strings(c, "commands")?;
    let mut ok = true;
    for command in &commands {
        if command.str().split_whitespace().next().is_none() {
            let why = "a command must name at least one word".into();
            c.error("value.form", Some(command.span), why)
                .label("empty");
            ok = false;
        }
    }
    ok.then(|| {
        commands
            .iter()
            .map(|c| c.str().split_whitespace().map(str::to_owned).collect())
            .collect()
    })
}

pub fn repos(c: &mut Check<'_>) -> Option<Vec<String>> {
    let repos = strings(c, "repos")?;
    let mut ok = true;
    for r in &repos {
        let bare = r.str().strip_prefix('!').unwrap_or(r.str());
        if bare.starts_with('@') && bare != "@declared" {
            let why = format!(
                "repos word {:?} is not @declared, and a name may not start with @",
                r.str()
            );
            c.error("value.form", Some(r.span), why)
                .label("not a repository word");
            ok = false;
        } else if bare.is_empty() || bare.contains(['/', '\\']) {
            let why = format!("repos pattern {:?} is not a repository name", r.str());
            c.error("value.form", Some(r.span), why)
                .label("not a repository name");
            ok = false;
        }
    }
    ok.then(|| repos.into_iter().map(|r| r.value.text).collect())
}

/// The `agents` key: actor-type patterns with `!` exclusions (`main` for
/// the main conversation), at least one without `!`.
pub fn agents(c: &mut Check<'_>) -> Option<Vec<String>> {
    let agents = strings(c, "agents")?;
    let mut ok = true;
    for a in &agents {
        let bare = a.str().strip_prefix('!').unwrap_or(a.str());
        if bare.trim().is_empty() || bare.contains(char::is_whitespace) {
            let why = format!("agents pattern {:?} is not an agent type", a.str());
            c.error("value.form", Some(a.span), why)
                .label("not an agent type");
            ok = false;
        }
    }
    if ok && !agents.is_empty() && agents.iter().all(|a| a.str().starts_with('!')) {
        let span = agents.first().map(|a| a.span);
        let why = "`agents` names at least one pattern without !, such as \"*\"".into();
        c.error("value.form", span, why).label("only exclusions");
        ok = false;
    }
    ok.then(|| agents.into_iter().map(|a| a.value.text).collect())
}
