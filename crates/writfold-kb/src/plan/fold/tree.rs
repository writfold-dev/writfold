//! Post-order expansion retains each step's template-use identity.
use super::super::event::{self, Event, Splice};
use super::super::template::Template;
use super::{Graph, MAX_DEPTH, Snapshots, Step, Use};
use std::collections::BTreeMap;

/// Rebuild from the snapshots at each cut. A route changes the traversal
/// of root steps only; later splices still expand under their own parent.
pub(super) fn build(
    graph: &mut Graph,
    library: &Snapshots,
    order: &[String],
    closes: &[(String, Event)],
    locked: &[String],
    skip_policy: &writfold_core::author::Policy,
) {
    graph.splices.sort_by(|a, b| {
        let (_, x, _) = a;
        let (_, y, _) = b;
        (&x.parent, x.ordinal, &x.template, &x.digest, &a.0).cmp(&(
            &y.parent,
            y.ordinal,
            &y.template,
            &y.digest,
            &b.0,
        ))
    });
    let mut tree = Tree {
        splices: &graph.splices,
        library,
        rank: order
            .iter()
            .enumerate()
            .map(|(i, path)| (path.as_str(), i))
            .collect(),
        used: vec![false; graph.splices.len()],
        steps: Vec::new(),
        uses: Vec::new(),
    };
    expand(&mut tree, "", 0);
    graph.steps = tree.steps;
    graph.uses = tree.uses;
    for ((path, s, _), used) in graph.splices.iter().zip(tree.used) {
        if !used {
            let why = format!(
                "splices under {}, which is not a step of this plan",
                s.parent
            );
            graph.invalid.push((path.clone(), why));
        }
    }
    lock(graph, locked);
    close(graph, closes, skip_policy);
    super::windows::windows(graph);
    graph.invalid.sort();
}

struct Tree<'a> {
    splices: &'a [(String, Splice, Template)],
    library: &'a Snapshots,
    rank: BTreeMap<&'a str, usize>,
    used: Vec<bool>,
    steps: Vec<Step>,
    uses: Vec<Use>,
}

/// Post-order expansion of the splices under `parent`.
fn expand(tree: &mut Tree<'_>, parent: &str, depth: usize) {
    if depth >= MAX_DEPTH {
        return;
    }
    let splices = tree.splices;
    for (i, (_, s, t)) in splices.iter().enumerate() {
        if s.parent != parent || tree.used[i] {
            continue;
        }
        tree.used[i] = true;
        tree.uses.push(Use {
            parent: s.parent.clone(),
            template: s.template.clone(),
            digest: s.digest.clone(),
            ordinal: s.ordinal,
        });
        let prefix = event::prefix(&s.parent, &s.template, s.ordinal);
        steps_of(tree, i, (t, &s.source), &prefix, depth);
    }
}

/// The steps of `t` (the template of splice `i`, or one it includes)
/// under `prefix`, each after its include and the splices under it.
fn steps_of(
    tree: &mut Tree<'_>,
    i: usize,
    (t, source): (&Template, &str),
    prefix: &str,
    depth: usize,
) {
    let (splices, library) = (tree.splices, tree.library);
    let (path, s, _) = &splices[i];
    let usage = tree.uses.len() - 1;
    let mut steps: Vec<_> = t
        .steps
        .iter()
        .map(|step| (format!("{prefix}/{}", step.id), step))
        .collect();
    if depth == 0 && !tree.rank.is_empty() {
        // Appended root templates have no rank yet and retain their own order.
        steps.sort_by_key(|(path, _)| tree.rank.get(path.as_str()).copied().unwrap_or(usize::MAX));
    }
    for (node, step) in steps {
        let include = step.include.as_deref().and_then(|name| {
            let recorded = s.includes.iter().find(|i| i.name == name)?;
            let found = library.get(&recorded.digest)?;
            Some((found, recorded.source.as_str()))
        });
        if let (Some(included), true) = (include, depth + 1 < MAX_DEPTH) {
            let inner = event::prefix(&node, &included.0.name, 1);
            tree.uses.push(Use {
                parent: node.clone(),
                template: included.0.name.clone(),
                digest: included.0.digest.clone(),
                ordinal: 1,
            });
            steps_of(tree, i, included, &inner, depth + 1);
        }
        expand(tree, &node, depth + 1);
        tree.steps.push(Step {
            path: node,
            id: step.id.clone(),
            gates: step.gates.clone(),
            template: t.name.clone(),
            digest: t.digest.clone(),
            source: source.to_owned(),
            splice: path.clone(),
            usage,
            root: s.parent.is_empty(),
            locked: false,
            done: None,
            dones: Vec::new(),
            skipped: None,
            skips: Vec::new(),
            untaken_skip: None,
            begin: s.records.clone(),
            saw: super::StepSaw {
                splice_saw: s.saw.clone(),
                prev_saw: (!s.saw.is_empty()).then(|| s.saw.clone()),
                prev_kb: vec![s.records.kb.clone()],
            },
            repeat: (step.include.clone()).zip(step.repeat),
            premises: step.premises.clone(),
            premised: Vec::new(),
        });
    }
}

/// Mark the steps a locked required template brings at the root.
fn lock(graph: &mut Graph, locked: &[String]) {
    let roots: Vec<(&str, &str)> = (graph.splices.iter())
        .filter(|(_, s, _)| s.parent.is_empty())
        .map(|(path, s, _)| (path.as_str(), s.template.as_str()))
        .collect();
    for step in &mut graph.steps {
        let template = roots
            .iter()
            .find(|(p, _)| *p == step.splice)
            .map(|(_, t)| *t);
        step.locked = step.root && template.is_some_and(|t| locked.iter().any(|l| l == t));
    }
}

fn close(
    graph: &mut Graph,
    closes: &[(String, Event)],
    skip_policy: &writfold_core::author::Policy,
) {
    let raw_skips: Vec<&(String, Event)> = closes
        .iter()
        .filter(|(_, e)| matches!(e, Event::Skip(_)))
        .collect();
    let taken_skips = crate::author::taken(skip_policy, raw_skips, |(_, e)| match e {
        Event::Skip(s) => (
            writfold_core::author::Act::Skip,
            s.effective_author().witness,
        ),
        _ => (
            writfold_core::author::Act::Close,
            writfold_core::author::Witness::None,
        ),
    });
    for (path, e) in closes {
        let node = match e {
            Event::Done(d) => &d.node,
            Event::Skip(s) => &s.node,
            Event::Splice(_) => continue,
        };
        let Some(step) = graph.steps.iter_mut().find(|s| &s.path == node) else {
            let why = format!("names {node}, which is not a step of this plan");
            graph.invalid.push((path.clone(), why));
            continue;
        };
        match e {
            Event::Done(d) => step.dones.push((path.clone(), d.clone())),
            Event::Skip(s)
                if !taken_skips
                    .items()
                    .iter()
                    .any(|(p, _)| p.as_str() == path.as_str()) =>
            {
                step.untaken_skip = Some((path.clone(), s.clone()));
            }
            // A skip of a step the run's pin locks counts for nothing.
            Event::Skip(_) if !writfold_core::plan::skipped(true, step.locked) => {
                let why = "a skip of a step this run cannot skip".to_owned();
                graph.invalid.push((path.clone(), why));
            }
            Event::Skip(s) => step.skips.push((path.clone(), s.clone())),
            Event::Splice(_) => {}
        }
    }
    for step in &mut graph.steps {
        step.dones.sort_by(|a, b| a.0.cmp(&b.0));
        step.skips.sort_by(|a, b| a.0.cmp(&b.0));
        step.done = step.dones.first().cloned();
        step.skipped = step.skips.first().cloned();
    }
}
