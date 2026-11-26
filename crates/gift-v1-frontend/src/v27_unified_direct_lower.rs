// @spec(SPEC-M4)
#![forbid(unsafe_code)]


//! Gift v2.4+ CST -> HIR / Rust-0 IR 直接降级器（ADR-063 / ADR-064）。
//!
//! 核心静态降级不变量：
//! 1. `check cond else { e : Never }`：强制校验 `else` 分支类型为 `HirType::Never`；
//! 2. `for` 有界循环：维护循环深度、校验 `break`/`continue` (`Never`) 作用域并保留 `within` 燃料界；
//! 3. 无 `else` 的 `when`：仅允许 `Unit` / `Never` 分支体，并降级为 `Unit` 类型；
//! 4. 唯一状态跃迁运算符 `<-`/`+=`/`-=` 显式降级为 `HirStmt::StateTransition`，零可变接收者方法；
//! 5. 保留 FE-04 模块私有可见性（`_helper` -> `pub(crate)`）并输出确定性 Rust-0 源码。


use std::collections::BTreeMap;
use std::fmt::Write as _;


use crate::v27_unified_cst::{
    BinaryOp, BindStmt, Block, CallArg, CstItem, CstProgram, CstType, DecideDecl, ElseBranch, Expr,
    InvariantDecl, InvariantKind, Literal, MatchArmBody, MatchExpr, Pattern, PortDecl, Stmt,
    TransitionOp, UnaryOp, UnitDecl, WhenExpr,
};
use crate::v27_unified_lexer::{Span, Visibility};


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowerDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirType {
    Unit,
    Never,
    Bool,
    Int,
    Float,
    Str,
    Duration,
    List(Box<HirType>),
    Set(Box<HirType>),
    Map(Box<HirType>, Box<HirType>),
    Named(String, Vec<HirType>),
    Unknown,
}


impl HirType {
    pub fn is_never(&self) -> bool {
        matches!(self, Self::Never)
    }


    pub fn unify(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Never, t) | (t, Self::Never) => t.clone(),
            (Self::Unknown, t) | (t, Self::Unknown) => t.clone(),
            (a, b) if a == b => a.clone(),
            _ => Self::Unknown,
        }
    }


    pub fn to_rust0(&self) -> String {
        match self {
            Self::Unit => "()".to_string(),
            Self::Never => "!".to_string(),
            Self::Bool => "bool".to_string(),
            Self::Int => "i64".to_string(),
            Self::Float => "f64".to_string(),
            Self::Str => "String".to_string(),
            Self::Duration => "u64".to_string(),
            Self::List(t) => format!("Vec<{}>", t.to_rust0()),
            Self::Set(t) => format!("std::collections::BTreeSet<{}>", t.to_rust0()),
            Self::Map(k, v) => format!(
                "std::collections::BTreeMap<{}, {}>",
                k.to_rust0(),
                v.to_rust0()
            ),
            Self::Named(n, args) if args.is_empty() => n.clone(),
            Self::Named(n, args) => {
                let inner: Vec<String> = args.iter().map(Self::to_rust0).collect();
                format!("{}<{}>", n, inner.join(", "))
            }
            Self::Unknown => "_".to_string(),
        }
    }
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirModule {
    pub items: Vec<HirItem>,
    pub diagnostics: Vec<LowerDiagnostic>,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirItem {
    Unit(HirUnit),
    Port(HirPort),
    Decide(HirDecide),
    Invariant(HirInvariant),
    TopConst {
        name: String,
        ty: HirType,
        value: HirExpr,
    },
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirUnit {
    pub name: String,
    pub visibility: Visibility,
    pub fields: Vec<(String, HirType)>,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirPort {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<(String, HirType)>,
    pub ret_ty: HirType,
    pub within: Option<HirExpr>,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirDecide {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<(String, HirType)>,
    pub ret_ty: HirType,
    pub within: Option<HirExpr>,
    pub round_mode: Option<String>,
    pub body: HirBlock,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirInvariant {
    pub kind: InvariantKind,
    pub name: String,
    pub body: HirBlock,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirBlock {
    pub stmts: Vec<HirStmt>,
    pub ty: HirType,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirStmt {
    Bind {
        pattern: HirPattern,
        ty: HirType,
        value: HirExpr,
    },
    Check {
        cond: HirExpr,
        within: Option<HirExpr>,
        else_block: HirBlock,
    },
    BoundedFor {
        var: String,
        iter: HirExpr,
        step: Option<HirExpr>,
        fuel_bound: Option<HirExpr>,
        body: HirBlock,
    },
    StateTransition {
        target: HirExpr,
        op: TransitionOp,
        value: HirExpr,
    },
    Expr(HirExpr),
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirExpr {
    pub kind: HirExprKind,
    pub ty: HirType,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirExprKind {
    Literal(Literal),
    Wildcard,
    Var(String),
    Break,
    Continue,
    Unary {
        op: UnaryOp,
        expr: Box<HirExpr>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<HirExpr>,
        rhs: Box<HirExpr>,
    },
    Call {
        callee: String,
        args: Vec<(Option<String>, HirExpr)>,
    },
    Construct {
        type_name: String,
        fields: Vec<(Option<String>, HirExpr)>,
    },
    /// 零可变接收者方法：始终以不可变借用 `&receiver` 降级。
    PureMethodCall {
        receiver: Box<HirExpr>,
        method: String,
        args: Vec<(Option<String>, HirExpr)>,
    },
    FieldAccess {
        receiver: Box<HirExpr>,
        field: String,
    },
    Index {
        target: Box<HirExpr>,
        index: Box<HirExpr>,
    },
    ListLit(Vec<HirExpr>),
    MapLit(Vec<(HirExpr, HirExpr)>),
    SetLit(Vec<HirExpr>),
    When {
        cond: Box<HirExpr>,
        then_block: HirBlock,
        else_block: Option<HirBlock>,
    },
    Match {
        scrutinee: Box<HirExpr>,
        arms: Vec<HirMatchArm>,
    },
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirMatchArm {
    pub pattern: HirPattern,
    pub body: HirBlock,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirPattern {
    Wildcard,
    Literal(Literal),
    Ident(String),
    Construct {
        name: String,
        fields: Vec<(String, Option<HirPattern>)>,
    },
}


/// 将 Gift v2.4+ CST 直接降级为 HIR。
pub fn lower_program(program: &CstProgram) -> HirModule {
    let mut lowerer = DirectLowerer::new();
    lowerer.register_signatures(&program.items);
    let mut items = Vec::with_capacity(program.items.len());
    for item in &program.items {
        items.push(lowerer.lower_item(item));
    }
    HirModule {
        items,
        diagnostics: lowerer.diagnostics,
    }
}


struct DirectLowerer {
    fn_ret_types: BTreeMap<String, HirType>,
    unit_fields: BTreeMap<String, BTreeMap<String, HirType>>,
    scopes: Vec<BTreeMap<String, HirType>>,
    loop_depth: u32,
    diagnostics: Vec<LowerDiagnostic>,
}


impl DirectLowerer {
    fn new() -> Self {
        let mut fn_ret_types = BTreeMap::new();
        // 内建发散原语（返回 Never，用于 check ... else { ... }）
        for builtin_never in ["reject", "abort", "halt", "fail"] {
            fn_ret_types.insert(builtin_never.to_string(), HirType::Never);
        }
        Self {
            fn_ret_types,
            unit_fields: BTreeMap::new(),
            scopes: vec![BTreeMap::new()],
            loop_depth: 0,
            diagnostics: Vec::new(),
        }
    }


    fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
    }


    fn pop_scope(&mut self) {
        self.scopes.pop();
    }


    fn define_var(&mut self, name: String, ty: HirType) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, ty);
        }
    }


    fn lookup_var(&self, name: &str) -> HirType {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return ty.clone();
            }
        }
        HirType::Unknown
    }


    fn register_signatures(&mut self, items: &[CstItem]) {
        for item in items {
            match item {
                CstItem::Unit(u) => {
                    let mut fields = BTreeMap::new();
                    for f in &u.fields {
                        fields.insert(f.name.clone(), Self::lower_type(&f.ty));
                    }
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
                    let ret = d
                        .ret_ty
                        .as_ref()
                        .map(Self::lower_type)
                        .unwrap_or(HirType::Unit);
                    self.fn_ret_types.insert(d.name.clone(), ret);
                }
                CstItem::Invariant(_) | CstItem::TopBind(_) => {}
            }
        }
    }


    fn lower_type(ty: &CstType) -> HirType {
        match ty {
            CstType::Unit(_) => HirType::Unit,
            CstType::List { elem, .. } => HirType::List(Box::new(Self::lower_type(elem))),
            CstType::Map { key, val, .. } => HirType::Map(
                Box::new(Self::lower_type(key)),
                Box::new(Self::lower_type(val)),
            ),
            CstType::Named { name, args, .. } => match name.as_str() {
                "Unit" => HirType::Unit,
                "Never" => HirType::Never,
                "Bool" => HirType::Bool,
                "Int" => HirType::Int,
                "Float" => HirType::Float,
                "Str" => HirType::Str,
                "Duration" => HirType::Duration,
                "List" if args.len() == 1 => HirType::List(Box::new(Self::lower_type(&args[0]))),
                "Set" if args.len() == 1 => HirType::Set(Box::new(Self::lower_type(&args[0]))),
                "Map" if args.len() == 2 => HirType::Map(
                    Box::new(Self::lower_type(&args[0])),
                    Box::new(Self::lower_type(&args[1])),
                ),
                _ => HirType::Named(name.clone(), args.iter().map(Self::lower_type).collect()),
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
                let ty = b
                    .ty
                    .as_ref()
                    .map(Self::lower_type)
                    .unwrap_or_else(|| value.ty.clone());
                let name = match &b.pattern {
                    Pattern::Ident(n, _) => {
                        self.define_var(n.clone(), ty.clone());
                        n.clone()
                    }
                    _ => "_".to_string(),
                };
                HirItem::TopConst { name, ty, value }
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
                .map(|f| (f.name.clone(), Self::lower_type(&f.ty)))
                .collect(),
        }
    }


    fn lower_port(&mut self, p: &PortDecl) -> HirPort {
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


    fn lower_decide(&mut self, d: &DecideDecl) -> HirDecide {
        self.push_scope();
        let params: Vec<(String, HirType)> = d
            .params
            .iter()
            .map(|p| {
                let ty = Self::lower_type(&p.ty);
                self.define_var(p.name.clone(), ty.clone());
                (p.name.clone(), ty)
            })
            .collect();
        let within = d.within.as_ref().map(|e| self.lower_expr(e));
        let body = self.lower_block(&d.body);
        self.pop_scope();
        HirDecide {
            name: d.name.clone(),
            visibility: d.visibility,
            params,
            ret_ty: d
                .ret_ty
                .as_ref()
                .map(Self::lower_type)
                .unwrap_or(HirType::Unit),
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
            Stmt::Bind(BindStmt {
                pattern, ty, value, ..
            }) => {
                let hir_val = self.lower_expr(value);
                let resolved_ty = ty
                    .as_ref()
                    .map(Self::lower_type)
                    .unwrap_or_else(|| hir_val.ty.clone());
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
            } => {
                let hir_cond = self.lower_expr(cond);
                let hir_within = within.as_ref().map(|e| self.lower_expr(e));
                let hir_else = self.lower_block(else_block);
                // 强制校验：check cond else { e : Never }
                if !hir_else.ty.is_never() {
                    self.diagnostics.push(LowerDiagnostic {
                        code: "E-TYPE-CHECK-ELSE-NOT-NEVER",
                        message: format!(
                            "`check ... else {{ ... }}` 的 else 分支必须发散为 `Never`，实际类型为 `{}`",
                            hir_else.ty.to_rust0()
                        ),
                        span: *span,
                    });
                }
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
                self.define_var(var.clone(), elem_ty);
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
                let expr = self.lower_match(m);
                let ty = expr.ty.clone();
                (HirStmt::Expr(expr), ty)
            }
            Stmt::StateTransition {
                target, op, value, ..
            } => {
                let hir_target = self.lower_expr(target);
                let hir_value = self.lower_expr(value);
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


    fn lower_when(&mut self, w: &WhenExpr) -> HirExpr {
        let cond = self.lower_expr(&w.cond);
        let then_block = self.lower_block(&w.then_block);
        let (else_block, ty) = match &w.else_branch {
            None => {
                // 无 else 的 when 必须为 Unit（或发散 Never）
                if then_block.ty != HirType::Unit && !then_block.ty.is_never() {
                    self.diagnostics.push(LowerDiagnostic {
                        code: "E-TYPE-WHEN-NO-ELSE-NON-UNIT",
                        message: format!(
                            "无 `else` 分支的 `when` 体必须为 `Unit` 类型，实际为 `{}`",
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


    fn lower_match(&mut self, m: &MatchExpr) -> HirExpr {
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


    fn lower_expr(&mut self, expr: &Expr) -> HirExpr {
        match expr {
            Expr::Literal(lit, _) => {
                let ty = match lit {
                    Literal::Int(_) => HirType::Int,
                    Literal::Float(_) => HirType::Float,
                    Literal::Duration(_) => HirType::Duration,
                    Literal::Str(_) => HirType::Str,
                    Literal::Bool(_) => HirType::Bool,
                };
                HirExpr {
                    kind: HirExprKind::Literal(lit.clone()),
                    ty,
                }
            }
            Expr::Wildcard(_) => HirExpr {
                kind: HirExprKind::Wildcard,
                ty: HirType::Unknown,
            },
            Expr::Ident { name, .. } => {
                let ty = self.lookup_var(name);
                HirExpr {
                    kind: HirExprKind::Var(name.clone()),
                    ty,
                }
            }
            Expr::Break(span) => {
                if self.loop_depth == 0 {
                    self.diagnostics.push(LowerDiagnostic {
                        code: "E-SEM-LOOP-CTRL-OUTSIDE-LOOP",
                        message: "`break` 仅允许在 `for` 循环体内使用".to_string(),
                        span: *span,
                    });
                }
                HirExpr {
                    kind: HirExprKind::Break,
                    ty: HirType::Never,
                }
            }
            Expr::Continue(span) => {
                if self.loop_depth == 0 {
                    self.diagnostics.push(LowerDiagnostic {
                        code: "E-SEM-LOOP-CTRL-OUTSIDE-LOOP",
                        message: "`continue` 仅允许在 `for` 循环体内使用".to_string(),
                        span: *span,
                    });
                }
                HirExpr {
                    kind: HirExprKind::Continue,
                    ty: HirType::Never,
                }
            }
            Expr::Unary { op, expr, .. } => {
                let inner = self.lower_expr(expr);
                let ty = match op {
                    UnaryOp::Not => HirType::Bool,
                    UnaryOp::Neg => inner.ty.clone(),
                };
                HirExpr {
                    kind: HirExprKind::Unary {
                        op: *op,
                        expr: Box::new(inner),
                    },
                    ty,
                }
            }
            Expr::Binary { op, lhs, rhs, .. } => {
                let hl = self.lower_expr(lhs);
                let hr = self.lower_expr(rhs);
                let ty = match op {
                    BinaryOp::Or
                    | BinaryOp::And
                    | BinaryOp::Eq
                    | BinaryOp::Ne
                    | BinaryOp::Lt
                    | BinaryOp::Le
                    | BinaryOp::Gt
                    | BinaryOp::Ge => HirType::Bool,
                    BinaryOp::Range | BinaryOp::RangeInclusive => {
                        HirType::List(Box::new(HirType::Int))
                    }
                    BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::Mul
                    | BinaryOp::Div
                    | BinaryOp::Rem => hl.ty.unify(&hr.ty),
                };
                HirExpr {
                    kind: HirExprKind::Binary {
                        op: *op,
                        lhs: Box::new(hl),
                        rhs: Box::new(hr),
                    },
                    ty,
                }
            }
            Expr::Call { callee, args, .. } => {
                let lowered_args = self.lower_args(args);
                let ty = self
                    .fn_ret_types
                    .get(callee)
                    .cloned()
                    .unwrap_or(HirType::Unknown);
                HirExpr {
                    kind: HirExprKind::Call {
                        callee: callee.clone(),
                        args: lowered_args,
                    },
                    ty,
                }
            }
            Expr::Construct {
                type_name, args, ..
            } => {
                let fields = self.lower_args(args);
                HirExpr {
                    kind: HirExprKind::Construct {
                        type_name: type_name.clone(),
                        fields,
                    },
                    ty: HirType::Named(type_name.clone(), Vec::new()),
                }
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                let hr = self.lower_expr(receiver);
                let hargs = self.lower_args(args);
                let ty = match method.as_str() {
                    "contains" | "is_empty" => HirType::Bool,
                    "len" => HirType::Int,
                    _ => HirType::Unknown,
                };
                HirExpr {
                    kind: HirExprKind::PureMethodCall {
                        receiver: Box::new(hr),
                        method: method.clone(),
                        args: hargs,
                    },
                    ty,
                }
            }
            Expr::FieldAccess {
                receiver, field, ..
            } => {
                let hr = self.lower_expr(receiver);
                let ty = match &hr.ty {
                    HirType::Named(unit_name, _) => self
                        .unit_fields
                        .get(unit_name)
                        .and_then(|m| m.get(field))
                        .cloned()
                        .unwrap_or(HirType::Unknown),
                    _ => HirType::Unknown,
                };
                HirExpr {
                    kind: HirExprKind::FieldAccess {
                        receiver: Box::new(hr),
                        field: field.clone(),
                    },
                    ty,
                }
            }
            Expr::Index { target, index, .. } => {
                let ht = self.lower_expr(target);
                let hi = self.lower_expr(index);
                let ty = match &ht.ty {
                    HirType::List(e) => (**e).clone(),
                    HirType::Map(_, v) => (**v).clone(),
                    _ => HirType::Unknown,
                };
                HirExpr {
                    kind: HirExprKind::Index {
                        target: Box::new(ht),
                        index: Box::new(hi),
                    },
                    ty,
                }
            }
            Expr::ListLit { elements, .. } => {
                let elems: Vec<HirExpr> = elements.iter().map(|e| self.lower_expr(e)).collect();
                let elem_ty = elems
                    .first()
                    .map(|e| e.ty.clone())
                    .unwrap_or(HirType::Unknown);
                HirExpr {
                    kind: HirExprKind::ListLit(elems),
                    ty: HirType::List(Box::new(elem_ty)),
                }
            }
            Expr::MapLit { entries, .. } => {
                let lowered: Vec<(HirExpr, HirExpr)> = entries
                    .iter()
                    .map(|(k, v)| (self.lower_expr(k), self.lower_expr(v)))
                    .collect();
                let (kt, vt) = lowered
                    .first()
                    .map(|(k, v)| (k.ty.clone(), v.ty.clone()))
                    .unwrap_or((HirType::Unknown, HirType::Unknown));
                HirExpr {
                    kind: HirExprKind::MapLit(lowered),
                    ty: HirType::Map(Box::new(kt), Box::new(vt)),
                }
            }
            Expr::SetLit { elements, .. } => {
                let elems: Vec<HirExpr> = elements.iter().map(|e| self.lower_expr(e)).collect();
                let elem_ty = elems
                    .first()
                    .map(|e| e.ty.clone())
                    .unwrap_or(HirType::Unknown);
                HirExpr {
                    kind: HirExprKind::SetLit(elems),
                    ty: HirType::Set(Box::new(elem_ty)),
                }
            }
            Expr::When(w) => self.lower_when(w),
            Expr::Match(m) => self.lower_match(m),
        }
    }


    fn lower_args(&mut self, args: &[CallArg]) -> Vec<(Option<String>, HirExpr)> {
        args.iter()
            .map(|arg| match arg {
                CallArg::Positional(e) => (None, self.lower_expr(e)),
                CallArg::Named { name, value, .. } => {
                    (Some(name.clone()), self.lower_expr(value))
                }
            })
            .collect()
    }
}


/// 将 HIR 降级输出为确定性 Rust-0 IR 源码文本。
pub fn emit_rust0(module: &HirModule) -> String {
    let mut out = String::from("// Generated by Gift v2.4+ Direct Lowerer (Rust-0 IR)\n");
    for item in &module.items {
        emit_item(&mut out, item);
        out.push('\n');
    }
    out
}


fn vis_prefix(vis: Visibility) -> &'static str {
    match vis {
        Visibility::Public => "pub ",
        Visibility::ModulePrivate => "pub(crate) ",
    }
}


fn emit_item(out: &mut String, item: &HirItem) {
    match item {
        HirItem::Unit(u) => {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq)]");
            let _ = writeln!(out, "{}struct {} {{", vis_prefix(u.visibility), u.name);
            for (fname, fty) in &u.fields {
                let _ = writeln!(out, "    pub {}: {},", fname, fty.to_rust0());
            }
            out.push_str("}\n");
        }
        HirItem::Port(p) => {
            let params: Vec<String> = p
                .params
                .iter()
                .map(|(n, t)| format!("{}: {}", n, t.to_rust0()))
                .collect();
            if let Some(w) = &p.within {
                let _ = writeln!(out, "// port within: {}", fmt_expr(w));
            }
            let _ = writeln!(
                out,
                "{}fn port_{}({}) -> {} {{ todo!(\"port boundary\") }}",
                vis_prefix(p.visibility),
                p.name,
                params.join(", "),
                p.ret_ty.to_rust0()
            );
        }
        HirItem::Decide(d) => {
            if let Some(w) = &d.within {
                let _ = writeln!(out, "// decide within: {}", fmt_expr(w));
            }
            if let Some(r) = &d.round_mode {
                let _ = writeln!(out, "// decide round: {}", r);
            }
            let params: Vec<String> = d
                .params
                .iter()
                .map(|(n, t)| format!("{}: {}", n, t.to_rust0()))
                .collect();
            let _ = writeln!(
                out,
                "{}fn {}({}) -> {} {{",
                vis_prefix(d.visibility),
                d.name,
                params.join(", "),
                d.ret_ty.to_rust0()
            );
            emit_block_body(out, &d.body, 1);
            out.push_str("}\n");
        }
        HirItem::Invariant(inv) => {
            let tag = match inv.kind {
                InvariantKind::Always => "always",
                InvariantKind::Keep => "keep",
                InvariantKind::Never => "never",
            };
            let _ = writeln!(out, "pub fn __inv_{}_{}() -> bool {{", tag, inv.name);
            emit_block_body(out, &inv.body, 1);
            out.push_str("}\n");
        }
        HirItem::TopConst { name, ty, value } => {
            let _ = writeln!(
                out,
                "pub fn __const_{}() -> {} {{ {} }}",
                name,
                ty.to_rust0(),
                fmt_expr(value)
            );
        }
    }
}


fn emit_block_body(out: &mut String, block: &HirBlock, indent: usize) {
    let pad = "    ".repeat(indent);
    for (idx, stmt) in block.stmts.iter().enumerate() {
        let is_last = idx + 1 == block.stmts.len();
        match stmt {
            HirStmt::Bind { pattern, ty, value } => {
                let _ = writeln!(
                    out,
                    "{}let mut {}: {} = {};",
                    pad,
                    fmt_pattern(pattern),
                    ty.to_rust0(),
                    fmt_expr(value)
                );
            }
            HirStmt::Check {
                cond,
                within,
                else_block,
            } => {
                if let Some(w) = within {
                    let _ = writeln!(out, "{}// check within: {}", pad, fmt_expr(w));
                }
                let _ = writeln!(out, "{}if !({}) {{", pad, fmt_expr(cond));
                emit_block_body(out, else_block, indent + 1);
                let _ = writeln!(out, "{}}}", pad);
            }
            HirStmt::BoundedFor {
                var,
                iter,
                step,
                fuel_bound,
                body,
            } => {
                if let Some(b) = fuel_bound {
                    let _ = writeln!(out, "{}let mut __fuel: i64 = {};", pad, fmt_expr(b));
                }
                let iter_code = match step {
                    Some(s) => format!("({}).step_by(({}) as usize)", fmt_expr(iter), fmt_expr(s)),
                    None => fmt_expr(iter),
                };
                let _ = writeln!(out, "{}for {} in {} {{", pad, var, iter_code);
                if fuel_bound.is_some() {
                    let inner_pad = "    ".repeat(indent + 1);
                    let _ = writeln!(out, "{}if __fuel <= 0 {{ break; }}", inner_pad);
                    let _ = writeln!(out, "{}__fuel -= 1;", inner_pad);
                }
                emit_block_body(out, body, indent + 1);
                let _ = writeln!(out, "{}}}", pad);
            }
            HirStmt::StateTransition { target, op, value } => {
                let op_str = match op {
                    TransitionOp::Assign => "=",
                    TransitionOp::AddAssign => "+=",
                    TransitionOp::SubAssign => "-=",
                };
                let _ = writeln!(
                    out,
                    "{}{} {} {};",
                    pad,
                    fmt_expr(target),
                    op_str,
                    fmt_expr(value)
                );
            }
            HirStmt::Expr(e) => {
                if is_last && block.ty != HirType::Unit && !block.ty.is_never() {
                    let _ = writeln!(out, "{}{}", pad, fmt_expr(e));
                } else {
                    let _ = writeln!(out, "{}{};", pad, fmt_expr(e));
                }
            }
        }
    }
}


fn fmt_pattern(pat: &HirPattern) -> String {
    match pat {
        HirPattern::Wildcard => "_".to_string(),
        HirPattern::Literal(l) => fmt_literal(l),
        HirPattern::Ident(n) => n.clone(),
        HirPattern::Construct { name, fields } => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(k, sub)| match sub {
                    Some(p) => format!("{}: {}", k, fmt_pattern(p)),
                    None => k.clone(),
                })
                .collect();
            format!("{} {{ {} }}", name, parts.join(", "))
        }
    }
}


fn fmt_literal(lit: &Literal) -> String {
    match lit {
        Literal::Int(s) | Literal::Float(s) => s.clone(),
        Literal::Duration(s) => {
            let digits: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '_').collect();
            format!("{}u64 /* {} */", digits, s)
        }
        Literal::Str(s) => format!("{:?}.to_string()", s),
        Literal::Bool(b) => b.to_string(),
    }
}


fn fmt_expr(expr: &HirExpr) -> String {
    match &expr.kind {
        HirExprKind::Literal(l) => fmt_literal(l),
        HirExprKind::Wildcard => "_".to_string(),
        HirExprKind::Var(n) => n.clone(),
        HirExprKind::Break => "break".to_string(),
        HirExprKind::Continue => "continue".to_string(),
        HirExprKind::Unary { op, expr } => {
            let s = match op {
                UnaryOp::Not => "!",
                UnaryOp::Neg => "-",
            };
            format!("({}{})", s, fmt_expr(expr))
        }
        HirExprKind::Binary { op, lhs, rhs } => {
            let s = match op {
                BinaryOp::Or => "||",
                BinaryOp::And => "&&",
                BinaryOp::Eq => "==",
                BinaryOp::Ne => "!=",
                BinaryOp::Lt => "<",
                BinaryOp::Le => "<=",
                BinaryOp::Gt => ">",
                BinaryOp::Ge => ">=",
                BinaryOp::Range => "..",
                BinaryOp::RangeInclusive => "..=",
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Rem => "%",
            };
            format!("({} {} {})", fmt_expr(lhs), s, fmt_expr(rhs))
        }
        HirExprKind::Call { callee, args } => {
            let parts: Vec<String> = args.iter().map(|(_, e)| fmt_expr(e)).collect();
            format!("{}({})", callee, parts.join(", "))
        }
        HirExprKind::Construct { type_name, fields } => {
            let parts: Vec<String> = fields
                .iter()
                .enumerate()
                .map(|(i, (k, e))| match k {
                    Some(name) => format!("{}: {}", name, fmt_expr(e)),
                    None => format!("_{}: {}", i, fmt_expr(e)),
                })
                .collect();
            format!("{} {{ {} }}", type_name, parts.join(", "))
        }
        HirExprKind::PureMethodCall {
            receiver,
            method,
            args,
        } => {
            let parts: Vec<String> = args.iter().map(|(_, e)| fmt_expr(e)).collect();
            format!("(&{}).{}({})", fmt_expr(receiver), method, parts.join(", "))
        }
        HirExprKind::FieldAccess { receiver, field } => {
            format!("{}.{}", fmt_expr(receiver), field)
        }
        HirExprKind::Index { target, index } => {
            format!("{}[{}]", fmt_expr(target), fmt_expr(index))
        }
        HirExprKind::ListLit(elems) => {
            let parts: Vec<String> = elems.iter().map(fmt_expr).collect();
            format!("vec![{}]", parts.join(", "))
        }
        HirExprKind::MapLit(entries) => {
            if entries.is_empty() {
                "std::collections::BTreeMap::new()".to_string()
            } else {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("({}, {})", fmt_expr(k), fmt_expr(v)))
                    .collect();
                format!("std::collections::BTreeMap::from([{}])", parts.join(", "))
            }
        }
        HirExprKind::SetLit(elems) => {
            let parts: Vec<String> = elems.iter().map(fmt_expr).collect();
            format!("std::collections::BTreeSet::from([{}])", parts.join(", "))
        }
        HirExprKind::When {
            cond,
            then_block,
            else_block,
        } => {
            let mut buf = format!("if {} {{\n", fmt_expr(cond));
            emit_block_body(&mut buf, then_block, 1);
            buf.push('}');
            if let Some(eb) = else_block {
                buf.push_str(" else {\n");
                emit_block_body(&mut buf, eb, 1);
                buf.push('}');
            }
            buf
        }
        HirExprKind::Match { scrutinee, arms } => {
            let mut buf = format!("match {} {{\n", fmt_expr(scrutinee));
            for arm in arms {
                let _ = writeln!(buf, "    {} => {{", fmt_pattern(&arm.pattern));
                emit_block_body(&mut buf, &arm.body, 2);
                buf.push_str("    },\n");
            }
            buf.push('}');
            buf
        }
    }
}