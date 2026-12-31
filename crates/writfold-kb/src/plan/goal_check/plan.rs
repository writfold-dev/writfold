//! Plan fold and verdict consult for `/goal plan` (#1652), delegating every
//! decision to [`writfold_core::native::goal::plan`].
use super::id_hash;
use crate::plan::{Loaded, drift, status, template};
use crate::runs;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::native::goal::plan::{
    self as gp, GoalPlan, GoalPlanOffer, GoalPlanPlace, GoalPlanSnap, GoalPlanStep, GoalPlanVerdict,
};
use writfold_core::policy::{Close, Facts, Pin};

/// Folded plan snapshot + human-readable labels for `/goal plan` (#1652).
pub struct FoldedPlan {
    pub run_id: String,
    pub template: String,
    pub digest: u64,
    pub plan: GoalPlan,
    pub step_names: Vec<(u64, String)>,
    pub bare_open: Vec<String>,
    pub bare_done: Vec<String>,
    pub exceptions: Vec<String>,
    pub done_count: usize,
    pub open_count: usize,
    pub templates: Vec<String>,
    /// Named tools declared on plan steps (`tools=read,edit,run`, #1747), keyed by hashed step ID.
    pub step_tools: Vec<(u64, Vec<String>)>,
}

impl FoldedPlan {
    pub fn unread(templates: Vec<String>) -> Self {
        FoldedPlan {
            run_id: String::new(),
            template: String::new(),
            digest: 0,
            plan: GoalPlan {
                read: false,
                run: 0,
                steps: Vec::new(),
                facts: Facts {
                    run_closed: false,
                    required_present: false,
                    pin: Pin::Unpinned,
                    repinned: false,
                    stale: false,
                },
            },
            step_names: Vec::new(),
            bare_open: Vec::new(),
            bare_done: Vec::new(),
            exceptions: Vec::new(),
            done_count: 0,
            open_count: 0,
            templates,
            step_tools: Vec::new(),
        }
    }

    /// Named tools declared on step `id`, if any (#1747).
    pub fn tools_for(&self, id: u64) -> &[String] {
        self.step_tools
            .iter()
            .find(|(step_id, _)| *step_id == id)
            .map_or(&[], |(_, tools)| tools.as_slice())
    }

    pub fn offer(&self) -> GoalPlanOffer {
        gp::offer(&self.plan)
    }

    pub fn snap(&self) -> GoalPlanSnap {
        gp::snap(&self.plan)
    }

    pub fn approve(shown: u64, now: u64) -> bool {
        gp::approve(shown, now)
    }

    pub fn verdict(&self, snap: &GoalPlanSnap) -> GoalPlanVerdict {
        gp::verdict(snap, &self.plan)
    }

    pub fn fact(&self, snap: &GoalPlanSnap) -> Fact {
        gp::fact(self.verdict(snap))
    }

    pub fn reached(&self, snap: &GoalPlanSnap) -> bool {
        gp::reached(snap, &self.plan)
    }

    pub fn may_claim(&self, snap: Option<&GoalPlanSnap>) -> bool {
        match snap {
            Some(s) => gp::may_claim(self.verdict(s)) && gp::claims(Some(s), &self.plan),
            None => gp::claims(None, &self.plan),
        }
    }

    pub fn told(&self) -> Option<GoalPlanPlace> {
        gp::told(&self.plan)
    }

    pub fn step_name(&self, id: u64) -> String {
        self.step_names
            .iter()
            .find(|(k, _)| *k == id)
            .map_or_else(|| format!("step#{id}"), |(_, name)| name.clone())
    }

    /// Names of all bare (ungated) steps from [`gp::named`].
    pub fn bare_names(&self) -> Vec<String> {
        gp::named(&self.plan)
            .into_iter()
            .map(|id| self.step_name(id))
            .collect()
    }

    /// One-line verdict sentence for `/show-plan` and stop notes (#1652).
    pub fn verdict_sentence(&self, snap: &GoalPlanSnap) -> String {
        match self.verdict(snap) {
            GoalPlanVerdict::Complete => {
                let bare = self.bare_names().len();
                let checked = self.plan.steps.len().saturating_sub(bare);
                format!("{checked} with checks, {bare} with none, as approved")
            }
            GoalPlanVerdict::Owed(id) => match self.told() {
                Some(place) => format!(
                    "owes step {} of {} ({})",
                    place.index,
                    place.total,
                    self.step_name(id)
                ),
                None => format!("owes step {}", self.step_name(id)),
            },
            GoalPlanVerdict::Exceptions => {
                "all steps closed, with exceptions — ask the operator to accept".to_owned()
            }
            GoalPlanVerdict::Stale => "all steps closed, but a gate or premise is stale".to_owned(),
            GoalPlanVerdict::Moved => {
                "all steps closed, but the policy moved since the run pinned it".to_owned()
            }
            GoalPlanVerdict::Missing => {
                "a required template or step is missing from the plan".to_owned()
            }
            GoalPlanVerdict::Changed => "an approved step was removed from the plan".to_owned(),
            GoalPlanVerdict::Unknown => "the plan could not be read".to_owned(),
        }
    }
}

/// Fold the plan of `run` (exact run ID when `Some`, current run when `None`)
/// into [`FoldedPlan`] (#1652).
pub fn fold_plan(ws: &Workspace, cwd: &Path, run: Option<&str>, now: i64) -> FoldedPlan {
    let templates = available_templates(&ws.root);
    let Ok(tool) = GitTool::locate() else {
        return FoldedPlan::unread(templates);
    };
    let Ok(session) = Session::open(ws, Some(&tool), false, now) else {
        return FoldedPlan::unread(templates);
    };
    let run_id = match run {
        Some(id) => id.to_owned(),
        None => match runs::found_at(&session, cwd) {
            Some(found) => found.id,
            None => return FoldedPlan::unread(templates),
        },
    };
    let Ok(loaded) = Loaded::open(&session, Some(&run_id), None, cwd) else {
        return FoldedPlan::unread(templates);
    };
    let judged = loaded.judged(&session).ok().flatten();
    let drift = drift::judge(&session.ws.root, &loaded);
    let (_, _, closes, facts) = status::decided_facts(&session, &loaded, judged.as_deref(), &drift);
    build_folded(&loaded, &closes, facts, templates)
}

fn available_templates(root: &Path) -> Vec<String> {
    let dir = root.join(template::DIR);
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_suffix(".toml").map(str::to_owned)
        })
        .collect();
    names.sort();
    names
}

fn copy_close(close: &Close) -> Close {
    match close {
        Close::Open => Close::Open,
        Close::Passed => Close::Passed,
        Close::Attested => Close::Attested,
        Close::Waived => Close::Waived,
        Close::Skipped => Close::Skipped,
    }
}

pub(super) fn fold_steps(
    items: &[(&str, bool, &Close)],
) -> (
    Vec<GoalPlanStep>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    usize,
    usize,
) {
    let mut steps = Vec::with_capacity(items.len());
    let mut bare_open = Vec::new();
    let mut bare_done = Vec::new();
    let mut exceptions = Vec::new();
    let (mut done_count, mut open_count) = (0_usize, 0_usize);
    for (path, gated, close) in items {
        let gp_step = GoalPlanStep {
            id: id_hash(path),
            close: copy_close(close),
            gated: *gated,
        };
        let open = gp::is_open(&gp_step);
        let passed = gp::is_passed(&gp_step);
        if open {
            open_count += 1;
            if !*gated {
                bare_open.push((*path).to_owned());
            }
        } else {
            done_count += 1;
            if !*gated {
                bare_done.push((*path).to_owned());
            }
            if !passed {
                let kind = match close {
                    Close::Skipped => "skipped",
                    Close::Attested => "attested",
                    Close::Waived => "waived",
                    _ => "closed",
                };
                exceptions.push(format!("{path} ({kind})"));
            }
        }
        steps.push(gp_step);
    }
    (
        steps, bare_open, bare_done, exceptions, done_count, open_count,
    )
}

fn build_folded(
    loaded: &Loaded,
    closes: &[Close],
    facts: Facts,
    templates: Vec<String>,
) -> FoldedPlan {
    let items: Vec<(&str, bool, &Close)> = loaded
        .graph
        .steps
        .iter()
        .zip(closes.iter())
        .map(|(step, close)| (step.path.as_str(), !step.gates.is_empty(), close))
        .collect();
    let (steps, bare_open, bare_done, exceptions, done_count, open_count) = fold_steps(&items);
    let mut step_names = Vec::with_capacity(steps.len());
    let mut step_tools = Vec::new();
    let mut hash_input = loaded.rec.id.clone();
    for (step, gp_step) in loaded.graph.steps.iter().zip(steps.iter()) {
        hash_input.push('|');
        hash_input.push_str(&step.path);
        hash_input.push(if gp_step.gated { 'G' } else { 'B' });
        hash_input.push(if gp::is_open(gp_step) {
            'O'
        } else if gp::is_passed(gp_step) {
            'P'
        } else {
            'E'
        });
        step_names.push((gp_step.id, step.path.clone()));
        if let Some(tools) = loaded
            .graph
            .splices
            .iter()
            .filter(|(_, _, t)| t.name == step.template && t.digest == step.digest)
            .flat_map(|(_, _, t)| &t.steps)
            .find(|ts| ts.id == step.id && !ts.tools.is_empty())
            .map(|ts| ts.tools.clone())
        {
            step_tools.push((gp_step.id, tools));
        }
    }

    let template = loaded
        .graph
        .uses
        .first()
        .map_or_else(String::new, |u| u.template.clone());
    let run = id_hash(&loaded.rec.id);
    let digest = id_hash(&hash_input);
    FoldedPlan {
        run_id: loaded.rec.id.clone(),
        template,
        digest,
        plan: GoalPlan {
            read: true,
            run,
            steps,
            facts,
        },
        step_names,
        bare_open,
        bare_done,
        exceptions,
        done_count,
        open_count,
        templates,
        step_tools,
    }
}
