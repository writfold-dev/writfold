//! A lifecycle's block, for the tests' reader: its changes and marks as
//! the keys of the TOML file. A mark word is one only when no `->`
//! follows it.
use super::reader::{Words, array, toml};
use std::collections::BTreeSet;

#[derive(Default)]
struct Life {
    starts: Option<String>,
    states: BTreeSet<String>,
    edges: Vec<String>,
    past: Vec<String>,
    finals: Vec<String>,
    needs: std::collections::BTreeMap<String, Vec<String>>,
    never: Vec<String>,
    through: Vec<String>,
    reaches: Vec<String>,
}

impl Life {
    fn state(&mut self, p: &mut impl Words) -> Result<String, String> {
        let name = p.name()?;
        self.states.insert(name.clone());
        Ok(name)
    }

    fn edge(&mut self, p: &mut impl Words) -> Result<String, String> {
        let from = self.state(p)?;
        match p.sym("->") {
            true => Ok(format!("{from} -> {}", self.state(p)?)),
            false => Err(format!("-> wanted after {from}")),
        }
    }

    fn change(&mut self, p: &mut impl Words) -> Result<(), String> {
        let edge = self.edge(p)?;
        // `after` opens the suffix only when `the fact` follows; a change
        // from a state of that name has `->` there.
        let past = p.words_ahead(&["after", "the", "fact"]);
        p.skip(if past { 3 } else { 0 });
        if p.words_ahead(&["needs", "gate"]) {
            p.skip(2);
            let gates = p.names()?.into_iter().map(|g| format!("gate:{g}"));
            self.needs.insert(edge.clone(), gates.collect());
        }
        match past {
            true => self.past.push(edge),
            false => self.edges.push(edge),
        }
        Ok(())
    }

    fn line(&mut self, p: &mut impl Words) -> Result<(), String> {
        if p.next_is("->") {
            return self.change(p);
        }
        if p.word("starts") {
            if self.starts.replace(p.name()?).is_some() {
                return Err("starts is said twice".into());
            }
        } else if p.word("state") {
            self.states.extend(p.names()?);
        } else if p.word("final") {
            let names = p.names()?;
            self.states.extend(names.iter().cloned());
            self.finals.extend(names);
        } else if p.word("never") {
            let edge = self.edge(p)?;
            self.never.push(edge);
        } else if p.word("through") {
            let via = self.state(p)?;
            p.sym(":");
            let edge = self.edge(p)?;
            self.through.push(format!("{edge} via {via}"));
        } else if p.words_ahead(&["all", "reach", "final"]) {
            p.skip(3);
            self.reaches.push("*".into());
        } else if p.words_ahead(&["reach", "final", "from"]) {
            p.skip(3);
            let names = p.names()?;
            self.states.extend(names.iter().cloned());
            self.reaches.extend(names);
        } else {
            return self.change(p);
        }
        Ok(())
    }
}

/// The block from after its `{`, as the lines of the file.
pub fn lifecycle(p: &mut impl Words) -> Result<String, String> {
    let mut life = Life::default();
    while !p.sym("}") {
        life.line(p)?;
    }
    // Where a record starts is the first of `states`.
    let mut rest = life.states;
    match &life.starts {
        Some(first) => _ = rest.remove(first),
        None if rest.is_empty() => {}
        None => return Err("a lifecycle with states says where it starts".into()),
    }
    let states: Vec<String> = life.starts.into_iter().chain(rest).collect();
    let mut out = format!(
        "states = {}\nedges = {}\npast = {}\nfinal = {}\n",
        array(&states),
        array(&life.edges),
        array(&life.past),
        array(&life.finals),
    );
    out.push_str("\n[needs]\n");
    for (edge, gates) in &life.needs {
        out.push_str(&format!("{} = {}\n", toml(edge), array(gates)));
    }
    out.push_str(&format!(
        "\n[invariants]\nnever = {}\nthrough = {}\nreaches_final = {}\n",
        array(&life.never),
        array(&life.through),
        array(&life.reaches),
    ));
    Ok(out)
}
