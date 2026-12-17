//! `writfold kb agent view [--run RUN] [--repo DIR] [--json]` prints the
//! view; with `--from NODE --rel REL [--to NODE]` it answers one question
//! of it ([`super::ask`]). Read only: nothing is recorded. Exit 0 whatever
//! the answer; 1 for a usage or IO error. Rendering only. Tested.
use super::ask::{Answer, Question, ask};
use super::{Edge, View, json};
use crate::emit::Output;
use crate::error::Result;
use serde_json::{Value, json};
use std::path::PathBuf;
use writfold_core::guard::Fact;

/// The schema of a question's answer as JSON.
pub const ANSWER: &str = "writfold-execution-answer/1";

/// `agent view`'s request.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ViewVerb {
    pub run: Option<String>,
    pub repo: Option<PathBuf>,
    /// The question, when `--from` and `--rel` were given.
    pub question: Option<Question>,
}

/// `yes`, `no` or `unknown`.
pub fn word(f: Fact) -> &'static str {
    match f {
        Fact::Met => "yes",
        Fact::Unmet => "no",
        Fact::Unknown => "unknown",
    }
}

/// Answer `agent view`.
pub fn run(request: &crate::Request, v: &ViewVerb) -> Result<Output> {
    let view = super::build(request, v.run.as_deref(), v.repo.as_deref())?;
    let text = match (&v.question, request.json) {
        (None, true) => format!("{}\n", json::to_json(&view)),
        (None, false) => text(&view),
        (Some(q), json) => {
            let a = ask(&view, q)?;
            match json {
                true => format!("{}\n", answer_json(&view, q, &a)),
                false => answer_text(q, &a),
            }
        }
    };
    Ok(Output {
        text,
        exit: 0,
        report: None,
        shown: None,
        drawn: None,
    })
}

/// One edge as a line: `edge FROM REL TO [target] class …  @source`.
pub fn edge_line(e: &Edge) -> String {
    let mut line = format!(
        "{} {} {} [{}] {}",
        e.from,
        e.rel,
        e.to,
        e.target.word(),
        e.class.word()
    );
    if let Some(s) = &e.standing {
        line.push_str(&format!(" standing={s}"));
    }
    if let Some(r) = &e.revision {
        line.push_str(&format!(" revision={r}"));
    }
    line.push_str(&format!(" @{}", e.source));
    line
}

fn text(v: &View) -> String {
    let mut out = format!(
        "view {} run={} nodes={} edges={}\n",
        json::digest(v),
        v.run.as_deref().unwrap_or("-"),
        v.nodes.len(),
        v.edges.len()
    );
    for r in &v.roots {
        out.push_str(&format!(
            "root {} {} [{}]\n",
            r.scope,
            r.root,
            r.read.word()
        ));
    }
    for n in &v.nodes {
        let mut line = format!("node {} {} {}", n.id, n.kind, n.path);
        if let Some(s) = &n.state {
            line.push_str(&format!(" [{s}]"));
        }
        if let Some(contract) = n.contract {
            use crate::agents::contract::Contract;
            line.push_str(&format!(
                " contract={} definition={} validator={} adapter={} declared-effect={}",
                Contract::NAME,
                contract.digest(),
                Contract::VALIDATOR,
                Contract::ADAPTER,
                Contract::EFFECT
            ));
        }
        for (k, w) in &n.judgment {
            line.push_str(&format!(" {k}={w}"));
        }
        if let Some(r) = &n.revision {
            line.push_str(&format!(" revision={r}"));
        }
        out.push_str(&format!("{line}\n"));
    }
    for e in &v.edges {
        out.push_str(&format!("edge {}\n", edge_line(e)));
    }
    for l in &v.left {
        out.push_str(&format!("left {} {}: {}\n", l.scope, l.what, l.why));
    }
    for s in super::SCOPES {
        let left = writfold_core::account::remainder(&v.members(s));
        out.push_str(&format!("# scope {s} whole={} left={left}\n", v.whole(s)));
    }
    out.push_str("# note: read only; nothing was recorded\n");
    out
}

fn answer_text(q: &Question, a: &Answer<'_>) -> String {
    let to =
        q.to.as_deref()
            .map_or_else(String::new, |t| format!(" {t}"));
    let mut out = format!(
        "ask {} {}{to} scope={} answer={}\n",
        q.from,
        q.rel,
        a.scope,
        word(a.answer())
    );
    for e in &a.ends {
        out.push_str(&format!("  end {}\n", edge_line(e)));
    }
    for (what, why) in &a.left {
        out.push_str(&format!("  left: {what} [{why}]\n"));
    }
    let coverage = if a.whole { "complete" } else { "partial" };
    out.push_str(&format!(
        "# note: read only; nothing was recorded\n# coverage={coverage} answer={}\n",
        word(a.answer())
    ));
    out
}

fn answer_json(v: &View, q: &Question, a: &Answer<'_>) -> Value {
    let ends: Vec<Value> = (a.ends.iter())
        .map(|e| {
            json!({"to": e.to, "class": e.class.word(), "source": e.source,
                   "standing": e.standing, "revision": e.revision})
        })
        .collect();
    let left: Vec<Value> = (a.left.iter())
        .map(|(what, why)| json!({"what": what, "why": why}))
        .collect();
    json!({
        "schema": ANSWER,
        "snapshot": {"digest": json::digest(v), "run": v.run},
        "from": q.from, "rel": q.rel, "to": q.to,
        "scope": a.scope, "whole": a.whole,
        "out": word(a.out), "answer": word(a.answer()),
        "ends": ends, "left": left,
    })
}
