//! Which guard rules a PreToolUse call matches, and where each is judged.
//!
//! A Bash command line is read into invocations ([`crate::shell`]); a
//! `commands` rule matches an invocation it names and is judged at that
//! invocation's directory. The KB root's rules apply to every invocation;
//! a repository's own rules (the nearest `.writfold/guards/` at or above a
//! directory) to the invocations at or below it, and only the KB root's to
//! one whose directory cannot be told. A `tools` rule is judged at the
//! event's working directory. Finding rules only reads files: one upward
//! walk by `stat` per distinct directory.
use super::paths;
use super::require::Place;
use super::rules::{self, Event, Rule};
use crate::shell::{self, Dir, Invocation, Why};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use writfold_core::rulescope::pattern_takes;

/// At most this many distinct directories are judged per call; a matched
/// invocation beyond them cannot be told ([`Why::TooMany`]).
pub const MOST: usize = 4;

/// The rule files that apply somewhere in one call.
#[derive(Default)]
pub struct Loaded {
    root: Vec<Rule>,
    /// Each repository rule directory found, with its rules.
    repos: Vec<(PathBuf, Vec<Rule>)>,
    /// For each directory looked at, the index of its repository rules.
    near: Vec<(PathBuf, Option<usize>)>,
    pub problems: Vec<crate::defs::Problem>,
}

impl Loaded {
    /// Read the KB root's rules and those near each of `places`, as they are on the day of `now`. `None`
    /// when no rule directory applies anywhere (nothing was read).
    pub fn find(kb: &Path, places: &[PathBuf], now: i64) -> Option<Self> {
        let root = rules::root_dir(kb);
        let mut loaded = Loaded::default();
        let mut dirs: Vec<(PathBuf, String)> = Vec::new();
        for place in places {
            let index = rules::near_dir(kb, place).map(|near| {
                let at = dirs.iter().position(|(d, _)| *d == near.0);
                at.unwrap_or_else(|| {
                    dirs.push(near);
                    dirs.len() - 1
                })
            });
            loaded.near.push((place.clone(), index));
        }
        if root.is_none() && dirs.is_empty() {
            return None;
        }
        let (found, problems) = rules::read(root.as_slice());
        loaded.root = found.iter().map(|r| r.at(now)).collect();
        loaded.problems = problems;
        for dir in dirs {
            let (found, problems) = rules::read(std::slice::from_ref(&dir));
            loaded.problems.extend(problems);
            let mut kept = Vec::new();
            for rule in found.iter().map(|r| r.at(now)) {
                match loaded.root.iter().any(|r| r.id == rule.id) {
                    true => loaded.problems.push(rules::twice(&rule)),
                    false => kept.push(rule),
                }
            }
            loaded.repos.push((dir.0, kept));
        }
        Some(loaded)
    }

    /// The rules of `event` that apply at `dir` (`None`: the KB root's
    /// only); of the stop rules, those with scope keys (#754).
    fn at_event(&self, dir: Option<&Path>, event: Event) -> impl Iterator<Item = &Rule> {
        let index = dir.and_then(|d| self.near.iter().find(|(p, _)| p == d).and_then(|(_, i)| *i));
        let repo = index.and_then(|i| self.repos.get(i)).map(|(_, r)| r);
        self.root
            .iter()
            .chain(repo.into_iter().flatten())
            .filter(move |r| r.event == event && (event != Event::Stop || r.scoped()))
    }

    /// The stop rules with scope keys that are in view of `places`: the KB
    /// root's and those of each place's nearest rule directory (#754).
    pub fn scoped_stops(&self, places: &[PathBuf]) -> Vec<&Rule> {
        let mut out: Vec<&Rule> = Vec::new();
        for place in places {
            for rule in self.at_event(Some(place), Event::Stop) {
                if rule.scoped() && !out.iter().any(|r| r.id == rule.id) {
                    out.push(rule);
                }
            }
        }
        if places.is_empty() {
            out.extend(self.at_event(None, Event::Stop).filter(|r| r.scoped()));
        }
        out
    }

    /// The rule directories (`<top>/.writfold/guards`) of the repositories
    /// near `places`: where a call is in view of a repository's rules.
    pub fn guard_dirs(&self, places: &[PathBuf]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for place in places {
            let index = self
                .near
                .iter()
                .find(|(p, _)| p == place)
                .and_then(|(_, i)| *i);
            if let Some((dir, _)) = index.and_then(|i| self.repos.get(i)) {
                let shown = dir.display().to_string();
                if !out.contains(&shown) {
                    out.push(shown);
                }
            }
        }
        out
    }

    /// Every rule that loaded, of any event.
    pub fn all(&self) -> impl Iterator<Item = &Rule> {
        self.root
            .iter()
            .chain(self.repos.iter().flat_map(|(_, r)| r))
    }

    /// Whether some pre-tool-use rule here names commands.
    pub fn names_commands(&self) -> bool {
        self.any(|r| r.event == Event::PreToolUse && !r.commands.is_empty())
    }

    /// The rules that judge a file a shell call wrote (RFC
    /// 2026-12-19-shell-written-files): `paths` and `kinds = ["write"]`,
    /// and no `tools`, which name a host's tool a shell call is not.
    pub fn writes(&self) -> Vec<&Rule> {
        let kind = writfold_core::rulescope::kind::Kind::Write;
        (self.all())
            .filter(|r| {
                r.event == Event::PreToolUse
                    && !r.paths.is_empty()
                    && r.tools.is_empty()
                    && r.kinds.contains(&kind)
            })
            .collect()
    }

    /// Whether the tree's state is taken around a shell call at `places`: a
    /// write rule has `paths`, or a scoped stop rule in view counts files a
    /// shell call wrote (#754).
    pub fn takes_tree(&self, places: &[PathBuf]) -> bool {
        !self.writes().is_empty()
            || self
                .scoped_stops(places)
                .into_iter()
                .any(super::stop_scope::by_tree)
    }

    /// Whether a rule with this ID loaded (of any event).
    pub fn has(&self, id: &str) -> bool {
        self.any(|r| super::rules::provides(&r.id, id))
    }

    fn any(&self, f: impl Fn(&Rule) -> bool) -> bool {
        self.root
            .iter()
            .chain(self.repos.iter().flat_map(|(_, r)| r))
            .any(f)
    }
}

/// One call, as read from the event.
pub struct Call<'a> {
    pub input: &'a Map<String, Value>,
    pub tool: &'a str,
    pub cwd: &'a Path,
    pub invocations: Vec<Invocation>,
    /// For each invocation, whether each of its words holds an expansion.
    pub expands: Vec<Vec<bool>>,
}

impl<'a> Call<'a> {
    pub fn read(input: &'a Map<String, Value>, cwd: &'a Path, home: Option<&Path>) -> Self {
        let tool = input.get("tool_name").and_then(Value::as_str).unwrap_or("");
        let line = input
            .get("tool_input")
            .and_then(|t| t.get("command"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let read = match super::event::is_shell(input) {
            true => {
                let home = home.map(|h| h.to_string_lossy().into_owned());
                shell::read_invocations(line, &cwd.to_string_lossy(), home.as_deref())
            }
            false => Vec::new(),
        };
        let (invocations, expands) = read.into_iter().unzip();
        Self {
            input,
            tool,
            cwd,
            invocations,
            expands,
        }
    }

    /// The directories rules are looked for at: the working directory,
    /// then each distinct resolved invocation directory.
    pub fn places(&self) -> Vec<PathBuf> {
        let mut out = vec![self.cwd.to_path_buf()];
        for inv in &self.invocations {
            if let Dir::At(d) = &inv.dir {
                let d = PathBuf::from(d);
                if !out.contains(&d) {
                    out.push(d);
                }
            }
        }
        out
    }
}

/// Why a matched invocation's directory cannot be told, with the way out.
pub fn unresolved(inv: &Invocation, why: Why) -> String {
    format!(
        "cannot tell which repository this command acts on ({}: {}); name the directory literally",
        inv.words.join(" "),
        why.text()
    )
}

/// The rules matched at one place, each with the command it matched (its
/// words, empty for a `tools` rule) and the doubt a rule with word keys
/// was kept on (#397).
pub struct Group<'r> {
    pub place: Place,
    pub rules: Vec<&'r Rule>,
    pub commands: Vec<String>,
    pub doubts: Vec<Option<String>>,
}

pub type Hit<'r, 'c> = (Dir, &'r Rule, Option<&'c Invocation>, Option<String>);

/// The matched rules grouped by where each is judged, in order of first
/// match; a rule is judged once per place.
pub fn groups<'r>(loaded: &'r Loaded, call: &Call<'_>) -> Vec<Group<'r>> {
    group(hits(loaded, call, Event::PreToolUse))
}

/// The rules of `event` the call meets, each with where it is judged, the
/// invocation it named and the doubt it was kept on. A stop rule that names
/// no tools, kinds or commands (only `repos`) meets every call (#754).
pub fn hits<'r, 'c>(loaded: &'r Loaded, call: &'c Call<'_>, event: Event) -> Vec<Hit<'r, 'c>> {
    let mut hits: Vec<Hit<'r, 'c>> = Vec::new();
    let file = loaded
        .any(|r| !r.paths.is_empty())
        .then(|| paths::target(call.input, call.cwd))
        .flatten();
    let cwd: PathBuf = call.cwd.components().collect();
    let here = Dir::At(cwd.to_string_lossy().into_owned());
    for rule in loaded.at_event(Some(call.cwd), event) {
        let tool = call.tool.as_bytes();
        let named = rule.tools.iter().any(|t| pattern_takes(t.as_bytes(), tool));
        // `kinds` alone judges every call of its kinds (#476); so does a
        // stop rule with neither tools, kinds nor commands (#754).
        let by_kind = rule.tools.is_empty()
            && (!rule.kinds.is_empty() || (event == Event::Stop && rule.commands.is_empty()));
        if (named || by_kind)
            && super::rule_kinds::judges(&rule.kinds, call.input)
            && paths::admits(&rule.paths, file.as_deref())
            && spawned(&rule.spawns, call.input)
        {
            hits.push((here.clone(), rule, None, None));
        }
    }
    for (k, inv) in call.invocations.iter().enumerate() {
        let dir = match &inv.dir {
            Dir::At(d) => Some(Path::new(d)),
            Dir::Unresolved(_) => None,
        };
        let expands = call.expands.get(k).map(Vec::as_slice).unwrap_or_default();
        for rule in loaded.at_event(dir, event).filter(|r| r.names(&inv.words)) {
            if let Some(doubt) = super::rule_words::judged(rule, inv, expands) {
                hits.push((inv.dir.clone(), rule, Some(inv), doubt));
            }
        }
    }
    hits
}

/// The hits grouped by where each is judged.
fn group<'r>(hits: Vec<Hit<'r, '_>>) -> Vec<Group<'r>> {
    let mut out: Vec<(Dir, Group<'r>)> = Vec::new();
    let mut judged = 0;
    for (dir, rule, inv, doubt) in hits {
        let known = out.iter().any(|(d, _)| *d == dir);
        let dir = match (&dir, known) {
            (Dir::At(_), false) if judged == MOST => Dir::Unresolved(Why::TooMany),
            _ => dir,
        };
        let slot = match out.iter().position(|(d, _)| *d == dir) {
            Some(i) => i,
            None => {
                let place = match (&dir, inv) {
                    (Dir::At(d), _) => {
                        judged += 1;
                        Place::At(PathBuf::from(d))
                    }
                    (Dir::Unresolved(why), Some(inv)) => Place::Unknown(unresolved(inv, *why)),
                    (Dir::Unresolved(why), None) => Place::Unknown(why.text().to_owned()),
                };
                let group = Group {
                    place,
                    rules: Vec::new(),
                    commands: Vec::new(),
                    doubts: Vec::new(),
                };
                out.push((dir, group));
                out.len() - 1
            }
        };
        let group = &mut out[slot].1;
        if !group.rules.iter().any(|r| r.id == rule.id) {
            group.rules.push(rule);
            group
                .commands
                .push(inv.map(|i| i.words.join(" ")).unwrap_or_default());
            group.doubts.push(doubt);
        }
    }
    out.into_iter().map(|(_, group)| group).collect()
}

/// Whether a rule's `spawns` takes this call (#250): the spawn's agent type
/// (`subagent_type`) against the patterns, as `agents` judges an actor; a
/// call that does not tell its type is a doubt, which keeps the rule.
fn spawned(spawns: &[String], input: &Map<String, Value>) -> bool {
    use writfold_core::guard::{Fact, applies};
    if spawns.is_empty() {
        return true;
    }
    let kind = input
        .get("tool_input")
        .and_then(|t| t.get("subagent_type"))
        .and_then(Value::as_str);
    let (inc, exc) = match kind {
        None => (Fact::Unknown, Fact::Unknown),
        Some(k) => {
            let hit = |exclude: bool| {
                spawns.iter().any(|p| match p.strip_prefix('!') {
                    Some(rest) => exclude && writfold_core::scope::glob(rest, k),
                    None => !exclude && writfold_core::scope::glob(p, k),
                })
            };
            let told = |b: bool| if b { Fact::Met } else { Fact::Unmet };
            (told(hit(false)), told(hit(true)))
        }
    };
    applies(inc, exc)
}
