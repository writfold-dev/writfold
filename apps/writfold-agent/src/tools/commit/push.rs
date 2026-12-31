//! `push` (#858): one local branch pushed to one remote by the host, never
//! forced, with every hook off (`core.hooksPath=/dev/null`), no terminal
//! prompt (`GIT_TERMINAL_PROMPT=0`), timeout bound, outside the sandbox with
//! the operator's credential helpers.
use super::{
    super::failed,
    git::{BOUND, Git, Program, operator_env, runnable},
    plan::empty,
};
use std::{ffi::OsString, path::PathBuf, time::Duration};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::{
    event::{PlannedCommit, PlannedPush},
    id::AgentId,
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Places, Wants},
};

/// The hooks pushing a branch would run.
const HOOKS: [&str; 2] = ["pre-push", "reference-transaction"];

pub struct Push {
    pub tree: PathBuf,
    pub trees: crate::trees::Trees,
    pub work: crate::work::Folders,
    pub env: Vec<(OsString, OsString)>,
    pub bound: Duration,
}

struct PushAsked {
    branch: String,
    remote: Option<String>,
    repository: Option<String>,
}

fn asked(args: &str) -> Option<PushAsked> {
    let value: serde_json::Value = serde_json::from_str(args).ok()?;
    let text = |key: &str| {
        value[key]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Some(PushAsked {
        branch: text("branch")?,
        remote: text("remote"),
        repository: text("repository"),
    })
}

/// Mask any embedded credentials (`user:pass@` or `token@`) in a remote URL
/// before showing it in the decision box or result (#858).
pub fn mask_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let Some((_, host)) = authority.rsplit_once('@') else {
        return url.to_owned();
    };
    format!("{scheme}://***@{host}{tail}")
}

impl Push {
    pub fn new(tree: PathBuf, trees: crate::trees::Trees) -> Self {
        Self {
            tree,
            trees,
            work: crate::work::Folders::default(),
            env: operator_env(),
            bound: BOUND,
        }
    }

    fn program(&self) -> Program {
        let mut places = super::writable(&self.tree, &self.trees);
        places.extend(self.work.list());
        Program::found(self.env.clone(), &places)
    }

    fn place_of(
        &self,
        agent: AgentId,
        asked: &PushAsked,
    ) -> Result<(PathBuf, Option<PathBuf>), String> {
        if let Some(repo) = &asked.repository {
            if let Some(folder) = self.work.named(repo) {
                return Ok((folder.clone(), Some(folder)));
            }
            let tree = self.trees.root(agent, &self.tree)?;
            let canon_tree = std::fs::canonicalize(&tree).unwrap_or(tree.clone());
            let canon_repo = std::fs::canonicalize(repo).map_err(|why| why.to_string())?;
            if canon_repo == canon_tree {
                return Ok((tree, None));
            }
            return Err(format!(
                "{repo} is not the work tree or a work folder of this session"
            ));
        }
        Ok((self.trees.root(agent, &self.tree)?, None))
    }

    /// What the call would push, as things are now.
    pub fn planned(&self, agent: AgentId, args: &str) -> Option<PlannedCommit> {
        let asked = asked(args)?;
        Some(self.planned_as(agent, &asked).unwrap_or_else(empty))
    }

    fn resolve_remote(&self, git: &Git, asked: &PushAsked) -> Result<(String, bool), String> {
        if let Some(remote) = &asked.remote {
            let exists = git.push_read(&["remote", "get-url", remote])?.ok;
            return Ok((remote.clone(), exists));
        }
        let upstream_key = format!("branch.{}.remote", asked.branch);
        let upstream = git.run(&["config", "--get", &upstream_key])?;
        if upstream.ok && !upstream.line().is_empty() {
            let name = upstream.line();
            let exists = git.push_read(&["remote", "get-url", &name])?.ok;
            return Ok((name, exists));
        }
        let remotes = git.push_read(&["remote"])?;
        let names: Vec<String> = remotes
            .line()
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        match names.as_slice() {
            [only] => Ok((only.clone(), true)),
            [] => Ok((String::new(), false)),
            _ => Err(format!(
                "branch `{}` has no upstream remote and multiple remotes exist ({}); pass `remote`",
                asked.branch,
                names.join(", ")
            )),
        }
    }

    fn commits_to_send(&self, git: &Git, remote: &str, branch: &str) -> Vec<(String, String)> {
        let local_ref = format!("refs/heads/{branch}");
        let tracking = format!("refs/remotes/{remote}/{branch}");
        let range = if git
            .run(&["show-ref", "--verify", "-q", &tracking])
            .is_ok_and(|s| s.ok)
        {
            format!("{tracking}..{local_ref}")
        } else {
            local_ref
        };
        let Ok(log) = git.run(&["log", "--format=%h\t%s", "-n", "50", &range]) else {
            return Vec::new();
        };
        if !log.ok {
            return Vec::new();
        }
        log.line()
            .lines()
            .filter_map(|line| {
                let (id, subject) = line.split_once('\t')?;
                Some((id.to_owned(), subject.to_owned()))
            })
            .collect()
    }

    fn planned_as(&self, agent: AgentId, asked: &PushAsked) -> Result<PlannedCommit, String> {
        let (at, folder) = self.place_of(agent, asked)?;
        let program = self.program();
        let mut git = program.at(&at, self.bound);
        let top = git.run(&["rev-parse", "--show-toplevel"])?;
        if !top.ok {
            return Err("the folder is not in a Git repository".to_owned());
        }
        let _entries = git.silence()?;
        let branch = &asked.branch;
        let formed = git.run(&["check-ref-format", "--branch", branch])?;
        if !formed.ok || formed.line() != *branch || branch.starts_with('-') {
            return Err(format!("`{branch}` is not a branch name Git takes"));
        }
        let full_ref = format!("refs/heads/{branch}");
        let branch_exists = git.run(&["show-ref", "--verify", "-q", &full_ref])?.ok;
        let tip = if branch_exists {
            git.run(&["rev-parse", "-q", "--verify", &full_ref])?.line()
        } else {
            String::new()
        };
        let (remote, remote_exists) = self.resolve_remote(&git, asked)?;
        let url = if remote_exists {
            let raw = git.push_read(&["remote", "get-url", &remote])?;
            if raw.ok {
                mask_url(&raw.line())
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let commits = if branch_exists && remote_exists {
            self.commits_to_send(&git, &remote, branch)
        } else {
            Vec::new()
        };
        let hooks_at = git.hooks_dir()?;
        let hooks = (HOOKS.iter())
            .filter(|name| runnable(&hooks_at.join(name)))
            .map(|name| (*name).to_owned())
            .chain(git.silenced().map(|name| format!("{name} (configured)")))
            .collect();
        Ok(PlannedCommit {
            folder: folder.map(|f| f.display().to_string()),
            branch: Some(branch.clone()),
            fresh: None,
            parent: (!tip.is_empty()).then_some(tip.clone()),
            places: Vec::new(),
            files: Vec::new(),
            hooks,
            barred: None,
            made: None,
            push: Some(PlannedPush {
                remote,
                url,
                branch: branch.clone(),
                tip,
                branch_exists,
                remote_exists,
                commits,
            }),
            forward: None,
            proposal: None,
        })
    }

    fn make(&self, claimed: &Claimed, call: &Call) -> Result<Outcome, String> {
        let asked = asked(&call.args).ok_or("the arguments are not readable")?;
        let shown = call.commit.as_deref().ok_or("the push was not planned")?;
        if let Some(why) = &shown.barred {
            return Err(why.clone());
        }
        let push = shown.push.as_ref().ok_or("the push was not planned")?;
        let (at, _) = self.place_of(call.agent, &asked)?;
        let program = self.program();
        let mut git = program.at(&at, self.bound);
        let now = self.planned_as(call.agent, &asked)?;
        if now.push != shown.push {
            return Err(
                "the branch moved or remote changed since this push was shown; call push again"
                    .to_owned(),
            );
        }
        git.silence()?;
        let refspec = format!("refs/heads/{}:refs/heads/{}", push.branch, push.branch);
        let said = git.push_send(claimed, &["push", &push.remote, &refspec])?;
        let remote_msg = combined_answer(&said.out, &said.err);
        if !said.ok {
            return Err(format!("git push failed:\n{remote_msg}"));
        }
        let check_ref = format!("refs/heads/{}", push.branch);
        let ls = git.push_read(&["ls-remote", &push.remote, &check_ref])?;
        let remote_oid = ls
            .ok
            .then(|| ls.line())
            .and_then(|out| parse_ls_remote(&out, &check_ref));
        let exact = remote_oid.as_deref() == Some(push.tip.as_str());
        let short: String = push.tip.chars().take(7).collect();
        let mut text = format!(
            "pushed {} to {} ({}) at {short}",
            push.branch, push.remote, push.url
        );
        if !remote_msg.is_empty() {
            text.push_str(&format!("\nremote: {remote_msg}"));
        }
        if !shown.hooks.is_empty() {
            text.push_str(&format!("\nhooks not run: {}", shown.hooks.join(", ")));
        }
        if !exact {
            text.push_str("\nthe remote branch could not be confirmed at the pushed commit");
        }
        Ok(Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("push:{}/{}:{}", push.remote, push.branch, short)),
                coverage: if exact {
                    Coverage::Whole
                } else {
                    Coverage::Unknown
                },
                lines: None,
            },
        })
    }
}

fn combined_answer(out: &[u8], err: &str) -> String {
    let stdout = String::from_utf8_lossy(out).trim().to_owned();
    match (stdout.is_empty(), err.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout,
        (true, false) => err.to_owned(),
        (false, false) => format!("{stdout}\n{err}"),
    }
}

fn parse_ls_remote(output: &str, full_ref: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let (oid, name) = line.split_once('\t')?;
        (name.trim() == full_ref).then(|| oid.trim().to_owned())
    })
}

impl Tool for Push {
    fn name(&self) -> &'static str {
        "push"
    }

    fn kind(&self) -> Kind {
        Kind::Push
    }

    fn effects(&self, _: AgentId, want: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(crate::tools::effects::push(want))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        let wanted = crate::tools::effects::push(call).must;
        let claimed = (wanted.into_iter())
            .map(|want| claims.act(want))
            .next()
            .unwrap_or_else(|| Err("a push that does nothing".into()));
        let outcome = claimed
            .and_then(|claimed| self.make(&claimed, call))
            .unwrap_or_else(|why| failed(format!("nothing pushed: {why}")));
        progress(&outcome.text);
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_url_hides_embedded_credentials_and_keeps_plain_urls() {
        assert_eq!(
            mask_url("https://user:s3cr3t@github.com/org/repo.git"),
            "https://***@github.com/org/repo.git"
        );
        assert_eq!(
            mask_url("https://ghp_token123@github.com/org/repo.git"),
            "https://***@github.com/org/repo.git"
        );
        assert_eq!(
            mask_url("https://github.com/org/repo.git"),
            "https://github.com/org/repo.git"
        );
        assert_eq!(
            mask_url("ssh://git@github.com/org/repo.git"),
            "ssh://***@github.com/org/repo.git"
        );
        assert_eq!(mask_url("/tmp/bare.git"), "/tmp/bare.git");
    }

    #[test]
    fn parse_ls_remote_extracts_exact_ref_oid() {
        let out = "1111111\trefs/heads/main\n2222222\trefs/heads/topic\n";
        assert_eq!(
            parse_ls_remote(out, "refs/heads/topic").as_deref(),
            Some("2222222")
        );
        assert_eq!(parse_ls_remote(out, "refs/heads/other"), None);
    }
}
