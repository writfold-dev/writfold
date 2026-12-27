//! Random vocabularies for the printer's properties, as TOML files. The
//! same seed gives the same declarations; `turn` says in which order the
//! files write every list that is a set.
use super::reader::{Files, array, toml};

pub struct Random {
    state: u64,
    turn: usize,
}

const STATES: [&str; 9] = [
    "planned", "active", "after", "the", "fact", "final", "state", "in", "v1.2",
];
const KEYS: [&str; 9] = [
    "owner",
    "size",
    "lifecycle",
    "via",
    "in",
    "of",
    "list",
    "2fa",
    "a--b",
];
const VALUES: [&str; 6] = [
    "low",
    "two words",
    "a \"quote\"",
    "back\\slash",
    "tab\there",
    "bell\u{7}",
];
const KINDS: [&str; 5] = ["thing", "service", "rule", "in", "infra/queue"];
const TYPES: [&str; 9] = [
    "type = \"string\"",
    "type = \"string\"\nformat = \"date\"",
    "type = \"integer\"\nminimum = -5",
    "type = \"integer\"\nmaximum = 9\nminimum = 0",
    "type = \"boolean\"",
    "type = \"ref\"",
    "type = \"list\"\nitems = \"string\"",
    "type = \"list\"\nitems = \"ref\"",
    "type = \"integer\"",
];

impl Random {
    pub fn new(seed: u64, turn: usize) -> Self {
        let state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        Random { state, turn }
    }

    fn below(&mut self, n: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        usize::try_from(self.state % (n as u64).max(1)).unwrap_or(0)
    }

    fn some<'a>(&mut self, from: &[&'a str], most: usize) -> Vec<&'a str> {
        let mut out: Vec<&str> = Vec::new();
        for _ in 0..self.below(most + 1) {
            let one = from[self.below(from.len())];
            if !out.contains(&one) {
                out.push(one);
            }
        }
        out
    }

    /// A list that is a set, in this turn's order.
    fn set(&self, mut all: Vec<String>) -> Vec<String> {
        all.sort();
        if self.turn % 2 == 1 {
            all.reverse();
        }
        let by = self.turn.min(all.len());
        all.rotate_left(by);
        all
    }

    fn owned(&mut self, from: &[&str], most: usize) -> Vec<String> {
        self.some(from, most)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn field(&mut self, kinds: &[&str]) -> String {
        let mut out = TYPES[self.below(TYPES.len())].to_owned();
        let of = out.contains("items = \"string\"") || out == "type = \"string\"";
        if of && self.below(2) == 0 {
            // The order of `enum` is the declaration's, not turned.
            let mut values = self.owned(&VALUES, 3);
            values.push("last".into());
            out.push_str(&format!("\nenum = {}", array(&values)));
        }
        let refs = out.contains("\"ref\"");
        if refs && self.below(2) == 0 {
            let mut to = self.owned(kinds, 2);
            to.push(kinds[0].to_owned());
            to.sort();
            to.dedup();
            out.push_str(&format!("\nto = {}", array(&self.set(to))));
        }
        if self.below(4) == 0 {
            out.push_str("\nnullable = true");
        }
        out
    }

    fn kind(&mut self, out: &mut Files, at: usize, lives: usize) {
        let name = KINDS[at];
        let short = name.rsplit('/').next().unwrap_or(name);
        let mut body = format!(
            "schema = \"writfold-asset-kind/1\"\nkind = {}\ndescription = {}\n",
            toml(short),
            toml(VALUES[self.below(VALUES.len())]),
        );
        if at > 0 && self.below(2) == 0 {
            body.push_str(&format!("is_a = {}\n", toml(KINDS[self.below(at)])));
        }
        if lives > 0 && self.below(2) == 0 {
            body.push_str(&format!("lifecycle = \"l{}\"\n", self.below(lives)));
        }
        let required = self.owned(&KEYS, 3);
        body.push_str(&format!("required = {}\n", array(&self.set(required))));
        let keys = self.owned(&KEYS, 4);
        let tables: Vec<(String, String)> = keys
            .into_iter()
            .map(|k| (k, self.field(&KINDS[..=at])))
            .collect();
        let order = self.set(tables.iter().map(|t| t.0.clone()).collect());
        for key in order {
            let table = tables.iter().find(|t| t.0 == key);
            let lines = table.map(|t| t.1.as_str()).unwrap_or_default();
            body.push_str(&format!("\n[field.{}]\n{lines}\n", toml(&key)));
        }
        out.insert(format!("kinds/{name}.toml"), body);
    }

    fn relation(&mut self, out: &mut Files, at: usize, kinds: &[&str]) {
        let mut body = format!(
            "schema = \"writfold-relation/1\"\nrelation = \"r{at}\"\ndescription = \"does {at}\"\n"
        );
        if kinds.len() > 1 && self.below(3) == 0 {
            let (a, b) = (kinds[0], kinds[1]);
            let pairs = vec![format!("{a} -> {b}"), format!("{b} -> {a}")];
            body.push_str(&format!("pairs = {}\n", array(&self.set(pairs))));
        } else {
            for key in ["from", "to"] {
                let side = self.owned(kinds, 2);
                if !side.is_empty() {
                    body.push_str(&format!("{key} = {}\n", array(&self.set(side))));
                }
            }
        }
        let each = ["", "one", "some", "at-most-one"][self.below(4)];
        if !each.is_empty() {
            body.push_str(&format!("each_from = \"{each}\"\n"));
        }
        out.insert(format!("relations/r{at}.toml"), body);
    }

    fn lifecycle(&mut self, out: &mut Files, at: usize) {
        let mut states = self.owned(&STATES, 5);
        states.extend(["first".to_owned(), "gone".to_owned()]);
        states.dedup();
        let (mut edges, mut past, mut needs) = (Vec::new(), Vec::new(), Vec::new());
        for from in states.iter().filter(|s| *s != "gone") {
            for to in states.iter().filter(|s| *s != from) {
                let edge = format!("{from} -> {to}");
                let way = self.below(8);
                if way == 0 || way == 2 {
                    edges.push(edge.clone());
                }
                if way == 1 || way == 2 {
                    past.push(edge.clone());
                }
                if way == 0 && self.below(3) == 0 {
                    let gates = vec!["gate:check".to_owned(), "gate:sign.off".to_owned()];
                    needs.push((edge, self.set(gates)));
                }
            }
        }
        let mut body = format!(
            "schema = \"writfold-lifecycle/1\"\nlifecycle = \"l{at}\"\nstates = {}\n\
             edges = {}\npast = {}\nfinal = [\"gone\"]\n\n[needs]\n",
            // Where a record starts is not a turn's to choose.
            array(&[&states[..1], &self.set(states[1..].to_vec())].concat()),
            array(&self.set(edges)),
            array(&self.set(past)),
        );
        for (edge, gates) in needs {
            body.push_str(&format!("{} = {}\n", toml(&edge), array(&gates)));
        }
        let never = vec![format!("gone -> {}", states[0]), "gone -> first".into()];
        let never = if states[0] == "first" {
            never[1..].to_vec()
        } else {
            never
        };
        body.push_str(&format!(
            "\n[invariants]\nnever = {}\nthrough = [\"first -> gone via {}\"]\n\
             reaches_final = [\"*\", \"first\"]\n",
            array(&self.set(never)),
            states[0],
        ));
        if states[0] == "first" || states[0] == "gone" {
            body = body.replace(
                &format!("through = [\"first -> gone via {}\"]\n", states[0]),
                "",
            );
        }
        out.insert(format!("lifecycles/l{at}.toml"), body);
    }

    pub fn vocabulary(mut self) -> Files {
        let mut out = Files::new();
        let lives = self.below(3);
        for at in 0..lives {
            self.lifecycle(&mut out, at);
        }
        let kinds = 1 + self.below(KINDS.len());
        for at in 0..kinds {
            self.kind(&mut out, at, lives);
        }
        for at in 0..self.below(3) {
            self.relation(&mut out, at, &KINDS[..kinds]);
        }
        out
    }
}
