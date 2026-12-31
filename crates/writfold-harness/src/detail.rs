//! What a permission box shows beyond the command (#547): which rung the
//! call asks for, the agent's reason in its own words, the folders it
//! names, what the rung adds, and what the command would have had without
//! it. Read from the call's compact-JSON arguments; nothing here decides.
mod planned;

use crate::{standings::Reach, tool::Call};

/// What the box shows about one request.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Detail {
    /// The rungs, in words ("no sandbox", "the network and folders").
    pub rung: String,
    /// What the call would do, as the box says it after "wants to".
    pub does: String,
    /// The agent's `why`, shown as the agent's words.
    pub why: Option<String>,
    /// Folders named to read.
    pub read: Vec<String>,
    /// Folders named to write.
    pub write: Vec<String>,
    /// An edit's rows, each with its sign: `- old`, then `+ new`.
    pub change: Vec<String>,
    /// What this rung adds to a command.
    pub adds: String,
    /// What the command would have had without it.
    pub without: String,
    /// What would make an `outside` question unnecessary, where known
    /// ([`crate::rung`]).
    pub instead: String,
    /// The call's digest: what an approval names.
    pub digest: String,
    /// Set when the request is of kind `owed`: the site's reason and its
    /// one next step. Such a request has once and no, and no session form.
    pub owed: Option<(String, Option<String>)>,
    /// Why it asks, a row for each thing asked (#981).
    pub asks: Vec<String>,
    /// Why something here has no answer for the session.
    pub once: Vec<String>,
    /// The folders an answer for the session would keep shown, read-only.
    pub offered: Vec<String>,
    /// The folders a yes with "work in this folder" would add (#1293).
    pub work: Vec<String>,
    /// Metadata for offered folders / work folders (#1293, #1314).
    pub work_meta: WorkMeta,
    /// Folders the call asks for that a session approval already shows.
    pub shown: Vec<String>,
    /// What a `commit` call would make (#853).
    pub commit: Option<CommitFacts>,
    /// A yes switches the network on for the session (#1297).
    pub network: bool,
    /// A yes for the session would cover this very command and no other: it
    /// runs with no sandbox (#1351).
    pub exact: bool,
}

impl Detail {
    /// First-use cross-provider consent metadata when a child would run on
    /// another provider than the session's (#1125).
    pub fn send_provider(&self) -> Option<&SendProvider> {
        self.work_meta.send_provider.as_ref()
    }

    /// What a `merge {"from": "change:N"}` call proposed by `compose` would apply (#1865).
    pub fn proposal(&self) -> Option<&ProposalDetail> {
        self.work_meta.proposal.as_ref()
    }
}

/// First-use consent metadata when a child would run on another provider (#1125).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SendProvider {
    /// Provider id (e.g. `kimi`).
    pub id: String,
    /// Provider display name (e.g. `Kimi Code`).
    pub name: String,
    /// Full model name (`provider/id`) and optional effort.
    pub model: String,
    /// Child agent name.
    pub child: String,
}

/// Extra facts about folders offered in a permission box (#1293, #1314) and
/// cross-provider child consent (#1125).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorkMeta {
    /// The repositories inside offered work folders.
    pub repos: u32,
    /// A folder to write holds Writfold's own, which is shown empty.
    pub own_kept: bool,
    /// At least one offered read or work folder may be kept across sessions (#1314).
    pub keepable: bool,
    /// Cross-provider child consent metadata (#1125).
    pub send_provider: Option<SendProvider>,
    /// What a `merge {"from": "change:N"}` call proposed by `compose` would apply (#1865).
    pub proposal: Option<ProposalDetail>,
}

/// A commit as the box shows it, beside its message.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CommitFacts {
    /// The branch a session answer would cover.
    pub branch: Option<String>,
    /// The files, the parent and the hooks, a name and a value each.
    pub rows: Vec<(&'static str, String)>,
}

/// A script-proposed change as the `merge · change:N` box shows it (#1865).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProposalDetail {
    /// Proposal id, e.g. `"change:7"`.
    pub id: String,
    /// Optional script `why` description.
    pub why: Option<String>,
    /// How many looks the script made.
    pub looks: usize,
    /// Total edited places across all files.
    pub total_places: usize,
    /// Files touched with their place counts, in script order.
    pub files: Vec<(String, usize)>,
}

/// The detail of a call that asks the operator; `digest` is the host's
/// digest of the call.
pub fn of(call: &Call, digest: String, musts: &[crate::wants::Want]) -> Detail {
    of_reaching(call, digest, &crate::standings::reaches_in(musts))
}

/// [`of`] for what is left to ask of a call: `all` are those reaches.
pub fn of_reaching(call: &Call, digest: String, all: &[Reach]) -> Detail {
    let rungs: Vec<Rung> = all.iter().filter_map(|reach| rung(*reach, call)).collect();
    // What a call may write in the tree is said beside a rung, not as one.
    let named = |part: fn(&Rung) -> &'static str| -> Vec<&'static str> {
        (rungs.iter())
            .filter(|rung| rungs.len() == 1 || rung.name != TREE)
            .map(part)
            .collect()
    };
    let every = |part: fn(&Rung) -> &'static str| -> String {
        rungs.iter().map(part).collect::<Vec<_>>().join("; ")
    };
    let mut detail = Detail {
        rung: named(|rung| rung.name).join(" and "),
        does: listed(&rungs),
        why: string(&call.args, "why"),
        read: folders(call, all, "read"),
        write: folders(call, all, "write"),
        change: change(call),
        adds: every(|rung| rung.adds),
        without: every(|rung| rung.without),
        instead: match all.contains(&Reach::Outside) {
            true => crate::rung::instead(call),
            false => String::new(),
        },
        digest,
        owed: None,
        asks: Vec::new(),
        once: Vec::new(),
        offered: Vec::new(),
        work: Vec::new(),
        work_meta: WorkMeta::default(),
        shown: Vec::new(),
        commit: None,
        network: false,
        exact: false,
    };
    planned::committing(&mut detail, call);
    planned::adding(&mut detail, call);
    planned::pushing(&mut detail, call);
    planned::forwarding(&mut detail, call);
    planned::proposing(&mut detail, call);
    detail
}

/// The folders the box names for `key`: as the host resolved them, else as
/// the call wrote them. None when the folders are not among what is asked.
fn folders(call: &Call, all: &[Reach], key: &str) -> Vec<String> {
    if !all.contains(&Reach::Folders) {
        return Vec::new();
    }
    if call.shows.is_empty() {
        return strings(&call.args, key);
    }
    (call.shows.iter())
        .filter(|shown| shown.write == (key == "write"))
        .map(|shown| shown.path.clone())
        .collect()
}

/// `use the network, reach folders beyond the work tree and publish`.
fn listed(rungs: &[Rung]) -> String {
    let all: Vec<&str> = rungs.iter().map(|rung| rung.does).collect();
    match all.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => String::new(),
    }
}

/// How the box speaks of one reach.
struct Rung {
    name: &'static str,
    does: &'static str,
    adds: &'static str,
    without: &'static str,
}

const TREE: &str = "the work tree";

fn rung(reach: Reach, call: &Call) -> Option<Rung> {
    let said = |name, does, adds, without| {
        Some(Rung {
            name,
            does,
            adds,
            without,
        })
    };
    match reach {
        Reach::Outside => said(
            "no sandbox",
            "run outside the sandbox",
            "everything you can do: your files, your network, your credentials",
            "a read-only system, a hidden home folder, no network, the work tree writable only by a write call",
        ),
        Reach::Network => said(
            "the network",
            "use the network",
            "network access",
            "no network",
        ),
        Reach::Folders => said(
            "folders",
            "reach folders beyond the work tree",
            "the folders named, bound at their own path",
            "no folder beyond the work tree",
        ),
        Reach::Web => said(
            "a web page",
            "read a web page",
            "one request that leaves this machine, with no cookies and no credentials; the page is untrusted text from the site, filed as a snapshot and marked as such",
            "nothing is sent",
        ),
        Reach::Publish => said(
            "publishing",
            "publish",
            "a commit, a push or a post that leaves the work tree: the checked candidate's exact bytes, or the command as written",
            "nothing is sent",
        ),
        Reach::Commit => said(
            "a commit",
            "make one local commit",
            "one commit on this branch, made by the harness as you; nothing leaves this machine",
            "the changes stay in the work tree, uncommitted",
        ),
        Reach::Deliver => said(
            "delivery",
            "check a candidate for delivery",
            "checks a candidate and, if it is ready, lets it go to the host to send",
            "no candidate is checked",
        ),
        // An edit shows its rows instead, and a list of folders to write
        // leaves the work tree read-only.
        Reach::Change
            if call.kind == crate::tool::Kind::Shell && strings(&call.args, "write").is_empty() =>
        {
            said(
                TREE,
                "change the work tree",
                "writing in the work tree, except .git, .writfold/ and the KB",
                "the work tree read-only",
            )
        }
        Reach::Observe | Reach::Change => None,
    }
}

/// The rows an edit takes out and puts in, in the order of its
/// replacements; a new file is all `+`. The arguments are compact JSON, so
/// a key inside a string has its quotes escaped and is never found.
fn change(call: &Call) -> Vec<String> {
    if call.kind != crate::tool::Kind::Write {
        return Vec::new();
    }
    let signed = |sign: &str, text: &str| -> Vec<String> {
        text.lines().map(|row| format!("{sign} {row}")).collect()
    };
    let before = every(&call.args, "before");
    let after = every(&call.args, "after");
    let mut out: Vec<String> = (before.iter().zip(&after))
        .flat_map(|(old, new)| [signed("-", old), signed("+", new)].concat())
        .collect();
    for text in every(&call.args, "create") {
        out.extend(signed("+", &text));
    }
    out
}

/// The string value of every `key` in `args`, in order.
fn every(args: &str, key: &str) -> Vec<String> {
    let open = format!("\"{key}\":\"");
    let mut rest = args;
    let mut out = Vec::new();
    while let Some(at) = rest.find(&open) {
        rest = after(rest, at.saturating_add(open.len()));
        let Some((text, end)) = quoted(rest) else {
            break;
        };
        out.push(text);
        rest = after(rest, end);
    }
    out
}

/// What a publish through an MCP route does, said plainly (#469): the host
/// starts the operator's server, outside the sandbox and as the operator.
/// `call.args` is the route; a tool route is `mcp__SERVER__TOOL`.
pub fn publishing(detail: &mut Detail, call: &Call, standings: &crate::standings::Standings) {
    if call.kind != crate::tool::Kind::Publish {
        return;
    }
    let route = call.args.trim();
    let Some(rest) = route.strip_prefix("mcp__") else {
        return;
    };
    let (server, tool) = rest.split_once("__").unwrap_or((rest, ""));
    detail.rung = "publishing, outside the sandbox".to_owned();
    detail.adds = match standings.servers.iter().find(|s| s.name == server) {
        Some(found) => format!(
            "the host starts MCP server `{server}` as you, outside the sandbox and with the network: `{}`, and calls its tool `{tool}` with the candidate's exact bytes",
            found.command.join(" ")
        ),
        None => {
            format!("MCP server `{server}` is not in your harness file: the publish is refused")
        }
    };
    detail.without = "nothing is sent".to_owned();
}

/// The JSON string starting just after an opening quote, and where it ended.
fn quoted(text: &str) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            // A quote is one byte, so this is the next char boundary; saturating
            // is the spec for an index that cannot overflow.
            '"' => return Some((out, at.saturating_add(1))),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                    out.push(
                        u32::from_str_radix(&hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .unwrap_or('\u{fffd}'),
                    );
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

fn string(args: &str, key: &str) -> Option<String> {
    let open = format!("\"{key}\":\"");
    let at = args.find(&open)?;
    quoted(after(args, at.saturating_add(open.len()))).map(|(text, _)| text)
}

pub(crate) fn strings(args: &str, key: &str) -> Vec<String> {
    let open = format!("\"{key}\":[");
    let Some(at) = args.find(&open) else {
        return Vec::new();
    };
    let mut rest = after(args, at.saturating_add(open.len()));
    let mut out = Vec::new();
    while let Some(next) = rest.find(['"', ']']) {
        if after(rest, next).starts_with(']') {
            break;
        }
        let Some((text, end)) = quoted(after(rest, next.saturating_add(1))) else {
            break;
        };
        out.push(text);
        rest = after(rest, next.saturating_add(1).saturating_add(end));
    }
    out
}

/// `text` from byte `from` on; empty when `from` is past the end or inside
/// a character (every caller passes a boundary it just found).
fn after(text: &str, from: usize) -> &str {
    text.get(from..).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    /// The box of a call, its effects as the tools declare them.
    fn of(call: &Call, digest: String) -> Detail {
        let wants = crate::engine::tests::declared::of(call);
        super::of(call, digest, &wants.must)
    }

    use super::*;
    use crate::{id::AgentId, id::CallId, tool::Kind};

    fn run(args: &str) -> Call {
        Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(1),
            agent: AgentId::MAIN,
            tool: "run".into(),
            kind: Kind::Shell,
            subject: "make".into(),
            args: args.into(),
        }
    }

    #[test]
    fn the_reason_and_folders_are_read_from_the_arguments() {
        let d = of(
            &run(
                r#"{"read":["/usr/share","/opt/x"],"write":["~/out"],"why":"it says \"hi\"\nthen builds"}"#,
            ),
            "sha256:x".into(),
        );
        assert_eq!(d.rung, "folders");
        assert!(!d.adds.contains("work tree"), "{d:?}");
        assert_eq!(d.read, ["/usr/share", "/opt/x"]);
        assert_eq!(d.write, ["~/out"]);
        assert_eq!(d.why.as_deref(), Some("it says \"hi\"\nthen builds"));
        assert_eq!(d.digest, "sha256:x");
    }

    #[test]
    fn an_edit_is_shown_as_its_rows() {
        let edit = |args: &str| {
            let call = Call {
                kind: Kind::Write,
                ..run(args)
            };
            of(&call, String::new()).change
        };
        assert_eq!(
            edit(r#"{"after":"  b\n  \"before\":\"no\"","before":"  a"}"#),
            ["-   a", "+   b", r#"+   "before":"no""#]
        );
        assert_eq!(
            edit(r#"{"edits":[{"after":"2","before":"1"},{"after":"4","before":"3"}]}"#),
            ["- 1", "+ 2", "- 3", "+ 4"]
        );
        assert_eq!(edit(r#"{"create":"x\ny\n"}"#), ["+ x", "+ y"]);
        assert!(
            of(&run(r#"{"before":"a","after":"b"}"#), String::new())
                .change
                .is_empty()
        );
    }

    #[test]
    fn each_rung_says_what_it_adds_and_what_the_command_had_without_it() {
        for (args, rung) in [
            (r#"{"outside":true,"why":"x"}"#, "no sandbox"),
            (r#"{"network":true,"why":"x"}"#, "the network"),
            (r#"{"write":true}"#, "the work tree"),
            (
                r#"{"network":true,"read":["~/.config/gh"],"write":true}"#,
                "the network and folders",
            ),
        ] {
            let d = of(&run(args), String::new());
            assert_eq!(d.rung, rung);
            assert!(!d.adds.is_empty() && !d.without.is_empty() && !d.does.is_empty());
        }
        let both = of(
            &run(r#"{"network":true,"read":["/x"],"write":true}"#),
            String::new(),
        );
        for part in [
            "network access",
            "the folders named",
            "writing in the work tree",
        ] {
            assert!(both.adds.contains(part), "{part}: {both:?}");
        }
        assert_eq!(
            both.does,
            "use the network, reach folders beyond the work tree and change the work tree"
        );
        assert_eq!(of(&run("{}"), String::new()).why, None);
    }
}
