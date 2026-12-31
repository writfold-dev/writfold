//! What the engine cannot do itself. The edge implements it: a provider
//! client, Core's policy in process, tool adapters and the journal.
//! The mocks in [`crate::mock`] implement them with canned answers.
use crate::{
    event::{Event, Released, Wanted},
    id::{AgentId, CallId},
    site::{Site, Verdict},
    tool::{Allowed, Call, Kind, Outcome, Tool},
};

/// One thing a model produced.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModelStep {
    Text(String),
    Call {
        tool: String,
        kind: Kind,
        subject: String,
        args: String,
    },
    /// Tokens the provider reported for this response. Order does not
    /// matter: it is accounting, not a turn input.
    Usage(crate::event::Used),
    /// The limits this response stated; before its [`ModelStep::Usage`].
    Stated(Box<crate::event::Stated>),
    /// The response failed or ended early. No call from it is run; the turn
    /// is interrupted, never settled.
    Failed(String),
    /// A call whose arguments did not read (#1836): refused alone, with why
    /// and what the tool takes; `args` is what came, cut to a bound.
    Unread {
        tool: String,
        kind: Kind,
        args: String,
        why: String,
    },
    Done,
    /// The response's output items, to be journaled with it (#912).
    Items {
        items: Vec<String>,
        mark: String,
    },
    /// Kept items are not sent again, and why.
    Dropped(String),
    /// Nothing was answered: the kept items were refused and are gone.
    /// The request is built again, asked of the site again and sent.
    Again(String),
    /// One or more pictures were taken out of the conversation (#1593).
    /// When `taken.resent` is true, the request is built again and sent once
    /// more without them.
    PicturesTakenOut(Box<crate::tool::TakenOut>),
    /// One or more unaccepted text items were withheld after a provider refusal
    /// (400, 413, 422; #1598). When `withheld.resent` is true, the request is
    /// sent once more without their original text.
    TextWithheld(Box<crate::tool::TextWithheld>),
}

/// One thing that passed between the engine and a model in an earlier
/// process, as the journal tells it.
#[derive(Clone, Copy, Debug)]
pub enum Past<'a> {
    /// What a request carried to the model.
    Released(&'a [Released]),
    /// What a completed response said, with the calls it asked for.
    Said {
        text: &'a str,
        calls: &'a [Wanted],
        /// The response's output items and their mark, when journaled.
        items: Option<(&'a [String], &'a str)>,
    },
    /// The agent's kept output items stopped being sent here.
    Dropped,
}

/// A request that is to be performed. It holds nothing of the model, so
/// several may be out while the session's thread goes on (#1837).
pub enum Flight {
    /// Answered as it was asked: nothing to perform.
    Here(Vec<ModelStep>),
    /// Performed on a thread of its own.
    Away(Box<dyn FnOnce() -> Landed + Send>),
}

/// What a flight brought back, for [`Model::land`] to read.
pub enum Landed {
    /// The steps themselves: a model that answered as it was asked.
    Steps(Vec<ModelStep>),
    /// An answer off a wire, in the model's own form.
    Wire(Box<dyn std::any::Any + Send>),
}

/// A model. It sees only what was released to it.
pub trait Model: Send {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep>;

    /// Build `agent`'s request and hand back what sends it. The default asks
    /// here and now, so its answers arrive in the order of the requests.
    fn start(&mut self, agent: AgentId, released: &[Released]) -> Flight {
        Flight::Here(self.next(agent, released))
    }

    /// Perform what a [`Flight::Away`] holds, on a thread the adapter has
    /// for it: the driver starts none. By default here and now, one request
    /// after the other.
    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        job();
    }

    /// The turn that asked for `agent`'s request in flight has ended: end
    /// it if it can be ended. Its answer is not landed.
    fn withdraw(&mut self, _agent: AgentId) {}

    /// Inspect a wire answer's calls beside a running tool, without adding
    /// anything to the conversation or recording usage. `None` means the
    /// answer must wait for the tool to end. Only `land` accepts an answer.
    fn preview_wire(
        &self,
        _agent: AgentId,
        _wire: &(dyn std::any::Any + Send),
    ) -> Option<Vec<ModelStep>> {
        None
    }

    /// Read what a flight of `agent` brought back into the conversation and
    /// say its steps. Never called for a request a stop withdrew.
    fn land(&mut self, _agent: AgentId, landed: Landed) -> Vec<ModelStep> {
        match landed {
            Landed::Steps(steps) => steps,
            Landed::Wire(_) => vec![ModelStep::Failed("the answer could not be read".into())],
        }
    }

    /// The row every agent's conversation starts with, before anything else
    /// it is told (#846): the project's and the operator's instruction
    /// files, as the host pinned them for this session. A cut or a rewind
    /// never drops it.
    fn brief(&mut self, _row: &str) {}

    /// Separate compact brief parts for child agents (#1066): project file
    /// pointers, declared skills (only when holding `Act::Skill`), and
    /// declared profiles / child models (only when holding `Act::Spawn`).
    fn child_brief(
        &mut self,
        _project: Option<&str>,
        _skills: Option<&str>,
        _spawns: Option<&str>,
    ) {
    }

    /// The acts `agent` holds or may ask for (#1066): the tool definitions
    /// sent to the model follow this set (the grant kernel still decides).
    fn grants(&mut self, _agent: AgentId, _acts: &[writfold_core::native::authority::Act]) {}

    /// Leave `tool` out of the list the model is offered (#892). The host
    /// refuses it all the same.
    fn withhold(&mut self, _tool: &str) {}

    /// While `open` is set the session holds a goal (#1600): the model is
    /// told of the argument that claims it. A request with none is as it
    /// was.
    fn claims(&mut self, _open: std::sync::Arc<std::sync::atomic::AtomicBool>) {}

    /// When `[tasks] on = true`, offer `task` and `run`'s `background`/`wake`
    /// arguments (#989). When false (default in dev.92), requests are byte-equal.
    fn tasks_on(&mut self, _on: bool) {}

    /// The model requests a turn may spend, which the model is told of
    /// with the tool that shares them (#1581).
    fn allowance(&mut self, _requests: u64) {}

    /// The model and effort the session is on; `None` for a model that has
    /// no names to choose.
    fn choice(&self) -> Option<crate::event::ModelChoice> {
        None
    }

    /// Name this model in every request from the next one on (#848).
    fn choose(&mut self, _agent: AgentId, _choice: &crate::event::ModelChoice) {}

    /// Take back into the agent's conversation what passed before this
    /// process started (a resume), in order. Nothing is asked. A model that
    /// keeps no conversation has nothing to take back.
    fn recall(&mut self, _agent: AgentId, _past: Past<'_>) {}

    /// Put `released` into the agent's conversation and return the exact
    /// bytes its request will carry, for the model-request site (#454). A
    /// model that returns bytes sends those bytes, and `start` then
    /// does not release the same rows again; a model with no wire returns
    /// `None`.
    fn assemble(&mut self, _agent: AgentId, _released: &[Released]) -> Option<String> {
        None
    }

    /// The request assembled for `agent` is held, not sent: drop it.
    fn forget(&mut self, _agent: AgentId) {}

    /// Cut the agent's conversation back to before its `passed`-th prompt
    /// (counted over the prompts that reached the model), dropping that
    /// prompt and all after it. `false` when it cannot (#454).
    fn rewind(&mut self, _agent: AgentId, _passed: usize) -> bool {
        false
    }

    /// Put `released` into `agent`'s conversation ahead of a mid-turn weigh
    /// and cut without sending a request yet (#1588).
    fn stage(&mut self, _agent: AgentId, _released: &[Released]) {}

    /// Cut the agent's conversation to its newest `keep` items when the
    /// `owed` rows to put back afterwards fit (#457). A model that keeps
    /// no conversation of its own cannot be cut.
    fn cut(
        &mut self,
        _agent: AgentId,
        _keep: usize,
        _owed: usize,
        _summary: Option<&str>,
        _inside: bool,
    ) -> crate::event::Cut {
        crate::event::Cut::Unsupported
    }

    /// What a cut would do now (#854); none when this model keeps no
    /// conversation. It is asked only between turns, so a call that still
    /// waits was interrupted, and is closed as the next prompt would.
    fn weigh(&mut self, _agent: AgentId) -> Option<crate::event::Weight> {
        None
    }

    /// The bytes of the request for a summary of what a cut keeping `keep`
    /// items drops, for the model-request site; none when this model writes
    /// no summary.
    fn digest_request(&mut self, _agent: AgentId, _keep: usize, _words: &str) -> Option<String> {
        None
    }

    /// Optional downcast hook for host-side adapter wiring (e.g. session picture store).
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }

    /// Send those bytes. The conversation does not change.
    fn digest(&mut self, _agent: AgentId, _bytes: &str) -> crate::event::Digest {
        crate::event::Digest {
            text: Err("this model writes no summary".to_owned()),
            used: None,
        }
    }
}

/// One consultation: the site, the agent, the call it judges and, after
/// the call returned, its outcome.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub site: Site,
    pub agent: AgentId,
    pub call: Option<&'a Call>,
    pub outcome: Option<&'a Outcome>,
    /// The text the site is about: the agent's text this turn at the stop
    /// site, the operator's prompt at the prompt site.
    pub said: Option<&'a str>,
}

/// Writfold at a site. The real implementation calls Core in process
/// under a closed posture (#483); it never lives in this crate.
pub trait Policy {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict;

    /// What the policy says of a single look requested inside `compose`
    /// (#1864). Defaults to `Site::PreTool`; `CorePolicy` overrides it to
    /// judge under the same rules without auto-loading skills (a look inside
    /// a script credits nothing).
    fn consult_compose_look(&mut self, agent: AgentId, call: &Call) -> Verdict {
        self.consult(Asked {
            site: Site::PreTool,
            agent,
            call: Some(call),
            outcome: None,
            said: None,
        })
    }

    /// The mode in force, told when it is shown: a verdict given after it
    /// holds by it.
    fn mode(&mut self, _shown: &crate::event::ModeShown) {}

    /// Whether the session currently owns a live handed-over child turn (#1840).
    fn handed_over(&mut self, _active: bool) {}

    /// The conversation was rewound to before prompt `keep` (#1193):
    /// anything taken out is no longer credit.
    fn rewound(&mut self, _agent: AgentId, _keep: usize) {}

    /// One or more tool results or `@` attachments were withheld after a
    /// provider refusal (#1598): revoke their `saw:` witness and edit views.
    fn withheld(&mut self, _agent: AgentId, _calls: &[CallId]) {}

    /// A child was added (#725), named by the profile it was spawned with:
    /// a stop rule that names agent types judges its stop by this name.
    fn started(&mut self, _agent: AgentId, _kind: &str) {}

    /// An agent received its host-assigned path address (`main`, `main/c0`,
    /// `main/c0#2`; #1838).
    fn addressed(&mut self, _agent: AgentId, _parent: Option<AgentId>, _address: &str) {}

    /// A skill was put in `agent`'s context by the host, as a spawned
    /// profile's start does (#531): record it as that agent's own load.
    fn loaded(&mut self, _agent: AgentId, _skill: &str) -> Result<(), String> {
        Ok(())
    }

    /// What the agent's stop would owe right now, by the same rules the
    /// stop site applies, read only: `Some(None)` is nothing, `Some(Some(
    /// next step))` is a step still owed, and `None` is a policy that
    /// cannot say. The host asks after every settled call.
    fn owes(&mut self, _agent: AgentId) -> Option<Option<String>> {
        None
    }

    /// Whether the guard rule that asked about `call` (an owed step allowed
    /// once) now passes on its own, read only: no refusal count bumped, no
    /// record written (#1702). `None` when the policy cannot say.
    fn met_for(&mut self, _agent: AgentId, _call: &Call) -> Option<bool> {
        None
    }

    /// A call was refused before it ran (#456): a way out the operator can
    /// take, as a question with options, or `None`. The host raises it as a
    /// request no call waits on; nothing is ever run for it.
    fn way_out(&mut self, _agent: AgentId, _call: &Call) -> Option<crate::question::Question> {
        None
    }

    /// After `call` returned (#956): a widening the operator may grant,
    /// raised as a way out is.
    fn after(&mut self, _agent: AgentId, _call: &Call) -> Option<crate::question::Question> {
        None
    }

    /// The operator chose `label` of a way out: carry it out and say what
    /// was done, in one line. Replay never carries a choice out.
    fn settle(&mut self, _about: &str, _label: &str) -> String {
        String::new()
    }

    /// Cell identities read by this policy when judging `call` (#1741).
    fn read_stamps(&mut self, _agent: AgentId, _call: &Call) -> Vec<crate::site::CellStamp> {
        Vec::new()
    }

    /// Re-sample the present identities of `stamps` right before the performer
    /// starts (#1741). Defaults to unchanged when the policy tracks no cells.
    fn resample(&mut self, stamps: &[crate::site::CellStamp]) -> Vec<u64> {
        stamps.iter().map(|s| s.at_judgement).collect()
    }
}

/// What is said of a tree of a child's own as it is made.
#[derive(Debug, Default)]
pub struct Grown {
    /// What the child is to read with its first result.
    pub child: Option<String>,
    /// What the operator should know.
    pub operator: Option<String>,
}

/// Callback sink a background tool worker uses to stream output rows and
/// report completion back to [`crate::drive::Driver`] (#919).
#[derive(Clone)]
pub struct ToolPost {
    row: std::sync::Arc<dyn Fn(CallId, String) + Send + Sync>,
    done: std::sync::Arc<dyn Fn(CallId, Outcome, crate::tool::ResultClass) + Send + Sync>,
}

impl ToolPost {
    pub fn new(
        row: std::sync::Arc<dyn Fn(CallId, String) + Send + Sync>,
        done: std::sync::Arc<dyn Fn(CallId, Outcome, crate::tool::ResultClass) + Send + Sync>,
    ) -> Self {
        Self { row, done }
    }

    pub fn row(&self, call: CallId, chunk: String) {
        (self.row)(call, chunk);
    }

    pub fn done(&self, call: CallId, outcome: Outcome, class: crate::tool::ResultClass) {
        (self.done)(call, outcome, class);
    }
}

/// The tools a session has. A name outside it cannot be dispatched.
pub trait Tools: Sync {
    fn find(&self, name: &str) -> Option<&dyn Tool>;

    /// Start `call` on a host-owned background worker (#919), reporting
    /// streaming output and completion through `post`. Returning `true` lets
    /// the driver return immediately and dispatch independent calls of other
    /// agents concurrently. Returning `false` (default) falls back to scoped
    /// threads inside [`crate::drive::Driver`].
    fn start_call(&self, _call: Call, _allowed: Allowed, _post: ToolPost) -> bool {
        false
    }

    /// The host's classifier of targets (#1350).
    fn places(&self) -> &dyn crate::wants::Places {
        &crate::wants::Unread
    }

    /// Waited for on a call's own thread before its tool runs: what the
    /// host must have done first. `say` is a row of the call's output.
    fn ready(&self, _say: &mut dyn FnMut(&str)) {}

    /// A child was given tree number `number` (#526): make it and root the
    /// child's tools in it. A tree that cannot be made refuses the child's
    /// calls with the reason. What is to be said of the tree comes back.
    fn grow(&self, _agent: AgentId, _number: u64) -> Grown {
        Grown::default()
    }

    /// Whether a call the model asked for needs the network without
    /// saying so in its arguments (a `kb gate run` of a gate that declares
    /// it, #456). The answer is journaled with the call and is never asked
    /// again, so a replay does not depend on the host.
    fn needs_network(&self, _agent: AgentId, _tool: &str, _subject: &str) -> bool {
        false
    }

    /// What the host has to tell the operator since the last time this was
    /// asked.
    fn notices(&self) -> Vec<String> {
        Vec::new()
    }

    /// A child that was not given every right is about to begin.
    fn held_in(&self) {}

    /// The mode in force, told at the start and after each change.
    fn mode(&self, _shown: &crate::event::ModeShown) {}

    /// The model's context lost results, to a cut or a rewind: what was
    /// said once is owed again.
    fn forgot(&self) {}

    /// The session's work folders (#1293): the tools take them as the work
    /// tree from now on.
    fn work(&self, _folders: &[String]) {}

    /// The session's read-only shown folders (#1313): `worktree` may add a
    /// worktree beside a repository in one without making it a work folder.
    fn shown(&self, _folders: &[String]) {}

    /// The work folders the host found it can no longer use, since the last
    /// time this was asked (#1293).
    fn lost_work(&self) -> Vec<String> {
        Vec::new()
    }

    /// The folders a call the model asked for wants shown, resolved by the
    /// host (#981); journaled with the call, like [`Self::needs_network`].
    fn shows(&self, _agent: AgentId, _tool: &str, _call: (&str, &str)) -> Vec<crate::event::Shown> {
        Vec::new()
    }

    /// What a `commit` call would make, planned by the host (#853);
    /// journaled with the call, like [`Self::needs_network`].
    fn plans(
        &self,
        _agent: AgentId,
        _tool: &str,
        _args: &str,
    ) -> Option<crate::event::PlannedCommit> {
        None
    }

    /// The child's turn ended: seal its tree as a commit and say what it
    /// came to, in one line (empty for nothing to say).
    fn seal(&self, _agent: AgentId) -> String {
        String::new()
    }

    /// Stop a running background task by its session task ID (#989).
    fn stop_task(&self, _id: u64) {}

    /// An agent received its host-assigned path address (`main`, `main/c0`,
    /// ...; #1838).
    fn addressed(&self, _agent: AgentId, _parent: Option<AgentId>, _address: &str) {}

    /// Record the per-agent 1-based local call number for `call` (#1838).
    fn record_call(&self, _agent: AgentId, _call: CallId, _local: u64) {}

    /// Start a live `compose` script stepped look-by-look by the driver
    /// (#1864). Returns `None` when the tool set does not provide `compose`.
    fn start_compose(&self, _call: &Call, _allowed: &Allowed) -> Option<Box<dyn LookScript>> {
        None
    }

    /// Execute one already-judged look (`read`, `search`, or read-only `kb`)
    /// inside `compose` without crediting `Seen` or `saw:` witnesses (#1864).
    fn run_compose_look(&self, _call: &Call, _allowed: &Allowed) -> LookAnswer {
        LookAnswer::Error("compose look is not supported by this tool set".into())
    }
}

/// One journaled look performed inside a `compose` script (#1864).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComposeLook {
    pub index: usize,
    pub line: u32,
    pub tool: String,
    pub subject: String,
    pub status: String,
    pub digest: String,
    pub bytes: usize,
}

/// Host's answer handed back to a paused `compose` script (#1864).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LookAnswer {
    Ok {
        value_json: String,
        digest: String,
        bytes: usize,
    },
    Error(String),
    Stopped(String),
}

/// One pause or completion from a live `compose` script (#1864).
#[derive(Debug)]
pub enum LookStep {
    /// The script asks for one look (`read`, `search`, or read-only `kb`).
    Look {
        line: u32,
        call: crate::event::Named,
    },
    /// The script ended (succeeded, failed, or stopped).
    Done {
        outcome: Outcome,
        class: crate::tool::ResultClass,
    },
}

/// A live looking script stepped from pause to pause by [`crate::drive::Driver`].
/// Pure trait: replay never constructs or calls one (#1864).
pub trait LookScript: Send {
    fn next(&mut self, answer: Option<LookAnswer>) -> LookStep;
    fn stop(&mut self);
}

/// The session journal (#470): every event the engine applied and, for
/// each dispatched call, an intent written and synced before it runs.
/// It lives outside the KB and every tracked root. Once a write fails the
/// journal is incomplete, and every later intent must fail too.
pub trait Journal {
    /// The engine is about to apply `event`.
    fn applied(&mut self, event: &Event) -> Result<(), String>;
    /// `call` is about to run: its intent is durable when this returns `Ok`.
    fn intent(&mut self, call: &Call, held: &Allowed) -> Result<(), String>;
    /// A call was released (#527): one line for it, with its call id. The
    /// manifest of a child's report counts these lines and nothing else.
    fn released(&mut self, release: &crate::engine::report::Release) -> Result<(), String>;
    /// The next request of `agent`'s model carries `released` (#1587): the
    /// words it is given are kept, where no other line holds them.
    fn given(&mut self, agent: AgentId, released: &[crate::event::Released]) -> Result<(), String>;
    /// The main turn ended with none of its `allowance` of model requests
    /// left: one line for it (#1581).
    fn out_of_requests(&mut self, _allowance: u64) -> Result<(), String> {
        Ok(())
    }
    /// Final fate of a message from a calling program (#1082).
    fn mail_fate(
        &mut self,
        _id: &str,
        _fate: crate::bus::MailFate,
        _reason: Option<&str>,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Closed outcome class for `call`'s upcoming `ToolReturned` line (#1514).
    fn result_class(&mut self, _call: CallId, _class: crate::tool::ResultClass) {}
    /// A question box was raised to the operator: record its right/rung on a
    /// journal line (#1514).
    fn asked(
        &mut self,
        _request: crate::id::RequestId,
        _agent: AgentId,
        _call: CallId,
        _right: &str,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Record one look made inside a `compose` script, with its answer digest (#1864).
    fn compose_look(
        &mut self,
        _call: CallId,
        _agent: AgentId,
        _look: &ComposeLook,
    ) -> Result<(), String> {
        Ok(())
    }

    /// What the released lines written so far say about `agent`.
    fn counts(&self, agent: AgentId) -> crate::engine::report::Tally;
}
