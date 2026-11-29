//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0

use std::collections::{BTreeMap, BTreeSet};

use crate::llm_compact_diag::{Severity, SourceSpan, UnifiedDiagnostic};

use super::checker::FinalParadigmChecker;
use super::is_forbidden_runtime_type_inspect_op;
use super::model::{
    CtorSig, DEFAULT_MAX_LOOP_BOUND, Expr, FnItem, ForBound, LoopSlotDecl, MatchArm, Pattern,
    ReceiverKind, SlotUpdateOp, Stmt, TypeEnv, TypeSig,
};

// ============================================================================
// Native HIR (`crate::Program`) -> FinalParadigmChecker Bridge (GAP-02)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HirVarKind {
    /// Read-only function parameter (never mutable anywhere under M2:50).
    ReadOnlyParam,
    /// Local `bind` (`Stmt::Let`); may be accumulated inside a bounded `for` loop
    /// (`<-`/`+=`/`-=`), while forbidding non-loop `<-` rebind outside `for`.
    LocalBind,
    OuterVar,
    LoopSlot,
    InductionVar,
}

struct HirLoweringCtx<'a> {
    file: &'a str,
    enum_names: BTreeSet<String>,
    unit_names: BTreeSet<String>,
    record_names: BTreeSet<String>,
    record_fields: BTreeMap<String, BTreeMap<String, TypeSig>>,
    fn_decls: BTreeMap<String, &'a crate::FnDecl>,
    effect_op_rets: BTreeMap<(String, String), TypeSig>,
    active_type_params: BTreeSet<String>,
    scopes: Vec<BTreeMap<String, (TypeSig, HirVarKind)>>,
    loop_depth: usize,
}

impl<'a> HirLoweringCtx<'a> {
    fn new(file: &'a str, program: &'a crate::Program) -> Self {
        let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
        let unit_names: BTreeSet<String> = program
            .records
            .iter()
            .filter(|r| r.is_unit)
            .map(|r| r.name.clone())
            .collect();
        let record_names: BTreeSet<String> = program
            .records
            .iter()
            .filter(|r| !r.is_unit)
            .map(|r| r.name.clone())
            .collect();
        let empty_tp = BTreeSet::new();
        let mut record_fields: BTreeMap<String, BTreeMap<String, TypeSig>> = BTreeMap::new();
        for rec in &program.records {
            let mut fields = BTreeMap::new();
            for f in &rec.fields {
                fields.insert(
                    f.name.clone(),
                    lower_hir_type(&f.ty, &enum_names, &unit_names, &record_names, &empty_tp),
                );
            }
            record_fields.insert(rec.name.clone(), fields);
        }
        let mut fn_decls = BTreeMap::new();
        for func in &program.functions {
            fn_decls.insert(func.name.clone(), func);
        }
        let mut effect_op_rets = BTreeMap::new();
        for eff in &program.effects {
            for op in &eff.ops {
                effect_op_rets.insert(
                    (eff.name.clone(), op.name.clone()),
                    lower_hir_type(
                        &op.ret_ty,
                        &enum_names,
                        &unit_names,
                        &record_names,
                        &empty_tp,
                    ),
                );
            }
        }
        Self {
            file,
            enum_names,
            unit_names,
            record_names,
            record_fields,
            fn_decls,
            effect_op_rets,
            active_type_params: BTreeSet::new(),
            scopes: vec![BTreeMap::new()],
            loop_depth: 0,
        }
    }

    fn lower_ty(&self, ty: &crate::Type) -> TypeSig {
        lower_hir_type(
            ty,
            &self.enum_names,
            &self.unit_names,
            &self.record_names,
            &self.active_type_params,
        )
    }

    fn span_of(&self, span: crate::Span) -> SourceSpan {
        SourceSpan::point(self.file, span.line.max(1) as u32, span.col.max(1) as u32)
    }

    fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: String, ty: TypeSig, kind: HirVarKind) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, (ty, kind));
        }
    }

    fn lookup(&self, name: &str) -> Option<(TypeSig, HirVarKind)> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info.clone());
            }
        }
        None
    }

    fn lower_function(&mut self, func: &crate::FnDecl) -> FnItem {
        let prev_type_params = std::mem::replace(
            &mut self.active_type_params,
            func.type_params.iter().cloned().collect(),
        );
        self.push_scope();
        let mut params = Vec::with_capacity(func.params.len());
        for p in &func.params {
            let sig = self.lower_ty(&p.ty);
            self.declare(p.name.clone(), sig.clone(), HirVarKind::ReadOnlyParam);
            params.push((p.name.clone(), sig));
        }
        let ret = self.lower_ty(&func.ret_ty);
        let (body, _) = self.lower_block(&func.body);
        self.pop_scope();
        self.active_type_params = prev_type_params;
        FnItem {
            name: func.name.clone(),
            receiver: ReceiverKind::None,
            owner: None,
            params,
            ret,
            body,
            span: self.span_of(func.span),
        }
    }

    fn lower_block(&mut self, block: &crate::Block) -> (Expr, TypeSig) {
        self.push_scope();
        let mut out_stmts: Vec<Stmt> = Vec::new();
        let mut implicit_tail: Option<(Expr, TypeSig)> = None;

        let last_idx = block.stmts.len().saturating_sub(1);
        for (idx, stmt) in block.stmts.iter().enumerate() {
            if block.tail.is_none()
                && idx == last_idx
                && let crate::Stmt::Return { value, span } = stmt
            {
                let (expr, ty) = self.lower_expr(value, *span);
                implicit_tail = Some((expr, ty));
                continue;
            }
            self.lower_stmt(stmt, &mut out_stmts);
        }

        let (tail, tail_ty) = if let Some(ref tail_expr) = block.tail {
            let (expr, ty) = self.lower_expr(tail_expr, block.span);
            (Some(Box::new(expr)), ty)
        } else if let Some((expr, ty)) = implicit_tail {
            (Some(Box::new(expr)), ty)
        } else {
            (None, TypeSig::Unit)
        };

        self.pop_scope();
        (
            Expr::Block {
                stmts: out_stmts,
                tail,
                span: self.span_of(block.span),
            },
            tail_ty,
        )
    }

    fn lower_stmt(&mut self, stmt: &crate::Stmt, out: &mut Vec<Stmt>) {
        match stmt {
            crate::Stmt::Let {
                name,
                ty,
                value,
                span,
            } => {
                let (val_expr, val_ty) = self.lower_expr(value, *span);
                let decl_ty = match ty {
                    Some(ann) => self.lower_ty(ann),
                    None => val_ty,
                };
                self.declare(name.clone(), decl_ty.clone(), HirVarKind::LocalBind);
                out.push(Stmt::DeclLocalAccum {
                    name: name.clone(),
                    ty: decl_ty,
                    value: val_expr,
                    span: self.span_of(*span),
                });
            }
            crate::Stmt::Var {
                name,
                ty,
                value,
                span,
            } => {
                let (val_expr, val_ty) = self.lower_expr(value, *span);
                let decl_ty = match ty {
                    Some(ann) => self.lower_ty(ann),
                    None => val_ty,
                };
                if self.loop_depth > 0 {
                    self.declare(name.clone(), decl_ty.clone(), HirVarKind::LoopSlot);
                    out.push(Stmt::DeclLoopSlot(LoopSlotDecl {
                        name: name.clone(),
                        ty: decl_ty,
                        init: val_expr,
                        span: self.span_of(*span),
                    }));
                } else {
                    self.declare(name.clone(), decl_ty.clone(), HirVarKind::OuterVar);
                    out.push(Stmt::Let {
                        name: name.clone(),
                        ty: decl_ty,
                        value: val_expr,
                        span: self.span_of(*span),
                    });
                }
            }
            crate::Stmt::Assign { name, value, span } => {
                let target_kind = self.lookup(name).map(|(_, k)| k);
                match target_kind {
                    Some(
                        HirVarKind::LoopSlot
                        | HirVarKind::InductionVar
                        | HirVarKind::LocalBind
                        | HirVarKind::ReadOnlyParam,
                    ) => {
                        let (op, rhs_expr) = match value {
                            crate::Expr::BinOp {
                                op: crate::BinOp::Add | crate::BinOp::CheckedAdd,
                                lhs,
                                rhs,
                            } if matches!(lhs.as_ref(), crate::Expr::Var(v) if v == name) => {
                                let (r, _) = self.lower_expr(rhs, *span);
                                (SlotUpdateOp::AddAssign, r)
                            }
                            crate::Expr::BinOp {
                                op: crate::BinOp::Sub | crate::BinOp::CheckedSub,
                                lhs,
                                rhs,
                            } if matches!(lhs.as_ref(), crate::Expr::Var(v) if v == name) => {
                                let (r, _) = self.lower_expr(rhs, *span);
                                (SlotUpdateOp::SubAssign, r)
                            }
                            _ => {
                                let (v, _) = self.lower_expr(value, *span);
                                (SlotUpdateOp::Assign, v)
                            }
                        };
                        out.push(Stmt::SlotUpdate {
                            target: name.clone(),
                            op,
                            value: rhs_expr,
                            span: self.span_of(*span),
                        });
                    }
                    _ => {
                        let (val_expr, _) = self.lower_expr(value, *span);
                        out.push(Stmt::Expr(val_expr));
                    }
                }
            }
            crate::Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => {
                let (start_expr, _) = self.lower_expr(start, *span);
                let (end_expr, _) = self.lower_expr(end, *span);
                out.push(Stmt::Expr(start_expr));
                out.push(Stmt::Expr(end_expr));

                let bound = match (start, end) {
                    (crate::Expr::IntLit(s), crate::Expr::IntLit(e)) => {
                        if let (Ok(s64), Ok(e64)) = (i64::try_from(*s), i64::try_from(*e)) {
                            ForBound::Range {
                                start: s64,
                                end: e64,
                                inclusive: false,
                                step: 1,
                            }
                        } else {
                            ForBound::BoundedIter {
                                collection_ty: TypeSig::Int,
                                static_cap: Some(DEFAULT_MAX_LOOP_BOUND),
                            }
                        }
                    }
                    _ => ForBound::BoundedIter {
                        collection_ty: TypeSig::Int,
                        static_cap: Some(DEFAULT_MAX_LOOP_BOUND),
                    },
                };

                self.loop_depth += 1;
                self.push_scope();
                self.declare(var.clone(), TypeSig::Int, HirVarKind::InductionVar);
                let mut body_stmts = Vec::new();
                for inner in &body.stmts {
                    self.lower_stmt(inner, &mut body_stmts);
                }
                if let Some(ref tail) = body.tail {
                    let (tail_expr, _) = self.lower_expr(tail, body.span);
                    body_stmts.push(Stmt::Expr(tail_expr));
                }
                self.pop_scope();
                self.loop_depth -= 1;

                out.push(Stmt::For {
                    induction_var: var.clone(),
                    bound,
                    slots: Vec::new(),
                    body: body_stmts,
                    span: self.span_of(*span),
                });
            }
            crate::Stmt::Return { value, span } => {
                let (val_expr, _) = self.lower_expr(value, *span);
                out.push(Stmt::Expr(val_expr));
            }
            crate::Stmt::Expr { expr, span } => {
                let (lowered, _) = self.lower_expr(expr, *span);
                out.push(Stmt::Expr(lowered));
            }
        }
    }

    fn lower_expr(&mut self, expr: &crate::Expr, span: crate::Span) -> (Expr, TypeSig) {
        let src_span = self.span_of(span);
        match expr {
            crate::Expr::IntLit(v) => (Expr::LitInt(*v as i64), TypeSig::Int),
            crate::Expr::DecimalLit { mantissa, .. } => {
                (Expr::LitInt(*mantissa as i64), TypeSig::Int)
            }
            crate::Expr::DurationLit { millis, .. } => (Expr::LitInt(*millis as i64), TypeSig::Int),
            crate::Expr::BoolLit(b) => (Expr::LitBool(*b), TypeSig::Bool),
            crate::Expr::StrLit(_) => (Expr::TypedVal(TypeSig::Str), TypeSig::Str),
            crate::Expr::Var(name) => match self.lookup(name) {
                Some((ty, _)) => (
                    Expr::Var {
                        name: name.clone(),
                        span: src_span,
                    },
                    ty,
                ),
                None if name == "None" => {
                    let ty = TypeSig::Enum("Option".to_string());
                    (Expr::TypedVal(ty.clone()), ty)
                }
                None => (Expr::TypedVal(TypeSig::Never), TypeSig::Never),
            },
            crate::Expr::UnaryNeg(inner) => {
                let (e, _) = self.lower_expr(inner, span);
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(e)],
                        tail: Some(Box::new(Expr::TypedVal(TypeSig::Int))),
                        span: src_span,
                    },
                    TypeSig::Int,
                )
            }
            crate::Expr::UnaryNot(inner) => {
                let (e, _) = self.lower_expr(inner, span);
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(e)],
                        tail: Some(Box::new(Expr::TypedVal(TypeSig::Bool))),
                        span: src_span,
                    },
                    TypeSig::Bool,
                )
            }
            crate::Expr::BinOp { op, lhs, rhs } => {
                let (l, _) = self.lower_expr(lhs, span);
                let (r, _) = self.lower_expr(rhs, span);
                let res_ty = match op {
                    crate::BinOp::Add
                    | crate::BinOp::Sub
                    | crate::BinOp::Mul
                    | crate::BinOp::CheckedAdd
                    | crate::BinOp::CheckedSub
                    | crate::BinOp::CheckedMul
                    | crate::BinOp::CheckedDiv
                    | crate::BinOp::CheckedMod => TypeSig::Int,
                    crate::BinOp::Eq
                    | crate::BinOp::Ne
                    | crate::BinOp::Lt
                    | crate::BinOp::Le
                    | crate::BinOp::Gt
                    | crate::BinOp::Ge
                    | crate::BinOp::And
                    | crate::BinOp::Or => TypeSig::Bool,
                };
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(l), Stmt::Expr(r)],
                        tail: Some(Box::new(Expr::TypedVal(res_ty.clone()))),
                        span: src_span,
                    },
                    res_ty,
                )
            }
            crate::Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let (c, _) = self.lower_expr(cond, span);
                let (t, t_ty) = self.lower_expr(then_expr, span);
                let (e, e_ty) = self.lower_expr(else_expr, span);
                let unified = t_ty.unify(&e_ty).unwrap_or(t_ty);
                (
                    Expr::When {
                        cond: Box::new(c),
                        then_branch: Box::new(t),
                        else_branch: Some(Box::new(e)),
                        span: src_span,
                    },
                    unified,
                )
            }
            crate::Expr::Call { name, args } => {
                let mut lowered_args = Vec::with_capacity(args.len());
                let mut arg_tys = Vec::with_capacity(args.len());
                for a in args {
                    let (le, lt) = self.lower_expr(a, span);
                    lowered_args.push(le);
                    arg_tys.push(lt);
                }

                if is_forbidden_runtime_type_inspect_op(name) && !self.fn_decls.contains_key(name) {
                    let first_arg = lowered_args.into_iter().next().unwrap_or(Expr::LitUnit);
                    return (
                        Expr::RuntimeTypeInspect {
                            op: name.clone(),
                            arg: Box::new(first_arg),
                            span: src_span,
                        },
                        TypeSig::Never,
                    );
                }

                let ret_ty = match self.fn_decls.get(name) {
                    Some(callee) => {
                        if callee.type_params.is_empty() {
                            self.lower_ty(&callee.ret_ty)
                        } else {
                            let mut subst: BTreeMap<String, TypeSig> = BTreeMap::new();
                            for (param, arg_ty) in callee.params.iter().zip(&arg_tys) {
                                if let crate::Type::Named(tp) = &param.ty
                                    && callee.type_params.contains(tp)
                                    && *arg_ty != TypeSig::Never
                                {
                                    subst.insert(tp.clone(), arg_ty.clone());
                                }
                            }
                            if let crate::Type::Named(ret_name) = &callee.ret_ty
                                && callee.type_params.contains(ret_name)
                            {
                                subst
                                    .get(ret_name)
                                    .cloned()
                                    .unwrap_or_else(|| TypeSig::TypeVar(ret_name.clone()))
                            } else {
                                let callee_tp: BTreeSet<String> =
                                    callee.type_params.iter().cloned().collect();
                                lower_hir_type(
                                    &callee.ret_ty,
                                    &self.enum_names,
                                    &self.unit_names,
                                    &self.record_names,
                                    &callee_tp,
                                )
                            }
                        }
                    }
                    None => match name.as_str() {
                        "Ok" | "Err" => TypeSig::Enum("Outcome".to_string()),
                        "Some" => TypeSig::Enum("Option".to_string()),
                        other if self.unit_names.contains(other) => TypeSig::Int,
                        _ => TypeSig::Never,
                    },
                };

                let stmts: Vec<Stmt> = lowered_args.into_iter().map(Stmt::Expr).collect();
                (
                    Expr::Block {
                        stmts,
                        tail: Some(Box::new(Expr::TypedVal(ret_ty.clone()))),
                        span: src_span,
                    },
                    ret_ty,
                )
            }
            crate::Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                let mut stmts = Vec::with_capacity(args.len());
                for a in args {
                    let (le, _) = self.lower_expr(a, span);
                    stmts.push(Stmt::Expr(le));
                }
                let ret_ty = self
                    .effect_op_rets
                    .get(&(effect_name.clone(), op.clone()))
                    .cloned()
                    .unwrap_or(TypeSig::Int);
                (
                    Expr::Block {
                        stmts,
                        tail: Some(Box::new(Expr::TypedVal(ret_ty.clone()))),
                        span: src_span,
                    },
                    ret_ty,
                )
            }
            crate::Expr::RecordLit { type_name, fields } => {
                let mut stmts = Vec::with_capacity(fields.len());
                for (_, val) in fields {
                    let (le, _) = self.lower_expr(val, span);
                    stmts.push(Stmt::Expr(le));
                }
                let ty = if self.unit_names.contains(type_name) {
                    TypeSig::Int
                } else {
                    TypeSig::Struct(type_name.clone())
                };
                (
                    Expr::Block {
                        stmts,
                        tail: Some(Box::new(Expr::TypedVal(ty.clone()))),
                        span: src_span,
                    },
                    ty,
                )
            }
            crate::Expr::FieldAccess { target, field } => {
                let (t_expr, t_ty) = self.lower_expr(target, span);
                let field_ty = match &t_ty {
                    TypeSig::Struct(rec_name) => self
                        .record_fields
                        .get(rec_name)
                        .and_then(|fields| fields.get(field))
                        .cloned()
                        .unwrap_or(TypeSig::Never),
                    _ => TypeSig::Never,
                };
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(t_expr)],
                        tail: Some(Box::new(Expr::TypedVal(field_ty.clone()))),
                        span: src_span,
                    },
                    field_ty,
                )
            }
            crate::Expr::EnumVariant { enum_name, variant } => {
                if self.enum_names.contains(enum_name) {
                    let ty = TypeSig::Enum(enum_name.clone());
                    (Expr::TypedVal(ty.clone()), ty)
                } else if matches!(enum_name.as_str(), "Outcome" | "Result") {
                    let ty = TypeSig::Enum("Outcome".to_string());
                    (Expr::TypedVal(ty.clone()), ty)
                } else if enum_name == "Option" {
                    let ty = TypeSig::Enum("Option".to_string());
                    (Expr::TypedVal(ty.clone()), ty)
                } else if let Some((TypeSig::Struct(rec_name), _)) = self.lookup(enum_name) {
                    let field_ty = self
                        .record_fields
                        .get(&rec_name)
                        .and_then(|fields| fields.get(variant))
                        .cloned()
                        .unwrap_or(TypeSig::Never);
                    (Expr::TypedVal(field_ty.clone()), field_ty)
                } else {
                    (Expr::TypedVal(TypeSig::Never), TypeSig::Never)
                }
            }
            crate::Expr::Match { scrutinee, arms } => {
                let (scrut_expr, _) = self.lower_expr(scrutinee, span);
                let mut lowered_arms = Vec::with_capacity(arms.len());
                let mut result_ty: Option<TypeSig> = None;
                for arm in arms {
                    let (body_expr, body_ty) = self.lower_expr(&arm.body, arm.span);
                    result_ty = match result_ty {
                        None => Some(body_ty),
                        Some(prev) => Some(prev.unify(&body_ty).unwrap_or(prev)),
                    };
                    lowered_arms.push(MatchArm {
                        pattern: Pattern::Ctor {
                            name: arm.variant.clone(),
                            args: Vec::new(),
                        },
                        guard: None,
                        body: body_expr,
                        span: self.span_of(arm.span),
                    });
                }
                let ty = result_ty.unwrap_or(TypeSig::Never);
                (
                    Expr::Match {
                        scrutinee: Box::new(scrut_expr),
                        arms: lowered_arms,
                        span: src_span,
                    },
                    ty,
                )
            }
            crate::Expr::Block(block) => self.lower_block(block),
        }
    }
}

fn is_single_upper_type_param(name: &str) -> bool {
    let mut chars = name.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if c.is_ascii_uppercase())
}

fn lower_hir_type(
    ty: &crate::Type,
    enum_names: &BTreeSet<String>,
    unit_names: &BTreeSet<String>,
    record_names: &BTreeSet<String>,
    type_params: &BTreeSet<String>,
) -> TypeSig {
    match ty {
        crate::Type::Int => TypeSig::Int,
        crate::Type::Bool => TypeSig::Bool,
        crate::Type::Named(name) => match name.as_str() {
            "Int" | "I8" | "I16" | "I32" | "I64" | "I128" | "U8" | "U16" | "U32" | "U64"
            | "U128" | "Decimal" | "Duration" | "TotalF64" | "Timestamp" | "Instant" => {
                TypeSig::Int
            }
            "Bool" => TypeSig::Bool,
            "String" | "Text" | "Str" => TypeSig::Str,
            "Unit" => TypeSig::Unit,
            "Never" => TypeSig::Never,
            "Outcome" | "Result" => TypeSig::Enum("Outcome".to_string()),
            "Option" => TypeSig::Enum("Option".to_string()),
            other if unit_names.contains(other) => TypeSig::Int,
            other if enum_names.contains(other) => TypeSig::Enum(other.to_string()),
            other
                if type_params.contains(other)
                    || (is_single_upper_type_param(other) && !record_names.contains(other)) =>
            {
                TypeSig::TypeVar(other.to_string())
            }
            other => TypeSig::Struct(other.to_string()),
        },
        crate::Type::Generic { name, .. } => match name.as_str() {
            "Outcome" | "Result" => TypeSig::Enum("Outcome".to_string()),
            "Option" => TypeSig::Enum("Option".to_string()),
            "Decimal" => TypeSig::Int,
            _ => TypeSig::Struct(name.clone()),
        },
        crate::Type::Fn { params, ret } => {
            let rendered: Vec<String> = params
                .iter()
                .map(|p| {
                    lower_hir_type(p, enum_names, unit_names, record_names, type_params).to_string()
                })
                .collect();
            let ret_sig = lower_hir_type(ret, enum_names, unit_names, record_names, type_params);
            TypeSig::Struct(format!("Fn({}) -> {ret_sig}", rendered.join(", ")))
        }
    }
}

/// Lowers a native Gift HIR [`crate::Program`] into [`FinalParadigmChecker`] items
/// and runs all paradigm, MVS-2A loop-slot, Maranget exhaustiveness/redundancy,
/// and runtime type-inspection checks.
pub fn check_hir_with_final_paradigm(
    file: &str,
    program: &crate::Program,
) -> Vec<UnifiedDiagnostic> {
    let mut env = TypeEnv::new();
    env.register_enum(
        "Outcome",
        vec![
            CtorSig {
                name: "Ok".to_string(),
                field_types: Vec::new(),
            },
            CtorSig {
                name: "Err".to_string(),
                field_types: Vec::new(),
            },
        ],
    );
    env.register_enum(
        "Option",
        vec![
            CtorSig {
                name: "Some".to_string(),
                field_types: Vec::new(),
            },
            CtorSig {
                name: "None".to_string(),
                field_types: Vec::new(),
            },
        ],
    );
    for en in &program.enums {
        let ctors = en
            .variants
            .iter()
            .map(|v| CtorSig {
                name: v.clone(),
                field_types: Vec::new(),
            })
            .collect();
        env.register_enum(en.name.clone(), ctors);
    }

    let mut lowering = HirLoweringCtx::new(file, program);
    let items: Vec<FnItem> = program
        .functions
        .iter()
        .map(|func| lowering.lower_function(func))
        .collect();

    FinalParadigmChecker::check_functions(&env, &items)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}
