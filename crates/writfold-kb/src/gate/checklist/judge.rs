//! The standing of a checklist gate, derived on every read: for each
//! declared item, its newest row by `seq` ([`super::rows_of`]), compared
//! with the gate's current definition and the present content in its
//! scope, with every cited reference re-grounded now
//! ([`crate::gate::ground`]); then the kernel's [`item`] and [`rollup`].
use super::cover::Cover;
use super::generated::Universe;
use super::present::Present;
use super::{Filed, rows_of};
use crate::error::Result;
use crate::gate::def::Definition;
use crate::gate::ground::Context;
use crate::gate::statement;
use crate::gate::status::{Filings, GateReport, Judged};
use crate::gate::subject::Subject;
use crate::session::Session;
use std::collections::BTreeMap;
use writfold_core::checklist::{self, Item, Outcome, Rollup, item, rollup_under};
use writfold_core::gate::about;

/// One declared item, as it stands now.
pub struct Entry<'a> {
    pub spec: super::spec::Item,
    pub item: Item,
    /// The deciding row, if any.
    pub row: Option<(&'a Filed, &'a Cover)>,
    /// All current causal head rows for this item (#1818); more than one
    /// when writers did not see each other.
    pub heads: Vec<(&'a Filed, &'a Cover)>,
    /// Why that row is stale, when it is.
    pub why: Option<String>,
    /// The run's observations made for this item (`observe --for`).
    pub looked: Option<crate::emit::More>,
    /// How many of the row's references are grounded by a check receipt.
    pub recorded: usize,
    /// Whether the checklist restricts the reasoned outcomes at all.
    pub restricted: bool,
    /// Binding notes on the row's references ([`super::bound`]).
    pub bound: Vec<crate::emit::More>,
    /// The `snapshot` list names the item and its row cites no look that
    /// kept a snapshot.
    pub unsnapped: bool,
}

impl Entry<'_> {
    /// Covered under the checklist's policy ([`checklist::covered_under`]).
    pub fn covers(&self) -> bool {
        checklist::covered_under(self.item, self.spec.na, self.spec.none, self.unsnapped)
    }

    /// Its row cites a file of the run that is not in this clone (#239).
    pub fn dangling(&self) -> bool {
        self.why
            .as_deref()
            .is_some_and(|w| w.starts_with("cited file is not here"))
    }

    /// A current row whose outcome the policy does not take for this item.
    pub fn not_accepted(&self) -> bool {
        matches!(self.item, Item::NotApplicable | Item::NoneFound) && !self.covers()
    }
}

/// What a checklist gate's row shows besides its standing.
pub struct View<'a> {
    pub entries: Vec<Entry<'a>>,
    pub rollup: Rollup,
    /// The subject's commit and the scope content digest judged against.
    pub commit: String,
    pub content: String,
    /// A generated checklist's universe ([`super::generated`]).
    pub universe: Option<Universe>,
    /// The `next:` command for the first required item still owed
    /// ([`super::propose`]).
    pub proposal: Option<String>,
}

impl View<'_> {
    /// `(covered, required)` counts of the required items.
    pub fn counts(&self) -> (usize, usize) {
        let required = self.entries.iter().filter(|e| e.spec.required);
        let (mut covered, mut all) = (0, 0);
        for e in required {
            all += 1;
            covered += usize::from(e.covers());
        }
        (covered, all)
    }

    /// The newest row among the covered items: what a plan step's done
    /// event names.
    pub fn newest(&self) -> Option<&Filed> {
        self.entries
            .iter()
            .filter(|e| e.covers())
            .filter_map(|e| e.row)
            .max_by(|a, b| (&a.1.recorded, &a.0.name).cmp(&(&b.1.recorded, &b.0.name)))
            .map(|(f, _)| f)
    }
}

pub(super) fn short(reference: &str) -> String {
    let one: String = reference.split_whitespace().collect::<Vec<_>>().join(" ");
    match one.chars().count() > 60 {
        true => format!("{}…", one.chars().take(59).collect::<String>()),
        false => one,
    }
}

/// Whether a row is about the present and, when not, why: a unit row by
/// its own digests (#166), any other by the definition and the content in
/// scope.
fn currency(
    d: &Definition,
    (content, universe): (&str, Option<&Universe>),
    c: &Cover,
) -> (bool, Option<String>) {
    if let Some(unit) = super::unit::currency(d, universe, c) {
        return unit;
    }
    let digest = super::generated::rows_digest(d);
    let same_definition = c.definition == digest;
    let current = about(
        c.definition.as_bytes(),
        c.content.as_bytes(),
        digest.as_bytes(),
        content.as_bytes(),
    );
    let why = match (current, same_definition) {
        (true, _) => None,
        (false, false) if digest != d.digest => {
            Some("the scope's members or the definition changed since this row".to_owned())
        }
        (false, false) => Some("the definition changed since this row".to_owned()),
        (false, true) => Some(
            crate::gate::subject::form_why(c.form, "this row's", "cover it again")
                .unwrap_or_else(|| "the content in scope changed since this row".into()),
        ),
    };
    (current, why)
}

/// One item's standing, and why its row is stale when it is.
fn entry<'a>(
    d: &Definition,
    spec: &super::spec::Item,
    against: (&str, Option<&Universe>),
    newest: Option<(&'a Filed, &'a Cover)>,
    present: &mut Present<'_, '_, '_>,
) -> Result<(Item, Option<String>)> {
    let Some((_, c)) = newest else {
        return Ok((item(None), None));
    };
    let (current, unwhy) = currency(d, against, c);
    let moved = match (current, c.outcome) {
        (true, Outcome::Supported) => present.moved(c)?,
        (true, Outcome::NoneFound) => super::looks::moved(present.cx, c)?,
        _ => None,
    };
    let all = moved.is_none();
    let judge = |t: &writfold_core::bind::Takes| {
        super::bound::answered(&present.looks(), (&d.id, spec), &c.evidence, all, t)
    };
    let (answered, untaken) = match c.outcome {
        Outcome::Supported | Outcome::NoneFound => {
            let yes = judge(&super::bound::allowed(d, c.outcome));
            (yes, !yes && judge(&super::takes::ALL))
        }
        Outcome::Unsupported | Outcome::NotApplicable => (true, false),
    };
    let row = checklist::Row {
        outcome: c.outcome,
        current,
        evidence: c.evidence.len(),
        grounded: moved.is_none(),
    };
    let got = writfold_core::bind::item_under(Some(row), answered);
    let why = match (got, moved) {
        (Item::Stale, _) if !current => unwhy,
        (Item::Stale, Some((path, then, now))) if now == super::present::NOT_HERE => Some(format!(
            "cited file is not here: {path} (recorded {then}); next: commit {path} where the row was written"
        )),
        (Item::Stale, Some((reference, then, now))) => Some(format!(
            "cited evidence moved: {} was {then}, now {now}",
            short(&reference)
        )),
        (Item::Stale, None) if untaken => super::bound::untaken(d, &c.evidence).map(|(l, at)| {
            let words: Vec<&str> = l.iter().map(|i| super::takes::word(*i)).collect();
            format!(
                "the checklist no longer takes a {} ({at})",
                words.join(" or a ")
            )
        }),
        (Item::Stale, None) if !answered => Some(format!(
            "no cited reference answers it: it takes {}",
            super::evidence::wanted(&d.id, spec)
        )),
        _ => None,
    };
    Ok((got, why))
}

/// Rank one evaluated current cover row by how much it withholds (#1818):
/// `Unsupported` = 2, not covered (`Stale`, unsnapped or unaccepted) = 1,
/// covered = 0.
fn cover_rank(item: Item, spec: &super::spec::Item, unsnapped: bool) -> u8 {
    if item == Item::Unsupported {
        return 2;
    }
    if checklist::covered_under(item, spec.na, spec.none, unsnapped) {
        0
    } else {
        1
    }
}

struct Picked<'a> {
    row: Option<(&'a Filed, &'a Cover)>,
    item: Item,
    why: Option<String>,
    unsnapped: bool,
    heads: Vec<(&'a Filed, &'a Cover)>,
}

/// Choose one item's deciding cover row via causal heads (`saw` / `seq`) and
/// currency-before-order (#1818).
fn pick_row<'a>(
    d: &Definition,
    spec: &super::spec::Item,
    against: (&str, Option<&Universe>),
    (rows, any_unread): (&[(&'a Filed, &'a Cover)], bool),
    present: &mut Present<'_, '_, '_>,
) -> Result<Picked<'a>> {
    let series: Vec<(&str, u64, Option<&[String]>)> = rows
        .iter()
        .map(|(f, c)| (f.name.as_str(), c.seq, c.saw.as_deref()))
        .collect();
    let head_flags = crate::gate::saw::causal_heads(&series, any_unread);
    let mut stands = vec![false; rows.len()];
    let mut ranks = vec![0u8; rows.len()];
    let mut evaluated: Vec<Option<(Item, Option<String>, bool)>> = vec![None; rows.len()];
    let mut heads = Vec::new();
    for (i, pair) in rows.iter().enumerate() {
        if !head_flags[i] || !currency(d, against, pair.1).0 {
            continue;
        }
        let (got, why) = entry(d, spec, against, Some(*pair), present)?;
        let unsnapped = spec.snapshot && !present.snapshotted(pair.1);
        stands[i] = true;
        ranks[i] = cover_rank(got, spec, unsnapped);
        evaluated[i] = Some((got, why, unsnapped));
        heads.push(*pair);
    }
    if let Some(at) = writfold_core::order::deciding(&head_flags, &stands, &ranks) {
        let (item, why, unsnapped) = evaluated[at].take().unwrap_or((Item::Open, None, false));
        return Ok(Picked {
            row: Some(rows[at]),
            item,
            why,
            unsnapped,
            heads,
        });
    }
    let row = rows.last().copied();
    let (item, why) = entry(d, spec, against, row, present)?;
    let unsnapped = spec.snapshot && row.is_some_and(|(_, c)| !present.snapshotted(c));
    Ok(Picked {
        row,
        item,
        why,
        unsnapped,
        heads: Vec::new(),
    })
}

/// Each item of `d` as it stands on `subject`, with its deciding row.
fn entries<'a>(
    d: &Definition,
    against: (&str, Option<&Universe>),
    (subject, filings): (&Subject, &'a Filings),
    present: &mut Present<'_, '_, '_>,
) -> Result<Vec<Entry<'a>>> {
    let mut entries = Vec::new();
    let author_policy = d.author_policy();
    for spec in d.checklist.iter().flat_map(|s| &s.items) {
        let raw_rows = rows_of(&filings.covers, &d.id, &spec.id, &subject.name);
        let taken_rows = crate::author::taken(&author_policy, raw_rows, |(_, c)| {
            let act = match c.outcome {
                Outcome::Supported => writfold_core::author::Act::CoverSupported,
                Outcome::NoneFound => writfold_core::author::Act::CoverNoneFound,
                Outcome::NotApplicable => writfold_core::author::Act::CoverNotApplicable,
                Outcome::Unsupported => writfold_core::author::Act::CoverUnsupported,
            };
            (act, c.effective_author().witness)
        });
        let rows = taken_rows.items();
        let prefix = format!("{}.{}-", d.id, super::cover::file_item(&spec.id));
        let any_unread = filings.covers.iter().any(|f| {
            f.parsed.is_err()
                && (f.name.is_empty() || f.name.starts_with(&prefix))
                && (filings.set_asides.is_empty()
                    || crate::gate::set_aside::standing(
                        &filings.root,
                        &filings.set_asides,
                        &f.path,
                    )
                    .is_none())
        });
        let Picked {
            row,
            item,
            mut why,
            unsnapped,
            heads,
        } = pick_row(d, spec, against, (rows, any_unread), present)?;
        if unsnapped && item == Item::Supported {
            why = Some(
                "cites no look that kept a snapshot, which `snapshot` asks of this item".into(),
            );
        }
        let recorded = match (item, row) {
            (Item::Supported, Some((_, c))) => present.recorded(c),
            _ => 0,
        };
        entries.push(Entry {
            recorded,
            spec: spec.clone(),
            item,
            row,
            heads,
            why,
            looked: present.looked(&d.id, &spec.id)?,
            restricted: d.checklist.as_ref().is_some_and(|s| s.restricted()),
            bound: Vec::new(),
            unsnapped,
        });
    }
    Ok(entries)
}

/// Judge every checklist definition on `subject`; `plain` is the report
/// of the run's command, attested and run-record gates, which references
/// are grounded against.
pub fn judge<'a>(
    session: &Session<'_>,
    subject: &Subject,
    filings: &'a Filings,
    plain: &GateReport<'a>,
    definitions: Vec<Definition>,
) -> Result<Vec<Judged<'a>>> {
    let cx = Context {
        session,
        subject,
        plain,
        filings,
        run_dir: &filings.run_dir,
        known: Default::default(),
    };
    let mut present = Present {
        cx: &cx,
        observed: crate::observe::filed(&session.ws.root, &filings.run_dir),
        seen: BTreeMap::new(),
        recorded: std::collections::BTreeSet::new(),
    };
    let mut out = Vec::new();
    for d in definitions {
        let (d, universe) = super::generated::expand(&session.ws.root, plain, d);
        let content = plain.snapshot.scoped(&d.patterns()).digest;
        let against = (content.as_str(), universe.as_ref());
        let entries = entries(&d, against, (subject, filings), &mut present)?;
        let cells: Vec<checklist::Entry> = (entries.iter())
            .map(|e| checklist::Entry {
                item: e.item,
                required: e.spec.required,
                na: e.spec.na,
                none: e.spec.none,
                unsnapped: e.unsnapped,
            })
            .collect();
        let rollup = match (
            &universe,
            d.checklist.as_ref().and_then(|s| s.generated.as_ref()),
        ) {
            (Some(u), Some(g)) => writfold_core::units::generated(
                u.present,
                u.units,
                g.allow_empty,
                rollup_under(&cells),
            ),
            _ => rollup_under(&cells),
        };
        let proposal = (rollup.first_owed.and_then(|i| entries.get(i))).map(|e| {
            let cited = e
                .row
                .map(|(_, c)| c.evidence.as_slice())
                .unwrap_or_default();
            super::propose::next(&cx, &present.looks(), (&d, &e.spec), cited, "WHO")
        });
        let statements = statement::summary(
            &filings.statements,
            &d.id,
            &subject.name,
            &d.digest,
            &content,
            &d.author_policy(),
        );
        out.push(Judged {
            standing: checklist::standing(rollup, statements.statements.waived_current),
            state: checklist::state(rollup),
            receipt: None,
            heads: Vec::new(),
            selected: None,
            same_definition: true,
            statements,
            checklist: Some(View {
                entries,
                rollup,
                commit: plain.snapshot.commit.as_str().to_owned(),
                content,
                universe,
                proposal,
            }),
            definition: d,
            premises: Default::default(),
        });
    }
    super::bound::annotate(&present.looks(), &mut out);
    Ok(out)
}
