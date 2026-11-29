//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 3 THIR type-owned invariant obligations (`always` / `keep` / `never`)
//! and type method symbol table extraction & validation (Phase B.3).

use std::collections::{BTreeMap, BTreeSet};

use crate::effect_row_solver::{EffectRow, EvidenceLowering, lower_to_static_evidence};
use crate::type_inference_engine::Ty;
use crate::unified_cst::{
    self, BinaryOp as CstBinOp, CallArg, CstFnDecl, CstItem, CstTypeDecl, Expr as CstExpr,
    InvariantKind, Literal as CstLiteral, Stmt as CstStmt, TypeInvariantDecl, UnaryOp as CstUnaryOp,
};
use crate::unified_lexer;
use crate::{BinOp, Block, Expr, FnDecl, Param, Program, Span, Stmt, Type, TypeInvariantKind};

use super::{ERR_E_COH_OVERLAP, ThirDiagnostic, ThirProgram, check_program_to_thir};

const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNKNOWN_FIELD: &str = "E-TYP-UNKNOWN-FIELD";

/// Kind of a type-owned invariant obligation declared inside a `type` body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TypeObligationKind {
    Always,
    Keep,
    Never,
}

impl TypeObligationKind {
    /// Canonical Gift keyword for this invariant obligation kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Keep => "keep",
            Self::Never => "never",
        }
    }

    /// Converts a Stage 1 CST [`InvariantKind`] into a Stage 3 [`TypeObligationKind`].
    #[must_use]
    pub const fn from_cst(kind: InvariantKind) -> Self {
        match kind {
            InvariantKind::Always => Self::Always,
            InvariantKind::Keep => Self::Keep,
            InvariantKind::Never => Self::Never,
        }
    }

    /// Converts a canonical IR [`TypeInvariantKind`] into a Stage 3 [`TypeObligationKind`].
    #[must_use]
    pub const fn from_ir(kind: TypeInvariantKind) -> Self {
        match kind {
            TypeInvariantKind::Always => Self::Always,
            TypeInvariantKind::Keep => Self::Keep,
            TypeInvariantKind::Never => Self::Never,
        }
    }
}

/// Verified Stage 3 THIR type-owned invariant obligation (`always` / `keep` / `never`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeObligation {
    pub type_name: String,
    pub kind: TypeObligationKind,
    pub clause_index: usize,
    pub predicate: Expr,
    pub predicate_summary: String,
    pub referenced_fields: BTreeSet<String>,
    pub proof_by: Option<String>,
    pub span: Span,
}

impl TypeObligation {
    /// Returns the effective boolean predicate that must hold (`!predicate` for `never`,
    /// `predicate` for `always` and `keep`).
    #[must_use]
    pub fn effective_predicate(&self) -> Expr {
        match self.kind {
            TypeObligationKind::Never => Expr::UnaryNot(Box::new(self.predicate.clone())),
            TypeObligationKind::Always | TypeObligationKind::Keep => self.predicate.clone(),
        }
    }
}

/// Verified Stage 3 THIR method symbol table entry owned by a nominal `type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThirTypeMethod {
    pub type_name: String,
    pub method_name: String,
    pub mangled_name: String,
    pub receiver_param: Option<String>,
    pub params: Vec<(String, Ty)>,
    pub inferred_ret: Ty,
    pub effect_row: EffectRow,
    pub evidence_lowering: EvidenceLowering,
    pub decl: Option<FnDecl>,
    pub span: Span,
}

/// Lowers and checks a parsed [`Program`] into Stage 3 THIR while also extracting
/// and validating type-owned `always`/`keep`/`never` obligations and `type_methods`
/// from the canonical P-1 CST of `source`.
pub fn check_program_to_thir_with_source(
    program: &Program,
    source: &str,
) -> Result<ThirProgram, Vec<ThirDiagnostic>> {
    let mut thir = check_program_to_thir(program)?;
    let (type_obligations, type_methods) = extract_type_members_from_p1_source(source, program)?;
    for (ty, obs) in type_obligations {
        thir.type_obligations.entry(ty).or_insert(obs);
    }
    for (key, method) in type_methods {
        thir.type_methods.entry(key).or_insert(method);
    }
    Ok(thir)
}

/// Attaches and validates pre-lowered type-owned obligations and methods onto a
/// Stage 3 [`ThirProgram`].
pub fn check_program_to_thir_with_type_members(
    program: &Program,
    type_obligations: BTreeMap<String, Vec<TypeObligation>>,
    type_methods: BTreeMap<(String, String), ThirTypeMethod>,
) -> Result<ThirProgram, Vec<ThirDiagnostic>> {
    let mut thir = check_program_to_thir(program)?;
    let mut diags: Vec<ThirDiagnostic> = Vec::new();
    let record_fields = build_record_field_index(program);

    for (type_name, obligations) in &type_obligations {
        let declared_fields = record_fields.get(type_name.as_str());
        for ob in obligations {
            validate_obligation_fields(type_name, ob, declared_fields, &mut diags);
            validate_obligation_is_bool(type_name, ob, &mut diags);
        }
    }

    if !diags.is_empty() {
        return Err(diags);
    }

    thir.type_obligations = type_obligations;
    thir.type_methods = type_methods;
    Ok(thir)
}

/// Extracts and statically validates type-owned `always`/`keep`/`never` obligations
/// and `type_methods` directly from canonical [`Program::records`] declarations.
pub fn extract_type_members_from_program(
    program: &Program,
) -> Result<
    (
        BTreeMap<String, Vec<TypeObligation>>,
        BTreeMap<(String, String), ThirTypeMethod>,
    ),
    Vec<ThirDiagnostic>,
> {
    let mut type_obligations: BTreeMap<String, Vec<TypeObligation>> = BTreeMap::new();
    let mut type_methods: BTreeMap<(String, String), ThirTypeMethod> = BTreeMap::new();
    let mut diags: Vec<ThirDiagnostic> = Vec::new();
    let empty_tps: BTreeMap<String, u32> = BTreeMap::new();

    for rec in &program.records {
        let declared_fields: BTreeSet<String> = rec.fields.iter().map(|f| f.name.clone()).collect();
        if !rec.invariants.is_empty() {
            let entry = type_obligations.entry(rec.name.clone()).or_default();
            for (clause_index, inv) in rec.invariants.iter().enumerate() {
                let mut referenced_fields = BTreeSet::new();
                collect_predicate_fields(&inv.expr, &mut referenced_fields);
                let ob = TypeObligation {
                    type_name: rec.name.clone(),
                    kind: TypeObligationKind::from_ir(inv.kind),
                    clause_index,
                    predicate: inv.expr.clone(),
                    predicate_summary: format_expr_summary(&inv.expr),
                    referenced_fields,
                    proof_by: inv.proof_by.clone(),
                    span: inv.span,
                };
                validate_obligation_fields(&rec.name, &ob, Some(&declared_fields), &mut diags);
                validate_obligation_is_bool(&rec.name, &ob, &mut diags);
                entry.push(ob);
            }
        }

        for method in &rec.methods {
            let key = (rec.name.clone(), method.name.clone());
            if type_methods.contains_key(&key) {
                diags.push(ThirDiagnostic::new(
                    ERR_E_COH_OVERLAP,
                    method.span,
                    format!(
                        "duplicate method `{}` on nominal type `{}`",
                        method.name, rec.name
                    ),
                    vec![
                        format!("checking type `{}` method symbol table", rec.name),
                        format!(
                            "method `{}` is already declared on `{}`",
                            method.name, rec.name
                        ),
                    ],
                    format!(
                        "Rename or remove the duplicate `fn {}` method on `type {}`.",
                        method.name, rec.name
                    ),
                ));
                continue;
            }
            let mangled_name = format!("{}__{}", rec.name, method.name);
            let receiver_param = method.params.first().and_then(|p| {
                if p.name == "self" || p.ty.as_str() == rec.name {
                    Some(p.name.clone())
                } else {
                    None
                }
            });
            let params: Vec<(String, Ty)> = method
                .params
                .iter()
                .map(|p| {
                    (
                        p.name.clone(),
                        super::diagnostics::lower_ast_type(&p.ty, &empty_tps),
                    )
                })
                .collect();
            let inferred_ret = super::diagnostics::lower_ast_type(&method.ret_ty, &empty_tps);
            let effect_row = if method.effects.is_empty() {
                EffectRow::pure()
            } else {
                EffectRow::closed(method.effects.iter().cloned())
            };
            let evidence_lowering = lower_to_static_evidence(&mangled_name, &effect_row);
            let mut lowered_decl = method.clone();
            lowered_decl.name = mangled_name.clone();
            type_methods.insert(
                key,
                ThirTypeMethod {
                    type_name: rec.name.clone(),
                    method_name: method.name.clone(),
                    mangled_name,
                    receiver_param,
                    params,
                    inferred_ret,
                    effect_row,
                    evidence_lowering,
                    decl: Some(lowered_decl),
                    span: method.span,
                },
            );
        }
    }

    if diags.is_empty() {
        Ok((type_obligations, type_methods))
    } else {
        Err(diags)
    }
}

/// Extracts and statically validates type-owned `always`/`keep`/`never` obligations
/// and `type_methods` symbol entries directly from P-1 source via the canonical
/// `unified_lexer` + `unified_cst` parser.
pub fn extract_type_members_from_p1_source(
    source: &str,
    program: &Program,
) -> Result<
    (
        BTreeMap<String, Vec<TypeObligation>>,
        BTreeMap<(String, String), ThirTypeMethod>,
    ),
    Vec<ThirDiagnostic>,
> {
    let lex_out = unified_lexer::lex(source);
    let cst = unified_cst::parse(&lex_out.tokens);
    let record_fields = build_record_field_index(program);

    let mut type_obligations: BTreeMap<String, Vec<TypeObligation>> = BTreeMap::new();
    let mut type_methods: BTreeMap<(String, String), ThirTypeMethod> = BTreeMap::new();
    let mut diags: Vec<ThirDiagnostic> = Vec::new();

    for item in &cst.items {
        if let CstItem::Type(decl) = item {
            let mut declared_fields: BTreeSet<String> =
                decl.fields.iter().map(|(name, _)| name.clone()).collect();
            if let Some(prog_fields) = record_fields.get(decl.name.as_str()) {
                declared_fields.extend(prog_fields.iter().cloned());
            }

            extract_type_obligations(decl, &declared_fields, &mut type_obligations, &mut diags);
            extract_type_methods(decl, &mut type_methods, &mut diags);
        }
    }

    if diags.is_empty() {
        Ok((type_obligations, type_methods))
    } else {
        Err(diags)
    }
}

fn build_record_field_index(program: &Program) -> BTreeMap<&str, BTreeSet<String>> {
    let mut map: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for rec in &program.records {
        let fields = rec.fields.iter().map(|f| f.name.clone()).collect();
        map.insert(rec.name.as_str(), fields);
    }
    map
}

fn span_from_lex(span: unified_lexer::Span) -> Span {
    Span::new(
        span.start as usize,
        span.end as usize,
        span.line.max(1) as usize,
        span.col.max(1) as usize,
    )
}

fn extract_type_obligations(
    decl: &CstTypeDecl,
    declared_fields: &BTreeSet<String>,
    out: &mut BTreeMap<String, Vec<TypeObligation>>,
    diags: &mut Vec<ThirDiagnostic>,
) {
    if decl.invariants.is_empty() {
        return;
    }
    let entry = out.entry(decl.name.clone()).or_default();
    for (clause_index, inv) in decl.invariants.iter().enumerate() {
        let obligation = lower_cst_type_invariant(&decl.name, clause_index, inv);
        validate_obligation_fields(&decl.name, &obligation, Some(declared_fields), diags);
        validate_obligation_is_bool(&decl.name, &obligation, diags);
        entry.push(obligation);
    }
}

fn lower_cst_type_invariant(
    type_name: &str,
    clause_index: usize,
    inv: &TypeInvariantDecl,
) -> TypeObligation {
    let kind = TypeObligationKind::from_cst(inv.kind);
    let predicate = lower_cst_expr(&inv.predicate);
    let mut referenced_fields = BTreeSet::new();
    collect_predicate_fields(&predicate, &mut referenced_fields);
    let predicate_summary = format_expr_summary(&predicate);
    TypeObligation {
        type_name: type_name.to_string(),
        kind,
        clause_index,
        predicate,
        predicate_summary,
        referenced_fields,
        proof_by: inv.proof_by.clone(),
        span: span_from_lex(inv.span),
    }
}

fn extract_type_methods(
    decl: &CstTypeDecl,
    out: &mut BTreeMap<(String, String), ThirTypeMethod>,
    diags: &mut Vec<ThirDiagnostic>,
) {
    for method in &decl.methods {
        let key = (decl.name.clone(), method.name.clone());
        let span = span_from_lex(method.span);
        if out.contains_key(&key) {
            diags.push(ThirDiagnostic::new(
                ERR_E_COH_OVERLAP,
                span,
                format!(
                    "duplicate method `{}` on nominal type `{}`",
                    method.name, decl.name
                ),
                vec![
                    format!("checking type `{}` method symbol table", decl.name),
                    format!(
                        "method `{}` is already declared on `{}`",
                        method.name, decl.name
                    ),
                ],
                format!(
                    "Rename or remove the duplicate `fn {}` method on `type {}`.",
                    method.name, decl.name
                ),
            ));
            continue;
        }
        out.insert(key, lower_cst_type_method(&decl.name, method));
    }
}

fn lower_cst_type_method(type_name: &str, method: &CstFnDecl) -> ThirTypeMethod {
    let span = span_from_lex(method.span);
    let mangled_name = format!("{type_name}__{}", method.name);
    let receiver_param = method.params.first().and_then(|(pname, pty)| {
        if pname == "self" || pty == type_name {
            Some(pname.clone())
        } else {
            None
        }
    });

    let params: Vec<(String, Ty)> = method
        .params
        .iter()
        .map(|(pname, pty)| (pname.clone(), parse_type_name_to_ty(pty)))
        .collect();

    let ret_ast_ty = method
        .ret_type
        .as_deref()
        .map(parse_type_name_to_ast_type)
        .unwrap_or_else(|| Type::Named("Unit".to_string()));
    let inferred_ret = method
        .ret_type
        .as_deref()
        .map(parse_type_name_to_ty)
        .unwrap_or(Ty::Unit);

    let effect_row = if method.effects.is_empty() {
        EffectRow::pure()
    } else {
        EffectRow::closed(method.effects.iter().cloned())
    };
    let evidence_lowering = lower_to_static_evidence(&mangled_name, &effect_row);

    let lowered_body = lower_cst_block(&method.body, span);
    let fn_decl = FnDecl {
        name: mangled_name.clone(),
        type_params: method.type_params.clone(),
        params: method
            .params
            .iter()
            .map(|(pname, pty)| Param {
                name: pname.clone(),
                ty: parse_type_name_to_ast_type(pty),
                span,
            })
            .collect(),
        ret_ty: ret_ast_ty,
        effects: method.effects.iter().cloned().collect(),
        body: lowered_body,
        span,
    };

    ThirTypeMethod {
        type_name: type_name.to_string(),
        method_name: method.name.clone(),
        mangled_name,
        receiver_param,
        params,
        inferred_ret,
        effect_row,
        evidence_lowering,
        decl: Some(fn_decl),
        span,
    }
}

fn validate_obligation_fields(
    type_name: &str,
    obligation: &TypeObligation,
    declared_fields: Option<&BTreeSet<String>>,
    diags: &mut Vec<ThirDiagnostic>,
) {
    let Some(fields) = declared_fields else {
        return;
    };
    for field_name in &obligation.referenced_fields {
        if field_name == "self"
            || (obligation.kind == TypeObligationKind::Keep && field_name == "old")
        {
            continue;
        }
        if !fields.contains(field_name) {
            diags.push(ThirDiagnostic::new(
                ERR_E_TYP_UNKNOWN_FIELD,
                obligation.span,
                format!(
                    "type `{type_name}` `{}` invariant references undeclared field `{field_name}`",
                    obligation.kind.as_str()
                ),
                vec![
                    format!(
                        "checking `{}` clause #{} on `type {type_name}`",
                        obligation.kind.as_str(),
                        obligation.clause_index
                    ),
                    format!("predicate: {}", obligation.predicate_summary),
                ],
                format!(
                    "Declare field `{field_name}` on `type {type_name}` or fix the `{}` predicate.",
                    obligation.kind.as_str()
                ),
            ));
        }
    }
}

fn validate_obligation_is_bool(
    type_name: &str,
    obligation: &TypeObligation,
    diags: &mut Vec<ThirDiagnostic>,
) {
    if !is_boolean_shaped_expr(&obligation.predicate) {
        diags.push(ThirDiagnostic::new(
            ERR_E_TYP_MISMATCH,
            obligation.span,
            format!(
                "type `{type_name}` `{}` invariant predicate `{}` must evaluate to `Bool`",
                obligation.kind.as_str(),
                obligation.predicate_summary
            ),
            vec![
                format!(
                    "checking `{}` clause #{} on `type {type_name}`",
                    obligation.kind.as_str(),
                    obligation.clause_index
                ),
                "expected boolean predicate expression".to_string(),
            ],
            format!(
                "Rewrite the `{}` clause on `type {type_name}` as a boolean comparison or predicate.",
                obligation.kind.as_str()
            ),
        ));
    }
}

fn is_boolean_shaped_expr(expr: &Expr) -> bool {
    match expr {
        Expr::BoolLit(_) | Expr::UnaryNot(_) | Expr::Var(_) | Expr::FieldAccess { .. } => true,
        Expr::BinOp { op, .. } => matches!(
            op,
            BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or
        ),
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => is_boolean_shaped_expr(then_expr) && is_boolean_shaped_expr(else_expr),
        Expr::Call { .. } => true,
        Expr::Block(block) => block.tail.as_deref().is_some_and(is_boolean_shaped_expr),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::StrLit(_)
        | Expr::UnaryNeg(_)
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. } => false,
    }
}

fn parse_type_name_to_ty(raw: &str) -> Ty {
    match raw.trim() {
        "Int" | "i128" | "i64" => Ty::Int,
        "Bool" | "bool" => Ty::Bool,
        "Str" | "String" => Ty::Str,
        "()" | "Unit" => Ty::Unit,
        other => Ty::Named(other.to_string(), Vec::new()),
    }
}

fn parse_type_name_to_ast_type(raw: &str) -> Type {
    match raw.trim() {
        "Int" | "i128" | "i64" => Type::Int,
        "Bool" | "bool" => Type::Bool,
        other => Type::Named(other.to_string()),
    }
}

fn lower_cst_block(block: &unified_cst::Block, fallback_span: Span) -> Block {
    let mut stmts: Vec<Stmt> = Vec::new();
    let mut tail: Option<Box<Expr>> = None;
    let last_idx = block.stmts.len().saturating_sub(1);

    for (idx, stmt) in block.stmts.iter().enumerate() {
        match stmt {
            CstStmt::Bind(bind) => {
                let name = match &bind.pattern {
                    unified_cst::Pattern::Ident { name, .. } => name.clone(),
                    _ => format!("__bind_{idx}"),
                };
                stmts.push(Stmt::Let {
                    name,
                    ty: None,
                    value: lower_cst_expr(&bind.value),
                    span: span_from_lex(bind.span),
                });
            }
            CstStmt::Expr(expr) => {
                let lowered = lower_cst_expr(expr);
                if idx == last_idx {
                    tail = Some(Box::new(lowered));
                } else {
                    stmts.push(Stmt::Expr {
                        expr: lowered,
                        span: fallback_span,
                    });
                }
            }
            CstStmt::Check { span, .. }
            | CstStmt::For { span, .. }
            | CstStmt::StateTransition { span, .. } => {
                stmts.push(Stmt::Expr {
                    expr: Expr::BoolLit(true),
                    span: span_from_lex(*span),
                });
            }
            CstStmt::When(when_expr) => {
                let lowered = Expr::If {
                    cond: Box::new(lower_cst_expr(&when_expr.cond)),
                    then_expr: Box::new(Expr::Block(lower_cst_block(
                        &when_expr.then_block,
                        span_from_lex(when_expr.span),
                    ))),
                    else_expr: Box::new(Expr::BoolLit(false)),
                };
                if idx == last_idx {
                    tail = Some(Box::new(lowered));
                } else {
                    stmts.push(Stmt::Expr {
                        expr: lowered,
                        span: span_from_lex(when_expr.span),
                    });
                }
            }
            CstStmt::Match(match_expr) => {
                stmts.push(Stmt::Expr {
                    expr: lower_cst_expr(&match_expr.scrutinee),
                    span: span_from_lex(match_expr.span),
                });
            }
        }
    }

    Block {
        stmts,
        tail,
        span: span_from_lex(block.span),
    }
}

fn lower_cst_expr(expr: &CstExpr) -> Expr {
    match expr {
        CstExpr::Literal(lit, _) => match lit {
            CstLiteral::Int(raw) => {
                let cleaned = raw.replace('_', "");
                Expr::IntLit(cleaned.parse::<i128>().unwrap_or(0))
            }
            CstLiteral::Bool(b) => Expr::BoolLit(*b),
            CstLiteral::Str(s) => Expr::StrLit(s.clone()),
            CstLiteral::Float(raw) => Expr::StrLit(raw.clone()),
            CstLiteral::Duration(raw) => Expr::DurationLit {
                raw: raw.clone(),
                millis: 0,
            },
            CstLiteral::Unit { raw, scale, .. } => Expr::DecimalLit {
                raw: raw.clone(),
                mantissa: 0,
                scale: *scale,
            },
        },
        CstExpr::Ident { name, .. } => Expr::Var(name.clone()),
        CstExpr::Unary { op, expr, .. } => {
            let inner = Box::new(lower_cst_expr(expr));
            match op {
                CstUnaryOp::Neg => Expr::UnaryNeg(inner),
                CstUnaryOp::Not => Expr::UnaryNot(inner),
            }
        }
        CstExpr::Binary { op, lhs, rhs, .. } => {
            let bin_op = match op {
                CstBinOp::Or => BinOp::Or,
                CstBinOp::And => BinOp::And,
                CstBinOp::Eq => BinOp::Eq,
                CstBinOp::Ne => BinOp::Ne,
                CstBinOp::Lt => BinOp::Lt,
                CstBinOp::Le => BinOp::Le,
                CstBinOp::Gt => BinOp::Gt,
                CstBinOp::Ge => BinOp::Ge,
                CstBinOp::Add => BinOp::Add,
                CstBinOp::Sub => BinOp::Sub,
                CstBinOp::Mul => BinOp::Mul,
                CstBinOp::Div => BinOp::CheckedDiv,
                CstBinOp::Rem => BinOp::CheckedMod,
                CstBinOp::Range | CstBinOp::RangeInclusive => BinOp::Le,
            };
            Expr::BinOp {
                op: bin_op,
                lhs: Box::new(lower_cst_expr(lhs)),
                rhs: Box::new(lower_cst_expr(rhs)),
            }
        }
        CstExpr::FieldAccess {
            receiver, field, ..
        } => {
            if let CstExpr::Ident { name, .. } = receiver.as_ref()
                && name == "self"
            {
                return Expr::Var(field.clone());
            }
            Expr::FieldAccess {
                target: Box::new(lower_cst_expr(receiver)),
                field: field.clone(),
            }
        }
        CstExpr::Construct {
            type_name, args, ..
        } => {
            let mut fields = Vec::with_capacity(args.len());
            for (idx, arg) in args.iter().enumerate() {
                match arg {
                    CallArg::Named { name, value, .. } => {
                        fields.push((name.clone(), lower_cst_expr(value)));
                    }
                    CallArg::Positional(value) => {
                        fields.push((format!("_{idx}"), lower_cst_expr(value)));
                    }
                }
            }
            Expr::RecordLit {
                type_name: type_name.clone(),
                fields,
            }
        }
        CstExpr::Call { callee, args, .. } => {
            let lowered_args = args
                .iter()
                .map(|arg| match arg {
                    CallArg::Positional(e) | CallArg::Named { value: e, .. } => lower_cst_expr(e),
                })
                .collect();
            Expr::Call {
                name: callee.clone(),
                args: lowered_args,
            }
        }
        CstExpr::MethodCall {
            receiver,
            method,
            args,
            ..
        } => {
            let mut lowered_args = Vec::with_capacity(args.len() + 1);
            lowered_args.push(lower_cst_expr(receiver));
            for arg in args {
                match arg {
                    CallArg::Positional(e) | CallArg::Named { value: e, .. } => {
                        lowered_args.push(lower_cst_expr(e));
                    }
                }
            }
            Expr::Call {
                name: method.clone(),
                args: lowered_args,
            }
        }
        _ => Expr::BoolLit(true),
    }
}

fn collect_predicate_fields(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Var(name) => {
            out.insert(name.clone());
        }
        Expr::FieldAccess { target, field } => {
            if let Expr::Var(recv) = target.as_ref()
                && (recv == "self" || recv == "old")
            {
                out.insert(field.clone());
            } else {
                collect_predicate_fields(target, out);
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_predicate_fields(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_predicate_fields(lhs, out);
            collect_predicate_fields(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_predicate_fields(cond, out);
            collect_predicate_fields(then_expr, out);
            collect_predicate_fields(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_predicate_fields(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                collect_predicate_fields(val, out);
            }
        }
        Expr::Match { scrutinee, arms } => {
            collect_predicate_fields(scrutinee, out);
            for arm in arms {
                collect_predicate_fields(&arm.body, out);
            }
        }
        Expr::Block(block) => {
            if let Some(tail) = block.tail.as_deref() {
                collect_predicate_fields(tail, out);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
    }
}

fn format_expr_summary(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::BoolLit(b) => b.to_string(),
        Expr::StrLit(s) => format!("\"{s}\""),
        Expr::DecimalLit { raw, .. } | Expr::DurationLit { raw, .. } => raw.clone(),
        Expr::Var(v) => v.clone(),
        Expr::UnaryNeg(inner) => format!("-{}", format_expr_summary(inner)),
        Expr::UnaryNot(inner) => format!("!({})", format_expr_summary(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::Add | BinOp::CheckedAdd => "+",
                BinOp::Sub | BinOp::CheckedSub => "-",
                BinOp::Mul | BinOp::CheckedMul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "({} {sym} {})",
                format_expr_summary(lhs),
                format_expr_summary(rhs)
            )
        }
        Expr::FieldAccess { target, field } => format!("{}.{field}", format_expr_summary(target)),
        Expr::Call { name, args } => {
            let rendered: Vec<String> = args.iter().map(format_expr_summary).collect();
            format!("{name}({})", rendered.join(", "))
        }
        Expr::RecordLit { type_name, .. } => format!("{type_name} {{ ... }}"),
        Expr::EnumVariant { enum_name, variant } => format!("{enum_name}.{variant}"),
        Expr::If { .. } | Expr::Perform { .. } | Expr::Match { .. } | Expr::Block(_) => {
            "<expr>".to_string()
        }
    }
}
