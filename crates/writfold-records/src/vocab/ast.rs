//! Lossless CST and diagnostic types for the `.vocab` language (#1815).
use writfold_sources::diag::Span;

/// Join two `Span`s (`a.start..b.end`) without `usize` conversion noise.
pub(crate) fn span_join(start: u32, end: u32) -> Span {
    Span { start, end }
}

/// Convert a `u32` byte offset from `Span` to `usize`.
pub(crate) fn off(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// One diagnostic from lexing, tiling, parsing, or checking a `.vocab` file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diag {
    pub code: &'static str,
    pub span: Span,
    pub message: String,
    pub label: String,
    pub help: Option<String>,
}

impl Diag {
    pub fn new(
        code: &'static str,
        span: Span,
        message: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            code,
            span,
            message: message.into(),
            label: label.into(),
            help: None,
        }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}

/// Token payload without span (used by `unparse` comparison).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TokVal {
    Word(String),
    Backtick(String),
    Int(i64),
    Text(String),
    Sym(&'static str),
}

/// One token with its byte span in the source file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    pub val: TokVal,
    pub span: Span,
}

/// A comment preserved for `kb vocab fmt`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Comment {
    pub span: Span,
    pub text: String,
}

/// A name keeping whether the author wrote it bare or in backticks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NameTok {
    pub value: String,
    pub backtick: bool,
    pub span: Span,
}

impl NameTok {
    pub fn tok_val(&self) -> TokVal {
        if self.backtick {
            TokVal::Backtick(self.value.clone())
        } else {
            TokVal::Word(self.value.clone())
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Module {
    pub decls: Vec<Decl>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Decl {
    Kind(KindDecl),
    ExtendKind(ExtendKindDecl),
    Relation(RelationDecl),
    Lifecycle(LifecycleDecl),
    Rule(RuleDecl),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KindDecl {
    pub is_abstract: bool,
    pub name: NameTok,
    pub parents: Vec<NameTok>,
    pub description: Option<(String, Span)>,
    pub members: Vec<Member>,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExtendKindDecl {
    pub name: NameTok,
    pub members: Vec<Member>,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Member {
    Lifecycle {
        name: NameTok,
        span: Span,
    },
    Field {
        name: NameTok,
        optional: bool,
        ty: TypeExpr,
        via: Option<NameTok>,
        span: Span,
    },
    Required {
        name: NameTok,
        span: Span,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeExpr {
    Alts(Vec<Alt>),
    List {
        elem: ListElem,
        nullable: bool,
        span: Span,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ListElem {
    Single(Alt),
    Group(Vec<Alt>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Alt {
    TextLit(String, Span),
    IntLit(i64, Span),
    Text {
        format: Option<NameTok>,
        span: Span,
    },
    Int {
        min: Option<i64>,
        max: Option<i64>,
        has_dots: bool,
        span: Span,
    },
    Bool(Span),
    Null(Span),
    Any(Span),
    Ref(Span),
    Kind(NameTok),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelationDecl {
    pub name: NameTok,
    pub pairs: Vec<Pair>,
    pub description: Option<(String, Span)>,
    pub has_block: bool,
    pub props: Vec<RelProp>,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pair {
    pub from: Vec<NameTok>,
    pub to: Vec<NameTok>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CountWord {
    One,
    Some,
    AtMostOne,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CountDir {
    TargetPerSource,
    SourcePerTarget,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RelProp {
    Acyclic(Span),
    Lifecycle(NameTok, Span),
    Count {
        count: CountWord,
        dir: CountDir,
        span: Span,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LifecycleDecl {
    pub name: NameTok,
    pub starts: Option<NameTok>,
    pub items: Vec<LifeItem>,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LifeItem {
    Change {
        from: NameTok,
        to: NameTok,
        after_the_fact: bool,
        needs_gates: Vec<NameTok>,
        span: Span,
    },
    State(Vec<NameTok>, Span),
    Final(Vec<NameTok>, Span),
    Never {
        from: NameTok,
        to: NameTok,
        span: Span,
    },
    Through {
        via: NameTok,
        from: NameTok,
        to: NameTok,
        span: Span,
    },
    AllReachFinal(Span),
    ReachFinalFrom(Vec<NameTok>, Span),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleDecl {
    pub name: NameTok,
    pub description: Option<(String, Span)>,
    pub formula: Formula,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuantKind {
    All,
    Some,
    No,
    Lone,
    One,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SetQuant {
    Some,
    No,
    Lone,
    One,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BinOp {
    Or,
    Iff,
    Implies,
    And,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Lossless formula CST keeping exact operator spelling and parentheses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Formula {
    Bin {
        op: BinOp,
        spelling: &'static str,
        left: Box<Formula>,
        right: Box<Formula>,
        span: Span,
    },
    Not {
        spelling: &'static str,
        inner: Box<Formula>,
        span: Span,
    },
    Quant {
        kind: QuantKind,
        vars: Vec<VarDecl>,
        body: Box<Formula>,
        span: Span,
    },
    Paren {
        inner: Box<Formula>,
        span: Span,
    },
    SetTest {
        kind: SetQuant,
        set: SetExpr,
        span: Span,
    },
    In {
        negated: bool,
        neg_spelling: &'static str,
        left: Operand,
        right: SetExpr,
        span: Span,
    },
    Cmp {
        op: CmpOp,
        spelling: &'static str,
        left: Operand,
        right: Operand,
        span: Span,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VarDecl {
    pub disj: bool,
    pub names: Vec<NameTok>,
    pub set: SetExpr,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Operand {
    Set(SetExpr),
    Int(i64, Span),
    Bool(bool, Span),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetExpr {
    pub terms: Vec<InterExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InterExpr {
    pub joins: Vec<JoinExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JoinHead {
    Name(NameTok),
    Text(String, Span),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JoinExpr {
    pub head: JoinHead,
    pub steps: Vec<Step>,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Step {
    pub closure: bool,
    pub inverse: bool,
    pub name: NameTok,
    pub not_through: Option<NameTok>,
    pub span: Span,
}
