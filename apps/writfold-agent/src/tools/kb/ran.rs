//! One `kb` line, run: the request seated as the session's, and what Core
//! answered as the call's result.
use super::super::failed;
use super::{Kb, core_coverage, line::Line, note, undeclared, words};
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_kb::proposal::{ProposalVerb, Store, Stores};
use writfold_kb::stale::checker::Checkers;
use writfold_kb::{Author, Request, Verb};

/// What the result says of a proposal the KB would have queued in the tree.
const LOCAL: &str = "this KB queues proposals in its tree; this one is queued in the clone, since a new file under .writfold/ would stop the session";

/// The result of a line that printed `text` and left with `exit`.
fn answered(line: &str, text: &str, exit: u8, coverage: Coverage) -> Outcome {
    let verb = words(line)
        .ok()
        .and_then(|all| all.into_iter().next())
        .unwrap_or_default();
    Outcome {
        did: Vec::new(),
        status: if matches!(exit, 0 | 2) {
            Status::Ok
        } else {
            Status::Error
        },
        text: format!("{}\n# exit={exit}", text.trim_end()),
        receipt: Receipt {
            record: None,
            source: Some(format!("kb:{verb}")),
            coverage,
            lines: None,
        },
    }
}

/// A line that did not run: the call's block shows why.
fn refused(why: String, progress: &mut dyn FnMut(&str)) -> Outcome {
    progress(&format!("{}\n", why.lines().next().unwrap_or_default()));
    failed(why)
}

impl Kb {
    /// Run one verb line, a gate's network as `network` says.
    pub(super) fn verb(
        &self,
        call: &Call,
        ((network, free), checkers): ((bool, bool), Checkers),
        progress: &mut dyn FnMut(&str),
    ) -> Outcome {
        let by = self.names.author(call);
        let read = self.request(&call.subject, (call.agent, call.id.0), (network, &by));
        match read {
            Err(why) => refused(why, progress),
            Ok(Line::Flow { args, .. }) => {
                let (text, exit) = self.flow(args);
                answered(&call.subject, &text, exit, Coverage::Unknown)
            }
            Ok(Line::Core {
                mut request,
                offered_by,
            }) => {
                request.contain.stop = Some(self.stops.flag(call.id, call.agent));
                request.contain.checkers = checkers;
                let note = self.seated(&mut request);
                let ran = self.ran(&mut request, (free, offered_by));
                self.stops.done(call.id);
                match ran {
                    Err(why) => refused(format!("kb: {why}"), progress),
                    Ok((out, undeclared)) => {
                        if out.exit == 0
                            && let Some(row) = note::written(&call.subject, &out.text)
                        {
                            progress(&row);
                        }
                        Self::shown(&call.subject, out, (undeclared, note))
                    }
                }
            }
        }
    }

    /// A proposal is this session's, and queued where the session may
    /// write. Says so when the KB would have had it elsewhere.
    fn seated(&self, request: &mut Request) -> Option<&'static str> {
        let session = Some(self.session.clone());
        match &mut request.verb {
            Verb::Proposal(ProposalVerb::Alias(alias)) => alias.session = session,
            Verb::Proposal(ProposalVerb::Propose(propose)) => {
                propose.session = session;
                let kb = writfold_kb::workspace::discover(Some(&self.kb), &request.cwd).ok()?;
                let tracked = Stores::of(&kb).is_some_and(|stores| stores.tracked_by_default());
                if propose.store.is_none() && tracked {
                    propose.store = Some(Store::Local);
                    return Some(LOCAL);
                }
            }
            _ => {}
        }
        None
    }

    /// [`Kb::run_verb`], again without the host's `--by` for a change that
    /// records nobody.
    fn ran(
        &self,
        request: &mut Request,
        (free, offered_by): (bool, bool),
    ) -> Result<(writfold_kb::emit::Output, bool), String> {
        let ran = self.run_verb(request, free);
        let nobody = writfold_kb::write::lifecycle::BY_WITHOUT_NOTE;
        match ran {
            Err(why) if offered_by && why.ends_with(nobody) => {
                if let Some(Author::Optional(by)) = request.verb.author() {
                    *by = None;
                }
                self.run_verb(request, free)
            }
            ran => ran,
        }
    }

    fn shown(
        line: &str,
        out: writfold_kb::emit::Output,
        (undeclared, note): (bool, Option<&str>),
    ) -> Outcome {
        let mut text = out.text;
        let added = undeclared.then_some(undeclared::UNDECLARED);
        for row in added.into_iter().chain(note) {
            text = format!("{}\n{row}", text.trim_end());
        }
        for report in out.report.iter().chain(&out.shown) {
            for entry in &report.diagnostics {
                text.push_str(&format!(
                    "\n{}: {}: {}",
                    entry.file, entry.code, entry.message
                ));
            }
        }
        let coverage = match out.exit {
            0 => core_coverage(&text),
            _ => Coverage::Unknown,
        };
        answered(line, &text, out.exit, coverage)
    }
}
