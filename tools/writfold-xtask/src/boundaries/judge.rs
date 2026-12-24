//! One crate's references held against its order and its list.
use super::{
    FILE, Outcome, graph,
    list::Plan,
    measure::{self, Measured, ROOT, Site},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const LOWER: &str = "cargo run -q -p writfold-xtask -- boundaries --lower";
/// How many places a message names before it says how many are left.
const NAMED: usize = 12;

pub struct Crate<'a> {
    pub root: &'a Path,
    pub name: &'a str,
    pub plan: &'a Plan,
    pub measured: &'a Measured,
}

impl Crate<'_> {
    fn relative(&self, path: &Path) -> String {
        path.strip_prefix(self.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    pub fn judge(&self, outcome: &mut Outcome) {
        for (path, line, why) in &self.measured.refused {
            outcome.say("boundary-refused", &self.relative(path), *line, why.clone());
        }
        let ranks = self.ranks(outcome);
        let mut found: BTreeMap<(&str, &str), Vec<&Site>> = BTreeMap::new();
        for ((from, to), sites) in &self.measured.edges {
            let (Some(low), Some(high)) = (ranks.get(from.as_str()), ranks.get(to.as_str())) else {
                continue;
            };
            if high > low {
                found.insert((from, to), sites.iter().collect());
            }
        }
        self.compare(&found, &ranks, outcome);
        for (&(from, to), sites) in &found {
            let key = (self.name.to_owned(), from.to_owned(), to.to_owned());
            outcome.against.insert(key, sites.len());
        }
        outcome.summaries.push(self.summary(&found));
    }

    /// Each module's place in the order; every module is claimed once.
    fn ranks(&self, outcome: &mut Outcome) -> BTreeMap<String, usize> {
        let (name, plan) = (self.name, self.plan);
        let mut claims: Vec<(usize, &str)> = Vec::new();
        let mut wrong = Vec::new();
        for (rank, entry) in plan.order.iter().enumerate() {
            match plan.components.get(entry) {
                Some(modules) => claims.extend(modules.iter().map(|m| (rank, m.as_str()))),
                None if plan.components.is_empty() => claims.push((rank, entry)),
                None => wrong.push(format!("component `{entry}` of `order` lists no modules")),
            }
        }
        for component in plan.components.keys() {
            if !plan.order.contains(component) {
                wrong.push(format!("component `{component}` is not in `order`"));
            }
        }
        let mut ranks = BTreeMap::new();
        for (rank, module) in claims {
            if ranks.insert(module.to_owned(), rank).is_some() {
                wrong.push(format!("`{module}` is claimed twice"));
            }
            if module != ROOT && !self.measured.modules.contains_key(module) {
                wrong.push(format!(
                    "`{module}` is claimed and is no module of this crate: remove it"
                ));
            }
        }
        let all = self.measured.modules.keys().map(String::as_str);
        for module in all.chain([ROOT]) {
            if !ranks.contains_key(module) {
                let place = match plan.components.is_empty() {
                    true => "`order`, after everything it uses",
                    false => "the list of one component",
                };
                wrong.push(format!(
                    "new module `{module}` is claimed by no component: add it to {place} \
                     (`crate` stands for the items of lib.rs or main.rs)"
                ));
            }
        }
        for what in wrong {
            let message = format!("{name}: {what}");
            outcome.say("boundary-claim", FILE, plan.line, message);
        }
        ranks
    }

    fn compare(
        &self,
        found: &BTreeMap<(&str, &str), Vec<&Site>>,
        ranks: &BTreeMap<String, usize>,
        outcome: &mut Outcome,
    ) {
        let mut listed = BTreeSet::new();
        for row in &self.plan.against {
            let edge = (row.from.as_str(), row.to.as_str());
            let count = found.get(&edge).map_or(0, Vec::len);
            if !listed.insert(edge) {
                let what = format!("{}: {} -> {} is listed twice", self.name, row.from, row.to);
                outcome.say("boundary-stale", FILE, row.line, what);
            } else if count < row.sites {
                let what = format!(
                    "{}: {} -> {} is listed with {} references and the code has {count}: the \
                     list only shrinks, so lower it now with `{LOWER}`",
                    self.name, row.from, row.to, row.sites
                );
                outcome.say("boundary-stale", FILE, row.line, what);
            } else if count > row.sites {
                self.refuse(edge, found, ranks, (Some(row.sites), outcome));
            }
        }
        for &edge in found.keys() {
            if !listed.contains(&edge) {
                self.refuse(edge, found, ranks, (None, outcome));
            }
        }
    }

    fn refuse(
        &self,
        (from, to): (&str, &str),
        found: &BTreeMap<(&str, &str), Vec<&Site>>,
        ranks: &BTreeMap<String, usize>,
        (listed, outcome): (Option<usize>, &mut Outcome),
    ) {
        let Some(sites) = found.get(&(from, to)) else {
            return;
        };
        let flat = self.plan.components.is_empty();
        let component = |module: &str| {
            let rank = ranks.get(module).copied().unwrap_or(0);
            self.plan.order.get(rank).map_or("", String::as_str)
        };
        let rule = if flat {
            format!(
                "{from} may use only what `order` lists before it, and {to} comes after it. \
                 Move what is needed to the lower side or move the caller up; if nothing in \
                 {to} depends back on {from}, {to} belongs earlier in `order`"
            )
        } else {
            let rank = ranks.get(from).copied().unwrap_or(0);
            let below = self.plan.order.get(..=rank).unwrap_or_default().join(", ");
            format!(
                "{from} is in `{}`, which may use only {below}; {to} is in `{}`, above it. \
                 Move what is needed down into one of those, or move the caller up",
                component(from),
                component(to)
            )
        };
        let count = match listed {
            Some(listed) => format!(
                "{} references, {listed} listed (the new one is among them)",
                sites.len()
            ),
            None => format!("{} new", sites.len()),
        };
        let places: Vec<String> = sites
            .iter()
            .take(NAMED)
            .map(|site| {
                let through = site
                    .through
                    .as_ref()
                    .map_or_else(String::new, |via| format!(" (re-exported by {via})"));
                let path = self.relative(&site.path);
                format!("{path}:{} `{}`{through}", site.line, site.written)
            })
            .collect();
        let left = match sites.len().saturating_sub(NAMED) {
            0 => String::new(),
            more => format!("; and {more} more"),
        };
        let message = format!(
            "{}: {from} -> {to} is against the order ({count}). {rule}. Never add or raise a \
             row in {FILE}. At {}{left}",
            self.name,
            places.join("; ")
        );
        let first = sites.first();
        let path = first.map_or_else(String::new, |site| self.relative(&site.path));
        let line = first.map_or(1, |site| site.line);
        outcome.say("boundary", &path, line, message);
    }

    /// The numbers each later step must lower. Edges and references of the
    /// root are left out of the totals, and so are those that exist only
    /// through a re-export.
    fn summary(&self, found: &BTreeMap<(&str, &str), Vec<&Site>>) -> String {
        let mut edges: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let (mut count, mut references) = (0, 0);
        for ((from, to), sites) in &self.measured.edges {
            let written = sites.iter().filter(|s| s.through.is_none()).count();
            if written > 0 && from != ROOT {
                edges.entry(from).or_default().insert(to);
                if to != ROOT {
                    count += 1;
                    references += written;
                }
            }
        }
        for module in measure::modules_of(self.measured.edges.keys()) {
            edges.entry(module).or_default();
        }
        let cycle = graph::largest_cycle(&edges);
        let lines: usize = cycle
            .iter()
            .filter_map(|m| self.measured.modules.get(*m))
            .sum();
        format!(
            "{}: {} modules, {count} edges, {references} references; largest cycle {} modules, \
             {lines} lines; against the order {} edges, {} references",
            self.name,
            self.measured.modules.len(),
            cycle.len(),
            found.len(),
            found.values().map(Vec::len).sum::<usize>()
        )
    }
}
