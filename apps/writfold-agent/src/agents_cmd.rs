//! `writfold-agent agents [SESSION]` (#1838): list sessions and their agents
//! as `SESSION/PATH` (no machine part), reading recorded journals read-only
//! and starting nothing.
use crate::{journal, last_word, sessions::Folder, start};
use clap::Parser;
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use writfold_harness::{
    engine::Engine,
    event::{Command, View},
    id::AgentId,
};

#[derive(Parser)]
#[command(
    name = "writfold-agent agents",
    about = "List sessions and their agents from recorded journals (read-only)"
)]
struct Options {
    /// Inspect one session of this work tree by ID.
    #[arg(value_name = "SESSION", conflicts_with = "file")]
    session: Option<String>,
    /// Inspect a specific journal file directly.
    #[arg(long, value_name = "FILE", conflicts_with = "kb")]
    file: Option<PathBuf>,
    /// The project knowledge base whose journals are read.
    #[arg(long, value_name = "DIR")]
    kb: Option<PathBuf>,
    /// Print the agent list as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Row {
    session: String,
    path: String,
    state: &'static str,
    turn: usize,
    requests: u64,
}

impl Row {
    fn full(&self) -> String {
        format!("{}/{}", self.session, self.path)
    }
}

/// Handle `writfold-agent agents ...`, or `None` when the command is another's.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    let (first, _) = args.split_first()?;
    if first != "agents" {
        return None;
    }
    let options = match Options::try_parse_from(args) {
        Ok(options) => options,
        Err(why) => {
            let code = u8::try_from(why.exit_code()).unwrap_or(2);
            let told = why.print();
            return Some(ExitCode::from(if told.is_err() { 1 } else { code }));
        }
    };
    Some(match run(&options, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            last_word::say(format_args!("writfold: {why}"));
            ExitCode::FAILURE
        }
    })
}

fn session_id_of(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("session-")?.strip_suffix(".jsonl"))
        .unwrap_or("session")
        .to_owned()
}

fn fold_journal(session: &str, path: &Path) -> Result<Vec<Row>, String> {
    let map_err = |why: journal::Refused| match why {
        journal::Refused::Damaged(line, why) => format!("journal damaged at line {line}: {why}"),
        other => other.to_string(),
    };
    let mut reader = journal::stream::StreamReader::open(path).map_err(map_err)?;
    let items = reader.read_past().map_err(map_err)?;
    let mut engine = Engine::new().0.with_digest(crate::digest::of);
    let mut turns: BTreeMap<AgentId, usize> = BTreeMap::new();
    for item in items {
        let journal::stream::StreamItem::Line { line, .. } = item else {
            continue;
        };
        let journal::Line::Applied(event) = *line else {
            continue;
        };
        for command in engine.step(event) {
            if let Command::Show(View::Prompt { agent, .. }) = command {
                let count = turns.entry(agent).or_default();
                *count = count.saturating_add(1);
            }
        }
    }
    let rows = engine
        .agents()
        .into_iter()
        .map(|agent| Row {
            session: session.to_owned(),
            path: writfold_harness::engine::address_of(&engine, agent)
                .unwrap_or("main")
                .to_owned(),
            state: if writfold_harness::engine::is_finished(&engine, agent) {
                "closed"
            } else {
                "works"
            },
            turn: turns.get(&agent).copied().unwrap_or(0),
            requests: writfold_harness::engine::requests_used(&engine, agent),
        })
        .collect();
    Ok(rows)
}

fn resolve_journals(options: &Options) -> Result<Vec<(String, PathBuf)>, String> {
    if let Some(file) = &options.file {
        return Ok(vec![(session_id_of(file), file.clone())]);
    }
    let cwd = std::env::current_dir().map_err(|why| why.to_string())?;
    let home = std::env::home_dir().ok_or("no home folder")?;
    let kb = start::kb(options.kb.clone(), &cwd, &home)?;
    if !kb.root.exists() {
        return Err("no knowledge base found for this work tree".to_owned());
    }
    let folder = Folder::of(&kb.root, &cwd)?;
    if let Some(id) = &options.session {
        folder.check_read(id)?;
        return Ok(vec![(id.clone(), folder.path(id))]);
    }
    Ok(folder
        .journals()
        .into_iter()
        .map(|path| (session_id_of(&path), path))
        .collect())
}

fn run(options: &Options, out: &mut impl Write) -> Result<(), String> {
    let journals = resolve_journals(options)?;
    let mut rows = Vec::new();
    for (session, path) in journals {
        rows.extend(fold_journal(&session, &path)?);
    }
    let said = |why: io::Error| why.to_string();
    if options.json {
        let items: Vec<serde_json::Value> = rows
            .iter()
            .map(|r| {
                json!({
                    "address": r.full(),
                    "session": r.session,
                    "path": r.path,
                    "state": r.state,
                    "turn": r.turn,
                    "requests": r.requests,
                })
            })
            .collect();
        writeln!(out, "{}", json!({ "agents": items })).map_err(said)?;
        return Ok(());
    }
    for row in &rows {
        writeln!(
            out,
            "{}\t{}\tturn={}\trequests={}",
            row.full(),
            row.state,
            row.turn,
            row.requests
        )
        .map_err(said)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness::{
        event::{Event, Wanted},
        port::Journal as _,
        site::Verdict,
    };
    use writfold_runtime::testdir::Dir;

    fn feed_and_pass(
        engine: &mut Engine,
        journal: &mut crate::journal::FileJournal,
        event: Event,
    ) -> Result<(), String> {
        journal.applied(&event)?;
        for cmd in engine.step(event) {
            if let Command::Consult {
                agent,
                site,
                consult,
                call,
                ..
            } = cmd
            {
                let v = Event::Verdict {
                    agent,
                    site,
                    consult,
                    call: call.map(|c| c.id),
                    verdict: Verdict::pass(),
                };
                journal.applied(&v)?;
                engine.step(v);
            }
        }
        Ok(())
    }

    #[test]
    fn agents_cmd_lists_session_slash_path_read_only_in_plain_and_json() -> Result<(), String> {
        let dir = Dir::new("agents-cmd").map_err(|e| e.to_string())?;
        let at = dir.join("session-rev-7.jsonl");
        let mut journal = crate::journal::FileJournal::open(&at)
            .map_err(|why| why.to_string())?
            .0;
        let mut engine = Engine::new().0;
        feed_and_pass(
            &mut engine,
            &mut journal,
            Event::Prompt {
                agent: AgentId::MAIN,
                text: "start".into(),
                blocks: Vec::new(),
            },
        )?;
        feed_and_pass(
            &mut engine,
            &mut journal,
            Event::ModelCalls {
                agent: AgentId::MAIN,
                calls: vec![Wanted::spawn("tester".into(), r#"{"task":"check"}"#.into())],
            },
        )?;
        drop(journal);

        let mut plain = Vec::new();
        run(
            &Options {
                session: None,
                file: Some(at.clone()),
                kb: None,
                json: false,
            },
            &mut plain,
        )?;
        let text = String::from_utf8(plain).map_err(|e| e.to_string())?;
        assert!(text.contains("rev-7/main\tworks\tturn=1"), "{text}");
        assert!(text.contains("rev-7/main/tester\tworks\tturn=1"), "{text}");

        let mut json_buf = Vec::new();
        run(
            &Options {
                session: None,
                file: Some(at),
                kb: None,
                json: true,
            },
            &mut json_buf,
        )?;
        let parsed: serde_json::Value =
            serde_json::from_slice(&json_buf).map_err(|e| e.to_string())?;
        let list = parsed["agents"].as_array().ok_or("no agents array")?;
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["address"], "rev-7/main");
        assert_eq!(list[1]["address"], "rev-7/main/tester");
        Ok(())
    }
}
