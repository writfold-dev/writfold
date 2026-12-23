//! The status box of a session (#560): its fields from the scene and from
//! how requests are paid for, and the keys that act now.
use super::Present;
use crate::provider::models;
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
            confirm: scene.confirm,
            model,
            effort,
            owes: owes.map(str::to_owned),
            uncertain: scene.uncertain(),
            ..self.fields.clone()
        };
        let held = self.held(scene, rows > 0);
        // A box says its own keys on its last row: here, only where the
        // whole request is, and how many wait.
        let mut doing = doing;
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
        let last = match &copying {
            // An opened agent's row count stays after the word.
            Some(copying) => {
                let then = self.opened().map(|_| doing.as_str());
                status::copy_row(copying, ("╰─ ", then), &hints, room)
            }
            None => status::doing(&doing, owes.is_some(), &hints, room),
        };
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
            ("╭─ | │  gpt-6-luna · auto", false),
            ("╭─ fix/a | │  gpt-6-luna · auto", false),
            ("╭─ fix/a | │  gpt-6-luna · auto · ctx 17% ▰▰▱▱▱▱▱▱", false),
            ("╭─ fix/a | │  gpt-6-luna · auto · ctx 18% ▰▰▱▱▱▱▱▱", true),
            ("╭─ fix/a | │  gpt-6-luna · auto", false),
            ("╭─ | │  gpt-6-luna · auto", false),
            ("╭─ | │  other · auto", false),
        ];
        let seen: Vec<_> = seen.iter().map(|(top, due)| (top.as_str(), *due)).collect();
        assert_eq!(seen, want);
    }
}
