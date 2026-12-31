//! Opaque `edit` marker (`planned #K`) and AST-guided runtime guard (#1865).
//!
//! A marker may be held, put in a list/dict/tuple, and returned. Any truth
//! test, comparison, attribute access, indexing, slicing, iteration, call, or
//! arithmetic on a marker raises the exact RFC error at its original line.
use starlark::syntax::AstModule;
use starlark::syntax::ast::{
    ArgumentP, AssignP, AssignTargetP, AstAssignTarget, AstExpr, AstStmt, BinOp, ClauseP, DefP,
    ExprP, ForP, LambdaP, ParameterP, StmtP,
};
use starlark::values::structs::{AllocStruct, StructRef};
use starlark::values::{Heap, Value};
use std::fmt;

/// Internal helper builtin name inserted around guarded operand spans.
pub(crate) const GUARD_FN: &str = "__wf_no_marker";
const RESERVED_PREFIX: &str = "__wf_";
const MARKER_FIELD: &str = "__wf_planned_marker__";

/// Opaque value returned by `edit(...)` inside a `compose` script.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct PlannedMarker {
    pub id: u64,
}

impl fmt::Debug for PlannedMarker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "planned #{}", self.id)
    }
}

/// Allocate an opaque [`PlannedMarker`] on the Starlark heap (zero `unsafe`).
pub fn alloc_marker<'v>(heap: Heap<'v>, id: u64) -> Value<'v> {
    let raw = i64::try_from(id).unwrap_or(i64::MAX);
    heap.alloc(AllocStruct([(MARKER_FIELD, heap.alloc(raw))]))
}

/// Extract a [`PlannedMarker`] from a Starlark [`Value`], if present.
pub fn as_marker(val: Value<'_>) -> Option<PlannedMarker> {
    let st = StructRef::from_value(val)?;
    let mut iter = st.iter();
    let (k, v) = iter.next()?;
    if k.as_str() != MARKER_FIELD || iter.next().is_some() {
        return None;
    }
    let raw = v
        .unpack_i32()
        .map(i64::from)
        .or_else(|| v.to_str().parse::<i64>().ok())?;
    u64::try_from(raw).ok().map(|id| PlannedMarker { id })
}

/// Exact RFC error text when a script inspects or computes on a marker.
pub fn marker_error(line: u32, id: u64) -> String {
    format!(
        "line {line}: the answer of `edit` is not known inside a script; it is planned as #{id}\nnext: end the script, and decide on its result in your next response"
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum EditKind {
    Close,
    Prefix(String),
    Open,
}

impl EditKind {
    fn order(&self) -> u8 {
        match self {
            Self::Close => 0,
            Self::Prefix(_) => 1,
            Self::Open => 2,
        }
    }
}

struct Collector<'a> {
    ast: &'a AstModule,
    source_len: usize,
    edits: Vec<(usize, EditKind)>,
}

impl<'a> Collector<'a> {
    fn line_of(&self, span: starlark::codemap::Span) -> u32 {
        let loc = self.ast.file_span(span).resolve_span();
        u32::try_from(loc.begin.line.saturating_add(1)).unwrap_or(u32::MAX)
    }

    fn check_ident(&self, name: &str, span: starlark::codemap::Span) -> Result<(), (u32, String)> {
        if name.starts_with(RESERVED_PREFIX) {
            return Err((
                self.line_of(span),
                format!("identifier `{name}` is reserved in compose"),
            ));
        }
        Ok(())
    }

    fn wrap_expr(&mut self, expr: &AstExpr) {
        if matches!(
            expr.node,
            ExprP::Literal(_)
                | ExprP::Tuple(_)
                | ExprP::List(_)
                | ExprP::Dict(_)
                | ExprP::ListComprehension(..)
                | ExprP::DictComprehension(..)
                | ExprP::Lambda(_)
                | ExprP::FString(_)
        ) {
            return;
        }
        let start = expr.span.begin().get() as usize;
        let end = expr.span.end().get() as usize;
        if start < end && end <= self.source_len {
            self.edits.push((start, EditKind::Open));
            self.edits.push((end, EditKind::Close));
        }
    }

    fn visit_stmt(&mut self, stmt: &AstStmt) -> Result<(), (u32, String)> {
        match &stmt.node {
            StmtP::Break | StmtP::Continue | StmtP::Pass | StmtP::Load(_) => {}
            StmtP::Return(expr) => {
                if let Some(e) = expr {
                    self.visit_expr(e)?;
                }
            }
            StmtP::Expression(e) => self.visit_expr(e)?,
            StmtP::Assign(AssignP { lhs, rhs, .. }) => {
                self.visit_target(lhs)?;
                self.visit_expr(rhs)?;
            }
            StmtP::AssignModify(lhs, _, rhs) => {
                if let AssignTargetP::Identifier(ident) = &lhs.node {
                    self.check_ident(&ident.node.ident, ident.span)?;
                    let start = stmt.span.begin().get() as usize;
                    if start <= self.source_len {
                        self.edits.push((
                            start,
                            EditKind::Prefix(format!("{GUARD_FN}({}); ", ident.node.ident)),
                        ));
                    }
                } else {
                    self.visit_target(lhs)?;
                }
                self.wrap_expr(rhs);
                self.visit_expr(rhs)?;
            }
            StmtP::Statements(list) => {
                for item in list {
                    self.visit_stmt(item)?;
                }
            }
            StmtP::If(cond, body) => {
                self.wrap_expr(cond);
                self.visit_expr(cond)?;
                self.visit_stmt(body)?;
            }
            StmtP::IfElse(cond, pair) => {
                self.wrap_expr(cond);
                self.visit_expr(cond)?;
                self.visit_stmt(&pair.0)?;
                self.visit_stmt(&pair.1)?;
            }
            StmtP::For(ForP { var, over, body }) => {
                self.visit_target(var)?;
                self.wrap_expr(over);
                self.visit_expr(over)?;
                self.visit_stmt(body)?;
            }
            StmtP::Def(DefP {
                name, params, body, ..
            }) => {
                self.check_ident(&name.node.ident, name.span)?;
                for p in params {
                    self.visit_param(&p.node, p.span)?;
                }
                self.visit_stmt(body)?;
            }
        }
        Ok(())
    }

    fn visit_param(
        &mut self,
        param: &ParameterP<starlark::syntax::ast::AstNoPayload>,
        span: starlark::codemap::Span,
    ) -> Result<(), (u32, String)> {
        match param {
            ParameterP::Normal(ident, _, default) => {
                self.check_ident(&ident.node.ident, span)?;
                if let Some(d) = default {
                    self.visit_expr(d)?;
                }
            }
            ParameterP::Args(ident, _) | ParameterP::KwArgs(ident, _) => {
                self.check_ident(&ident.node.ident, span)?;
            }
            ParameterP::NoArgs | ParameterP::Slash => {}
        }
        Ok(())
    }

    fn visit_target(&mut self, target: &AstAssignTarget) -> Result<(), (u32, String)> {
        match &target.node {
            AssignTargetP::Identifier(ident) => self.check_ident(&ident.node.ident, ident.span),
            AssignTargetP::Tuple(items) => {
                for item in items {
                    self.visit_target(item)?;
                }
                Ok(())
            }
            AssignTargetP::Index(pair) => {
                self.wrap_expr(&pair.0);
                self.wrap_expr(&pair.1);
                self.visit_expr(&pair.0)?;
                self.visit_expr(&pair.1)
            }
            AssignTargetP::Dot(obj, _) => {
                self.wrap_expr(obj);
                self.visit_expr(obj)
            }
        }
    }

    fn visit_expr(&mut self, expr: &AstExpr) -> Result<(), (u32, String)> {
        match &expr.node {
            ExprP::Literal(_) => Ok(()),
            ExprP::Identifier(ident) => self.check_ident(&ident.node.ident, ident.span),
            ExprP::Tuple(items) | ExprP::List(items) => {
                for item in items {
                    self.visit_expr(item)?;
                }
                Ok(())
            }
            ExprP::Dict(pairs) => {
                for (k, v) in pairs {
                    self.wrap_expr(k);
                    self.visit_expr(k)?;
                    self.visit_expr(v)?;
                }
                Ok(())
            }
            ExprP::Dot(obj, _) => {
                self.wrap_expr(obj);
                self.visit_expr(obj)
            }
            ExprP::Call(callee, args) => {
                self.wrap_expr(callee);
                self.visit_expr(callee)?;
                for arg in &args.args {
                    if let ArgumentP::Named(name, _) = &arg.node {
                        self.check_ident(&name.node, name.span)?;
                    }
                    self.visit_expr(arg.expr())?;
                }
                Ok(())
            }
            ExprP::Index(pair) => {
                self.wrap_expr(&pair.0);
                self.wrap_expr(&pair.1);
                self.visit_expr(&pair.0)?;
                self.visit_expr(&pair.1)
            }
            ExprP::Index2(triple) => {
                self.wrap_expr(&triple.0);
                self.wrap_expr(&triple.1);
                self.wrap_expr(&triple.2);
                self.visit_expr(&triple.0)?;
                self.visit_expr(&triple.1)?;
                self.visit_expr(&triple.2)
            }
            ExprP::Slice(obj, a, b, c) => self.visit_slice(obj, a, b, c),
            ExprP::Not(e) | ExprP::Minus(e) | ExprP::Plus(e) | ExprP::BitNot(e) => {
                self.wrap_expr(e);
                self.visit_expr(e)
            }
            ExprP::Op(lhs, op, rhs) => self.visit_op(lhs, *op, rhs),
            ExprP::If(triple) => {
                self.wrap_expr(&triple.0);
                self.visit_expr(&triple.0)?;
                self.visit_expr(&triple.1)?;
                self.visit_expr(&triple.2)
            }
            ExprP::Lambda(LambdaP { params, body, .. }) => {
                for p in params {
                    self.visit_param(&p.node, p.span)?;
                }
                self.visit_expr(body)
            }
            ExprP::ListComprehension(body, first, rest) => {
                self.visit_expr(body)?;
                self.visit_clauses(first, rest)
            }
            ExprP::DictComprehension(pair, first, rest) => {
                self.wrap_expr(&pair.0);
                self.visit_expr(&pair.0)?;
                self.visit_expr(&pair.1)?;
                self.visit_clauses(first, rest)
            }
            ExprP::FString(fs) => {
                for part in &fs.node.expressions {
                    self.visit_expr(part)?;
                }
                Ok(())
            }
        }
    }

    fn visit_slice(
        &mut self,
        obj: &AstExpr,
        a: &Option<Box<AstExpr>>,
        b: &Option<Box<AstExpr>>,
        c: &Option<Box<AstExpr>>,
    ) -> Result<(), (u32, String)> {
        self.wrap_expr(obj);
        self.visit_expr(obj)?;
        for part in [a, b, c].into_iter().flatten() {
            self.wrap_expr(part);
            self.visit_expr(part)?;
        }
        Ok(())
    }

    fn visit_op(&mut self, lhs: &AstExpr, op: BinOp, rhs: &AstExpr) -> Result<(), (u32, String)> {
        self.wrap_expr(lhs);
        if !matches!(op, BinOp::And | BinOp::Or) {
            self.wrap_expr(rhs);
        }
        self.visit_expr(lhs)?;
        self.visit_expr(rhs)
    }

    fn visit_clauses(
        &mut self,
        first: &starlark::syntax::ast::ForClauseP<starlark::syntax::ast::AstNoPayload>,
        rest: &[ClauseP<starlark::syntax::ast::AstNoPayload>],
    ) -> Result<(), (u32, String)> {
        self.visit_target(&first.var)?;
        self.wrap_expr(&first.over);
        self.visit_expr(&first.over)?;
        for clause in rest {
            match clause {
                ClauseP::For(fc) => {
                    self.visit_target(&fc.var)?;
                    self.wrap_expr(&fc.over);
                    self.visit_expr(&fc.over)?;
                }
                ClauseP::If(cond) => {
                    self.wrap_expr(cond);
                    self.visit_expr(cond)?;
                }
            }
        }
        Ok(())
    }
}

/// Instrument `source` in-place (preserving exact line numbers) so any truth
/// test, comparison, attribute access, indexing, iteration, call, or arithmetic
/// on a [`PlannedMarker`] raises [`marker_error`] at its original line.
pub fn guard_markers(source: &str, ast: &AstModule) -> Result<String, (u32, String)> {
    let mut collector = Collector {
        ast,
        source_len: source.len(),
        edits: Vec::new(),
    };
    collector.visit_stmt(ast.statement())?;
    if collector.edits.is_empty() {
        return Ok(source.to_owned());
    }
    collector.edits.sort_by(|(a_pos, a_kind), (b_pos, b_kind)| {
        a_pos
            .cmp(b_pos)
            .then_with(|| a_kind.order().cmp(&b_kind.order()))
    });
    let mut out = String::with_capacity(source.len().saturating_add(collector.edits.len() * 18));
    let mut cursor: usize = 0;
    for (pos, kind) in collector.edits {
        if pos > cursor
            && let Some(slice) = source.get(cursor..pos)
        {
            out.push_str(slice);
            cursor = pos;
        }
        match kind {
            EditKind::Open => {
                out.push_str(GUARD_FN);
                out.push('(');
            }
            EditKind::Close => out.push(')'),
            EditKind::Prefix(prefix) => out.push_str(&prefix),
        }
    }
    if let Some(tail) = source.get(cursor..) {
        out.push_str(tail);
    }
    Ok(out)
}
