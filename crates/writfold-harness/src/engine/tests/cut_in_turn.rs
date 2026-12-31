//! Cutting a context inside a turn (#1588, `spec/HarnessCutInTurn.tla`):
//! between requests of a turn (after tool results and after a refused stop),
//! stated size (reported + estimated unsent), and two marks with spacing and
//! the weighing guard (`CreditSpared`). Additional lifecycle tests live in
//! [`more`].
mod more;

use crate::{
    drive::{Driver, Ports},
    engine::{COMPACT_GAP, Engine},
    event::{Command, Cut, Digest, Event, Released, Used, View, Weight},
    id::{AgentId, Consult, CutId},
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Owed, Reply, ScriptedModel},
    port::{Asked, Model, ModelStep, Policy},
    site::{Injection, Site, Verdict},
    tool::{Coverage, Kind},
    turn::Ended,
};
use writfold_core::native::compact::{Before, before};

pub(super) fn consult_of(commands: &[Command], want: Site) -> Option<Consult> {
    commands.iter().find_map(|c| match c {
        Command::Consult { site, consult, .. } if *site == want => Some(*consult),
        _ => None,
    })
}

pub(super) fn answer(consult: Consult, site: Site, verdict: Verdict) -> Event {
    Event::Verdict {
        agent: AgentId::MAIN,
        site,
        consult,
        call: None,
        verdict,
    }
}

pub(super) fn digest_cmd(commands: &[Command]) -> Option<CutId> {
    commands.iter().find_map(|c| match c {
        Command::Digest { cut, .. } => Some(*cut),
        _ => None,
    })
}

pub(super) fn call_read(subject: &str) -> Vec<ModelStep> {
    vec![
        ModelStep::Call {
            tool: "read".into(),
            kind: Kind::Read,
            subject: subject.into(),
            args: String::new(),
        },
        ModelStep::Done,
    ]
}

pub(super) fn tools_with(text: &'static str) -> MockTools {
    MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![Reply {
                subject: "",
                progress: &[],
                text,
                source: "src/lib.rs",
                coverage: Coverage::Whole,
            }],
        }],
    }
}

/// A scripted model that supports weighing, cutting and summarizing.
pub(super) struct CutModel {
    pub inner: ScriptedModel,
    pub weight: Weight,
    pub cut_result: Cut,
    pub summary_text: Result<String, String>,
    pub digests: usize,
    pub cuts: Vec<(usize, bool, Option<String>)>,
}

impl CutModel {
    pub(super) fn new(script: Vec<Vec<ModelStep>>, weight: Weight) -> Self {
        let mut inner = ScriptedModel::default();
        inner.script(AgentId::MAIN, script);
        Self {
            inner,
            weight,
            cut_result: Cut::Done {
                dropped: weight.dropped,
                kept: weight.keep,
                prompts: 1,
            },
            summary_text: Ok("summary of dropped work".into()),
            digests: 0,
            cuts: Vec::new(),
        }
    }
}

impl Model for CutModel {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        self.inner.next(agent, released)
    }

    fn stage(&mut self, agent: AgentId, released: &[Released]) {
        self.inner.stage(agent, released);
    }

    fn weigh(&mut self, _: AgentId) -> Option<Weight> {
        Some(self.weight)
    }

    fn digest_request(&mut self, _: AgentId, _: usize, _: &str) -> Option<String> {
        Some("digest".into())
    }

    fn digest(&mut self, _: AgentId, _: &str) -> Digest {
        self.digests += 1;
        Digest {
            text: self.summary_text.clone(),
            used: Some(Used::of(40)),
        }
    }

    fn cut(
        &mut self,
        _: AgentId,
        keep: usize,
        _: usize,
        summary: Option<&str>,
        inside: bool,
    ) -> Cut {
        self.cuts.push((keep, inside, summary.map(str::to_owned)));
        self.cut_result
    }
}

/// Policy that injects required rows on `PostCompact` and can refuse `PreCompact`.
pub(super) struct CutPolicy {
    pub inner: MockPolicy,
    pub refuse_pre: Option<String>,
    pub post_rows: Vec<Injection>,
    pub pre_asks: usize,
}

impl CutPolicy {
    pub(super) fn new(post_rows: Vec<Injection>) -> Self {
        Self {
            inner: MockPolicy::default(),
            refuse_pre: None,
            post_rows,
            pre_asks: 0,
        }
    }
}

impl Policy for CutPolicy {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        match asked.site {
            Site::PreCompact => {
                self.pre_asks += 1;
                match &self.refuse_pre {
                    Some(why) => Verdict::deny(why, "retry"),
                    None => Verdict::pass(),
                }
            }
            Site::PostCompact => Verdict {
                injected: self.post_rows.clone(),
                ..Verdict::pass()
            },
            _ => self.inner.consult(asked),
        }
    }
}

pub(super) fn run_turn(
    engine: &mut Engine,
    model: &mut CutModel,
    policy: &mut CutPolicy,
    tools: &MockTools,
    fuel: usize,
) -> Vec<View> {
    let (mut journal, mut driver) = (MemoryJournal::default(), Driver::default());
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model,
        policy,
        tools,
        journal: Some(&mut journal),
    };
    driver.settle(engine, &mut ports, fuel)
}

#[test]
fn a_mid_turn_cut_runs_between_requests_with_summary_and_put_back_rows() {
    let mut step1 = vec![ModelStep::Usage(Used::of(900))];
    step1.extend(call_read("a.rs"));
    let step2 = vec![ModelStep::Text("done".into()), ModelStep::Done];
    let weight = Weight {
        dropped: 4,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(vec![step1, step2], weight);
    let row = Injection {
        source: "session-start".into(),
        text: "start packet".into(),
        required: true,
    };
    let mut policy = CutPolicy::new(vec![row]);
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    let tools = tools_with("x".repeat(600).leak());
    let views = run_turn(&mut engine, &mut model, &mut policy, &tools, 400);
    assert_eq!(model.digests, 1);
    assert_eq!(
        model.cuts,
        vec![(2, true, Some("summary of dropped work".into()))]
    );
    assert!(views.iter().any(|v| matches!(
        v,
        View::Compacted { cut, .. } if cut.inside && cut.estimated > 0 && cut.rows == ["session-start"]
    )));
    assert!(views.iter().any(|v| matches!(
        v,
        View::TurnEnded {
            agent: AgentId::MAIN,
            how: Ended::Settled
        }
    )));
    assert!(model.inner.seen.iter().any(|(_, r)| matches!(
        r,
        Released::Note { source, text } if source == "session-start" && text == "start packet"
    )));
}

#[test]
fn a_mid_turn_pre_compact_refusal_lets_the_turn_go_on_with_one_notice() {
    let mut step1 = vec![ModelStep::Usage(Used::of(1_200))];
    step1.extend(call_read("a.rs"));
    let step2 = vec![ModelStep::Text("continued".into()), ModelStep::Done];
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(vec![step1, step2], weight);
    let mut policy = CutPolicy::new(Vec::new());
    policy.refuse_pre = Some("draft write refused".into());
    let mut engine = Engine::new().0.with_compact(1_000, 2_000);
    let views = run_turn(
        &mut engine,
        &mut model,
        &mut policy,
        &tools_with("small"),
        400,
    );
    assert_eq!(policy.pre_asks, 1);
    assert!(model.cuts.is_empty());
    let notices: Vec<&str> = views
        .iter()
        .filter_map(|v| match v {
            View::Notice { text, .. } if text.starts_with("not cut:") => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("draft write refused"), "{}", notices[0]);
    assert!(notices[0].contains("in 8 requests"), "{}", notices[0]);
}

/// Reported context is under the first mark, while the tool result pushes
/// `reported + added` over the second mark: cut is tried (planted miswire:
/// judging by `reported` alone returns `Before::Go` and skips it).
#[test]
fn unsent_results_pushing_over_hard_trigger_cut_unlike_reported_only() {
    let (limit, hard, reported) = (1_000, 1_500, 800);
    assert_eq!(
        before(reported, 0, limit, hard, COMPACT_GAP, COMPACT_GAP, 10),
        Before::Go,
        "planted miswire: reported alone would skip the cut"
    );
    assert_eq!(
        before(reported, 1_000, limit, hard, COMPACT_GAP, COMPACT_GAP, 10),
        Before::Cut { summary: true }
    );
    let mut step1 = vec![ModelStep::Usage(Used::of(reported))];
    step1.extend(call_read("big.rs"));
    let step2 = vec![ModelStep::Text("ok".into()), ModelStep::Done];
    let weight = Weight {
        dropped: 2,
        keep: 2,
        dropped_chars: 8_000,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(vec![step1, step2], weight);
    let mut policy = CutPolicy::new(Vec::new());
    let mut engine = Engine::new().0.with_compact(limit, hard);
    let tools = tools_with("z".repeat(4_000).leak());
    let views = run_turn(&mut engine, &mut model, &mut policy, &tools, 400);
    assert_eq!(model.cuts.len(), 1);
    assert!(views.iter().any(|v| matches!(
        v,
        View::Compacted { cut, .. } if cut.inside && cut.was == Some(800) && cut.estimated >= 1_000
    )));
}

#[test]
fn a_refused_stop_over_the_limit_cuts_before_the_next_request() {
    let step1 = vec![
        ModelStep::Usage(Used::of(1_200)),
        ModelStep::Text("early".into()),
        ModelStep::Done,
    ];
    let step2 = vec![ModelStep::Text("final".into()), ModelStep::Done];
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(vec![step1, step2], weight);
    let mut policy = CutPolicy::new(Vec::new());
    policy.inner.owed.push(Owed {
        site: Site::Stop,
        agent: Some(AgentId::MAIN),
        kind: None,
        subject: "",
        until: "never",
        reason: "tests not run",
        fix: "run tests",
        rule: None,
    });
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    let views = run_turn(
        &mut engine,
        &mut model,
        &mut policy,
        &MockTools::default(),
        400,
    );
    assert_eq!(model.cuts.len(), 1);
    assert!(
        views
            .iter()
            .any(|v| matches!(v, View::Compacted { cut, .. } if cut.inside))
    );
    assert!(model.inner.seen.iter().any(|(_, r)| matches!(
        r,
        Released::Note { text, .. } if text.contains("tests not run")
    )));
}
