//! The status box of a session (#560): its fields from the scene and from
//! how requests are paid for, and the keys that act now.
use super::Present;
use crate::providers::models;
use writfold_core::native::compact;
use writfold_harness::id::AgentId;
use writfold_harness_view::{
    clock::Cause,
    layout::Room,
    line::Line,
    openview,
    picker::Mode,
    scene::Scene,
    status::{self, Fields, Held},
    usage::{self, asked::Account},
};

impl Present {
    /// Whether requests use the operator's ChatGPT plan now.
    pub fn uses_plan(&mut self, plan: bool) {
        self.fields.plan = plan;
        self.clock.mark(Cause::Input);
    }

    pub fn on_plan(&self) -> bool {
        self.fields.plan
    }

    /// What is left of the session's provider: on a plan what Codex said,
    /// else what the newest response stated.
    fn standing(&self, scene: &Scene) -> Option<usage::Standing> {
        let now = (self.now)();
        let zone = crate::usage::day::known_zone();
        if !self.on_plan() {
            let (_, _, stated) = scene.limits.as_ref()?;
            return usage::standing(&stated.windows, stated.at, now, zone);
        }
        // Not while a turn runs: never between a prompt and its request.
        if !scene.working(AgentId::MAIN) {
            self.codex.ask_again();
        }
        // The last numbers, until their window's reset time has passed.
        let (at, said) = self.codex.stated()?;
        // Another account's share is not the session's: the screen says whose.
        let own = self.own.clone().map(Account);
        if let (Some(own), Some(theirs)) = (&own, &said.account)
            && !own.is(theirs)
        {
            return None;
        }
        usage::standing(&said.windows, at, now, zone)
    }

    /// Who has the keys, for the status box's hints.
    fn held(&self, scene: &Scene, rows: bool) -> Held {
        if self.shared.boxed()
            && let Some(boxed) = &self.ask.boxed
        {
            return Held::Decide(boxed.deciding(&scene.asks));
        }
        match self.picker.mode {
            _ if self.rewind.is_some() => Held::Rewind,
            _ if self.files.list.open() => Held::Files {
                folder: (self.files.list.focused()).is_some_and(|path| path.ends_with('/')),
            },
            _ if self.login.is_none() && self.listing(scene) => Held::Menu,
            _ if self.picker.confirm.is_some() => Held::Confirm,
            _ if self.picker.mailing.is_some() => Held::Mail,
            Mode::List => Held::List,
            Mode::Open => Held::Open,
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

    /// The box's last row: what the session is doing and the keys that act
    /// now.
    fn last_row(
        &self,
        scene: &Scene,
        (doing, copying): (&str, Option<status::Copying>),
        rows: bool,
        room: Room,
    ) -> Line {
        let held = self.held(scene, rows);
        // A box says its own keys on its last row: here, only where the
        // whole request is, and how many wait.
        let mut doing = doing.to_owned();
        let hints = if matches!(held, Held::Decide(_)) {
            if scene.asks.len() > 1 {
                doing = format!("{doing} · {} requests", scene.asks.len());
                Vec::new()
            } else {
                vec![status::whole_request()]
            }
        } else {
            status::hints(held)
        };
        match copying {
            // An opened agent's row count stays after the word.
            Some(copying) => {
                let then = self.opened().map(|_| doing.as_str());
                status::copy_row(&copying, ("╰─ ", then), &hints, room)
            }
            None => status::doing(&doing, scene.owes(AgentId::MAIN).is_some(), &hints, room),
        }
    }

    /// The status box: its fields as the scene says, then what the
    /// session is doing and the keys that act now.
    pub(super) fn status(&self, scene: &Scene, doing: &str, rows: usize, room: Room) -> [Line; 3] {
        let asked = (self.picker.confirm).and_then(|agent| openview::asked(scene, agent));
        let mailing = (self.picker.mailing)
            .and_then(|agent| scene.agents.iter().find(|row| row.agent == agent))
            .map(|row| format!("mail to {}", row.name));
        let doing = asked
            .as_deref()
            .or(mailing.as_deref())
            .or(self.armed.then_some("ctrl+c again to exit"))
            .unwrap_or(doing);
        let copying =
            (self.hand.word()).filter(|_| asked.is_none() && mailing.is_none() && !self.armed);
        let owes = scene.owes(AgentId::MAIN);
        let context = scene.context(AgentId::MAIN);
        let due = context.is_some_and(|used| compact::due(used, self.cut_at));
        let doing = if due && asked.is_none() && mailing.is_none() && !self.armed {
            format!("{doing} · a context cut is due")
        } else {
            doing.to_owned()
        };
        let chosen = scene.model.as_ref().map(|choice| choice.id.clone());
        let model = chosen.or_else(|| self.fields.model.clone());
        let effort = match &scene.model {
            Some(choice) => choice.effort.clone(),
            None => self.fields.effort.clone(),
        };
        let fields = Fields {
            branch: scene.branch.clone().or_else(|| self.fields.branch.clone()),
            tree: scene.tree,
            ctx: (context.zip(model.as_deref().and_then(models::window)))
                .and_then(|(used, window)| status::percent(used, window))
                .or(self.fields.ctx),
            agents: (rows > 0).then_some(rows),
            mode: Some(scene.mode_in_force()),
            model,
            effort,
            owes: owes.map(str::to_owned),
            uncertain: scene.uncertain(),
            left: self.standing(scene).or_else(|| self.fields.left.clone()),
            ..self.fields.clone()
        };
        let last = self.last_row(scene, (&doing, copying), rows > 0, room);
        [
            status::place(&fields, room),
            status::facts(&fields, room),
            last,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::cells;

    /// The branch and the context come from the session's views, and a cut
    /// that is due is said until it is made.
    #[test]
    fn the_box_follows_the_branch_and_the_context() {
        use writfold_harness::event::{Compacted, ModelChoice, Spent, View};
        let agent = AgentId::MAIN;
        let mut scene = Scene::default();
        let mut present = Present::new(Fields::default(), cells);
        present.fields.model = Some("gpt-6-luna".into());
        present.cut_at = 180_000;
        let room = Room {
            draw: writfold_harness_view::markdown::Draw::Full,
            width: 100,
            measure: cells,
        };
        let mut seen = Vec::new();
        for view in [
            View::AgentAdded {
                agent,
                parent: None,
                name: "main".into(),
            },
            View::Branch(Some("fix/a".into())),
            View::Usage {
                agent,
                spent: Spent::default(),
                context: Some(170_000),
            },
            View::Usage {
                agent,
                spent: Spent::default(),
                context: Some(180_000),
            },
            View::Compacted {
                agent,
                cut: Compacted {
                    asked: false,
                    dropped: 1,
                    kept: 8,
                    prompts: 0,
                    rows: Vec::new(),
                    summary: Err("none".into()),
                    was: None,
                },
            },
            View::Branch(None),
            View::Model(ModelChoice {
                id: "other".into(),
                effort: None,
            }),
        ] {
            scene.apply(&view);
            let [place, top, bottom] = present.status(&scene, "idle", 0, room);
            seen.push((
                format!("{} | {}", place.text, top.text),
                bottom.text.contains("a context cut is due"),
            ));
        }
        let want = [
            (
                "╭─ | │  auto · asks beyond the work tree · gpt-6-luna",
                false,
            ),
            (
                "╭─ fix/a | │  auto · asks beyond the work tree · gpt-6-luna",
                false,
            ),
            (
                "╭─ fix/a | │  auto · asks beyond the work tree · gpt-6-luna · ctx 17% ▰▰▱▱▱▱▱▱",
                false,
            ),
            (
                "╭─ fix/a | │  auto · asks beyond the work tree · gpt-6-luna · ctx 18% ▰▰▱▱▱▱▱▱",
                true,
            ),
            (
                "╭─ fix/a | │  auto · asks beyond the work tree · gpt-6-luna",
                false,
            ),
            (
                "╭─ | │  auto · asks beyond the work tree · gpt-6-luna",
                false,
            ),
            ("╭─ | │  auto · asks beyond the work tree · other", false),
        ];
        let seen: Vec<_> = seen.iter().map(|(top, due)| (top.as_str(), *due)).collect();
        assert_eq!(seen, want);
    }

    /// On a key the field follows the newest statement, whatever the share;
    /// a window with no share or one that has ended gives none.
    #[test]
    fn what_is_left_is_always_on_the_box() {
        use writfold_harness::event::{Resets, Stated, View, Window};
        let mut scene = Scene::default();
        let mut present = Present::new(Fields::default(), cells);
        present.now = || 1_000;
        let room = Room {
            draw: writfold_harness_view::markdown::Draw::Full,
            width: 100,
            measure: cells,
        };
        let mut said = |window: Window| {
            scene.apply(&View::Limits {
                agent: AgentId::MAIN,
                request: 1,
                stated: Stated {
                    at: 1_000,
                    windows: vec![window],
                },
            });
            present.status(&scene, "idle", 0, room)[1].text.clone()
        };
        let used = |used| Window {
            name: "primary".into(),
            length: Some(18_000),
            used: Some(used),
            ..Window::default()
        };
        assert!(said(used(4_000)).ends_with(" · 5 hours 60% left"));
        assert!(said(used(9_000)).ends_with(" · 5 hours 10% left"));
        let ended = Window {
            resets: Some(Resets::At(1_000)),
            ..used(9_900)
        };
        assert!(!said(ended).contains('%'));
        let shareless = Window {
            name: "tokens".into(),
            resets: Some(Resets::After(60, "1m0s".into())),
            ..Window::default()
        };
        assert!(!said(shareless).contains('%'));
    }
}
