//! `deliver CANDIDATE` and `publish CANDIDATE ROUTE` (#469): the host's
//! two delivery effects. Whether either may run was decided at its site
//! (#475 for the candidate's checks; the delivery guard, proved by
//! `publish_needs_ready`, for the bytes); each tool performs its effect
//! and nothing else. `deliver` reports where the candidate stands.
//! `publish` sends the candidate's own exact bytes through a route of
//! `guard.toml`: the model names the candidate and the route and never
//! supplies the body. The host asks again as it sends, so a candidate
//! edited or posted since the site is refused, and it records the post
//! only after the route succeeded.
use super::failed;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};
use writfold_harness::wants::Want;
use writfold_harness::wants::{Places, Wants};
use writfold_kb::deliver::host::{self, Planned, Via};

/// What a delivery tool needs to open the run: the KB, the work tree and
/// the session.
#[derive(Clone)]
pub struct Where {
    pub kb: PathBuf,
    pub cwd: PathBuf,
    pub session: String,
    pub clock: Option<i64>,
    /// The MCP servers the operator's own file names (#469).
    pub servers: Vec<crate::mcp::Server>,
    pub limits: crate::mcp::Limits,
}

impl Where {
    fn now(&self) -> i64 {
        self.clock.unwrap_or_else(writfold_kb::time::now)
    }
}

fn done(text: String, source: String) -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text,
        receipt: Receipt {
            record: None,
            source: Some(source),
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

/// `deliver CANDIDATE`: the candidate's check, as the site ran it.
pub struct Deliver(pub Where);

impl Tool for Deliver {
    fn name(&self) -> &'static str {
        "deliver"
    }

    fn kind(&self) -> Kind {
        Kind::Deliver
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(writfold_harness::wants::Act::Deliver))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        if let Err(why) = claims.act(Want::tree(writfold_harness::wants::Act::Deliver)) {
            return failed(why);
        }
        let id = call.subject.trim();
        let at = &self.0;
        let checked = writfold_kb::deliver::site::check(
            &at.kb,
            &at.cwd,
            &at.session,
            (id, None),
            Some(at.now()),
        );
        match checked {
            Ok(said) if said.ready => done(
                format!("delivery candidate {id} is ready\n{}", said.text.trim_end()),
                format!("candidate:{id}"),
            ),
            Ok(said) => failed(format!(
                "delivery candidate {id} is not ready:\n{}",
                said.text.trim_end()
            )),
            Err(why) => failed(format!(
                "delivery candidate {id} could not be checked: {why}"
            )),
        }
    }
}

/// `publish CANDIDATE ROUTE`: the host sends the candidate's bytes.
pub struct Publish(pub Where);

/// Send `planned`: its route's command with the body as the route takes
/// it. The command's own words and flag come from `guard.toml`.
fn send(claimed: &Claimed, planned: &Planned, at: &Where) -> Result<String, String> {
    claimed.of(writfold_harness::wants::Act::Publish)?;
    let cwd = &at.cwd;
    if planned.via == Via::Field {
        return send_mcp(claimed, planned, at);
    }
    let file = scratch_file(planned);
    let body = match planned.via {
        Via::Field => return send_mcp(claimed, planned, at),
        Via::Text => String::from_utf8(planned.payload.clone()).map_err(|why| {
            format!("the candidate is not text: the route takes its body as text: {why}")
        })?,
        Via::File => {
            std::fs::write(&file, &planned.payload).map_err(|e| e.to_string())?;
            file.display().to_string()
        }
    };
    let argv = planned.argv(&body);
    let ran = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover temporary file does not change what is reported"
    )]
    let _ = std::fs::remove_file(&file);
    let out = ran.map_err(|e| format!("{} could not start: {e}", planned.route))?;
    let said = String::from_utf8_lossy(&out.stdout);
    match out.status.code() {
        Some(0) => Ok(said.trim().chars().take(500).collect()),
        code => {
            let err = String::from_utf8_lossy(&out.stderr);
            let tail: String = err.trim().chars().take(500).collect();
            Err(format!(
                "{} exited {}: {tail}; nothing was recorded as posted",
                planned.route,
                code.map_or("by a signal".to_owned(), |c| c.to_string())
            ))
        }
    }
}

/// An MCP tool route: the operator's server for the route's `SERVER` gets
/// one call with the candidate's exact bytes under the route's field.
fn send_mcp(claimed: &Claimed, planned: &Planned, at: &Where) -> Result<String, String> {
    claimed.of(writfold_harness::wants::Act::Publish)?;
    let (name, tool) = crate::mcp::split(&planned.route)
        .ok_or_else(|| format!("{} is not an `mcp__SERVER__TOOL` name", planned.route))?;
    let server = at.servers.iter().find(|s| s.name == name).ok_or_else(|| {
        format!(
            "MCP server {name} is not in the operator's harness file ([mcp.{name}]): nothing was sent"
        )
    })?;
    let text = String::from_utf8(planned.payload.clone())
        .map_err(|why| format!("the candidate is not text: an MCP field takes text: {why}"))?;
    let said = crate::mcp::call(server, &at.cwd, (tool, &planned.flag, &text), at.limits)?;
    Ok(said.trim().chars().take(500).collect())
}

fn scratch_file(planned: &Planned) -> PathBuf {
    std::env::temp_dir().join(format!(
        "writfold-publish-{}-{}.md",
        std::process::id(),
        planned.candidate
    ))
}

impl Tool for Publish {
    fn name(&self) -> &'static str {
        "publish"
    }

    fn kind(&self) -> Kind {
        Kind::Publish
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(writfold_harness::wants::Act::Publish))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let claimed = match claims.act(Want::tree(writfold_harness::wants::Act::Publish)) {
            Ok(claimed) => claimed,
            Err(why) => return failed(why),
        };
        let at = &self.0;
        let named = (call.subject.trim(), call.args.trim());
        let mut perform = |planned: &Planned| send(&claimed, planned, at);
        match host::publish(
            &at.kb,
            &at.cwd,
            &at.session,
            named,
            (None, at.now()),
            &mut perform,
        ) {
            Ok(sent) => done(
                format!(
                    "published candidate {} through {} ({} bytes, exactly the candidate's; call {})\nreply: {}\n{}",
                    sent.planned.candidate,
                    sent.planned.route,
                    sent.planned.payload.len(),
                    crate::digest::of(call),
                    sent.said,
                    sent.record.trim_end()
                ),
                format!("candidate:{}", sent.planned.candidate),
            ),
            Err(why) => failed(why),
        }
    }
}
