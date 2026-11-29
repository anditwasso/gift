//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_DUP_FIELD, ERR_E_TYP_GUARD_MUST_BE_NEVER, ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
    ERR_E_TYP_WHEN_MISSING_ELSE,
};

const ERR_E_LOW_AMBIGUOUS_EMPTY_COLLECTION: &str = "E-LOW-AMBIGUOUS-EMPTY-COLLECTION";
const ERR_E_LOW_RECURSION_LIMIT: &str = "E-LOW-RECURSION-LIMIT";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";

use super::*;

/// Fallibly lowers a Gift P-1 CST to HIR, returning `Err` if recursion depth or lowering diagnostics occur.
pub fn try_lower_program(program: &CstProgram) -> Result<HirModule, Vec<LowerDiagnostic>> {
    let module = lower_program(program);
    if module
        .diagnostics
        .iter()
        .any(|d| d.code == ERR_E_LOW_RECURSION_LIMIT)
    {
        return Err(module.diagnostics);
    }
    Ok(module)
}

/// Directly lowers a Gift P-1 CST to HIR.
pub fn lower_program(program: &CstProgram) -> HirModule {
    let mut lowerer = DirectLowerer::new();
    lowerer.register_signatures(&program.items);
    let mut items = Vec::with_capacity(program.items.len());
    for item in &program.items {
        items.push(lowerer.lower_item(item));
    }
    let mut module = HirModule {
        items,
        diagnostics: lowerer.diagnostics,
    };
    // Type-name closure check: undeclared names like `BTreeMap` / `VaultEngine` must be rejected during `check`
    // rather than leaking into codegen and failing later in `rustc` with `cannot find type`.
    let unknown = unknown_type_names(&module);
    for name in unknown {
        module.diagnostics.push(LowerDiagnostic {
            code: ERR_E_TYP_UNKNOWN_TYPE,
            message: format!(
                "undeclared type `{name}`: the v2.4 type universe only includes built-in primitives (Unit/Never/Bool/Int/Float/Str/Duration/Decimal/TotalF64/List/Set/Map) and local `unit` declarations"
            ),
            span: Span::new(0, 0, 0, 0),
        });
    }
    module
}

/// Collects undeclared `Named` type names appearing in a module.
fn unknown_type_names(module: &HirModule) -> BTreeSet<String> {
    const BUILTIN: [&str; 10] = [
        "Unit", "Never", "Bool", "Int", "Float", "Str", "Duration", "Decimal", "List", "Set",
    ];
    let mut declared: BTreeSet<String> = BUILTIN.iter().map(|s| (*s).to_string()).collect();
    declared.insert("Map".to_string());
    declared.insert("Outcome".to_string());
    declared.insert("TotalF64".to_string());
    for item in &module.items {
        match item {
            HirItem::Unit(u) => {
                declared.insert(u.name.clone());
            }
            HirItem::Type(t) => {
                declared.insert(t.name.clone());
            }
            _ => {}
        }
    }
    let mut found: BTreeSet<String> = BTreeSet::new();
    let visit_ty = |ty: &HirType, found: &mut BTreeSet<String>| match ty {
        HirType::Named(name, args) => {
            if !declared.contains(name) {
                found.insert(name.clone());
            }
            for a in args {
                walk_ty(a, &declared, found, 1);
            }
        }
        HirType::List(t) | HirType::Set(t) => walk_ty(t, &declared, found, 1),
        HirType::Map(k, v) => {
            walk_ty(k, &declared, found, 1);
            walk_ty(v, &declared, found, 1);
        }
        _ => {}
    };
    for item in &module.items {
        match item {
            HirItem::Unit(u) => {
                for (_, ty) in &u.fields {
                    visit_ty(ty, &mut found);
                }
            }
            HirItem::Port(p) => {
                for (_, ty) in &p.params {
                    visit_ty(ty, &mut found);
                }
                visit_ty(&p.ret_ty, &mut found);
            }
            HirItem::Decide(d) => {
                for (_, ty) in &d.params {
                    visit_ty(ty, &mut found);
                }
                visit_ty(&d.ret_ty, &mut found);
            }
            HirItem::TopConst { ty, .. } => visit_ty(ty, &mut found),
            HirItem::Type(t) => {
                for (_, ty) in &t.fields {
                    visit_ty(ty, &mut found);
                }
                if let Some(target) = &t.alias_target {
                    visit_ty(target, &mut found);
                }
            }
            HirItem::Fn(f) => {
                for (_, ty) in &f.params {
                    visit_ty(ty, &mut found);
                }
                visit_ty(&f.ret_ty, &mut found);
            }
            HirItem::Invariant(_) => {}
        }
    }
    found
}

fn walk_ty(ty: &HirType, declared: &BTreeSet<String>, found: &mut BTreeSet<String>, depth: usize) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    match ty {
        HirType::Named(name, args) => {
            if !declared.contains(name) && !name.chars().all(|c| c.is_ascii_digit()) {
                found.insert(name.clone());
            }
            for a in args {
                walk_ty(a, declared, found, depth + 1);
            }
        }
        HirType::List(t) | HirType::Set(t) => walk_ty(t, declared, found, depth + 1),
        HirType::Map(k, v) => {
            walk_ty(k, declared, found, depth + 1);
            walk_ty(v, declared, found, depth + 1);
        }
        _ => {}
    }
}

pub(super) struct DirectLowerer {
    pub(super) fn_ret_types: BTreeMap<String, HirType>,
    pub(super) unit_fields: BTreeMap<String, BTreeMap<String, HirType>>,
    /// Declaration order of `unit` fields (used to bind positional arguments; cannot be inferred from `unit_fields` key order).
    pub(super) unit_field_order: BTreeMap<String, Vec<String>>,
    /// Explicit defaults for record fields, keyed by type and field name.
    pub(super) unit_field_defaults: BTreeMap<String, BTreeMap<String, HirExpr>>,
    /// User-defined immutable-receiver methods, keyed by `(owner type, method name)`.
    pub(super) type_methods: BTreeMap<(String, String), HirFnDecl>,
    /// Standalone dimensional unit declarations (`unit USD`, `unit Bps`) with zero struct fields.
    pub(super) dimensional_units: BTreeSet<String>,
    pub(super) inferred_field_hints: BTreeMap<String, HirType>,
    pub(super) declared_enums: Vec<(String, Vec<String>)>,
    pub(super) scopes: Vec<BTreeMap<String, HirType>>,
    pub(super) loop_depth: u32,
    pub(super) recursion_depth: usize,
    pub(super) diagnostics: Vec<LowerDiagnostic>,
}

impl DirectLowerer {
    pub(super) fn new() -> Self {
        let mut fn_ret_types = BTreeMap::new();
        // Built-in diverging primitives (returning `Never`, used in `check ... else { ... }`)
        for builtin_never in ["reject", "abort", "halt", "fail"] {
            fn_ret_types.insert(builtin_never.to_string(), HirType::Never);
        }
        Self {
            fn_ret_types,
            unit_fields: BTreeMap::new(),
            unit_field_order: BTreeMap::new(),
            unit_field_defaults: BTreeMap::new(),
            type_methods: BTreeMap::new(),
            dimensional_units: BTreeSet::new(),
            inferred_field_hints: BTreeMap::new(),
            declared_enums: Vec::new(),
            scopes: vec![BTreeMap::new()],
            loop_depth: 0,
            recursion_depth: 0,
            diagnostics: Vec::new(),
        }
    }

    pub(super) fn enter_recursion(&mut self, span: Span) -> Result<(), ()> {
        if self.recursion_depth >= MAX_RECURSION_DEPTH {
            self.diagnostics.push(LowerDiagnostic {
                code: ERR_E_LOW_RECURSION_LIMIT,
                message: format!(
                    "maximum lowering recursion depth ({MAX_RECURSION_DEPTH}) exceeded"
                ),
                span,
            });
            return Err(());
        }
        self.recursion_depth += 1;
        Ok(())
    }

    pub(super) fn leave_recursion(&mut self) {
        self.recursion_depth = self.recursion_depth.saturating_sub(1);
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(super) fn define_var(&mut self, name: String, ty: HirType) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, ty);
        }
    }

    pub(super) fn lookup_var(&self, name: &str) -> HirType {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return ty.clone();
            }
        }
        HirType::Unknown
    }

    /// Returns whether a name is bound (distinct from being bound with an unknown type).
    pub(super) fn is_bound(&self, name: &str) -> bool {
        self.scopes.iter().any(|scope| scope.contains_key(name))
    }

    pub(super) fn is_local_bound(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .skip(1)
            .any(|scope| scope.contains_key(name))
    }

    pub(super) fn is_total_f64_hir_ty(ty: &HirType) -> bool {
        matches!(ty, HirType::Named(name, args) if name == "TotalF64" && args.is_empty())
    }

    pub(super) fn total_f64_hir_ty() -> HirType {
        HirType::Named("TotalF64".to_string(), Vec::new())
    }

    /// Returns `true` strictly for syntactic decimal/float literals (or negated literals)
    /// eligible for compile-time bidirectional narrowing to `TotalF64`.
    /// Runtime `Decimal` identifiers and expressions always return `false`.
    pub(super) fn is_narrowable_hir_dec_literal(expr: &Expr) -> bool {
        match expr {
            Expr::Literal(Literal::Float(_), _) => true,
            Expr::Literal(Literal::Unit { unit, .. }, _) if unit == "d" => true,
            Expr::Unary {
                op: UnaryOp::Neg,
                expr: inner,
                ..
            } => match inner.as_ref() {
                Expr::Literal(Literal::Float(_), _) => true,
                Expr::Literal(Literal::Unit { unit, .. }, _) => unit == "d",
                _ => false,
            },
            _ => false,
        }
    }

    /// Lowers `expr` with an optional expected `HirType`: when `expected` is `TotalF64`
    /// and `expr` is a syntactic decimal literal, narrows its HIR type cleanly to `TotalF64`
    /// without allowing silent runtime `Decimal` variable coercion.
    pub(super) fn lower_expr_with_expected(
        &mut self,
        expr: &Expr,
        expected: Option<&HirType>,
    ) -> HirExpr {
        let mut lowered = self.lower_expr(expr);
        if expected.is_some_and(Self::is_total_f64_hir_ty)
            && Self::is_narrowable_hir_dec_literal(expr)
        {
            lowered.ty = Self::total_f64_hir_ty();
        }
        lowered
    }

    fn register_signatures(&mut self, items: &[CstItem]) {
        self.inferred_field_hints = super::program_lower::collect_module_field_hints(items);
        self.declared_enums = super::program_lower::collect_declared_enums(items);
        for item in items {
            match item {
                CstItem::Unit(u) => {
                    if u.fields.is_empty() {
                        self.dimensional_units.insert(u.name.clone());
                    }
                    let mut fields = BTreeMap::new();
                    for f in &u.fields {
                        let fty = if super::program_lower::is_omitted_cst_type(&f.ty) {
                            super::program_lower::infer_omitted_hir_type(
                                &f.name,
                                &self.inferred_field_hints,
                            )
                        } else {
                            Self::lower_type(&f.ty)
                        };
                        fields.insert(f.name.clone(), fty);
                    }
                    // Declaration order must be stored separately: `unit_fields` is a BTreeMap (sorted by name),
                    // whereas positional arguments in `Ctor(a, b)` bind by **declaration order**.
                    self.unit_field_order.insert(
                        u.name.clone(),
                        u.fields.iter().map(|f| f.name.clone()).collect(),
                    );
                    self.unit_fields.insert(u.name.clone(), fields);
                }
                CstItem::Port(p) => {
                    let ret = p
                        .ret_ty
                        .as_ref()
                        .map(Self::lower_type)
                        .unwrap_or(HirType::Unit);
                    self.fn_ret_types.insert(p.name.clone(), ret);
                }
                CstItem::Decide(d) => {
                    let ret = self.compute_decide_ret_ty(d, None);
                    self.fn_ret_types.insert(d.name.clone(), ret);
                }
                CstItem::Type(t) => {
                    if !t.fields.is_empty() {
                        let mut fields = BTreeMap::new();
                        let mut order = Vec::with_capacity(t.fields.len());
                        for (fname, fty) in &t.fields {
                            let resolved = if super::program_lower::is_omitted_type_str(fty) {
                                super::program_lower::infer_omitted_hir_type(
                                    fname,
                                    &self.inferred_field_hints,
                                )
                            } else {
                                parse_hir_type_str(fty)
                            };
                            fields.insert(fname.clone(), resolved);
                            order.push(fname.clone());
                        }
                        self.unit_field_order.insert(t.name.clone(), order);
                        self.unit_fields.insert(t.name.clone(), fields);
                    }
                }
                CstItem::Fn(f) => {
                    let (params, ret) = self.resolve_fn_signature(f);
                    self.fn_ret_types.insert(f.name.clone(), ret.clone());
                    if let Some(scope) = self.scopes.first_mut() {
                        scope.insert(
                            f.name.clone(),
                            HirType::Fn {
                                params: params.into_iter().map(|(_, ty)| ty).collect(),
                                ret: Box::new(ret),
                            },
                        );
                    }
                }
                CstItem::Invariant(_) | CstItem::TopBind(_) => {}
            }
        }

        // Methods are indexed after every type and top-level function has registered, so
        // method body and return-type inference is independent of source declaration order.
        for item in items {
            let CstItem::Type(ty) = item else {
                continue;
            };
            for method in &ty.methods {
                let (mut params, ret_ty) = self.resolve_fn_signature(method);
                let receiver_ty = HirType::Named(ty.name.clone(), Vec::new());
                match params.first() {
                    Some((name, declared_ty)) if name == "self" => {
                        if declared_ty != &receiver_ty {
                            self.diagnostics.push(LowerDiagnostic {
                                code: ERR_E_TYP_MISMATCH,
                                message: format!(
                                    "method `{}.{}` receiver must have type `{}`",
                                    ty.name, method.name, ty.name
                                ),
                                span: method.span,
                            });
                        }
                        params[0].1 = receiver_ty;
                    }
                    _ => params.insert(0, ("self".to_string(), receiver_ty)),
                }
                if params.iter().skip(1).any(|(name, _)| name == "self") {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_TYP_MISMATCH,
                        message: format!(
                            "method `{}.{}` may declare its receiver only as the first parameter",
                            ty.name, method.name
                        ),
                        span: method.span,
                    });
                }
                self.type_methods.insert(
                    (ty.name.clone(), method.name.clone()),
                    HirFnDecl {
                        name: method.name.clone(),
                        visibility: visibility_of(&method.name),
                        params,
                        ret_ty,
                        effects: method.effects.clone(),
                        body_src: method.body_src.clone(),
                    },
                );
            }
        }

        // Lower defaults only after every declaration has registered its function and type
        // signatures, so declaration order does not change whether a default can be checked.
        for item in items {
            let CstItem::Type(ty) = item else {
                continue;
            };
            if ty.field_defaults.is_empty() {
                continue;
            }
            let mut defaults = BTreeMap::new();
            for (field, expr) in &ty.field_defaults {
                if !ty.fields.iter().any(|(declared, _)| declared == field) {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_LOW_UNKNOWN_CTOR_FIELD,
                        message: format!(
                            "default refers to unknown field `{field}` in type `{}`",
                            ty.name
                        ),
                        span: expr.span(),
                    });
                    continue;
                }
                if defaults.contains_key(field) {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_SYN_DUP_FIELD,
                        message: format!(
                            "duplicate default for field `{field}` in type `{}`",
                            ty.name
                        ),
                        span: expr.span(),
                    });
                    continue;
                }
                defaults.insert(field.clone(), self.lower_expr(expr));
            }
            self.unit_field_defaults.insert(ty.name.clone(), defaults);
        }
    }

    fn resolve_fn_signature(
        &self,
        f: &crate::unified_cst::CstFnDecl,
    ) -> (Vec<(String, HirType)>, HirType) {
        let parsed_fallback = if f.body.stmts.is_empty() {
            super::program_lower::parse_fn_body_block_fallback(&f.body_src)
        } else {
            None
        };
        let body_cst_ref = if !f.body.stmts.is_empty() {
            Some(&f.body)
        } else {
            parsed_fallback.as_ref()
        };
        let param_hints = body_cst_ref
            .map(|blk| {
                super::program_lower::infer_block_param_hints(blk, None, &self.inferred_field_hints)
            })
            .unwrap_or_else(|| self.inferred_field_hints.clone());

        let mut param_env = self.inferred_field_hints.clone();
        let mut params = Vec::with_capacity(f.params.len());
        for (pname, pty) in &f.params {
            let resolved = if super::program_lower::is_omitted_type_str(pty) {
                super::program_lower::infer_omitted_hir_type(pname, &param_hints)
            } else {
                parse_hir_type_str(pty)
            };
            param_env.insert(pname.clone(), resolved.clone());
            params.push((pname.clone(), resolved));
        }

        let has_check_variant = body_cst_ref
            .is_some_and(|blk| super::program_lower::block_has_check_else_variant(blk, 0));
        let explicit_ret = match f.ret_type.as_deref() {
            Some(rt) if !super::program_lower::is_omitted_type_str(rt) => {
                Some(parse_hir_type_str(rt))
            }
            _ => None,
        };
        let ret_ty = if has_check_variant {
            match explicit_ret {
                Some(existing) if super::program_lower::is_outcome_hir_type(&existing) => existing,
                other => {
                    let ok_ty = other.unwrap_or_else(|| {
                        body_cst_ref
                            .map(|blk| {
                                super::program_lower::infer_cst_block_tail_hir_type(blk, &param_env)
                            })
                            .unwrap_or(HirType::Unit)
                    });
                    let err_ty = body_cst_ref
                        .map(|blk| {
                            super::program_lower::resolve_check_error_hir_type(
                                blk,
                                &self.declared_enums,
                            )
                        })
                        .unwrap_or(HirType::Str);
                    HirType::Named("Outcome".to_string(), vec![ok_ty, err_ty])
                }
            }
        } else if let Some(rt) = f.ret_type.as_deref() {
            if super::program_lower::is_omitted_type_str(rt) {
                body_cst_ref
                    .map(|blk| super::program_lower::infer_cst_block_tail_hir_type(blk, &param_env))
                    .unwrap_or(HirType::Int)
            } else {
                parse_hir_type_str(rt)
            }
        } else {
            HirType::Unit
        };

        (params, ret_ty)
    }

    fn compute_decide_ret_ty(&self, d: &DecideDecl, body_ty: Option<&HirType>) -> HirType {
        let has_check_variant = super::program_lower::block_has_check_else_variant(&d.body, 0);
        let explicit_ret = match &d.ret_ty {
            Some(rt) if !super::program_lower::is_omitted_cst_type(rt) => {
                Some(Self::lower_type(rt))
            }
            _ => None,
        };
        if has_check_variant {
            match explicit_ret {
                Some(existing) if super::program_lower::is_outcome_hir_type(&existing) => existing,
                other => {
                    let ok_ty = other.unwrap_or_else(|| {
                        if let Some(bt) = body_ty
                            && !bt.is_never()
                            && *bt != HirType::Unknown
                        {
                            bt.clone()
                        } else {
                            super::program_lower::infer_cst_block_tail_hir_type(
                                &d.body,
                                &self.inferred_field_hints,
                            )
                        }
                    });
                    let err_ty = super::program_lower::resolve_check_error_hir_type(
                        &d.body,
                        &self.declared_enums,
                    );
                    HirType::Named("Outcome".to_string(), vec![ok_ty, err_ty])
                }
            }
        } else if let Some(rt) = &d.ret_ty {
            if super::program_lower::is_omitted_cst_type(rt) {
                if let Some(bt) = body_ty
                    && !bt.is_never()
                    && *bt != HirType::Unknown
                {
                    bt.clone()
                } else {
                    super::program_lower::infer_cst_block_tail_hir_type(
                        &d.body,
                        &self.inferred_field_hints,
                    )
                }
            } else {
                Self::lower_type(rt)
            }
        } else {
            HirType::Unit
        }
    }

    fn is_already_outcome_hir_expr(expr: &HirExpr) -> bool {
        if expr.ty.is_never() || super::program_lower::is_outcome_hir_type(&expr.ty) {
            return true;
        }
        match &expr.kind {
            HirExprKind::Call { callee, .. } => matches!(
                callee.as_str(),
                "Ok" | "Outcome::Ok" | "Fail" | "Outcome::Fail"
            ),
            HirExprKind::Construct { type_name, .. } => matches!(
                type_name.as_str(),
                "Ok" | "Outcome::Ok" | "Fail" | "Outcome::Fail" | ".Ok" | ".Fail"
            ),
            _ => false,
        }
    }

    fn lift_hir_block_tail_to_outcome(block: &mut HirBlock, outcome_ty: &HirType) {
        let should_lift = matches!(
            block.stmts.last(),
            Some(HirStmt::Expr(expr)) if !Self::is_already_outcome_hir_expr(expr)
        );
        if should_lift && let Some(HirStmt::Expr(tail_expr)) = block.stmts.pop() {
            block.stmts.push(HirStmt::Expr(HirExpr {
                kind: HirExprKind::Call {
                    callee: "Outcome::Ok".to_string(),
                    args: vec![(None, tail_expr)],
                },
                ty: outcome_ty.clone(),
            }));
            block.ty = outcome_ty.clone();
        }
    }

    pub(super) fn lower_type(ty: &CstType) -> HirType {
        Self::lower_type_depth(ty, 0)
    }

    fn lower_type_depth(ty: &CstType, depth: usize) -> HirType {
        if depth >= MAX_RECURSION_DEPTH {
            return HirType::Unknown;
        }
        match ty {
            CstType::Unit(_) => HirType::Unit,
            CstType::List { elem, .. } => {
                HirType::List(Box::new(Self::lower_type_depth(elem, depth + 1)))
            }
            CstType::Map { key, val, .. } => HirType::Map(
                Box::new(Self::lower_type_depth(key, depth + 1)),
                Box::new(Self::lower_type_depth(val, depth + 1)),
            ),
            CstType::Fn { params, ret, .. } => {
                let lowered_params = params
                    .iter()
                    .map(|param| Self::lower_type_depth(param, depth + 1))
                    .collect();
                let lowered_ret = Self::lower_type_depth(ret, depth + 1);
                HirType::Fn {
                    params: lowered_params,
                    ret: Box::new(lowered_ret),
                }
            }
            CstType::Named { name, args, .. } => match name.as_str() {
                "_" | "Inferred" if args.is_empty() => HirType::Unknown,
                "Unit" => HirType::Unit,
                "Never" => HirType::Never,
                "Bool" => HirType::Bool,
                "Int" => HirType::Int,
                "Float" => HirType::Float,
                "Str" => HirType::Str,
                "Duration" => HirType::Duration,
                "Decimal" => match args.as_slice() {
                    [] => HirType::Decimal {
                        unit: "d".to_string(),
                        scale: 0,
                    },
                    [
                        CstType::Named {
                            name: a0,
                            args: inner,
                            ..
                        },
                    ] if inner.is_empty() => {
                        if let Ok(scale) = a0.parse::<u8>() {
                            HirType::Decimal {
                                unit: "d".to_string(),
                                scale,
                            }
                        } else {
                            HirType::Decimal {
                                unit: a0.clone(),
                                scale: 0,
                            }
                        }
                    }
                    [
                        CstType::Named {
                            name: unit_name,
                            args: u_inner,
                            ..
                        },
                        CstType::Named {
                            name: scale_str,
                            args: s_inner,
                            ..
                        },
                    ] if u_inner.is_empty() && s_inner.is_empty() => {
                        let scale = scale_str.parse::<u8>().unwrap_or(0);
                        HirType::Decimal {
                            unit: unit_name.clone(),
                            scale,
                        }
                    }
                    _ => HirType::Decimal {
                        unit: "d".to_string(),
                        scale: 0,
                    },
                },
                "List" if args.len() == 1 => {
                    HirType::List(Box::new(Self::lower_type_depth(&args[0], depth + 1)))
                }
                "Set" if args.len() == 1 => {
                    HirType::Set(Box::new(Self::lower_type_depth(&args[0], depth + 1)))
                }
                "Map" if args.len() == 2 => HirType::Map(
                    Box::new(Self::lower_type_depth(&args[0], depth + 1)),
                    Box::new(Self::lower_type_depth(&args[1], depth + 1)),
                ),
                _ => HirType::Named(
                    name.clone(),
                    args.iter()
                        .map(|a| Self::lower_type_depth(a, depth + 1))
                        .collect(),
                ),
            },
        }
    }

    fn lower_item(&mut self, item: &CstItem) -> HirItem {
        match item {
            CstItem::Unit(u) => HirItem::Unit(self.lower_unit(u)),
            CstItem::Port(p) => HirItem::Port(self.lower_port(p)),
            CstItem::Decide(d) => HirItem::Decide(self.lower_decide(d)),
            CstItem::Invariant(inv) => HirItem::Invariant(self.lower_invariant(inv)),
            CstItem::TopBind(b) => {
                let value = self.lower_expr(&b.value);
                let ty = value.ty.clone();
                let name = match &b.pattern {
                    Pattern::Ident(n, _) => {
                        self.define_var(n.clone(), ty.clone());
                        n.clone()
                    }
                    _ => "_".to_string(),
                };
                HirItem::TopConst { name, ty, value }
            }
            CstItem::Type(t) => {
                let fields: Vec<(String, HirType)> = t
                    .fields
                    .iter()
                    .map(|(fname, fty)| {
                        let resolved = if super::program_lower::is_omitted_type_str(fty) {
                            super::program_lower::infer_omitted_hir_type(
                                fname,
                                &self.inferred_field_hints,
                            )
                        } else {
                            parse_hir_type_str(fty)
                        };
                        (fname.clone(), resolved)
                    })
                    .collect();
                let field_defaults = self
                    .unit_field_defaults
                    .get(&t.name)
                    .map(|defaults| {
                        defaults
                            .iter()
                            .map(|(name, value)| (name.clone(), value.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let methods = t
                    .methods
                    .iter()
                    .filter_map(|method| {
                        self.type_methods
                            .get(&(t.name.clone(), method.name.clone()))
                            .cloned()
                    })
                    .collect();
                let invariants = t
                    .invariants
                    .iter()
                    .map(|invariant| {
                        self.push_scope();
                        let type_ty = HirType::Named(t.name.clone(), Vec::new());
                        if invariant.kind == InvariantKind::Keep {
                            self.define_var("old".to_string(), type_ty.clone());
                            self.define_var("new".to_string(), type_ty);
                        } else {
                            self.define_var("self".to_string(), type_ty);
                            for (field, field_ty) in &fields {
                                self.define_var(field.clone(), field_ty.clone());
                            }
                        }
                        let mut predicate = self.lower_expr(&invariant.predicate);
                        if invariant.kind != InvariantKind::Keep {
                            for (field, _) in &fields {
                                super::rust0_emit::rename_expr(
                                    &mut predicate,
                                    field,
                                    &format!("_gift_field_{field}"),
                                );
                            }
                        }
                        let proof_body = invariant
                            .proof_body
                            .as_ref()
                            .map(|body| self.lower_block(body));
                        self.pop_scope();
                        HirTypeInvariant {
                            kind: invariant.kind,
                            predicate,
                            proof_by: invariant.proof_by.clone(),
                            proof_body,
                        }
                    })
                    .collect();
                HirItem::Type(HirTypeDecl {
                    name: t.name.clone(),
                    visibility: visibility_of(&t.name),
                    fields,
                    field_defaults,
                    variants: t.variants.clone(),
                    methods,
                    invariants,
                    alias_target: t.alias_target.as_deref().map(parse_hir_type_str),
                    refinement: t.refinement.clone(),
                })
            }
            CstItem::Fn(f) => {
                let (params, ret_ty) = self.resolve_fn_signature(f);
                HirItem::Fn(HirFnDecl {
                    name: f.name.clone(),
                    visibility: visibility_of(&f.name),
                    params,
                    ret_ty,
                    effects: f.effects.clone(),
                    body_src: f.body_src.clone(),
                })
            }
        }
    }

    fn lower_unit(&self, u: &UnitDecl) -> HirUnit {
        HirUnit {
            name: u.name.clone(),
            visibility: u.visibility,
            fields: u
                .fields
                .iter()
                .map(|f| {
                    let fty = if super::program_lower::is_omitted_cst_type(&f.ty) {
                        super::program_lower::infer_omitted_hir_type(
                            &f.name,
                            &self.inferred_field_hints,
                        )
                    } else {
                        Self::lower_type(&f.ty)
                    };
                    (f.name.clone(), fty)
                })
                .collect(),
        }
    }

    fn lower_port(&mut self, p: &PortDecl) -> HirPort {
        if let Some(first_method) = p.methods.first() {
            return HirPort {
                name: p.name.clone(),
                visibility: p.visibility,
                params: first_method
                    .params
                    .iter()
                    .map(|param| (param.name.clone(), Self::lower_type(&param.ty)))
                    .collect(),
                ret_ty: first_method
                    .ret_ty
                    .as_ref()
                    .map(Self::lower_type)
                    .unwrap_or(HirType::Unit),
                within: first_method
                    .within
                    .as_ref()
                    .or(p.within.as_ref())
                    .map(|e| self.lower_expr(e)),
            };
        }
        HirPort {
            name: p.name.clone(),
            visibility: p.visibility,
            params: p
                .params
                .iter()
                .map(|param| (param.name.clone(), Self::lower_type(&param.ty)))
                .collect(),
            ret_ty: p
                .ret_ty
                .as_ref()
                .map(Self::lower_type)
                .unwrap_or(HirType::Unit),
            within: p.within.as_ref().map(|e| self.lower_expr(e)),
        }
    }

    pub(super) fn lower_decide(&mut self, d: &DecideDecl) -> HirDecide {
        self.push_scope();
        let has_omitted_param = d
            .params
            .iter()
            .any(|p| super::program_lower::is_omitted_cst_type(&p.ty));
        let param_hints = if has_omitted_param {
            super::program_lower::infer_block_param_hints(
                &d.body,
                d.within.as_ref(),
                &self.inferred_field_hints,
            )
        } else {
            BTreeMap::new()
        };
        let params: Vec<(String, HirType)> = d
            .params
            .iter()
            .map(|p| {
                let ty = if super::program_lower::is_omitted_cst_type(&p.ty) {
                    super::program_lower::infer_omitted_hir_type(&p.name, &param_hints)
                } else {
                    Self::lower_type(&p.ty)
                };
                self.define_var(p.name.clone(), ty.clone());
                (p.name.clone(), ty)
            })
            .collect();
        let within = d.within.as_ref().map(|e| self.lower_expr(e));
        let mut body = self.lower_block(&d.body);
        self.pop_scope();
        let ret_ty = self.compute_decide_ret_ty(d, Some(&body.ty));
        if Self::is_total_f64_hir_ty(&ret_ty)
            && let Some(Stmt::Expr(tail_cst)) = d.body.stmts.last()
            && Self::is_narrowable_hir_dec_literal(tail_cst)
            && let Some(HirStmt::Expr(tail_hir)) = body.stmts.last_mut()
        {
            tail_hir.ty = Self::total_f64_hir_ty();
            body.ty = Self::total_f64_hir_ty();
        }
        if super::program_lower::block_has_check_else_variant(&d.body, 0) {
            Self::lift_hir_block_tail_to_outcome(&mut body, &ret_ty);
        }
        HirDecide {
            name: d.name.clone(),
            visibility: d.visibility,
            params,
            ret_ty,
            within,
            round_mode: d.round_mode.clone(),
            body,
        }
    }

    fn lower_invariant(&mut self, inv: &InvariantDecl) -> HirInvariant {
        let body = self.lower_block(&inv.body);
        HirInvariant {
            kind: inv.kind,
            name: inv.name.clone(),
            body,
        }
    }

    fn lower_block(&mut self, block: &Block) -> HirBlock {
        if self.enter_recursion(block.span).is_err() {
            return HirBlock {
                stmts: Vec::new(),
                ty: HirType::Unknown,
            };
        }
        let out = self.lower_block_inner(block);
        self.leave_recursion();
        out
    }

    fn lower_block_inner(&mut self, block: &Block) -> HirBlock {
        self.push_scope();
        let mut stmts = Vec::with_capacity(block.stmts.len());
        let mut block_ty = HirType::Unit;
        let mut diverged = false;

        for (idx, stmt) in block.stmts.iter().enumerate() {
            let (hir_stmt, stmt_ty) = self.lower_stmt(stmt);
            if stmt_ty.is_never() {
                diverged = true;
            }
            if idx + 1 == block.stmts.len() {
                block_ty = if diverged { HirType::Never } else { stmt_ty };
            }
            stmts.push(hir_stmt);
        }

        if diverged {
            block_ty = HirType::Never;
        }
        self.pop_scope();
        HirBlock {
            stmts,
            ty: block_ty,
        }
    }

    fn lower_stmt(&mut self, stmt: &Stmt) -> (HirStmt, HirType) {
        match stmt {
            Stmt::Bind(BindStmt { pattern, value, .. }) => {
                let hir_val = self.lower_expr(value);
                // The sole type source is the RHS expression: the language has no local type annotations.
                let resolved_ty = hir_val.ty.clone();
                // Empty collection literals carry no element-type evidence on their own, so Rust's
                // `BTreeMap::new()` / `BTreeSet::from([])` would fail with `E0282`.
                // Reject this ambiguity during `check` instead of deferring failure to `rustc` during `build`.
                let is_empty_collection_literal = matches!(
                    &hir_val.kind,
                    HirExprKind::MapLit(v) if v.is_empty()
                ) || matches!(&hir_val.kind, HirExprKind::SetLit(v) if v.is_empty())
                    || matches!(&hir_val.kind, HirExprKind::ListLit(v) if v.is_empty());
                if is_empty_collection_literal && resolved_ty.has_unknown() {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_LOW_AMBIGUOUS_EMPTY_COLLECTION,
                        message: "empty collection literal `[:]`/`Set([])`/`[]` lacks type evidence and has no inferring use site: pass it to a typed position (argument, field initializer, or return) or remove the unused binding"
                            .to_string(),
                        span: value.span(),
                    });
                }
                let hir_pat = self.lower_pattern(pattern, &resolved_ty);
                (
                    HirStmt::Bind {
                        pattern: hir_pat,
                        ty: resolved_ty,
                        value: hir_val,
                    },
                    HirType::Unit,
                )
            }
            Stmt::Check {
                cond,
                within,
                else_block,
                span,
                ..
            } => {
                let hir_cond = self.lower_expr(cond);
                let hir_within = within.as_ref().map(|e| self.lower_expr(e));
                let hir_else = if let Some((variant_name, variant_args)) =
                    extract_leading_dot_check_variant(else_block)
                {
                    // ADR-074: `check cond else .Variant(...)` automatically desugars to a diverging
                    // `when !cond { return Outcome::Fail(.Variant(...)) }`.
                    let lowered_args = self.lower_args(variant_args);
                    let variant_hir = HirExpr {
                        kind: HirExprKind::Construct {
                            type_name: variant_name.to_string(),
                            fields: lowered_args,
                        },
                        ty: HirType::Named(variant_name.to_string(), Vec::new()),
                    };
                    let fail_call = HirExpr {
                        kind: HirExprKind::Call {
                            callee: "Outcome::Fail".to_string(),
                            args: vec![(None, variant_hir)],
                        },
                        ty: HirType::Never,
                    };
                    HirBlock {
                        stmts: vec![HirStmt::Expr(fail_call)],
                        ty: HirType::Never,
                    }
                } else {
                    let block = self.lower_block(else_block);
                    // Enforce: `check cond else { e : Never }`
                    if !block.ty.is_never() {
                        self.diagnostics.push(LowerDiagnostic {
                            code: ERR_E_TYP_GUARD_MUST_BE_NEVER,
                            message: format!(
                                "the `else` branch of `check ... else {{ ... }}` must diverge to `Never`, found `{}`",
                                block.ty.to_rust0()
                            ),
                            span: *span,
                        });
                    }
                    block
                };
                (
                    HirStmt::Check {
                        cond: hir_cond,
                        within: hir_within,
                        else_block: hir_else,
                    },
                    HirType::Unit,
                )
            }
            Stmt::For {
                var,
                iter,
                step,
                within,
                body,
                ..
            } => {
                let hir_iter = self.lower_expr(iter);
                let hir_step = step.as_ref().map(|e| self.lower_expr(e));
                let hir_bound = within.as_ref().map(|e| self.lower_expr(e));
                let elem_ty = match &hir_iter.ty {
                    HirType::List(t) | HirType::Set(t) => (**t).clone(),
                    HirType::Int => HirType::Int,
                    _ => HirType::Unknown,
                };
                self.push_scope();
                if var.starts_with('(') && var.ends_with(')') {
                    for part in var[1..var.len() - 1].split(',') {
                        let ident = part.trim().trim_matches(|c| c == '(' || c == ')');
                        if !ident.is_empty() && ident != "_" {
                            self.define_var(ident.to_string(), HirType::Unknown);
                        }
                    }
                } else {
                    self.define_var(var.clone(), elem_ty);
                }
                self.loop_depth += 1;
                let hir_body = self.lower_block(body);
                self.loop_depth -= 1;
                self.pop_scope();
                (
                    HirStmt::BoundedFor {
                        var: var.clone(),
                        iter: hir_iter,
                        step: hir_step,
                        fuel_bound: hir_bound,
                        body: hir_body,
                    },
                    HirType::Unit,
                )
            }
            Stmt::When(w) => {
                let expr = self.lower_when(w);
                let ty = expr.ty.clone();
                (HirStmt::Expr(expr), ty)
            }
            Stmt::Match(m) => {
                let expr = self.lower_match_checked(m);
                let ty = expr.ty.clone();
                (HirStmt::Expr(expr), ty)
            }
            Stmt::StateTransition {
                target, op, value, ..
            } => {
                let hir_target = self.lower_expr(target);
                let hir_value = self.lower_expr_with_expected(value, Some(&hir_target.ty));
                (
                    HirStmt::StateTransition {
                        target: hir_target,
                        op: *op,
                        value: hir_value,
                    },
                    HirType::Unit,
                )
            }
            Stmt::Expr(e) => {
                let hir_e = self.lower_expr(e);
                let ty = hir_e.ty.clone();
                (HirStmt::Expr(hir_e), ty)
            }
        }
    }

    pub(super) fn lower_when(&mut self, w: &WhenExpr) -> HirExpr {
        if self.enter_recursion(w.span).is_err() {
            return HirExpr {
                kind: HirExprKind::Wildcard,
                ty: HirType::Unknown,
            };
        }
        let out = self.lower_when_inner(w);
        self.leave_recursion();
        out
    }

    fn lower_when_inner(&mut self, w: &WhenExpr) -> HirExpr {
        let cond = self.lower_expr(&w.cond);
        let then_block = self.lower_block(&w.then_block);
        let (else_block, ty) = match &w.else_branch {
            None => {
                // `else`-less `when` must evaluate to `Unit` (or diverge as `Never`)
                if then_block.ty != HirType::Unit && !then_block.ty.is_never() {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_TYP_WHEN_MISSING_ELSE,
                        message: format!(
                            "a `when` body without an `else` branch must have type `Unit`, found `{}`",
                            then_block.ty.to_rust0()
                        ),
                        span: w.span,
                    });
                }
                (None, HirType::Unit)
            }
            Some(branch) => {
                let eb = match branch.as_ref() {
                    ElseBranch::ElseBlock(b) => self.lower_block(b),
                    ElseBranch::ElseWhen(nested) => {
                        let nested_expr = self.lower_when(nested);
                        let nested_ty = nested_expr.ty.clone();
                        HirBlock {
                            stmts: vec![HirStmt::Expr(nested_expr)],
                            ty: nested_ty,
                        }
                    }
                };
                let unified = then_block.ty.unify(&eb.ty);
                (Some(eb), unified)
            }
        };
        HirExpr {
            kind: HirExprKind::When {
                cond: Box::new(cond),
                then_block,
                else_block,
            },
            ty,
        }
    }

    /// Lowers `match` expressions with exhaustiveness checking.
    ///
    /// `Str` is an **open type**: no finite set of literal arms can exhaust it, so an explicit
    /// catch-all arm (`_` or a binding variable) is required during lowering rather than deferring
    /// `non-exhaustive patterns` to the Rust backend.
    pub(super) fn lower_match_checked(&mut self, m: &MatchExpr) -> HirExpr {
        let expr = self.lower_match(m);
        let HirExprKind::Match { scrutinee, arms } = &expr.kind else {
            return expr;
        };
        let open = matches!(scrutinee.ty, HirType::Str);
        let has_catch_all = arms
            .iter()
            .any(|arm| matches!(arm.pattern, HirPattern::Wildcard | HirPattern::Ident(_)));
        if open && !has_catch_all {
            self.diagnostics.push(LowerDiagnostic {
                code: ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
                message: "`match` scrutinee has open type `Str` and requires an explicit catch-all arm `_ => { .. }`"
                    .to_string(),
                span: m.span,
            });
        }
        expr
    }

    fn lower_match(&mut self, m: &MatchExpr) -> HirExpr {
        if self.enter_recursion(m.span).is_err() {
            return HirExpr {
                kind: HirExprKind::Wildcard,
                ty: HirType::Unknown,
            };
        }
        let out = self.lower_match_inner(m);
        self.leave_recursion();
        out
    }

    fn lower_match_inner(&mut self, m: &MatchExpr) -> HirExpr {
        let scrutinee = self.lower_expr(&m.scrutinee);
        let mut arms = Vec::with_capacity(m.arms.len());
        let mut result_ty = HirType::Never;

        for arm in &m.arms {
            self.push_scope();
            let pat = self.lower_pattern(&arm.pattern, &scrutinee.ty);
            let body = match &arm.body {
                MatchArmBody::Block(b) => self.lower_block(b),
                MatchArmBody::Expr(e) => {
                    let he = self.lower_expr(e);
                    let ty = he.ty.clone();
                    HirBlock {
                        stmts: vec![HirStmt::Expr(he)],
                        ty,
                    }
                }
            };
            self.pop_scope();
            result_ty = result_ty.unify(&body.ty);
            arms.push(HirMatchArm { pattern: pat, body });
        }

        if arms.is_empty() {
            result_ty = HirType::Unit;
        }

        HirExpr {
            kind: HirExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            ty: result_ty,
        }
    }

    fn lower_pattern(&mut self, pat: &Pattern, expected_ty: &HirType) -> HirPattern {
        if self.enter_recursion(Span::new(0, 0, 0, 0)).is_err() {
            return HirPattern::Wildcard;
        }
        let out = self.lower_pattern_inner(pat, expected_ty);
        self.leave_recursion();
        out
    }

    fn lower_pattern_inner(&mut self, pat: &Pattern, expected_ty: &HirType) -> HirPattern {
        match pat {
            Pattern::Wildcard(_) => HirPattern::Wildcard,
            Pattern::Literal(l, _) => HirPattern::Literal(l.clone()),
            Pattern::Ident(name, _) => {
                self.define_var(name.clone(), expected_ty.clone());
                HirPattern::Ident(name.clone())
            }
            Pattern::Construct { name, fields, .. } => {
                let lowered = fields
                    .iter()
                    .map(|f| {
                        let fty = self
                            .unit_fields
                            .get(name)
                            .and_then(|m| m.get(&f.name))
                            .cloned()
                            .unwrap_or(HirType::Unknown);
                        let sub = match &f.binding {
                            Some(p) => Some(self.lower_pattern(p, &fty)),
                            None => {
                                self.define_var(f.name.clone(), fty);
                                None
                            }
                        };
                        (f.name.clone(), sub)
                    })
                    .collect();
                HirPattern::Construct {
                    name: name.clone(),
                    fields: lowered,
                }
            }
        }
    }
}
