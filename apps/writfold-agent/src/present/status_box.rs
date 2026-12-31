//! The status line of a session (#560, #1380): its fields from the scene and
//! from how requests are paid for, and who has the keys.
use super::Present;
use crate::providers::models;
use writfold_core::native::compact;
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    clock::Cause,
    line::Line,
    openview,
    picker::Mode,
    scene::Scene,
    status::{self, Fields, Held, News, OpenRows, Pay, Place, Share},
    usage::{self, asked::Account},
};

impl Present {
    /// Whether requests use the operator's ChatGPT plan now.
    pub fn uses_plan(&mut self, plan: bool) {
        self.fields.news.pay = plan.then_some(Pay::Plan);
        self.clock.mark(Cause::Input);
    }

    pub fn on_plan(&self) -> bool {
        self.fields.news.pay == Some(Pay::Plan)
    }

    /// What is left of the session's provider, or an amber/red warning for a
    /// running child's provider when it differs from the session's (#1126).
    fn standing(&self, scene: &Scene) -> Option<usage::Standing> {
        let now = (self.now)();
        let zone = crate::usage::day::known_zone();
        let used = scene.model.as_ref().unwrap_or(&self.models.used);
        let session_prov = crate::providers::for_model(None, &used.id).id;
        let own_standing = session_standing(self, scene, session_prov, now, zone);
        let child_warning = child_provider_warning(self, scene, session_prov, now, zone);
        match (own_standing, child_warning) {
            (Some(own), Some(child)) => {
                if own.mood == usage::Mood::Fine || child.left < own.left {
                    Some(child)
                } else {
                    Some(own)
                }
            }
            (None, Some(child)) => Some(child),
            (own, None) => own,
        }
    }

    /// Who has the keys, for the status line's keys.
    fn held(&self, scene: &Scene, rows: bool) -> Held {
        if let Some(boxed) = self.ask.boxed.as_ref().filter(|_| self.holds(scene)) {
            return Held::Decide(boxed.deciding(&scene.asks));
        }
        let slider = (self.login.is_none())
            .then(|| self.sliding(scene))
            .flatten();
        match self.picker.mode {
            _ if self.rewind.is_some() => Held::Rewind,
            _ if self.picker.confirm.is_some() => Held::Confirm,
            _ if self.picker.mailing.is_some() && self.surface.paste_at().is_some() => {
                Held::Paste {
                    open: self.surface.paste_at() == Some(true),
                }
            }
            _ if self.picker.mailing.is_some() => Held::Mail,
            Mode::List => Held::List,
            Mode::Open => Held::Open,
            _ if self.files.list.open() => Held::Files {
                folder: (self.files.list.focused()).is_some_and(|path| path.ends_with('/')),
            },
            _ if (self.files.skills.as_ref()).is_some_and(|list| list.lists(&self.declared)) => {
                Held::Files { folder: false }
            }
            _ if slider.is_some() => slider.unwrap_or(Held::Menu),
            _ if self.login.is_none() && self.listing(scene) => Held::Menu,
            Mode::Off if self.surface.paste_at().is_some() => Held::Paste {
                open: self.surface.paste_at() == Some(true),
            },
            Mode::Off if self.surface.path_count() > 0 => Held::Paths {
                count: self.surface.path_count(),
                working: scene.working(AgentId::MAIN),
            },
            Mode::Off => Held::Prompt {
                working: scene.working(AgentId::MAIN),
                rows: rows && self.surface.draft_empty(),
            },
        }
    }

    /// What is left before the context is cut, of the cut; of the model's
    /// window where no cut is set. Nothing before the first response and
    /// after a cut.
    fn context(&self, scene: &Scene, model: Option<&str>) -> Option<Share> {
        let used = scene.context(AgentId::MAIN)?;
        let of = match self.cut_at {
            0 => model.and_then(models::window)?,
            at => at,
        };
        let due = compact::due(used, self.cut_at);
        // A turn at work is cut when it has ended (#1589).
        let waits = due && scene.working(AgentId::MAIN);
        let words = if waits {
            "cut at the turn's end"
        } else {
            "a cut is due"
        };
        Some(Share {
            label: "context".to_owned(),
            left: status::left(used, of)?,
            instead: due.then(|| words.to_owned()),
            alone: waits,
        })
    }

    /// What is left of an open goal's request allowance (#1602).
    fn goal_share(&self, scene: &Scene) -> Option<Share> {
        let stated = scene.goal()?;
        let left = scene.goal_left()?;
        let granted = stated.granted();
        let used = granted.saturating_sub(left);
        Some(Share {
            label: "left".to_owned(),
            left: status::left(used, granted)?,
            instead: Some("/goal more 100".to_owned()),
            alone: false,
        })
    }

    /// The fields of the line as the session stands.
    fn fields(&self, scene: &Scene, held: Held, opened: Option<OpenRows>) -> Fields {
        let chosen = scene.model.as_ref().map(|choice| choice.id.clone());
        let model = chosen.or_else(|| self.fields.model.clone());
        let effort = match &scene.model {
            Some(choice) => choice.effort.clone(),
            None => self.fields.effort.clone(),
        };
        let own = model.as_deref().and_then(|id| self.reported.of(id));
        let place = &self.fields.place;
        let plan = self.standing(scene).map(|standing| Share {
            label: standing.label,
            left: standing.left,
            instead: standing.reset.map(|reset| format!("until {reset}")),
            alone: false,
        });
        let paths = match held {
            Held::Paths { count, .. } => count,
            _ => 0,
        };
        // A stop's question has the row to itself.
        let news = match held {
            Held::Confirm => News::default(),
            _ => News {
                exit: self.armed,
                copy: self.hand.word(),
                paths,
                unseen: self.fields.news.unseen,
                folded: self.fields.news.folded,
                removed: self.fields.news.removed,
                secret: self.fields.news.secret,
                paste_line: self.fields.news.paste_line,
                owes: scene.owes(AgentId::MAIN).is_some(),
                uncertain: scene.uncertain(),
                opened,
                pay: self.fields.news.pay.or(self.keyed.then_some(Pay::Key)),
            },
        };
        Fields {
            place: Place {
                branch: scene.branch.clone().or_else(|| place.branch.clone()),
                tree: scene.tree,
                folders: scene.work.len(),
                ..place.clone()
            },
            mode: scene.mode_in_force(),
            network: scene.network_on(),
            open_kept: scene.open_kept(),
            context: (self.context(scene, model.as_deref()))
                .or_else(|| self.fields.context.clone()),
            plan: plan.or_else(|| self.fields.plan.clone()),
            model,
            effort,
            own: own.map(|own| own.word),
            news,
            goal: scene.goal().map(|goal| goal.shown().to_owned()),
            goal_share: self.goal_share(scene),
            step: self.stepped_with_sync(),
            presence: scene.presence.word.map(|word| status::StatusWord {
                word: word.into(),
                phrase: scene.presence.phrase.clone(),
            }),
            shift_enter: crate::terminal::kitty_active(),
        }
    }

    /// The plan's status row, carrying any unpushed/failed KB sync status (#1779).
    fn stepped_with_sync(&self) -> Option<writfold_harness_view::status::Stepped> {
        let mut step = self.stepped();
        let kb = self.kb_root()?;
        let ws = writfold_kb::workspace::discover(Some(kb), kb).ok()?;
        let now = i64::try_from((self.now)()).unwrap_or(i64::MAX);
        let sync = writfold_kb::workspace::sync_state::harness_status_line(&ws, now)?;
        match &mut step {
            Some(s) => {
                if s.owes.is_empty() {
                    s.owes = sync;
                } else {
                    s.owes.push_str(" · ");
                    s.owes.push_str(&sync);
                }
            }
            None => {
                step = Some(writfold_harness_view::status::Stepped {
                    template: "kb".into(),
                    place: sync.strip_prefix("kb: ").unwrap_or(&sync).to_owned(),
                    owes: String::new(),
                });
            }
        }
        step
    }

    /// The status line: its three rows, or one in a terminal `height` rows
    /// tall that is short. `opened`: the rows of an opened
    /// agent's transcript that show.
    pub(super) fn status(
        &self,
        scene: &Scene,
        opened: Option<OpenRows>,
        rows: usize,
        (room, height): (Room, usize),
    ) -> Vec<Line> {
        let held = self.held(scene, rows > 0);
        let asked = (self.picker.confirm).and_then(|item| openview::asked_item(scene, item));
        let fields = self.fields(scene, held, opened);
        // The line's widths are the terminal's, and it leaves the last cell
        // free itself; every screen is given that one less (`terminal::fit`).
        let terminal = Room {
            width: room.width.saturating_add(1),
            ..room
        };
        status::lines(&fields, held, asked.as_deref(), terminal, height)
    }
}

fn session_standing(
    present: &Present,
    scene: &Scene,
    session_prov: &str,
    now: u64,
    zone: i64,
) -> Option<usage::Standing> {
    if session_prov != crate::providers::OPENAI.id {
        if !scene.working(AgentId::MAIN) {
            present.providers.quotas.ask_again(session_prov);
        }
        if let Some(s) = present.providers.quotas.standing(session_prov, now, zone) {
            return Some(s);
        }
        let (_, _, stated) = scene.limits.as_ref()?;
        return usage::standing(&stated.windows, stated.at, now, zone);
    }
    if !present.on_plan() {
        let (_, _, stated) = scene.limits.as_ref()?;
        return usage::standing(&stated.windows, stated.at, now, zone);
    }
    // Not while a turn runs: never between a prompt and its request.
    if !scene.working(AgentId::MAIN) {
        present.providers.codex.ask_again();
    }
    // The last numbers, until their window's reset time has passed.
    let (at, said) = present.providers.codex.stated()?;
    // Another account's share is not the session's: the screen says whose.
    let own = present.providers.own.clone().map(Account);
    if let (Some(own), Some(theirs)) = (&own, &said.account)
        && !own.is(theirs)
    {
        return None;
    }
    usage::standing(&said.windows, at, now, zone)
}

/// When an active child runs on a provider other than the session's and
/// that provider's window is amber or red, name it on the status line
/// (e.g. `kimi 5 h 6% left`, #1126).
fn child_provider_warning(
    present: &Present,
    scene: &Scene,
    session_prov: &str,
    now: u64,
    zone: i64,
) -> Option<usage::Standing> {
    let mut worst: Option<usage::Standing> = None;
    for row in scene
        .agents
        .iter()
        .filter(|r| r.active && r.parent.is_some())
    {
        let Some(choice) = scene.model_of(row.agent) else {
            continue;
        };
        let child_prov = crate::providers::for_model(None, &choice.id).id;
        if child_prov == session_prov {
            continue;
        }
        present.providers.quotas.ask_again(child_prov);
        let standing = present
            .providers
            .quotas
            .standing(child_prov, now, zone)
            .or_else(|| {
                let (_, stated) = row.limits.as_ref()?;
                usage::standing(&stated.windows, stated.at, now, zone)
            });
        let Some(mut s) = standing else {
            continue;
        };
        if s.mood == usage::Mood::Fine {
            continue;
        }
        s.label = format!("{child_prov} {}", s.label);
        if worst.as_ref().is_none_or(|prev| s.left < prev.left) {
            worst = Some(s);
        }
    }
    worst
}

#[cfg(test)]
mod tests;
