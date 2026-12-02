//! Tests of [`super::parse`].
use super::*;

fn one(text: &str) -> Atom {
    parse(text)
        .map(|e| e.clauses[0].atom.clone())
        .unwrap_or(Atom::Has(String::new()))
}

fn fault(text: &str) -> Fault {
    parse(text).err().unwrap_or(Fault {
        col: 0,
        message: "parsed".into(),
    })
}

#[test]
fn every_atom_reads() {
    assert_eq!(one("is:database"), Atom::Is("database".into()));
    assert_eq!(
        one("kind:infra/service"),
        Atom::Kind("infra/service".into())
    );
    assert_eq!(
        one("state:active,planned"),
        Atom::State(vec!["active".into(), "planned".into()])
    );
    assert_eq!(
        one("out:depends-on=harbor-db"),
        Atom::Out("depends-on".into(), Some("harbor-db".into()))
    );
    assert_eq!(one("in:owned-by"), Atom::In("owned-by".into(), None));
    assert_eq!(
        one("out:depends-on=rel:a__b"),
        Atom::Out("depends-on".into(), Some("rel:a__b".into()))
    );
    assert_eq!(one("has:owner"), Atom::Has("owner".into()));
    assert_eq!(one("fit:misfit"), Atom::Fit("misfit".into()));
}

#[test]
fn every_operator_reads() {
    for (text, op) in [
        ("n=5", Op::Eq),
        ("n<=5", Op::Le),
        ("n>=5", Op::Ge),
        ("n<5", Op::Lt),
        ("n>5", Op::Gt),
    ] {
        assert_eq!(
            one(text),
            Atom::Field("n".into(), op, Literal::Int(5)),
            "{text}"
        );
    }
    assert_eq!(
        one("n=-5"),
        Atom::Field("n".into(), Op::Eq, Literal::Int(-5))
    );
}

#[test]
fn a_quoted_value_is_text_even_when_it_looks_like_a_number() {
    let text = |t: &str| Atom::Field("n".into(), Op::Eq, Literal::Text(t.into()));
    assert_eq!(one("n=\"250\""), text("250"));
    assert_eq!(one("n=\"a b\""), text("a b"));
    assert_eq!(one("n=high"), text("high"));
}

#[test]
fn clauses_and_negation() -> Result<(), Fault> {
    let e = parse("is:service  !out:owned-by state:active")?;
    assert_eq!(e.clauses.len(), 3);
    assert!(!e.clauses[0].not && e.clauses[1].not && !e.clauses[2].not);
    assert_eq!(e.clauses[1].col, 18);
    Ok(())
}

#[test]
fn a_fault_names_its_column() {
    assert_eq!(fault("is:a ?").col, 6);
    assert_eq!(fault("is:").col, 4);
    assert_eq!(fault("").col, 1);
    assert_eq!(fault("is:a !").col, 7);
    assert_eq!(fault("fit:nope").col, 5);
    assert_eq!(fault("n<=high").col, 4);
    assert_eq!(fault("n=\"open").col, 3);
    assert!(fault("n<=high").message.contains("integers"));
}

#[test]
fn an_unknown_atom_suggests() {
    let f = fault("kidn:database");
    assert_eq!(f.col, 1);
    assert!(f.message.contains("did you mean `kind`?"), "{}", f.message);
    assert!(fault("is database").message.contains("did you mean `is:`"));
}

#[test]
fn record_is_the_one_variable_target() -> Result<(), Fault> {
    let mut expr = parse("in:depends-on=@record state:deprecated")?;
    assert_eq!(expr.record_col(), Some(4));
    expr.bind("harbor-api");
    assert_eq!(expr.record_col(), None);
    assert_eq!(
        expr.clauses[0].atom,
        Atom::In("depends-on".into(), Some("harbor-api".into()))
    );
    assert!(fault("out:depends-on=@asset").message.contains("@record"));
    Ok(())
}
