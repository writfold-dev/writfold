//! `/goal` on the loop's side (#1600, #1602, #1603, #1652): handles
//! `/goal`, `/goal done`, `/goal drop`, `/goal more N`, `/goal gate:<id>`,
//! `/goal gates`, `/goal plan`, `/goal WORDS`, and `/goal until "CMD"`,
//! including pre-checks and plan-approval drift checks (`plan::approve`).
use super::{Present, Step};
use std::path::PathBuf;
use writfold_core::guard::Fact;
use writfold_core::native::goal::plan::GoalPlanOffer;
use writfold_harness_view::{
    cells::Room,
    decide::Key,
    goal::{self, Check, GoalBox, PlanOfferView, PlanSnap, Stated, Typed},
    line::Line,
    scene::Scene,
};
use writfold_kb::plan::goal_check::{self, FoldedPlan};
use writfold_kb::workspace::Workspace;

/// What the operator's `/goal` comes to: a box, more requests, or ending it.
pub(crate) enum Asked {
    Shown,
    More(u64),
    Done,
    Drop,
}

fn goal_defaults() -> crate::roots::GoalConfig {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    crate::standings::goal(home.as_deref())
}

fn now_i64() -> i64 {
    i64::try_from(crate::auth::now()).unwrap_or(i64::MAX)
}

fn plan_offer_box(folded: &FoldedPlan, moved: bool) -> Result<(PlanOfferView, PlanSnap), String> {
    let by_host = match folded.offer() {
        GoalPlanOffer::Plan { by_host } => by_host,
        GoalPlanOffer::Unread => {
            return Err("cannot read the run's plan: nothing was opened".to_owned());
        }
        GoalPlanOffer::NoPlan => {
            let names = if folded.templates.is_empty() {
                "no templates found".to_owned()
            } else {
                format!("templates: {}", folded.templates.join(", "))
            };
            return Err(format!(
                "the current run has no plan ({names}; /show-plan shows more): nothing was opened"
            ));
        }
        GoalPlanOffer::RunClosed => {
            return Err("the current run is closed: nothing was opened".to_owned());
        }
        GoalPlanOffer::NothingOpen => {
            return Err("every step of the plan is already closed: nothing was opened".to_owned());
        }
        GoalPlanOffer::NoCheck => {
            return Err(
                "no open step of the plan names a gate check: nothing was opened".to_owned(),
            );
        }
    };
    let total = folded.plan.steps.len();
    let now_step = match folded.told() {
        Some(place) => format!(
            " · now step {} of {}, {}",
            place.index,
            place.total,
            folded.step_name(place.step)
        ),
        None => String::new(),
    };
    let plan_line = format!(
        "{} · {total} steps: {} done, {} open{now_step}",
        folded.template, folded.done_count, folded.open_count
    );
    let checked = total.saturating_sub(folded.bare_open.len() + folded.bare_done.len());
    let mut checks_line = format!("{checked} of {total} steps name gate checks");
    if let Some(place) = folded.told() {
        let tools = folded.tools_for(place.step);
        if !tools.is_empty() {
            let step_bound = writfold_harness::engine::bound::for_plan_step(
                &folded.step_name(place.step),
                tools,
                None,
                None,
            );
            checks_line = format!("{checks_line} · {}", step_bound.summary());
        }
    }
    let snap = PlanSnap {
        run: folded.run_id.clone(),
        ids: folded.step_names.iter().map(|(_, n)| n.clone()).collect(),
        opens: folded.open_count,
        bare: folded.bare_names(),
    };
    let view = PlanOfferView {
        plan_line,
        by_host,
        checks_line,
        bare_open: folded.bare_open.clone(),
        bare_done: folded.bare_done.clone(),
        digest: folded.digest,
        moved,
    };
    Ok((view, snap))
}

impl Present {
    fn open_ws(&self) -> Option<(Workspace, PathBuf)> {
        let watch = self.watch.as_ref()?;
        let (kb, cwd) = watch.kb_and_cwd();
        let ws = writfold_kb::workspace::discover(Some(kb), cwd).ok()?;
        Some((ws, cwd.to_path_buf()))
    }

    /// Read what followed `/goal`. A goal to set opens its box.
    pub(crate) fn goal_typed(
        &mut self,
        rest: &str,
        scene: &mut Scene,
        running: bool,
    ) -> Option<Asked> {
        let open = scene.goal().cloned();
        let said = match (goal::typed(rest), open) {
            (Err(why), _) => why,
            (Ok(Typed::Show), Some(stated)) => goal::standing(&stated, scene.early()),
            (Ok(Typed::Show), None) => goal::NONE.to_owned(),
            (Ok(Typed::Done), Some(_)) => return Some(Asked::Done),
            (Ok(Typed::Drop), Some(_)) => return Some(Asked::Drop),
            (Ok(Typed::More(n)), Some(_)) => return Some(Asked::More(n)),
            (Ok(Typed::Done | Typed::Drop | Typed::More(_)), None) => "no goal is open".to_owned(),
            (Ok(Typed::Set(_)), Some(stated)) => goal::second(&stated),
            (Ok(Typed::Set(mut stated)), None) => {
                let cfg = goal_defaults();
                if stated.requests == 0 {
                    stated.requests = cfg.requests;
                }
                if stated.stops == 0 {
                    stated.stops = cfg.stops;
                }
                match self.prepare_goal_box(stated, running) {
                    Ok(boxed) => {
                        self.goal_box = Some(boxed);
                        self.ask.goal = self.ask.opened();
                        return Some(Asked::Shown);
                    }
                    Err(why) => why,
                }
            }
        };
        scene.goal_note(&said);
        None
    }

    fn prepare_goal_box(&self, mut stated: Stated, running: bool) -> Result<GoalBox, String> {
        let mut boxed = GoalBox::new(stated.clone(), running);
        let now = now_i64();
        match stated.effective_check() {
            Check::Gates => {
                let (ws, cwd) = self.open_ws().ok_or_else(|| {
                    "no KB open to check owed gates: nothing was opened".to_owned()
                })?;
                let (run_id, owed, already) = goal_check::owed_gates(&ws, &cwd, now)?;
                if owed == 0 {
                    return Err("this run owes no gates: nothing was opened".to_owned());
                }
                stated.run = Some(run_id);
                boxed.stated = stated;
                boxed.already_passed = already;
            }
            Check::Gate(ref id) => {
                if let Some((ws, cwd)) = self.open_ws() {
                    let rep = goal_check::check_gates(&ws, &cwd, None, Some(id), 0, now);
                    stated.run = rep.run_id;
                    boxed.stated = stated;
                    boxed.already_passed = rep.fact == Fact::Met;
                }
            }
            Check::Plan => {
                let (ws, cwd) = self
                    .open_ws()
                    .ok_or_else(|| "no KB open to read the plan: nothing was opened".to_owned())?;
                let folded = goal_check::fold_plan(&ws, &cwd, None, now);
                let (view, snap) = plan_offer_box(&folded, false)?;
                stated.run = Some(folded.run_id);
                stated.plan_snap = Some(snap);
                boxed.stated = stated;
                boxed.plan = Some(view);
            }
            Check::Words | Check::Command(_) => {}
        }
        Ok(boxed)
    }

    /// The box was answered: the goal to open, when it was approved. For
    /// `/goal plan`, re-reads the plan and checks [`FoldedPlan::approve`]; if
    /// the plan moved while the box was open, redraws the box instead (#1652).
    pub(crate) fn close_goal_box(&mut self, approved: bool) -> Option<Stated> {
        if approved
            && let Some(boxed) = &self.goal_box
            && let Some(shown) = &boxed.plan
            && let Some((ws, cwd)) = self.open_ws()
        {
            let folded = goal_check::fold_plan(&ws, &cwd, boxed.stated.run.as_deref(), now_i64());
            if !FoldedPlan::approve(shown.digest, folded.digest) {
                if let Ok((view, snap)) = plan_offer_box(&folded, true)
                    && let Some(current) = self.goal_box.as_mut()
                {
                    current.plan = Some(view);
                    current.stated.plan_snap = Some(snap);
                    return None;
                }
                self.no_box();
                self.reader_wake.set_editable(false);
                self.goal_box = None;
                return None;
            }
        }
        self.no_box();
        self.reader_wake.set_editable(false);
        let mut boxed = self.goal_box.take()?;
        if !approved {
            return None;
        }
        boxed.stated.approved_at = now_i64();
        Some(boxed.stated)
    }

    /// Whether the box has the keys: a request comes first.
    pub(super) fn asking_goal(&self, scene: &Scene) -> bool {
        self.goal_box.is_some() && scene.front().is_none()
    }

    pub(super) fn goal_box_key(&mut self, key: &Key) -> Step {
        let answer = self.goal_box.as_mut().and_then(|boxed| boxed.key(key));
        answer.map_or(Step::Continue, Step::Goal)
    }

    /// The box's rows. `holds`: it has the keyboard.
    pub(super) fn paint_goal_box(&mut self, room: Room, holds: bool) -> Option<Vec<Line>> {
        let painted = self.goal_box.as_ref()?.paint(room, holds);
        self.reader_wake.set_editable(true);
        Some(painted.lines)
    }
}
