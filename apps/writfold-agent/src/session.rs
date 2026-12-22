//! A scripted session over Core (#483): the engine, Core's policy at the
//! sites, the `read`, `kb` and `skill` tools, and a model read from a
//! script. It prints what the scrollback would hold and the main agent's
//! status, writes the session-end draft and exits by how the turn ended.
use crate::{core_policy::CorePolicy, journal, script, theme::Theme, tools};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, View},
    id::AgentId,
    port::Model,
    turn::Ended,
};
use writfold_harness_view::{layout::Room, live::Composer, scene::Scene};
use writfold_kb::guard::ledger;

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

/// The session's journal, and its engine resumed from it.
pub(crate) fn journaled(
    policy: &CorePolicy,
    session: &str,
    driver: &mut Driver,
    (model, out): (&mut dyn Model, &mut impl Write),
) -> io::Result<(Engine, Vec<Command>, journal::FileJournal)> {
    let git_dir = (policy.ws.repo.as_ref())
        .map(|repo| repo.git_dir.clone())
        .ok_or_else(|| {
            io::Error::other("the session cannot start: no Git directory to keep its journal in")
        })?;
    let at = journal::path(&git_dir, session);
    let (engine, first) = resume(
        &at,
        (&policy.ws, session),
        driver,
        (model, out),
        lost_history(policy, session),
    )?;
    let file = journal::FileJournal::open(&at).map_err(io::Error::other)?;
    Ok((engine, first, file))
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

/// Whether the session's own ledger shows it did something: then a journal
/// that is not there is lost local history, never a new session.
fn lost_history(policy: &CorePolicy, session: &str) -> bool {
    ledger::path(&policy.ws, session)
        .and_then(|path| std::fs::metadata(path).ok())
        .is_some_and(|meta| meta.len() > 0)
}

/// The engine for a session: fresh, or the journal's events replayed
/// (#470). Replay carries nothing out. A call journaled as about to run
/// with no return is uncertain and is never run again; a turn the journal
/// left in progress is closed by an interrupt, queued first so the journal
/// records it. A damaged journal refuses the start: its history is unknown,
/// and so is a missing one when the session's ledger shows it had history.
fn resume(
    at: &Path,
    (ws, session): (&writfold_kb::workspace::Workspace, &str),
    driver: &mut Driver,
    (model, out): (&mut dyn Model, &mut impl Write),
    had_history: bool,
) -> io::Result<(Engine, Vec<Command>)> {
    let read = journal::read(at).map_err(|why| {
        io::Error::other(format!(
            "the session cannot resume: its journal {} is {why}; its history is unknown; next: start a new session",
            at.display()
        ))
    })?;
    let Some(read) = read else {
        if had_history {
            return Err(io::Error::other(format!(
                "the session cannot resume: its journal {} is missing, but the session ledger shows it ran; its local history is lost; next: start a new session",
                at.display()
            )));
        }
        let (engine, first) = Engine::new();
        return Ok((engine.with_digest(crate::digest::of), first));
    };
    let calls: Vec<_> = read.intents.iter().map(|(call, ..)| *call).collect();
    let open = writfold_harness::replay::uncertain(&calls, &read.events);
    // Configured as the live session was: the digest is the host's, and
    // everything else it said is in the journal as `Configure` events.
    let (fresh, first) = Engine::new();
    let (engine, commands) = writfold_harness::replay::replay_in(
        fresh.with_digest(crate::digest::of),
        first,
        read.events,
        model,
    );
    writeln!(
        out,
        "resumed {} events from {}",
        engine.applied(),
        at.display()
    )?;
    if read.torn {
        writeln!(
            out,
            "the journal's last line was cut short by a crash and was left out"
        )?;
    }
    for (call, tool, subject) in read.intents.iter().filter(|(call, ..)| open.contains(call)) {
        writeln!(
            out,
            "uncertain: call {} {tool} {subject} may have taken effect; it is not run again",
            call.0
        )?;
    }
    for done in crate::attempts::reconcile(ws, session, &open) {
        journal::append_reconciled(at, done.call, &done.receipt).map_err(io::Error::other)?;
        writeln!(
            out,
            "reconciled: call {} filed {}; it is not run again",
            done.call.0, done.receipt
        )?;
    }
    for event in writfold_harness::replay::close(&engine) {
        driver.push(event);
    }
    Ok((engine, commands))
}

/// The session's tools, sharing what the session read and wrote.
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
    let kb = tools::Kb {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        trees: policy.trees.clone(),
        roots: tool_roots(at),
        approvals: Default::default(),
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
        web: web_tool(at, policy),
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
        },
        run: tools::Run {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            kb: at.kb.clone(),
            held: tools::SESSION_GRANTS,
            seen: policy.seen.clone(),
            retained,
            stops: Arc::default(),
            known: Default::default(),
            roots: tool_roots(at),
            approvals: Default::default(),
            session: policy.session.clone(),
        },
        skill: tools::Skill {
            skills: crate::skills::Skills::open(&at.kb, &at.cwd),
            kb: kb.clone(),
        },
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

/// Tell the engine how this session is configured (#456): its standings, and
/// whether children get trees of their own and an operator can be asked.
/// It is an event, so the journal holds it and a resume replays it where it
/// stood. Queue it before anything else.
pub(crate) fn configure(
    driver: &mut Driver,
    at: &Where,
    set: &tools::CoreTools,
    no_operator: bool,
) -> io::Result<()> {
    driver.push(Event::Configure(Box::new(writfold_harness::event::Setup {
        standings: standings(at)?,
        own_trees: set.trees.can(),
        no_operator,
    })));
    Ok(())
}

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
    if let Some(row) = &found.row {
        model.brief(row);
    }
    policy.give(found.project.clone());
    let before = engine.instructions().is_some_and(|told| !told.is_empty());
    if before || !found.told.is_empty() {
        driver.push(Event::Instructions(found.told.clone()));
    }
    found
}

/// Run `prompt` against any model in `at`: the same session as a script's.
pub fn run_with(
    at: &Where,
    prompt: String,
    model: &mut dyn Model,
    out: &mut impl Write,
) -> io::Result<(u8, CorePolicy)> {
    let mut policy =
        CorePolicy::open(&at.kb, &at.cwd, &at.session, at.clock).map_err(io::Error::other)?;
    policy.run = Some(at.run.clone());
    let set = tool_set(at, &policy);
    attach(&set.kb, &at.run).map_err(io::Error::other)?;
    let mut driver = Driver::default();
    let (mut engine, first, mut file) =
        journaled(&policy, &at.session, &mut driver, (&mut *model, out))?;
    configure(&mut driver, at, &set, true)?; // a script has none to ask (#546)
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
    crate::profiles::tell(&at.kb, &mut driver);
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
        let Some(views) = driver.pump(&mut engine, &mut ports) else {
            break frame.live;
        };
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
    Ok((code(ended), policy))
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
    }
}
