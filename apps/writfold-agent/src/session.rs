//! A scripted session over Core (#483): the engine, Core's policy at the
//! sites, the `read`, `kb` and `skill` tools, and a model read from a
//! script. It prints what the scrollback would hold and the main agent's
//! status, writes the session-end draft and exits by how the turn ended.
use crate::{core_policy::CorePolicy, script, theme::Theme, tools};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use writfold_core::native::mode;
use writfold_harness::standings::ModeSet;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, View},
    id::AgentId,
    port::Model,
    turn::Ended,
};
use writfold_harness_view::markdown::Draw;
use writfold_harness_view::{layout::Room, live::Composer, scene::Scene};

mod opened;
pub mod usage;
pub(crate) use opened::journaled;

/// Where a session runs.
#[derive(Clone)]
pub struct Where {
    pub kb: PathBuf,
    pub run: String,
    pub cwd: PathBuf,
    pub session: String,
    /// A fixed clock, for tests; `None` reads the time.
    pub clock: Option<i64>,
    /// Whether the model is given the instruction files (#846).
    pub instructions: bool,
    /// `--mode NAME` or `--open`.
    pub mode: Option<writfold_core::native::approval::Mode>,
}

/// The exit code for how the main turn ended: 0 settled, 3 unsettled (a
/// stop still owed something), 4 held or declined, 1 otherwise.
pub(crate) fn code(how: Option<Ended>) -> u8 {
    match how {
        Some(Ended::Settled) => 0,
        Some(Ended::Unsettled) => 3,
        Some(Ended::Held | Ended::Declined) => 4,
        Some(Ended::Interrupted) | None => 1,
    }
}

/// Attach the session to `run` (`writfold kb resume RUN --here`).
pub(crate) fn attach(kb: &tools::Kb, run: &str) -> Result<(), String> {
    let line = format!("resume {run} --here");
    let call = writfold_harness::tool::Call {
        net: false,
        shows: Vec::new(),
        id: writfold_harness::id::CallId(0),
        agent: AgentId::MAIN,
        tool: "kb".into(),
        kind: writfold_harness::tool::Kind::Kb,
        subject: line,
        args: String::new(),
    };
    let done = writfold_harness::tool::Tool::run(kb, &call, &mut |_| {});
    // Core answers an unknown or closed run as a read with an exit trailer
    // (`# exit=2`), which is not an attachment: the session must not go on
    // against whatever run happens to be current.
    let refused = (done.text.lines())
        .filter_map(|line| line.strip_prefix("# exit="))
        .any(|rest| !rest.starts_with('0'));
    match done.status {
        writfold_harness::tool::Status::Ok if !refused => Ok(()),
        _ => Err(format!(
            "the session cannot start: run {run} cannot be resumed: {}; next: writfold kb runs",
            done.text.trim_end()
        )),
    }
}

/// What a contained command could read that the operator should know of: a
/// remote whose address in the Git configuration holds a secret (#845).
pub(crate) fn exposed(tree: &Path) -> Vec<String> {
    writfold_runtime::contain::gitdir::remotes_with_a_secret(tree)
        .into_iter()
        .map(|name| {
            format!("the address of the Git remote {name:?} holds a credential, which commands here can read; next: move it to a credential helper")
        })
        .collect()
}

/// The session's tools, sharing what the session read and wrote.
impl Where {
    /// The record of use (#883), as the operator's harness file and this
    /// project's have it.
    pub(crate) fn record(&self) -> crate::usage::Record {
        crate::usage::Record::open(&self.harness_files())
    }

    /// The way of asking what is left on a plan (#1114), as the same files
    /// have it.
    pub(crate) fn codex(&self) -> crate::usage::codex::Codex {
        let trees = vec![self.cwd.clone(), self.kb.clone()];
        crate::usage::codex::Codex::open(&self.harness_files(), trees)
    }

    fn harness_files(&self) -> [PathBuf; 2] {
        [
            self.cwd.join(".writfold/harness.toml"),
            self.kb.join(".writfold/harness.toml"),
        ]
    }
}

/// The sandbox's tool roots: the project's list (under the policy pin) and
/// the operator's own, resolved for this session (#548).
fn tool_roots(at: &Where) -> crate::roots::Roots {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return crate::roots::Roots::default();
    };
    let files = [
        at.cwd.join(".writfold/harness.toml"),
        at.kb.join(".writfold/harness.toml"),
    ];
    let tree = std::fs::canonicalize(&at.cwd).unwrap_or_else(|_| at.cwd.clone());
    crate::roots::for_session(&files, &tree, &home)
}

/// The session's standings (#550). A harness file that does not parse or
/// that widens refuses the start and names its line.
pub(crate) fn standings(at: &Where) -> io::Result<writfold_harness::standings::Standings> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let files = [
        at.cwd.join(".writfold/harness.toml"),
        at.kb.join(".writfold/harness.toml"),
    ];
    crate::standings::for_session(&files, home.as_deref()).map_err(io::Error::other)
}

pub(crate) fn tool_set(at: &Where, policy: &CorePolicy) -> tools::CoreTools {
    let stops: Arc<tools::run::stops::Stops> = Arc::default();
    let roots = policy.roots.clone();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    roots.open(tool_roots(at), home, &at.cwd);
    let kb = tools::Kb {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        trees: policy.trees.clone(),
        roots: roots.clone(),
        approvals: Default::default(),
        stops: stops.clone(),
        given: Default::default(),
    };
    let delivering = tools::Delivering {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        clock: at.clock,
        servers: crate::standings::servers(std::env::var_os("HOME").map(PathBuf::from).as_deref()),
        limits: crate::mcp::Limits::default(),
    };
    let retained = (policy.ws.repo.as_ref())
        .map(|repo| tools::Retained::in_git_dir(&repo.git_dir, &policy.session))
        .unwrap_or_default();
    let trees = policy.trees.clone();
    tools::CoreTools {
        web: tools::Web {
            stops: stops.clone(),
            ..web_tool(at, policy)
        },
        adopt: tools::Adopt {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
        },
        trees: trees.clone(),
        read: tools::Read {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
            retained: retained.clone(),
            pins: tools::Pins::default(),
        },
        edit: tools::Edit {
            kb: at.kb.clone(),
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
        },
        search: tools::Search {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            stops: stops.clone(),
        },
        run: tools::Run {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            kb: at.kb.clone(),
            given: Default::default(),
            seen: policy.seen.clone(),
            retained,
            stops,
            known: Default::default(),
            roots,
            approvals: Default::default(),
            session: policy.session.clone(),
        },
        skill: tools::Skill {
            skills: crate::skills::Skills::open(&at.kb, &at.cwd),
            kb: kb.clone(),
        },
        report: report_tool(at, policy),
        deliver: tools::Deliver(delivering.clone()),
        publish: tools::Publish(delivering),
        kb,
    }
}

/// Run `script_file` in `at` and print the transcript to `out`. The
/// policy is returned for its timings.
pub fn run(at: &Where, script_file: &Path, out: &mut impl Write) -> io::Result<(u8, CorePolicy)> {
    let text = std::fs::read_to_string(script_file)?;
    let script::Script { prompt, mut model } = script::parse(&text).map_err(io::Error::other)?;
    run_with(at, prompt, &mut model, out)
}

/// The footer's last word on the main agent: an unsettled end keeps what
/// it owes.
fn footer(out: &mut impl Write, scene: &Scene, theme: &Theme) -> io::Result<()> {
    if let Some(row) = scene.agents.iter().find(|row| row.agent == AgentId::MAIN) {
        writeln!(out, "status: {}", theme.text(&row.status))?;
    }
    Ok(())
}

/// What the harness files say of this folder's mode.
pub(crate) fn mode_files(at: &Where) -> io::Result<crate::standings::ModeFiles> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let files = [
        at.cwd.join(".writfold/harness.toml"),
        at.kb.join(".writfold/harness.toml"),
    ];
    crate::standings::modes(&files, home.as_deref(), &at.cwd).map_err(io::Error::other)
}

/// This sitting's word on the mode (#1297).
fn sitting(at: &Where, present: bool, resumed: bool) -> io::Result<ModeSet> {
    let files = mode_files(at)?;
    Ok(ModeSet {
        flag: at.mode,
        file: files.start,
        ceiling: mode::ceiling(files.folder, files.project, present),
        kept: files.kept,
        resumed,
    })
}

/// Why a session with this flag may not start here, if it may not.
pub(crate) fn mode_refused(at: &Where, present: bool) -> io::Result<Option<String>> {
    let set = sitting(at, present, false)?;
    if mode::start(set.flag, set.file, set.ceiling).is_some() {
        return Ok(None);
    }
    let asked = set.flag.map_or("that mode", crate::journal::mode_name);
    let most = crate::journal::mode_name(set.ceiling);
    Ok(Some(match present {
        true => format!("{asked} is refused: this folder or project allows at most {most}"),
        false => format!("{asked} is refused: it needs a person at the terminal"),
    }))
}

/// Tell the engine how this session is configured (#456): its standings, and
/// whether children get trees of their own and an operator can be asked.
/// It is an event, so the journal holds it and a resume replays it where it
/// stood. Queue it before anything else.
pub(crate) fn configure(
    driver: &mut Driver,
    at: &Where,
    set: &tools::CoreTools,
    (no_operator, resumed): (bool, bool),
) -> io::Result<()> {
    set.run.roots.present(!no_operator);
    let mut standings = standings(at)?;
    standings.modes = sitting(at, !no_operator, resumed)?;
    driver.push(Event::Configure(Box::new(writfold_harness::event::Setup {
        standings,
        own_trees: set.trees.can(),
        no_operator,
    })));
    Ok(())
}

/// What the model of a resumed session is told (#849).
const RESUMED: &str = "[This is a resumed session. The work tree may have changed since the earlier tool results in this conversation: read a file again before you rely on what it said.]";

/// Give the session its instruction files (#846): the row to the model, the
/// project's to the policy (the ledger's lines), and to the engine what was
/// given, unless there is nothing to say now and there was nothing before.
pub(crate) fn instruct(
    at: &Where,
    engine: &Engine,
    driver: &mut Driver,
    (model, policy): (&mut dyn Model, &mut CorePolicy),
) -> crate::instructions::Found {
    let found = crate::instructions::for_session(&at.cwd, at.instructions);
    policy.reports_off = reports_off(at);
    if policy.reports_off {
        model.withhold("report");
    }
    // Said once, before the conversation: a resumed one holds results that
    // may no longer be true. An edit needs a fresh read regardless.
    let resumed = (engine.applied() > 0).then_some(RESUMED);
    let declared = crate::declared::row(&policy.declared());
    let models = crate::child_models::tell(at, driver, model);
    let row = (found.row.iter().map(String::as_str))
        .chain(declared.as_deref())
        .chain(models.as_deref())
        .chain(resumed)
        .collect::<Vec<_>>()
        .join("\n\n");
    if !row.is_empty() {
        model.brief(&row);
    }
    policy.give(found.project.clone());
    let before = engine.instructions().is_some_and(|told| !told.is_empty());
    if before || !found.told.is_empty() {
        driver.push(Event::Instructions(found.told.clone()));
    }
    found
}

/// Whether the harness files turn reports off (#892).
pub(crate) fn reports_off(at: &Where) -> bool {
    off(standings(at))
}

/// Off unless the files read and say otherwise: an error is never less strict.
fn off(read: io::Result<writfold_harness::standings::Standings>) -> bool {
    !read.is_ok_and(|s| s.report != writfold_core::native::approval::Standing::Off)
}

fn report_tool(at: &Where, policy: &CorePolicy) -> tools::Report {
    tools::Report {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        clock: at.clock,
        off: reports_off(at),
    }
}

/// Run `prompt` against any model in `at`: the same session as a script's,
/// with the report drafts that wait said before and after it.
pub fn run_with(
    at: &Where,
    prompt: String,
    model: &mut dyn Model,
    out: &mut impl Write,
) -> io::Result<(u8, CorePolicy)> {
    waits(at, out)?;
    let done = one_prompt(at, prompt, model, out)?;
    waits(at, out)?;
    Ok(done)
}

fn one_prompt(
    at: &Where,
    prompt: String,
    model: &mut dyn Model,
    out: &mut impl Write,
) -> io::Result<(u8, CorePolicy)> {
    let mut policy =
        CorePolicy::open(&at.kb, &at.cwd, &at.session, at.clock).map_err(io::Error::other)?;
    policy.run = Some(at.run.clone());
    let set = tool_set(at, &policy);
    let mut driver = Driver::default();
    // Before anything is written for the session: it may be refused.
    let (mut engine, first, mut file) =
        journaled(&policy, &at.session, &mut driver, (&mut *model, out, false))?;
    attach(&set.kb, &at.run).map_err(io::Error::other)?;
    let place = crate::faults::Place::of(at);
    crate::faults::watch(place.clone());
    configure(&mut driver, at, &set, (true, engine.applied() > 0))?; // a script has none to ask (#546)
    for line in exposed(&at.cwd) {
        writeln!(out, "{line}")?;
    }
    let mut scene = Scene::default();
    for command in first {
        if let Command::Show(view) = command {
            scene.apply(&view);
        }
    }
    instruct(at, &engine, &mut driver, (&mut *model, &mut policy));
    crate::profiles::tell((&at.kb, &at.cwd), &mut driver);
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: prompt,
    });
    let mut composer = Composer::default();
    let theme = Theme::detect();
    let room = Room {
        width: 100,
        measure: theme.measure(),
        // A program may read this: the answer is as the model wrote it.
        draw: Draw::Written,
    };
    let mut ended = None;
    let rest = loop {
        let frame = composer.compose(&scene, room, 12);
        for line in frame.commit {
            writeln!(out, "{}", theme.text(line.text.trim_end()))?;
        }
        let mut ports = Ports {
            model: &mut *model,
            policy: &mut policy,
            tools: &set,
            journal: Some(&mut file),
        };
        let Some(mut views) = driver.pump(&mut engine, &mut ports) else {
            break frame.live;
        };
        views.extend(
            file.broke()
                .and_then(|at| crate::faults::journal(&place, at)),
        );
        for view in &views {
            if let View::TurnEnded { agent, how } = view
                && *agent == AgentId::MAIN
            {
                ended = Some(*how);
            }
            scene.apply(view);
        }
    };
    for line in rest {
        writeln!(out, "{}", theme.text(line.text.trim_end()))?;
    }
    footer(out, &scene, &theme)?;
    let mut ports = Ports {
        model,
        policy: &mut policy,
        tools: &set,
        journal: Some(&mut file),
    };
    close(&mut driver, &mut engine, &mut ports, ended, out)?;
    file.stand(policy.stands()).map_err(io::Error::other)?;
    Ok((code(ended), policy))
}

/// How many report drafts wait for the operator, when any does (#889).
fn waits(at: &Where, out: &mut impl Write) -> io::Result<()> {
    match tools::report::waits(&at.kb, &at.cwd) {
        Some(line) => writeln!(out, "{line}"),
        None => Ok(()),
    }
}

/// Close the session through its own site; what refuses it is shown.
fn close(
    driver: &mut Driver,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    how: Option<Ended>,
    out: &mut impl Write,
) -> io::Result<()> {
    driver.push(Event::SessionEnd { how });
    while let Some(views) = driver.pump(engine, ports) {
        for view in views {
            if let View::Refused {
                site: writfold_harness::site::Site::SessionEnd,
                reason,
                ..
            } = view
            {
                writeln!(out, "✗ {reason}")?;
            }
        }
    }
    Ok(())
}

/// The `web` tool: the origins both the operator's and the project's lists
/// name (no operator list, none), snapshots filed under the git dir.
fn web_tool(at: &Where, policy: &CorePolicy) -> tools::Web {
    let standings = standings(at).unwrap_or_default();
    let allow = (standings.web_operator.iter())
        .filter(|origin| standings.web_allowed(origin))
        .cloned()
        .collect();
    let git_dir =
        (policy.ws.repo.as_ref()).map_or_else(|| at.cwd.join(".git"), |r| r.git_dir.clone());
    tools::Web {
        allow,
        store: git_dir.join("writfold").join("web"),
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        clock: at.clock,
        timeout: writfold_fetch::config::TIMEOUT,
        stops: Arc::default(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn harness_files_that_cannot_be_read_leave_reports_off() {
        assert!(super::off(Err(std::io::Error::other("unreadable"))));
        assert!(!super::off(Ok(crate::standings::defaults())));
    }
}
