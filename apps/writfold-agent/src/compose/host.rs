//! `compose` tool adapter: argument parsing, `Tool` impl, and `LookScript`
//! driving a confined Starlark [`WorkerProcess`] (#1864).
use super::bounds::{Bounds, DEFAULT_LOOKS, MAX_LOOKS};
use super::worker::{WorkerMsg, WorkerProcess};
use serde_json::{Value as Json, json};
use writfold_harness::claim::Claims;
use writfold_harness::event::Named;
use writfold_harness::id::AgentId;
use writfold_harness::port::{LookAnswer, LookScript, LookStep};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, ResultClass, Status, Tool};
use writfold_harness::wants::{Act, Places, Wants};

/// Tool declaration for `compose` in `CoreTools`.
#[derive(Clone, Default)]
pub struct ComposeTool;

/// Parsed arguments of one `compose` call.
pub struct ComposeArgs {
    pub script: String,
    pub looks: usize,
}

/// Parse and validate `compose` call arguments.
pub fn parse_args(raw: &str) -> Result<ComposeArgs, String> {
    let val: Json =
        serde_json::from_str(raw).map_err(|e| format!("compose: arguments are not JSON: {e}"))?;
    let script = val["script"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "compose: `script` must be a non-empty Starlark string".to_owned())?
        .to_owned();
    let looks = match val.get("looks") {
        None | Some(Json::Null) => DEFAULT_LOOKS,
        Some(n) => {
            let v = n
                .as_u64()
                .ok_or_else(|| "compose: `looks` must be a positive integer".to_owned())?;
            let v = usize::try_from(v).unwrap_or(usize::MAX);
            if v == 0 || v > MAX_LOOKS {
                return Err(format!(
                    "compose: `looks` must be between 1 and {MAX_LOOKS}"
                ));
            }
            v
        }
    };
    Ok(ComposeArgs { script, looks })
}

impl Tool for ComposeTool {
    fn name(&self) -> &'static str {
        "compose"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn effects(&self, _agent: AgentId, want: &Call, _places: &dyn Places) -> Result<Wants, String> {
        let _ = parse_args(&want.args)?;
        Ok(Wants::one(Act::Read))
    }

    fn run(&self, _call: &Call, _claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        error_outcome("compose must be stepped by the harness driver".into())
    }
}

/// Live stepped script wrapping a confined Starlark [`WorkerProcess`].
pub struct ComposeScript {
    worker: Option<WorkerProcess>,
    immediate: Option<(Outcome, ResultClass)>,
    max_looks: usize,
    looks_seen: usize,
}

impl ComposeScript {
    /// Start a live confined worker for `call`.
    pub fn start(call: &Call) -> Box<dyn LookScript> {
        let parsed = match parse_args(&call.args) {
            Ok(p) => p,
            Err(why) => {
                return Box::new(Self {
                    worker: None,
                    immediate: Some((error_outcome(why), ResultClass::OtherError)),
                    max_looks: DEFAULT_LOOKS,
                    looks_seen: 0,
                });
            }
        };
        let bounds = Bounds::with_looks(parsed.looks);
        match WorkerProcess::spawn(&parsed.script, bounds) {
            Ok(worker) => Box::new(Self {
                worker: Some(worker),
                immediate: None,
                max_looks: parsed.looks,
                looks_seen: 0,
            }),
            Err(why) => Box::new(Self {
                worker: None,
                immediate: Some((
                    error_outcome(format!(
                        "compose worker failed to start: {why}\n0 looks; nothing changed"
                    )),
                    ResultClass::OtherError,
                )),
                max_looks: parsed.looks,
                looks_seen: 0,
            }),
        }
    }
}

impl LookScript for ComposeScript {
    fn next(&mut self, answer: Option<LookAnswer>) -> LookStep {
        if let Some((outcome, class)) = self.immediate.take() {
            return LookStep::Done { outcome, class };
        }
        if let Some(ans) = answer
            && let Some(step) = self.deliver_answer(ans)
        {
            return step;
        }
        let Some(worker) = self.worker.as_mut() else {
            return self.stopped_step(None);
        };
        match worker.next_msg() {
            WorkerMsg::Look(req) => {
                self.looks_seen = self.looks_seen.saturating_add(1);
                match decode_look_named(&req.tool, &req.args) {
                    Ok(call) => LookStep::Look {
                        line: req.line,
                        call,
                    },
                    Err(why) => {
                        let _ = worker.send_answer(&json!({"ok": false, "error": why}));
                        self.next(None)
                    }
                }
            }
            msg => self.finish_msg(msg),
        }
    }

    fn stop(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            worker.stop();
        }
    }
}

impl ComposeScript {
    fn deliver_answer(&mut self, ans: LookAnswer) -> Option<LookStep> {
        let Some(worker) = self.worker.as_mut() else {
            return Some(self.stopped_step(None));
        };
        let msg = match ans {
            LookAnswer::Ok {
                value_json, bytes, ..
            } => {
                let value: Json =
                    serde_json::from_str(&value_json).unwrap_or(Json::String(value_json));
                json!({"ok": true, "value": value, "bytes": bytes})
            }
            LookAnswer::Error(err) => json!({"ok": false, "error": err}),
            LookAnswer::Stopped(reason) => json!({"stop": true, "reason": reason}),
        };
        worker
            .send_answer(&msg)
            .err()
            .map(|_| self.stopped_step(None))
    }

    fn finish_msg(&self, msg: WorkerMsg) -> LookStep {
        match msg {
            WorkerMsg::Done {
                looks, result_text, ..
            } => {
                let word = if looks == 1 { "look" } else { "looks" };
                let text = format!(
                    "compose: {looks} {word}, nothing changed\n  result: {result_text}\nwhat the script read is not in your view"
                );
                LookStep::Done {
                    outcome: Outcome {
                        status: Status::Ok,
                        text,
                        receipt: Receipt {
                            record: None,
                            source: Some(format!("compose:{looks}-looks")),
                            coverage: Coverage::Whole,
                            lines: None,
                        },
                        did: Vec::new(),
                        pictures: Vec::new(),
                    },
                    class: ResultClass::Ok,
                }
            }
            WorkerMsg::Error {
                looks,
                line,
                message,
            } => {
                let word = if looks == 1 { "look" } else { "looks" };
                let prefix = if message.starts_with("line ") {
                    message
                } else {
                    format!("line {line}: {message}")
                };
                LookStep::Done {
                    outcome: error_outcome(format!("{prefix}\n{looks} {word}; nothing changed")),
                    class: ResultClass::OtherError,
                }
            }
            WorkerMsg::Stopped { looks, reason } => {
                let count = if looks > 0 { looks } else { self.looks_seen };
                let text = format!(
                    "stopped after {count} of at most {} looks; nothing changed ({reason})",
                    self.max_looks
                );
                LookStep::Done {
                    outcome: error_outcome(text),
                    class: ResultClass::OtherError,
                }
            }
            WorkerMsg::Look(_) => self.stopped_step(None),
        }
    }

    fn stopped_step(&self, reason: Option<&str>) -> LookStep {
        let base = format!(
            "stopped after {} of at most {} looks; nothing changed",
            self.looks_seen, self.max_looks
        );
        let text = match reason {
            Some(r) => format!("{base} ({r})"),
            None => base,
        };
        LookStep::Done {
            outcome: error_outcome(text),
            class: ResultClass::OtherError,
        }
    }
}

fn error_outcome(text: String) -> Outcome {
    Outcome {
        status: Status::Error,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
        did: Vec::new(),
        pictures: Vec::new(),
    }
}

/// Convert a worker look request JSON into a harness [`Named`] call.
pub fn decode_look_named(tool: &str, args: &Json) -> Result<Named, String> {
    match tool {
        "read" => {
            let path = args["path"]
                .as_str()
                .ok_or_else(|| "read: `path` must be a string".to_owned())?;
            let range = args["range"].as_str().unwrap_or("");
            let read_args = if range.is_empty() {
                "plain".to_owned()
            } else {
                format!("{range} plain")
            };
            Ok(Named {
                tool: "read".to_owned(),
                kind: Kind::Read,
                subject: path.to_owned(),
                args: read_args,
            })
        }
        "search" => {
            let subject = match (args.get("pattern"), args.get("paths")) {
                (Some(p), None) => p
                    .as_str()
                    .ok_or_else(|| "search: `pattern` must be a string".to_owned())?
                    .to_owned(),
                (None, Some(p)) => format!(
                    "--paths {}",
                    p.as_str()
                        .ok_or_else(|| "search: `paths` must be a string".to_owned())?
                ),
                _ => return Err("search: give `pattern` or `paths`, and only one".into()),
            };
            let mut rest = serde_json::Map::new();
            for key in ["path", "glob", "limit", "offset", "regex"] {
                if let Some(v) = args.get(key)
                    && !v.is_null()
                {
                    rest.insert(key.to_owned(), v.clone());
                }
            }
            Ok(Named {
                tool: "search".to_owned(),
                kind: Kind::Read,
                subject,
                args: Json::Object(rest).to_string(),
            })
        }
        "kb" => {
            let line = args["line"]
                .as_str()
                .ok_or_else(|| "kb: `line` must be a string".to_owned())?;
            Ok(Named {
                tool: "kb".to_owned(),
                kind: Kind::Kb,
                subject: line.to_owned(),
                args: String::new(),
            })
        }
        other => Err(format!(
            "`{other}` is not offered in compose (only read, search, and read-only kb)"
        )),
    }
}
