//! A relation's `pairs` (#941): an array of `"<kind> -> <kind>"`, written
//! instead of `from` and `to`. At least one, none twice. Whether a kind is
//! declared is the checker's. Tested, with a golden diagnostic per fault.
use super::decl::line_of;
use super::names::is_qname;
use super::{Pairs, Words};
use crate::defs::{Check, Field};
use writfold_sources::diag::Span;

/// `pairs`, read; `Some(None)` when absent. With it, `from` and `to` are
/// keys this file does not take.
pub(super) fn pairs(c: &mut Check<'_>) -> Option<Option<Pairs>> {
    let list = match c.list("pairs") {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(list) => list,
    };
    let mut fine = true;
    for key in ["from", "to"] {
        let why = format!("`{key}` is not written beside `pairs`");
        fine &= !c.not_here(key, why, "`pairs` says both ends");
    }
    if list.value.is_empty() {
        let why = "`pairs` is empty".to_owned();
        c.error("key.range", Some(list.span), why)
            .label("empty")
            .help("list at least one pair, or write `from` and `to`".into());
        return None;
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    let (mut left, mut right) = (Side::default(), Side::default());
    for item in &list.value {
        let split = item.str().split_once("->");
        let split = split.map(|(a, b)| (a.trim(), b.trim()));
        let Some((from, to)) = split.filter(|(a, b)| is_qname(a) && is_qname(b)) else {
            let why = format!("{:?} is not a pair of kind names", item.str());
            c.error("value.form", Some(item.span), why)
                .label("not `kind -> kind`")
                .help("write a pair as \"a -> b\"".into());
            fine = false;
            continue;
        };
        let pair = (from.to_owned(), to.to_owned());
        if pairs.contains(&pair) {
            let why = format!("pair {:?} is in `pairs` twice", item.str());
            c.error("value.twice", Some(item.span), why)
                .label("given again");
            fine = false;
        }
        left.add(from, item.span);
        right.add(to, item.span);
        pairs.push(pair);
    }
    let line = line_of(c, list.span);
    fine.then(|| {
        Some(Pairs {
            list: pairs,
            line,
            left: left.words(line),
            right: right.words(line),
        })
    })
}

/// The kinds of one side, each once, at the first pair that names it.
#[derive(Default)]
struct Side(Vec<String>, Vec<Span>);

impl Side {
    fn add(&mut self, kind: &str, span: Span) {
        if !self.0.iter().any(|k| k == kind) {
            self.0.push(kind.to_owned());
            self.1.push(span);
        }
    }

    fn words(self, line: u32) -> Words {
        Words {
            words: self.0,
            line,
            spans: self.1,
        }
    }
}
