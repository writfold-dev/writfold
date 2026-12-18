//! A scripted session over Core (#483): the engine, Core's policy at the
//! sites, the `read`, `kb` and `skill` tools, and a model read from a
//! script. It prints what the scrollback would hold and the main agent's
//! status, writes the session-end draft and exits by how the turn ended.
use crate::{core_policy::CorePolicy, script, tools};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use unicode_width::UnicodeWidthChar;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, View},
    id::AgentId,
    turn::Ended,
};
use writfold_harness_view::{layout::Room, live::Composer, scene::Scene};

/// Where a session runs.
pub struct Where {
    pub kb: PathBuf,
    pub run: String,
    pub cwd: PathBuf,
    pub session: String,
    /// A fixed clock, for tests; `None` reads the time.
    pub clock: Option<i64>,
}

/// The exit code for how the main turn ended: 0 settled, 3 unsettled (a
/// stop still owed something), 4 held or declined, 1 otherwise.
fn code(how: Option<Ended>) -> u8 {
    match how {
        Some(Ended::Settled) => 0,
        Some(Ended::Unsettled) => 3,
        Some(Ended::Held | Ended::Declined) => 4,
        Some(Ended::Interrupted) | None => 1,
    }
}

/// Attach the session to `run` (`writfold kb resume RUN --here`).
fn attach(kb: &tools::Kb, run: &str) -> Result<(), String> {
    let line = format!("resume {run} --here");
    let call = writfold_harness::tool::Call {
        id: writfold_harness::id::CallId(0),
        agent: AgentId::MAIN,
        tool: "kb".into(),
        kind: writfold_harness::tool::Kind::Kb,
        subject: line,
        args: String::new(),
    };
    let done = writfold_harness::tool::Tool::run(kb, &call, &mut |_| {});
    match done.status {
        writfold_harness::tool::Status::Ok => Ok(()),
        _ => Err(format!(
            "the session cannot start: run {run} cannot be resumed: {}; next: writfold kb runs",
            done.text.trim_end()
        )),
    }
}

/// Run `script_file` in `at` and print the transcript to `out`. The
/// policy is returned for its timings.
pub fn run(at: &Where, script_file: &Path, out: &mut impl Write) -> io::Result<(u8, CorePolicy)> {
    let text = std::fs::read_to_string(script_file)?;
    let script::Script { prompt, mut model } = script::parse(&text).map_err(io::Error::other)?;
    let mut policy =
        CorePolicy::open(&at.kb, &at.cwd, &at.session, at.clock).map_err(io::Error::other)?;
    let kb = tools::Kb {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
    };
    let set = tools::CoreTools {
        read: tools::Read {
            tree: at.cwd.clone(),
        },
        skill: tools::Skill {
            skills: crate::skills::Skills::open(&at.kb, &at.cwd),
            kb: kb.clone(),
        },
        kb,
    };
    attach(&set.kb, &at.run).map_err(io::Error::other)?;
    let (mut engine, first) = Engine::new();
    let mut scene = Scene::default();
    for command in first {
        if let Command::Show(view) = command {
            scene.apply(&view);
        }
    }
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: prompt,
    });
    let mut composer = Composer::default();
    let room = Room {
        width: 100,
        measure: |letter: char| letter.width().unwrap_or(0),
    };
    let mut ended = None;
    let rest = loop {
        let frame = composer.compose(&scene, room, 12);
        for line in frame.commit {
            writeln!(out, "{}", line.text.trim_end())?;
        }
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &set,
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
        writeln!(out, "{}", line.text.trim_end())?;
    }
    // The footer's last word on the main agent: an unsettled end keeps
    // what it owes.
    if let Some(row) = scene.agents.iter().find(|row| row.agent == AgentId::MAIN) {
        writeln!(out, "status: {}", row.status)?;
    }
    let closed = policy.end(ended);
    if closed.decision != writfold_core::guard::Decision::Pass {
        writeln!(out, "✗ {}", closed.reason)?;
    }
    Ok((code(ended), policy))
}
