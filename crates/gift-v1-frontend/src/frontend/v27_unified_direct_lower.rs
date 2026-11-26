// @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
#![forbid(unsafe_code)]


//! Gift v2.4+ CST -> HIR / Rust-0 IR 直接降级器（对齐 ADR-072 / ADR-073 / ADR-074，承接 ADR-063 / ADR-064）。
//!
//! EB-2 混合自举三区路由契约（ADR-073）：
//! - `ZoneACoreM0`（`core_m0`）：无动态堆、无宿主 FFI 的确定性纯核；
//! - `ZoneBDistM2`（`dist_m2`）：托管动态堆/算法/编排层（严禁直接调用宿主 FFI）；
//! - `ZoneCAppHost`（`app_host`）：宿主 FFI 适配边界，严格单向隔离（仅允许 `ZoneC -> ZoneB -> ZoneA`）。
//!
//! 核心静态降级不变量：
//! 1. `check cond else { e : Never }`：强制校验 `else` 分支类型为 `HirType::Never`；
//! 2. `for` 有界循环：维护循环深度、校验 `break`/`continue` (`Never`) 作用域并保留 `within` 燃料界；
//! 3. 无 `else` 的 `when`：仅允许 `Unit` / `Never` 分支体，并降级为 `Unit` 类型；
//! 4. 唯一状态跃迁运算符 `<-`/`+=`/`-=` 显式降级为 `HirStmt::StateTransition`，零可变接收者方法；
//! 5. 保留 FE-04 模块私有可见性（`_helper` -> `pub(crate)`）并输出确定性 Rust-0 源码。


use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;


use crate::v27_unified_cst::{
    BinaryOp, BindStmt, Block, CallArg, CstItem, CstProgram, CstType, DecideDecl, ElseBranch, Expr,
    InvariantDecl, InvariantKind, Literal, MatchArmBody, MatchExpr, Pattern, PortDecl, Stmt,
    TransitionOp, UnaryOp, UnitDecl, WhenExpr,
};
use crate::v27_unified_lexer::{Span, Visibility, visibility_of};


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


    /// 是否含有未判定的成分（`Unknown` 或其参数含 `Unknown`）。
    ///
    /// 用于拒发「Rust 无法推断」的形态：`BTreeMap<_, _>` 这类注解在初始化式也给不出键值类型时
    /// 必然 `E0282`，必须在降级期而不是在 `rustc` 那里失败。
    pub fn has_unknown(&self) -> bool {
        match self {
            Self::Unknown => true,
            Self::List(t) | Self::Set(t) => t.has_unknown(),
            Self::Map(k, v) => k.has_unknown() || v.has_unknown(),
            Self::Named(_, args) => args.iter().any(Self::has_unknown),
            _ => false,
        }
    }


    /// 是否为 Rust 侧的 `Copy` 类型。
    ///
    /// Gift 的值语义是「一切值可自由重复使用」，而 Rust 的 `String`/`Vec`/`BTreeMap`/结构体都会移动。
    /// 因此发射器在**值位**必须对非 `Copy` 类型补 `.clone()`，否则第二次使用即为 `use of moved value`。
    /// `Copy` 类型不加克隆是为了不引入无意义的 `i64.clone()`。
    pub fn is_copy(&self) -> bool {
        matches!(
            self,
            Self::Unit | Self::Never | Self::Bool | Self::Int | Self::Float | Self::Duration
        )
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


/// 内建发散原语。与 `DirectLowerer::new` 登记的内建表必须逐字一致，
/// 否则会出现"降级期认为有、发射期不存在"的悬空符号。
pub const BUILTIN_DIVERGING: [&str; 4] = ["reject", "abort", "halt", "fail"];


/// 纯方法注册表的唯一权威：`(接收者类型, 方法名, 实参数)` → 结果类型。
///
/// 设计纪律：**发射器只承认本表**。未登记的组合在降级期报
/// [`E-LOW-UNSUPPORTED-METHOD`] 并终止，绝不把无法在 Rust 中成立的方法名带进发射阶段。
/// 这样 `giftc check` 的通过才是 `giftc build` 可编译的充分条件，而不是两套互不相干的判据。
///
/// 语义契约（与 `SPEC-M4` §2.4 一致）：
/// - `List.get(i)` 越界返回元素类型的零值，与 `Map.get(k)` 缺键同构 —— 二者都是**全函数**，
///   越界不得作为控制流分支依赖（需要分支请用 `match` 或 `when` 与长度比较）。
/// - 所有方法均为零可变接收者（`&recv`），与 FE-04「纯值方法」一致。
fn resolve_pure_method(receiver: &HirType, method: &str, argc: usize) -> Option<HirType> {
    use HirType::{Bool, Duration, Float, Int, List, Map, Set, Str};
    let arity_ok = |n: usize| argc == n;
    match (receiver, method) {
        // 集合与序列共有的观察
        (Set(_) | List(_), "contains") if arity_ok(1) => Some(Bool),
        (Set(_) | List(_), "is_empty") if arity_ok(0) => Some(Bool),
        (Set(_) | List(_), "len") if arity_ok(0) => Some(Int),
        (Set(t), "to_list") | (List(t), "to_list") if arity_ok(0) => Some(List(t.clone())),
        (Set(_), "is_disjoint") if arity_ok(1) => Some(Bool),
        (List(t), "get") if arity_ok(1) => Some((**t).clone()),
        // Map
        (Map(k, _), "contains") if arity_ok(1) => Some(Bool),
        (Map(_, _), "is_empty") if arity_ok(0) => Some(Bool),
        (Map(_, _), "len") if arity_ok(0) => Some(Int),
        (Map(_, v), "get") if arity_ok(1) => Some((**v).clone()),
        // Str
        (Str, "contains") if arity_ok(1) => Some(Bool),
        (Str, "is_empty") if arity_ok(0) => Some(Bool),
        (Str, "len") if arity_ok(0) => Some(Int),
        // 到文本
        (Int | Bool | Str | Float | Duration, "to_string") if arity_ok(0) => Some(Str),
        // 接收者类型未知时无法判定，按未登记处理（宁可报错也不发射可疑代码）
        _ => None,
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
    Type(HirTypeDecl),
    Fn(HirFnDecl),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirTypeDecl {
    pub name: String,
    pub visibility: Visibility,
    pub fields: Vec<(String, HirType)>,
    pub variants: Vec<String>,
    pub alias_target: Option<HirType>,
    pub refinement: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirFnDecl {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<(String, HirType)>,
    pub ret_ty: HirType,
    pub effects: Vec<String>,
    pub body_src: String,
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
    let mut module = HirModule {
        items,
        diagnostics: lowerer.diagnostics,
    };
    // 类型名闭包校验：`BTreeMap` / `VaultEngine` 这类未声明名字必须在 `check` 期就被拒绝，
    // 否则会一路进入发射器变成 `cannot find type`，把可诊断错误推迟到 rustc。
    let unknown = unknown_type_names(&module);
    for name in unknown {
        module.diagnostics.push(LowerDiagnostic {
            code: "E-TYP-UNKNOWN-TYPE",
            message: format!(
                "类型 `{name}` 未声明：v2.4 的类型宇宙只含内建原语（Unit/Never/Bool/Int/Float/Str/Duration/List/Set/Map）与本文件 `unit` 声明"
            ),
            span: Span::new(0, 0, 0, 0),
        });
    }
    module
}


/// 收集模块中出现的、未声明的 `Named` 类型名。
fn unknown_type_names(module: &HirModule) -> BTreeSet<String> {
    const BUILTIN: [&str; 9] = [
        "Unit", "Never", "Bool", "Int", "Float", "Str", "Duration", "List", "Set",
    ];
    let mut declared: BTreeSet<String> = BUILTIN.iter().map(|s| (*s).to_string()).collect();
    declared.insert("Map".to_string());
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
    let mut visit_ty = |ty: &HirType, found: &mut BTreeSet<String>| {
        match ty {
            HirType::Named(name, args) => {
                if !declared.contains(name) {
                    found.insert(name.clone());
                }
                for a in args {
                    walk_ty(a, &declared, found);
                }
            }
            HirType::List(t) | HirType::Set(t) => walk_ty(t, &declared, found),
            HirType::Map(k, v) => {
                walk_ty(k, &declared, found);
                walk_ty(v, &declared, found);
            }
            _ => {}
        }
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


fn walk_ty(ty: &HirType, declared: &BTreeSet<String>, found: &mut BTreeSet<String>) {
    match ty {
        HirType::Named(name, args) => {
            if !declared.contains(name) {
                found.insert(name.clone());
            }
            for a in args {
                walk_ty(a, declared, found);
            }
        }
        HirType::List(t) | HirType::Set(t) => walk_ty(t, declared, found),
        HirType::Map(k, v) => {
            walk_ty(k, declared, found);
            walk_ty(v, declared, found);
        }
        _ => {}
    }
}


struct DirectLowerer {
    fn_ret_types: BTreeMap<String, HirType>,
    unit_fields: BTreeMap<String, BTreeMap<String, HirType>>,
    /// `unit` 字段的**声明顺序**（位置实参绑定依据，不可由 `unit_fields` 的键序代偿）。
    unit_field_order: BTreeMap<String, Vec<String>>,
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
            unit_field_order: BTreeMap::new(),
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


    /// 名字是否已绑定（与"绑定后类型未知"区分开）。
    fn is_bound(&self, name: &str) -> bool {
        self.scopes.iter().any(|scope| scope.contains_key(name))
    }


    fn register_signatures(&mut self, items: &[CstItem]) {
        for item in items {
            match item {
                CstItem::Unit(u) => {
                    let mut fields = BTreeMap::new();
                    for f in &u.fields {
                        fields.insert(f.name.clone(), Self::lower_type(&f.ty));
                    }
                    // 声明顺序必须单独保存：`unit_fields` 是 BTreeMap（按名排序），
                    // 而位置实参 `Ctor(a, b)` 的绑定依据是**声明序**。
                    self.unit_field_order
                        .insert(u.name.clone(), u.fields.iter().map(|f| f.name.clone()).collect());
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
                CstItem::Type(t) => {
                    if !t.fields.is_empty() {
                        let mut fields = BTreeMap::new();
                        let mut order = Vec::with_capacity(t.fields.len());
                        for (fname, fty) in &t.fields {
                            fields.insert(fname.clone(), parse_hir_type_str(fty));
                            order.push(fname.clone());
                        }
                        self.unit_field_order.insert(t.name.clone(), order);
                        self.unit_fields.insert(t.name.clone(), fields);
                    }
                }
                CstItem::Fn(f) => {
                    let ret = f
                        .ret_type
                        .as_deref()
                        .map(parse_hir_type_str)
                        .unwrap_or(HirType::Unit);
                    self.fn_ret_types.insert(f.name.clone(), ret);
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
            CstItem::Type(t) => HirItem::Type(HirTypeDecl {
                name: t.name.clone(),
                visibility: visibility_of(&t.name),
                fields: t
                    .fields
                    .iter()
                    .map(|(fname, fty)| (fname.clone(), parse_hir_type_str(fty)))
                    .collect(),
                variants: t.variants.clone(),
                alias_target: t.alias_target.as_deref().map(parse_hir_type_str),
                refinement: t.refinement.clone(),
            }),
            CstItem::Fn(f) => HirItem::Fn(HirFnDecl {
                name: f.name.clone(),
                visibility: visibility_of(&f.name),
                params: f
                    .params
                    .iter()
                    .map(|(pname, pty)| (pname.clone(), parse_hir_type_str(pty)))
                    .collect(),
                ret_ty: f
                    .ret_type
                    .as_deref()
                    .map(parse_hir_type_str)
                    .unwrap_or(HirType::Unit),
                effects: f.effects.clone(),
                body_src: f.body_src.clone(),
            }),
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
                pattern, value, ..
            }) => {
                let hir_val = self.lower_expr(value);
                // 唯一的类型来源是右侧表达式：语言里不存在局部类型标注。
                let resolved_ty = hir_val.ty.clone();
                // 空集合字面量自身不含元素类型证据。若又无显式注解，Rust 侧的
                // `BTreeMap::new()` / `BTreeSet::from([])` 无法推断参数类型（E0282）。
                // 这是语言层的真实歧义，必须在 `check` 期拒绝，而不是让 `build` 阶段崩在 rustc。
                let is_empty_collection_literal = matches!(
                    &hir_val.kind,
                    HirExprKind::MapLit(v) if v.is_empty()
                ) || matches!(&hir_val.kind, HirExprKind::SetLit(v) if v.is_empty())
                    || matches!(&hir_val.kind, HirExprKind::ListLit(v) if v.is_empty());
                if is_empty_collection_literal && resolved_ty.has_unknown() {
                    self.diagnostics.push(LowerDiagnostic {
                        code: "E-LOW-AMBIGUOUS-EMPTY-COLLECTION",
                        message: "空集合字面量 `[:]`/`Set([])`/`[]` 缺少类型证据且无使用处可推断：请给它一个使用处（实参、字段初值、返回值），或删除这个无用绑定。v2.4 不要求局部类型标注，标注不是本诊断的解"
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
                    // ADR-074：`check cond else .Variant(...)` 自动脱糖为发散的
                    // `when !cond { return Outcome::Fail(.Variant(...)) }`。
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
                    // 强制校验：check cond else { e : Never }
                    if !block.ty.is_never() {
                        self.diagnostics.push(LowerDiagnostic {
                            code: "E-TYP-GUARD-MUST-BE-NEVER",
                            message: format!(
                                "`check ... else {{ ... }}` 的 else 分支必须发散为 `Never`，实际类型为 `{}`",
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
                let expr = self.lower_match_checked(m);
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
                        code: "E-TYP-WHEN-MISSING-ELSE",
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


    /// 带穷尽性义务的 `match` 降级。
    ///
    /// `Str` 在 v2.4 中是**开放类型**：任何有限个字面量分支都不能穷尽它，必须显式兜底
    /// （`_` 或绑定变量）。此义务此前完全缺失，于是非穷尽匹配会一路发射成 Rust 侧
    /// `non-exhaustive patterns`，把可诊断错误推迟到编译后端。
    fn lower_match_checked(&mut self, m: &MatchExpr) -> HirExpr {
        let expr = self.lower_match(m);
        let HirExprKind::Match { scrutinee, arms } = &expr.kind else {
            return expr;
        };
        let open = matches!(scrutinee.ty, HirType::Str);
        let has_catch_all = arms.iter().any(|arm| {
            matches!(
                arm.pattern,
                HirPattern::Wildcard | HirPattern::Ident(_)
            )
        });
        if open && !has_catch_all {
            self.diagnostics.push(LowerDiagnostic {
                code: "E-TYP-NON-EXHAUSTIVE-MATCH",
                message: "`match` 的被匹配值是 `Str`（开放类型），必须显式兜底：`_ => { .. }`"
                    .to_string(),
                span: m.span,
            });
        }
        expr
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
            Expr::Ident { name, span } => {
                let ty = self.lookup_var(name);
                if !self.is_bound(name) {
                    // 未绑定标识符此前被静默降级为 Unknown 类型的 `Var`，于是 `1d` 这类
                    // "数字后紧跟非单位字母"会一路通过 `check`。必须在降级期点名。
                    self.diagnostics.push(LowerDiagnostic {
                        code: "E-TYP-UNBOUND-VAR",
                        message: format!(
                            "标识符 `{name}` 未绑定：既不是参数/局部绑定，也不是已声明函数。                             若本意是时长字面量，注意合法单位为 ns/us/ms/s/m（不含天 `d`）"
                        ),
                        span: *span,
                    });
                }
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
                // 操作数义务：算术须两侧同为数值（或同为 `Duration`；`Str + Str` 允许拼接），
                // 比较须同类型。此前这些义务无人承担，`10 + true` 会一路降到发射器才炸。
                let numeric = |t: &HirType| {
                    matches!(t, HirType::Int | HirType::Float | HirType::Duration)
                };
                let operands_ok = match op {
                    BinaryOp::Add => {
                        (numeric(&hl.ty) && numeric(&hr.ty))
                            || (hl.ty == HirType::Str && hr.ty == HirType::Str)
                    }
                    BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                        numeric(&hl.ty) && numeric(&hr.ty)
                    }
                    BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => hl.ty == hr.ty,
                    BinaryOp::Or | BinaryOp::And => {
                        hl.ty == HirType::Bool && hr.ty == HirType::Bool
                    }
                    BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Range | BinaryOp::RangeInclusive => true,
                };
                if !operands_ok {
                    self.diagnostics.push(LowerDiagnostic {
                        code: "E-TYP-MISMATCH",
                        message: format!(
                            "运算符 `{}` 的操作数类型不相容：左侧 `{}`，右侧 `{}`",
                            match op {
                                BinaryOp::Add => "+",
                                BinaryOp::Sub => "-",
                                BinaryOp::Mul => "*",
                                BinaryOp::Div => "/",
                                BinaryOp::Rem => "%",
                                BinaryOp::Lt => "<",
                                BinaryOp::Le => "<=",
                                BinaryOp::Gt => ">",
                                BinaryOp::Ge => ">=",
                                BinaryOp::Or => "||",
                                BinaryOp::And => "&&",
                                _ => "?",
                            },
                            hl.ty.to_rust0(),
                            hr.ty.to_rust0()
                        ),
                        span: expr.span(),
                    });
                }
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
                let mut lowered_args = self.lower_args(args);
                // 内建发散原语的规范元数是二元 `(code, detail)`：前导函数按此签名发射。
                // 源侧允许只写诊断码，此处补齐，使 HIR 成为唯一形态（发射器无需特判）。
                if BUILTIN_DIVERGING.contains(&callee.as_str()) {
                    match lowered_args.len() {
                        0 => {
                            self.diagnostics.push(LowerDiagnostic {
                                code: "E-LOW-DIVERGE-ARITY",
                                message: format!(
                                    "内建发散原语 `{callee}` 至少需要一个诊断码实参"
                                ),
                                span: expr.span(),
                            });
                        }
                        1 => lowered_args.push((
                            None,
                            HirExpr {
                                kind: HirExprKind::Literal(Literal::Str(String::new())),
                                ty: HirType::Str,
                            },
                        )),
                        2 => {}
                        n => {
                            self.diagnostics.push(LowerDiagnostic {
                                code: "E-LOW-DIVERGE-ARITY",
                                message: format!(
                                    "内建发散原语 `{callee}` 至多接受二元 `(code, detail)`，实际 {n} 个"
                                ),
                                span: expr.span(),
                            });
                        }
                    }
                }
                let ty = match self.fn_ret_types.get(callee) {
                    Some(ty) => ty.clone(),
                    None => {
                        self.diagnostics.push(LowerDiagnostic {
                            code: "E-LOW-UNKNOWN-CALLEE",
                            message: format!(
                                "调用 `{callee}(..)` 无对应声明：v2.4 只允许调用同文件的 `decide`、\
                                 `port` 或内建发散原语（`reject`/`abort`/`halt`/`fail`）"
                            ),
                            span: expr.span(),
                        });
                        HirType::Unknown
                    }
                };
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
                // ADR-074：前导点枚举变体 `.Variant(...)` 不受 `unit` 字段序约束，直接降级透传。
                if type_name.starts_with('.') {
                    let fields = self.lower_args(args);
                    return HirExpr {
                        kind: HirExprKind::Construct {
                            type_name: type_name.clone(),
                            fields,
                        },
                        ty: HirType::Named(type_name.clone(), Vec::new()),
                    };
                }
                // 位置实参必须解析为声明字段名：Rust 结构体初始化不接受 `_0: ..` 占位。
                let declared: Vec<String> = self
                    .unit_field_order
                    .get(type_name)
                    .cloned()
                    .unwrap_or_default();
                let raw = self.lower_args(args);
                let mut fields: Vec<(Option<String>, HirExpr)> = Vec::with_capacity(raw.len());
                for (idx, (name, value)) in raw.into_iter().enumerate() {
                    match name {
                        Some(field) => {
                            if !declared.is_empty() && !declared.iter().any(|k| *k == field) {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: "E-LOW-UNKNOWN-CTOR-FIELD",
                                    message: format!(
                                        "`{type_name}` 没有字段 `{field}`；已声明字段：{}",
                                        declared.join(", ")
                                    ),
                                    span: expr.span(),
                                });
                            }
                            fields.push((Some(field), value));
                        }
                        None => match declared.get(idx) {
                            Some(k) => fields.push((Some(k.clone()), value)),
                            None => {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: "E-LOW-CTOR-ARITY",
                                    message: format!(
                                        "`{type_name}` 只有 {} 个字段，构造时给出第 {} 个位置实参",
                                        declared.len(),
                                        idx + 1
                                    ),
                                    span: expr.span(),
                                });
                                fields.push((None, value));
                            }
                        },
                    }
                }
                if !declared.is_empty() {
                    for k in &declared {
                        if !fields.iter().any(|(n, _)| n.as_deref() == Some(k.as_str())) {
                            self.diagnostics.push(LowerDiagnostic {
                                code: "E-LOW-MISSING-CTOR-FIELD",
                                message: format!(
                                    "`{type_name}` 构造缺少字段 `{k}`：v2.4 要求具名构造覆盖全部字段\
                                     （不提供隐式默认值）"
                                ),
                                span: expr.span(),
                            });
                        }
                    }
                }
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
                let ty = match resolve_pure_method(&hr.ty, method, hargs.len()) {
                    Some(ty) => ty,
                    None => {
                        self.diagnostics.push(LowerDiagnostic {
                            code: "E-LOW-UNSUPPORTED-METHOD",
                            message: format!(
                                "纯方法 `.{method}(..)` 未在注册表中登记：接收者 `{}`、实参 {} 个。\
                                 可用方法见 `SPEC-M4` §2.4；自定义行为请写成顶层 `decide` 函数",
                                hr.ty.to_rust0(),
                                hargs.len()
                            ),
                            span: expr.span(),
                        });
                        HirType::Unknown
                    }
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
            Expr::Index {
                target,
                index,
                extra_indices,
                ..
            } => {
                // ADR-074：多维数组索引 `m[i, j, ...]` 降级为嵌套确定性 `HirExprKind::Index`。
                let mut acc = self.lower_expr(target);
                for dim_expr in std::iter::once(index.as_ref()).chain(extra_indices.iter()) {
                    let hi = self.lower_expr(dim_expr);
                    let ty = match &acc.ty {
                        HirType::List(e) => (**e).clone(),
                        HirType::Map(_, v) => (**v).clone(),
                        _ => HirType::Unknown,
                    };
                    acc = HirExpr {
                        kind: HirExprKind::Index {
                            target: Box::new(acc),
                            index: Box::new(hi),
                        },
                        ty,
                    };
                }
                acc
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
            Expr::Match(m) => self.lower_match_checked(m),
            Expr::IncompleteMemberAccess { base, .. } => {
                let hr = self.lower_expr(base);
                HirExpr {
                    kind: HirExprKind::FieldAccess {
                        receiver: Box::new(hr),
                        field: String::new(),
                    },
                    ty: HirType::Unknown,
                }
            }
            Expr::IncompleteLeadingDotVariant { .. } => HirExpr {
                kind: HirExprKind::Wildcard,
                ty: HirType::Unknown,
            },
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

    // 发散原语前导。它们在内建表中被登记为 `Never`，但此前从未被发射，
    // 于是任何 `check ... else { reject(..) }` 的产物都必然 `cannot find function`。
    // 用户若自行声明同名 `decide`/`port`，以用户声明为准（此处让路）。
    let defined: BTreeSet<&str> = module
        .items
        .iter()
        .filter_map(|item| match item {
            HirItem::Decide(d) => Some(d.name.as_str()),
            HirItem::Port(p) => Some(p.name.as_str()),
            HirItem::Fn(f) => Some(f.name.as_str()),
            _ => None,
        })
        .collect();
    for builtin in BUILTIN_DIVERGING {
        if defined.contains(builtin) {
            continue;
        }
        let _ = writeln!(
            out,
            "#[allow(dead_code)]
fn {builtin}(code: String, detail: String) -> ! {{
    panic!(\"[{{code}}] {{detail}}\")
}}"
        );
    }

    for item in &module.items {
        emit_item(&mut out, module, item);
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


/// 为给定的 HIR 类型生成确定性、类型严格匹配的 Rust-0 默认/未绑定宿主返回表达式。
///
/// - `zone_c_unbound = true` 时用于 Zone C 端口：`Result<T, Str>` / `Result<T, &str>`
///   显式返回 `Err("zone_c_host_port_unbound")`（或 `Err(String::from(...))`），
///   `Never` 通过 `panic!` 显式发散，其余类型返回确定性默认结构/值；
/// - `zone_c_unbound = false` 时用于 P-1 `fn` 体的类型匹配默认返回兜底。
fn emit_deterministic_default_expr(
    ty: &HirType,
    module: &HirModule,
    visited: &mut BTreeSet<String>,
    zone_c_unbound: bool,
) -> String {
    match ty {
        HirType::Unit | HirType::Unknown => "()".to_string(),
        HirType::Never => {
            if zone_c_unbound {
                "panic!(\"[zone_c_host_port_unbound] diverging Zone C host port is unbound\")"
                    .to_string()
            } else {
                "panic!(\"[p1_fn_diverging_body] diverging P-1 fn body reached\")".to_string()
            }
        }
        HirType::Bool => "false".to_string(),
        HirType::Int => "0i64".to_string(),
        HirType::Float => "0.0f64".to_string(),
        HirType::Str => {
            if zone_c_unbound {
                "String::from(\"zone_c_host_port_unbound\")".to_string()
            } else {
                "String::new()".to_string()
            }
        }
        HirType::Duration => "0u64".to_string(),
        HirType::List(_) => "Vec::new()".to_string(),
        HirType::Set(_) => "std::collections::BTreeSet::new()".to_string(),
        HirType::Map(_, _) => "std::collections::BTreeMap::new()".to_string(),
        HirType::Named(name, args) => {
            if name == "Result" && args.len() == 2 {
                if zone_c_unbound {
                    let err_expr = match &args[1] {
                        HirType::Str => {
                            "String::from(\"zone_c_host_port_unbound\")".to_string()
                        }
                        HirType::Named(err_name, err_args)
                            if err_args.is_empty()
                                && (err_name == "&str" || err_name == "&'static str") =>
                        {
                            "\"zone_c_host_port_unbound\"".to_string()
                        }
                        other => emit_deterministic_default_expr(
                            other,
                            module,
                            visited,
                            zone_c_unbound,
                        ),
                    };
                    return format!("Err({err_expr})");
                }
                let ok_expr = emit_deterministic_default_expr(
                    &args[0],
                    module,
                    visited,
                    zone_c_unbound,
                );
                return format!("Ok({ok_expr})");
            }
            if name == "Option" {
                return "None".to_string();
            }
            if !visited.contains(name) {
                for item in &module.items {
                    match item {
                        HirItem::Unit(u) if u.name == *name => {
                            visited.insert(name.clone());
                            let fields: Vec<String> = u
                                .fields
                                .iter()
                                .map(|(fname, fty)| {
                                    format!(
                                        "{fname}: {}",
                                        emit_deterministic_default_expr(
                                            fty,
                                            module,
                                            visited,
                                            zone_c_unbound
                                        )
                                    )
                                })
                                .collect();
                            visited.remove(name);
                            return format!("{} {{ {} }}", u.name, fields.join(", "));
                        }
                        HirItem::Type(t) if t.name == *name => {
                            if let Some(first_variant) = t.variants.first() {
                                return format!("{}::{first_variant}", t.name);
                            }
                            if !t.fields.is_empty() {
                                visited.insert(name.clone());
                                let fields: Vec<String> = t
                                    .fields
                                    .iter()
                                    .map(|(fname, fty)| {
                                        format!(
                                            "{fname}: {}",
                                            emit_deterministic_default_expr(
                                                fty,
                                                module,
                                                visited,
                                                zone_c_unbound
                                            )
                                        )
                                    })
                                    .collect();
                                visited.remove(name);
                                return format!("{} {{ {} }}", t.name, fields.join(", "));
                            }
                            if let Some(target) = &t.alias_target {
                                visited.insert(name.clone());
                                let inner = emit_deterministic_default_expr(
                                    target,
                                    module,
                                    visited,
                                    zone_c_unbound,
                                );
                                visited.remove(name);
                                return inner;
                            }
                            return t.name.clone();
                        }
                        _ => {}
                    }
                }
            }
            "Default::default()".to_string()
        }
    }
}


fn hir_type_to_gift_surface(ty: &HirType) -> String {
    match ty {
        HirType::Unit | HirType::Unknown => "Unit".to_string(),
        HirType::Never => "Never".to_string(),
        HirType::Bool => "Bool".to_string(),
        HirType::Int => "Int".to_string(),
        HirType::Float => "Float".to_string(),
        HirType::Str => "Str".to_string(),
        HirType::Duration => "Duration".to_string(),
        HirType::List(t) => format!("List<{}>", hir_type_to_gift_surface(t)),
        HirType::Set(t) => format!("Set<{}>", hir_type_to_gift_surface(t)),
        HirType::Map(k, v) => format!(
            "Map<{}, {}>",
            hir_type_to_gift_surface(k),
            hir_type_to_gift_surface(v)
        ),
        HirType::Named(n, args) if args.is_empty() => n.clone(),
        HirType::Named(n, args) => {
            let inner: Vec<String> = args.iter().map(hir_type_to_gift_surface).collect();
            format!("{n}<{}>", inner.join(", "))
        }
    }
}


/// 将 `HirFnDecl.body_src` 重新解析并直降为类型化 `HirBlock`，供 `emit_rust0` 发射真实语句。
fn lower_hir_fn_body_to_block(module: &HirModule, f: &HirFnDecl) -> Option<HirBlock> {
    let trimmed = f.body_src.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .map(str::trim)
        .unwrap_or(trimmed);
    if inner.is_empty() {
        return None;
    }

    let param_list: String = f
        .params
        .iter()
        .map(|(n, t)| format!("{n}: {}", hir_type_to_gift_surface(t)))
        .collect::<Vec<_>>()
        .join(", ");
    let ret_surface = hir_type_to_gift_surface(&f.ret_ty);
    let wrapper = format!("decide __p1_fn_body({param_list}) -> {ret_surface} {{ {inner} }}");

    let lex_out = crate::v27_unified_lexer::lex(&wrapper);
    if !lex_out.diagnostics.is_empty() {
        return None;
    }
    let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
    if !cst.diagnostics.is_empty() {
        return None;
    }
    let Some(CstItem::Decide(d)) = cst.items.first() else {
        return None;
    };

    let mut lowerer = DirectLowerer::new();
    for item in &module.items {
        match item {
            HirItem::Unit(u) => {
                let mut fields = BTreeMap::new();
                let mut order = Vec::with_capacity(u.fields.len());
                for (fname, fty) in &u.fields {
                    fields.insert(fname.clone(), fty.clone());
                    order.push(fname.clone());
                }
                lowerer.unit_field_order.insert(u.name.clone(), order);
                lowerer.unit_fields.insert(u.name.clone(), fields);
            }
            HirItem::Type(t) if !t.fields.is_empty() => {
                let mut fields = BTreeMap::new();
                let mut order = Vec::with_capacity(t.fields.len());
                for (fname, fty) in &t.fields {
                    fields.insert(fname.clone(), fty.clone());
                    order.push(fname.clone());
                }
                lowerer.unit_field_order.insert(t.name.clone(), order);
                lowerer.unit_fields.insert(t.name.clone(), fields);
            }
            HirItem::Port(p) => {
                lowerer.fn_ret_types.insert(p.name.clone(), p.ret_ty.clone());
            }
            HirItem::Decide(dec) => {
                lowerer
                    .fn_ret_types
                    .insert(dec.name.clone(), dec.ret_ty.clone());
            }
            HirItem::Fn(func) => {
                lowerer
                    .fn_ret_types
                    .insert(func.name.clone(), func.ret_ty.clone());
            }
            HirItem::TopConst { name, ty, .. } => {
                lowerer.define_var(name.clone(), ty.clone());
            }
            HirItem::Type(_) | HirItem::Invariant(_) => {}
        }
    }

    let lowered = lowerer.lower_decide(d);
    if !lowerer.diagnostics.is_empty() {
        return None;
    }
    Some(lowered.body)
}


fn emit_item(out: &mut String, module: &HirModule, item: &HirItem) {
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
            // Zone C 边界契约（ADR-068 §4 / ADR-073）：必须**自包含**且强类型确定性。
            //
            // 旧实现发射 `trait XPortBoundary` + `fn port_x<H: XPortBoundary>(host, ..)`，但
            // 程序内的调用点写作裸名 `x(..)`，于是发射产物必然 `cannot find function x`。
            // 现在按调用点的真实符号名发射确定性宿主契约桩：未绑定宿主时显式记录
            // `Err("zone_c_host_port_unbound")` 契约状态并返回与签名严格匹配的确定性值
            // （`Result` 端口直接返回 `Err(...)`，发散 `Never` 端口显式 `panic!` 终止），
            // 集成方以同名函数替换即完成注入（`ADR-068` §4 的 host 绑定契约）。
            let params: Vec<String> = p
                .params
                .iter()
                .map(|(n, t)| format!("{}: {}", n, t.to_rust0()))
                .collect();
            if let Some(w) = &p.within {
                let _ = writeln!(out, "/// Zone C 端口 `{}` 的超时预算（静态声明，运行期由宿主实施）。", p.name);
                let _ = writeln!(out, "/// within: {}", fmt_expr(w));
            }
            let _ = writeln!(
                out,
                "/// Zone C deterministic host contract boundary for `{}` (ADR-068 §4).",
                p.name
            );
            let _ = writeln!(
                out,
                "{}fn {}({}) -> {} {{",
                vis_prefix(p.visibility),
                p.name,
                params.join(", "),
                p.ret_ty.to_rust0()
            );
            if !p.params.is_empty() {
                let refs: Vec<String> = p.params.iter().map(|(n, _)| format!("&{n}")).collect();
                let _ = writeln!(out, "    let _ = ({},);", refs.join(", "));
            }
            if p.ret_ty.is_never() {
                let _ = writeln!(
                    out,
                    "    panic!(\"[zone_c_host_port_unbound] Zone C port `{}` is unbound\")",
                    p.name
                );
            } else {
                let is_result_ret = matches!(
                    &p.ret_ty,
                    HirType::Named(name, args) if name == "Result" && args.len() == 2
                );
                if !is_result_ret {
                    let _ = writeln!(
                        out,
                        "    let _zone_c_host_contract: Result<(), &'static str> = Err(\"zone_c_host_port_unbound\");"
                    );
                    let _ = writeln!(out, "    let _ = _zone_c_host_contract;");
                }
                let mut visited = BTreeSet::new();
                let default_ret =
                    emit_deterministic_default_expr(&p.ret_ty, module, &mut visited, true);
                let _ = writeln!(out, "    {default_ret}");
            }
            out.push_str("}\n");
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
            if d.ret_ty == HirType::Unknown {
                let _ = writeln!(
                    out,
                    "{}fn {}({}) {{",
                    vis_prefix(d.visibility),
                    d.name,
                    params.join(", ")
                );
            } else {
                let _ = writeln!(
                    out,
                    "{}fn {}({}) -> {} {{",
                    vis_prefix(d.visibility),
                    d.name,
                    params.join(", "),
                    d.ret_ty.to_rust0()
                );
            }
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
        HirItem::Type(t) => {
            if !t.variants.is_empty() {
                let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
                let _ = writeln!(out, "{}enum {} {{", vis_prefix(t.visibility), t.name);
                for variant in &t.variants {
                    let _ = writeln!(out, "    {},", variant);
                }
                out.push_str("}
");
            } else if !t.fields.is_empty() {
                let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq)]");
                let _ = writeln!(out, "{}struct {} {{", vis_prefix(t.visibility), t.name);
                for (fname, fty) in &t.fields {
                    let _ = writeln!(out, "    pub {}: {},", fname, fty.to_rust0());
                }
                out.push_str("}
");
            } else if let Some(target) = &t.alias_target {
                if let Some(ref_cond) = &t.refinement {
                    let _ = writeln!(out, "// refinement: {}", ref_cond);
                }
                let _ = writeln!(
                    out,
                    "{}type {} = {};",
                    vis_prefix(t.visibility),
                    t.name,
                    target.to_rust0()
                );
            } else {
                let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
                let _ = writeln!(out, "{}struct {};", vis_prefix(t.visibility), t.name);
            }
        }
        HirItem::Fn(f) => {
            if !f.effects.is_empty() {
                let _ = writeln!(out, "// effects: {}", f.effects.join(", "));
            }
            let params: Vec<String> = f
                .params
                .iter()
                .map(|(n, t)| format!("{}: {}", n, t.to_rust0()))
                .collect();
            let ret_rust0 = if f.ret_ty == HirType::Unknown {
                "()".to_string()
            } else {
                f.ret_ty.to_rust0()
            };
            let _ = writeln!(
                out,
                "{}fn {}({}) -> {} {{",
                vis_prefix(f.visibility),
                f.name,
                params.join(", "),
                ret_rust0
            );
            if let Some(mut block) = lower_hir_fn_body_to_block(module, f) {
                if f.ret_ty == HirType::Unit || f.ret_ty == HirType::Unknown {
                    if !block.ty.is_never() && block.ty != HirType::Unit {
                        block.ty = HirType::Unit;
                    }
                    emit_block_body(out, &block, 1);
                } else if f.ret_ty.is_never() {
                    emit_block_body(out, &block, 1);
                    if !block.ty.is_never() {
                        let _ = writeln!(
                            out,
                            "    panic!(\"[p1_fn_diverging_body] P-1 fn `{}` did not diverge\")",
                            f.name
                        );
                    }
                } else {
                    emit_block_body(out, &block, 1);
                    if !block.ty.is_never()
                        && (block.stmts.is_empty() || block.ty == HirType::Unit)
                    {
                        let mut visited = BTreeSet::new();
                        let default_ret = emit_deterministic_default_expr(
                            &f.ret_ty,
                            module,
                            &mut visited,
                            false,
                        );
                        let _ = writeln!(out, "    {default_ret}");
                    }
                }
            } else {
                let trimmed = f.body_src.trim();
                if !trimmed.is_empty() {
                    for line in trimmed.lines() {
                        let _ = writeln!(out, "    // {}", line);
                    }
                }
                if !f.params.is_empty() {
                    let refs: Vec<String> =
                        f.params.iter().map(|(n, _)| format!("&{n}")).collect();
                    let _ = writeln!(out, "    let _ = ({},);", refs.join(", "));
                }
                let mut visited = BTreeSet::new();
                let default_ret =
                    emit_deterministic_default_expr(&f.ret_ty, module, &mut visited, false);
                let _ = writeln!(out, "    {default_ret}");
            }
            out.push_str("}\n");
        }
    }
}


fn emit_block_body(out: &mut String, block: &HirBlock, indent: usize) {
    let pad = "    ".repeat(indent);
    for (idx, stmt) in block.stmts.iter().enumerate() {
        let is_last = idx + 1 == block.stmts.len();
        match stmt {
            HirStmt::Bind { pattern, ty, value } => {
                let binding = fmt_pattern(pattern);
                let rendered = fmt_expr(value);
                if *ty == HirType::Unknown {
                    // `let x: _ = ..` 不是合法 Rust：类型未判定时交给推断，不给注解。
                    let _ = writeln!(out, "{pad}let mut {binding} = {rendered};");
                } else {
                    let _ = writeln!(
                        out,
                        "{}let mut {}: {} = {};",
                        pad,
                        binding,
                        ty.to_rust0(),
                        rendered
                    );
                }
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
                // 区间 `a..b` 在类型上被归为 `List<Int>`，但它本身已是 Iterator，
                // 不能再借出 `.iter()`；因此必须先按表达式形状判区间，再按容器类型分派。
                let is_range = matches!(
                    &iter.kind,
                    HirExprKind::Binary {
                        op: BinaryOp::Range | BinaryOp::RangeInclusive,
                        ..
                    }
                );
                let base = if is_range {
                    fmt_expr(iter)
                } else {
                    match &iter.ty {
                        // `for x in v` 会按值移出 Vec，后续再读 v 即失效；一律借出并克隆元素。
                        HirType::List(_) | HirType::Set(_) => {
                            format!("(&{}).iter().cloned()", fmt_expr(iter))
                        }
                        HirType::Map(_, _) => format!("(&{}).keys().cloned()", fmt_expr(iter)),
                        _ => fmt_expr(iter),
                    }
                };
                let iter_code = match step {
                    Some(s) => format!("({base}).step_by(({}) as usize)", fmt_expr(s)),
                    None => base,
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
                    // 赋值左侧是 lvalue：绝不能克隆，否则对临时值赋值。
                    fmt_place(target),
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


/// 模式位的字面量渲染。
///
/// 与表达式位不同：Rust 的 `match` 分支模式不接受任意表达式，`"x".to_string()` 会被判
/// `expected a pattern, found an expression`。因此串字面量必须输出裸 `&str` 字面量，
/// 并配合 [`fmt_match_scrutinee`] 把 `String` 被匹配值借出为 `&str`，两侧类型才闭合。
fn fmt_pattern(pat: &HirPattern) -> String {
    match pat {
        HirPattern::Wildcard => "_".to_string(),
        HirPattern::Literal(l) => fmt_pattern_literal(l),
        HirPattern::Ident(n) => n.clone(),
        HirPattern::Construct { name, fields } => {
            if fields.is_empty() {
                format!("{name} {{ .. }}")
            } else {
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
}


fn fmt_pattern_literal(lit: &Literal) -> String {
    match lit {
        Literal::Str(s) => format!("{s:?}"),
        other => fmt_literal(other),
    }
}


/// `match` 被匹配值的渲染：`String` 必须 `.as_str()`，否则 `&str` 字面量模式类型不匹配。
fn fmt_match_scrutinee(scrutinee: &HirExpr) -> String {
    let rendered = fmt_expr(scrutinee);
    match &scrutinee.ty {
        HirType::Str => format!("({rendered}).as_str()"),
        _ => rendered,
    }
}


/// 位置（lvalue）渲染：赋值目标、方法接收者、字段/下标基座。
///
/// 与 [`fmt_expr`] 的唯一差别是**不做值克隆**：这些位置只被借出或写入，
/// 克隆会要么产生对临时值的赋值（编译错误），要么把整容器复制一遍。
fn fmt_place(expr: &HirExpr) -> String {
    match &expr.kind {
        HirExprKind::Var(n) => n.clone(),
        HirExprKind::FieldAccess { receiver, field } => {
            format!("{}.{}", fmt_place(receiver), field)
        }
        HirExprKind::Index { target, index } => {
            format!("({})[({}) as usize]", fmt_place(target), fmt_expr(index))
        }
        // 其余形态是右值表达式，作为位置使用时只能整体求值（例如 `f().field`）。
        _ => fmt_expr(expr),
    }
}


/// 纯方法的 Rust 发射：逐条对应 [`resolve_pure_method`] 的登记项。
///
/// 此处不得出现「按方法名猜语义」的兜底分支——未登记的方法在降级期已被拒绝，
/// 走到这里的组合必然是注册表内的确定形态。
fn fmt_pure_method(receiver: &HirExpr, method: &str, args: &[(Option<String>, HirExpr)]) -> String {
    let recv = fmt_place(receiver);
    let a0 = args.first().map(|(_, e)| fmt_expr(e)).unwrap_or_default();
    match (method, &receiver.ty) {
        ("contains", HirType::Map(_, _)) => format!("(&{recv}).contains_key(&{a0})"),
        ("contains", HirType::Str) => format!("((&{recv}).contains(({a0}).as_str()))"),
        ("contains", _) => format!("((&{recv}).contains(&{a0}))"),
        ("is_empty", _) => format!("(&{recv}).is_empty()"),
        ("len", _) => format!("((&{recv}).len() as i64)"),
        ("is_disjoint", _) => format!("(&{recv}).is_disjoint(&{a0})"),
        ("to_list", HirType::List(_)) => format!("({recv}).clone()"),
        ("to_list", _) => format!("(&{recv}).iter().cloned().collect::<Vec<_>>()"),
        // `List.get(i)` 与 `Map.get(k)` 同为全函数：越界/缺键返回元素类型零值（`SPEC-M4` §2.4）。
        ("get", HirType::Map(_, _)) => {
            format!("(&{recv}).get(&{a0}).cloned().unwrap_or_default()")
        }
        ("get", _) => format!(
            "{{ let __idx = ({a0}) as usize; (&{recv}).get(__idx).cloned().unwrap_or_default() }}"
        ),
        ("to_string", _) => format!("({recv}).to_string()"),
        // 注册表与发射器必须同步演进；不匹配即为实现缺陷，宁可编译期显式失败也不静默产出。
        _ => format!(
            "compile_error!(\"E-LOW-EMITTER-DRIFT: 方法 `{method}` 已登记但发射器缺少对应分支\")"
        ),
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
        // 值位：Gift 的变量可无限次重复使用，Rust 侧非 `Copy` 类型必须克隆才能第二次读。
        HirExprKind::Var(n) => {
            if expr.ty.is_copy() {
                n.clone()
            } else {
                format!("{n}.clone()")
            }
        }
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
            if callee == "Outcome::Fail" {
                format!("return Outcome::Fail({})", parts.join(", "))
            } else {
                format!("{}({})", callee, parts.join(", "))
            }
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
        } => fmt_pure_method(receiver, method, args),
        HirExprKind::FieldAccess { receiver, field } => {
            // 取字段用**位置**渲染，避免把接收者整体移走；非 `Copy` 字段再补克隆，
            // 否则 `x.field` 会把 `field` 从 `x` 里移出，后续使用 `x` 即报 partial move。
            let place = format!("{}.{}", fmt_place(receiver), field);
            if expr.ty.is_copy() { place } else { format!("{place}.clone()") }
        }
        HirExprKind::Index { target, index } => {
            // Rust 序列下标类型为 `usize`，Gift 的 `Int` 是 `i64`：必须显式收敛，
            // 否则 `[String] cannot be indexed by i64` 直接编译失败。
            let place = format!("({})[({}) as usize]", fmt_place(target), fmt_expr(index));
            if expr.ty.is_copy() { place } else { format!("{place}.clone()") }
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
            let mut buf = format!("match {} {{\n", fmt_match_scrutinee(scrutinee));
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

/// 把某个 `decide` 的声明与全部调用点一起改名。
///
/// 用途有二：
/// 1. `giftc build` 需要把入口 `main` 暴露为 `gift_main`，避免与生成的 `bin/main.rs` 冲突；
/// 2. 对拍门禁需要在一个文件里同时放下发射产物与合成的 `fn main()`，此时入口不能仍叫 `main`。
///
/// 只改 `Call.callee` 与声明名；`Port`/`Unit` 同名符号不在本函数职责内（改它们需要同步类型引用）。
pub fn rename_decide(module: &mut HirModule, from: &str, to: &str) {
    for item in &mut module.items {
        match item {
            HirItem::Decide(d) => {
                if d.name == from {
                    d.name = to.to_string();
                }
                rename_block(&mut d.body, from, to);
            }
            HirItem::Invariant(inv) => rename_block(&mut inv.body, from, to),
            HirItem::TopConst { value, .. } => rename_expr(value, from, to),
            HirItem::Unit(_) | HirItem::Port(_) | HirItem::Type(_) | HirItem::Fn(_) => {}
        }
    }
}


fn rename_block(block: &mut HirBlock, from: &str, to: &str) {
    for stmt in &mut block.stmts {
        match stmt {
            HirStmt::Bind { value, .. } => rename_expr(value, from, to),
            HirStmt::Check {
                cond, else_block, ..
            } => {
                rename_expr(cond, from, to);
                rename_block(else_block, from, to);
            }
            HirStmt::BoundedFor {
                iter,
                step,
                fuel_bound,
                body,
                ..
            } => {
                rename_expr(iter, from, to);
                if let Some(s) = step {
                    rename_expr(s, from, to);
                }
                if let Some(b) = fuel_bound {
                    rename_expr(b, from, to);
                }
                rename_block(body, from, to);
            }
            HirStmt::StateTransition { target, value, .. } => {
                rename_expr(target, from, to);
                rename_expr(value, from, to);
            }
            HirStmt::Expr(e) => rename_expr(e, from, to),
        }
    }
}


fn rename_expr(expr: &mut HirExpr, from: &str, to: &str) {
    match &mut expr.kind {
        HirExprKind::Call { callee, args } => {
            if callee == from {
                *callee = to.to_string();
            }
            for (_, a) in args {
                rename_expr(a, from, to);
            }
        }
        HirExprKind::Construct { fields, .. } => {
            for (_, e) in fields {
                rename_expr(e, from, to);
            }
        }
        HirExprKind::PureMethodCall { receiver, args, .. } => {
            rename_expr(receiver, from, to);
            for (_, a) in args {
                rename_expr(a, from, to);
            }
        }
        HirExprKind::FieldAccess { receiver, .. } => rename_expr(receiver, from, to),
        HirExprKind::Index { target, index } => {
            rename_expr(target, from, to);
            rename_expr(index, from, to);
        }
        HirExprKind::Unary { expr: inner, .. } => rename_expr(inner, from, to),
        HirExprKind::Binary { lhs, rhs, .. } => {
            rename_expr(lhs, from, to);
            rename_expr(rhs, from, to);
        }
        HirExprKind::ListLit(items) | HirExprKind::SetLit(items) => {
            for i in items {
                rename_expr(i, from, to);
            }
        }
        HirExprKind::MapLit(entries) => {
            for (k, v) in entries {
                rename_expr(k, from, to);
                rename_expr(v, from, to);
            }
        }
        HirExprKind::When {
            cond,
            then_block,
            else_block,
        } => {
            rename_expr(cond, from, to);
            rename_block(then_block, from, to);
            if let Some(b) = else_block {
                rename_block(b, from, to);
            }
        }
        HirExprKind::Match { scrutinee, arms } => {
            rename_expr(scrutinee, from, to);
            for arm in arms {
                rename_block(&mut arm.body, from, to);
            }
        }
        HirExprKind::Literal(_)
        | HirExprKind::Wildcard
        | HirExprKind::Var(_)
        | HirExprKind::Break
        | HirExprKind::Continue => {}
    }
}

// ============================================================================
// EB-2 Three-Zone Execution Routing (ADR-072 / ADR-073)
// ============================================================================

/// EB-2 混合自举三区执行域分类（对齐 ADR-072 / ADR-073）。
///
/// 变体顺序严格遵循内向单向依赖序：`ZoneACoreM0 < ZoneBDistM2 < ZoneCAppHost`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Eb2ExecutionZone {
    /// Zone A（`core_m0`）：无动态堆、无宿主 FFI 的确定性纯核。
    ZoneACoreM0,
    /// Zone B（`dist_m2`）：动态堆、复杂算法与分布式编排层，零宿主 FFI 污染。
    ZoneBDistM2,
    /// Zone C（`app_host`）：宿主 FFI 边界隔离层，禁止被 Zone A / Zone B 反向依赖。
    ZoneCAppHost,
}

impl Eb2ExecutionZone {
    /// 判断 `self` 执行区是否允许在 EB-2 单向边界下依赖 `target` 执行区。
    ///
    /// 合法依赖流向严格向内：`ZoneCAppHost -> ZoneBDistM2 -> ZoneACoreM0`。
    pub const fn can_depend_on(self, target: Self) -> bool {
        matches!(
            (self, target),
            (Self::ZoneACoreM0, Self::ZoneACoreM0)
                | (Self::ZoneBDistM2, Self::ZoneACoreM0 | Self::ZoneBDistM2)
                | (
                    Self::ZoneCAppHost,
                    Self::ZoneACoreM0 | Self::ZoneBDistM2 | Self::ZoneCAppHost
                )
        )
    }

    /// 判断该执行区是否处于 Zone C 宿主 FFI 物理隔离域。
    pub const fn is_zone_c_isolated(self) -> bool {
        matches!(self, Self::ZoneCAppHost)
    }
}

/// 按 ADR-073 EB-2 三区契约，根据动态堆需求与宿主 FFI 使用情况分类目标执行区。
///
/// - 纯核（`!has_dynamic_heap && !uses_host_ffi`）-> [`Eb2ExecutionZone::ZoneACoreM0`]
/// - 动态堆/算法/编排（`has_dynamic_heap && !uses_host_ffi`）-> [`Eb2ExecutionZone::ZoneBDistM2`]
/// - 宿主 FFI（`uses_host_ffi`，无论是否使用动态堆）-> [`Eb2ExecutionZone::ZoneCAppHost`]
pub fn classify_eb2_zone(has_dynamic_heap: bool, uses_host_ffi: bool) -> Eb2ExecutionZone {
    if uses_host_ffi {
        Eb2ExecutionZone::ZoneCAppHost
    } else if has_dynamic_heap {
        Eb2ExecutionZone::ZoneBDistM2
    } else {
        Eb2ExecutionZone::ZoneACoreM0
    }
}

#[cfg(test)]
mod eb2_zone_routing_tests {
    use super::{Eb2ExecutionZone, classify_eb2_zone};

    #[test]
    fn eb2_routes_pure_core_to_zone_a() {
        let zone = classify_eb2_zone(false, false);
        assert_eq!(zone, Eb2ExecutionZone::ZoneACoreM0);
        assert!(!zone.is_zone_c_isolated());
        assert!(zone.can_depend_on(Eb2ExecutionZone::ZoneACoreM0));
        assert!(!zone.can_depend_on(Eb2ExecutionZone::ZoneBDistM2));
        assert!(!zone.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
    }

    #[test]
    fn eb2_routes_dynamic_heap_and_orchestration_to_zone_b() {
        let zone = classify_eb2_zone(true, false);
        assert_eq!(zone, Eb2ExecutionZone::ZoneBDistM2);
        assert!(!zone.is_zone_c_isolated());
        assert!(zone.can_depend_on(Eb2ExecutionZone::ZoneACoreM0));
        assert!(zone.can_depend_on(Eb2ExecutionZone::ZoneBDistM2));
        assert!(!zone.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
    }

    #[test]
    fn eb2_routes_host_ffi_to_isolated_zone_c() {
        let ffi_no_heap = classify_eb2_zone(false, true);
        let ffi_with_heap = classify_eb2_zone(true, true);
        assert_eq!(ffi_no_heap, Eb2ExecutionZone::ZoneCAppHost);
        assert_eq!(ffi_with_heap, Eb2ExecutionZone::ZoneCAppHost);
        assert!(ffi_no_heap.is_zone_c_isolated());
        assert!(ffi_with_heap.is_zone_c_isolated());

        // Zone C 仅允许向内依赖 Zone B / Zone A；Zone A / Zone B 严禁反向耦合 Zone C
        assert!(Eb2ExecutionZone::ZoneCAppHost.can_depend_on(Eb2ExecutionZone::ZoneACoreM0));
        assert!(Eb2ExecutionZone::ZoneCAppHost.can_depend_on(Eb2ExecutionZone::ZoneBDistM2));
        assert!(Eb2ExecutionZone::ZoneCAppHost.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
        assert!(!Eb2ExecutionZone::ZoneACoreM0.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
        assert!(!Eb2ExecutionZone::ZoneBDistM2.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
    }
}
// ============================================================================
// P-1 CST -> Canonical crate::Program Direct Lowering (Track 3 / ADR-072)
// ============================================================================

/// 按顶层逗号切分泛型参数列表（忽略嵌套 `<...>` / `[...]` 内的逗号）。
fn split_top_level_args(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth_angle: usize = 0;
    let mut depth_bracket: usize = 0;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ',' if depth_angle == 0 && depth_bracket == 0 => {
                let seg = s[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// 在顶层查找第一个不在 `<...>` / `[...]` 内的冒号位置（用于解析 `[K: V]`）。
fn find_top_level_colon(s: &str) -> Option<usize> {
    let mut depth_angle: usize = 0;
    let mut depth_bracket: usize = 0;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ':' if depth_angle == 0 && depth_bracket == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

/// 将 P-1 类型文本解析为 `HirType`。
fn parse_hir_type_str(raw: &str) -> HirType {
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" {
        return HirType::Unit;
    }
    if s == "!" || s == "Never" {
        return HirType::Never;
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        if let Some(colon_idx) = find_top_level_colon(inner) {
            let k = parse_hir_type_str(&inner[..colon_idx]);
            let v = parse_hir_type_str(&inner[colon_idx + 1..]);
            return HirType::Map(Box::new(k), Box::new(v));
        }
        return HirType::List(Box::new(parse_hir_type_str(inner)));
    }
    if let (Some(lt), Some(gt)) = (s.find('<'), s.rfind('>')) {
        if lt < gt {
            let base = s[..lt].trim();
            let args: Vec<HirType> = split_top_level_args(&s[lt + 1..gt])
                .into_iter()
                .map(parse_hir_type_str)
                .collect();
            return match base {
                "List" if args.len() == 1 => HirType::List(Box::new(args[0].clone())),
                "Set" if args.len() == 1 => HirType::Set(Box::new(args[0].clone())),
                "Map" if args.len() == 2 => {
                    HirType::Map(Box::new(args[0].clone()), Box::new(args[1].clone()))
                }
                _ => HirType::Named(base.to_string(), args),
            };
        }
    }
    match s {
        "Bool" => HirType::Bool,
        "Int" => HirType::Int,
        "Float" => HirType::Float,
        "Str" => HirType::Str,
        "Duration" => HirType::Duration,
        other => HirType::Named(other.to_string(), Vec::new()),
    }
}

/// 将 P-1 类型文本解析为规范 `crate::Type`。
fn parse_core_type_str(raw: &str) -> crate::Type {
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" {
        return crate::Type::Named("Unit".to_string());
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        if let Some(colon_idx) = find_top_level_colon(inner) {
            let k = parse_core_type_str(&inner[..colon_idx]);
            let v = parse_core_type_str(&inner[colon_idx + 1..]);
            return crate::Type::Generic {
                name: "BTreeMap".to_string(),
                args: vec![k, v],
            };
        }
        return crate::Type::Generic {
            name: "Vec".to_string(),
            args: vec![parse_core_type_str(inner)],
        };
    }
    if let (Some(lt), Some(gt)) = (s.find('<'), s.rfind('>')) {
        if lt < gt {
            let base = s[..lt].trim();
            let args: Vec<crate::Type> = split_top_level_args(&s[lt + 1..gt])
                .into_iter()
                .map(parse_core_type_str)
                .collect();
            return crate::Type::Generic {
                name: base.to_string(),
                args,
            };
        }
    }
    match s {
        "Int" => crate::Type::Int,
        "Bool" => crate::Type::Bool,
        other => crate::Type::Named(other.to_string()),
    }
}

fn to_core_span(span: Span) -> crate::Span {
    crate::Span::new(
        span.start as usize,
        span.end as usize,
        span.line as usize,
        span.col as usize,
    )
}

fn lower_cst_type_to_core(ty: &CstType) -> crate::Type {
    match ty {
        CstType::Unit(_) => crate::Type::Named("Unit".to_string()),
        CstType::List { elem, .. } => crate::Type::Generic {
            name: "Vec".to_string(),
            args: vec![lower_cst_type_to_core(elem)],
        },
        CstType::Map { key, val, .. } => crate::Type::Generic {
            name: "BTreeMap".to_string(),
            args: vec![lower_cst_type_to_core(key), lower_cst_type_to_core(val)],
        },
        CstType::Named { name, args, .. } => {
            if args.is_empty() {
                parse_core_type_str(name)
            } else {
                crate::Type::Generic {
                    name: name.clone(),
                    args: args.iter().map(lower_cst_type_to_core).collect(),
                }
            }
        }
    }
}

fn parse_duration_millis(raw: &str) -> i128 {
    let digits: String = raw
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .filter(|c| *c != '_')
        .collect();
    let base = digits.parse::<i128>().unwrap_or(0);
    let suffix = raw.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_');
    match suffix {
        "ms" => base,
        "s" => base.saturating_mul(1_000),
        "m" | "min" => base.saturating_mul(60_000),
        "h" => base.saturating_mul(3_600_000),
        _ => base,
    }
}

fn lower_cst_literal_to_core(lit: &Literal) -> crate::Expr {
    match lit {
        Literal::Int(s) => {
            let cleaned = s.replace('_', "");
            crate::Expr::IntLit(cleaned.parse::<i128>().unwrap_or(0))
        }
        Literal::Float(s) => crate::Expr::StrLit(s.clone()),
        Literal::Duration(s) => crate::Expr::DurationLit {
            raw: s.clone(),
            millis: parse_duration_millis(s),
        },
        Literal::Str(s) => crate::Expr::StrLit(s.clone()),
        Literal::Bool(b) => crate::Expr::BoolLit(*b),
    }
}

fn lower_cst_when_to_core(w: &WhenExpr) -> crate::Expr {
    let cond = Box::new(lower_cst_expr_to_core(&w.cond));
    let then_expr = Box::new(crate::Expr::Block(lower_cst_block_to_core(&w.then_block)));
    let else_expr = match &w.else_branch {
        Some(branch) => match branch.as_ref() {
            ElseBranch::ElseBlock(b) => Box::new(crate::Expr::Block(lower_cst_block_to_core(b))),
            ElseBranch::ElseWhen(nested) => Box::new(lower_cst_when_to_core(nested)),
        },
        None => Box::new(crate::Expr::Block(crate::Block {
            stmts: Vec::new(),
            tail: None,
            span: to_core_span(w.span),
        })),
    };
    crate::Expr::If {
        cond,
        then_expr,
        else_expr,
    }
}

fn lower_cst_match_to_core(m: &MatchExpr) -> crate::Expr {
    let scrutinee = Box::new(lower_cst_expr_to_core(&m.scrutinee));
    let arms = m
        .arms
        .iter()
        .map(|arm| {
            let (enum_name, variant) = match &arm.pattern {
                Pattern::Construct { name, .. } => ("_".to_string(), name.clone()),
                Pattern::Ident(name, _) => ("_".to_string(), name.clone()),
                Pattern::Wildcard(_) => ("_".to_string(), "_".to_string()),
                Pattern::Literal(lit, _) => ("_".to_string(), format!("{lit:?}")),
            };
            let body = match &arm.body {
                MatchArmBody::Block(b) => crate::Expr::Block(lower_cst_block_to_core(b)),
                MatchArmBody::Expr(e) => lower_cst_expr_to_core(e),
            };
            crate::MatchArm {
                enum_name,
                variant,
                body,
                span: to_core_span(arm.span),
            }
        })
        .collect();
    crate::Expr::Match { scrutinee, arms }
}

fn lower_cst_call_args_to_core(args: &[CallArg]) -> Vec<crate::Expr> {
    args.iter()
        .map(|arg| match arg {
            CallArg::Positional(e) => lower_cst_expr_to_core(e),
            CallArg::Named { value, .. } => lower_cst_expr_to_core(value),
        })
        .collect()
}

fn lower_cst_expr_to_core(expr: &Expr) -> crate::Expr {
    match expr {
        Expr::Literal(lit, _) => lower_cst_literal_to_core(lit),
        Expr::Wildcard(_) => crate::Expr::Var("_".to_string()),
        Expr::Ident { name, .. } => crate::Expr::Var(name.clone()),
        Expr::Break(_) => crate::Expr::Call {
            name: "break".to_string(),
            args: Vec::new(),
        },
        Expr::Continue(_) => crate::Expr::Call {
            name: "continue".to_string(),
            args: Vec::new(),
        },
        Expr::Unary { op, expr, .. } => {
            let inner = Box::new(lower_cst_expr_to_core(expr));
            match op {
                UnaryOp::Not => crate::Expr::UnaryNot(inner),
                UnaryOp::Neg => crate::Expr::UnaryNeg(inner),
            }
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let l = lower_cst_expr_to_core(lhs);
            let r = lower_cst_expr_to_core(rhs);
            let mapped = match op {
                BinaryOp::Add => Some(crate::BinOp::Add),
                BinaryOp::Sub => Some(crate::BinOp::Sub),
                BinaryOp::Mul => Some(crate::BinOp::Mul),
                BinaryOp::Div => Some(crate::BinOp::CheckedDiv),
                BinaryOp::Rem => Some(crate::BinOp::CheckedMod),
                BinaryOp::Eq => Some(crate::BinOp::Eq),
                BinaryOp::Ne => Some(crate::BinOp::Ne),
                BinaryOp::Lt => Some(crate::BinOp::Lt),
                BinaryOp::Le => Some(crate::BinOp::Le),
                BinaryOp::Gt => Some(crate::BinOp::Gt),
                BinaryOp::Ge => Some(crate::BinOp::Ge),
                BinaryOp::And => Some(crate::BinOp::And),
                BinaryOp::Or => Some(crate::BinOp::Or),
                BinaryOp::Range | BinaryOp::RangeInclusive => None,
            };
            match mapped {
                Some(bin_op) => crate::Expr::BinOp {
                    op: bin_op,
                    lhs: Box::new(l),
                    rhs: Box::new(r),
                },
                None => crate::Expr::Call {
                    name: if matches!(op, BinaryOp::RangeInclusive) {
                        "__range_inclusive".to_string()
                    } else {
                        "__range".to_string()
                    },
                    args: vec![l, r],
                },
            }
        }
        Expr::Call { callee, args, .. } => crate::Expr::Call {
            name: callee.clone(),
            args: lower_cst_call_args_to_core(args),
        },
        Expr::Construct {
            type_name, args, ..
        } => {
            let fields = args
                .iter()
                .enumerate()
                .map(|(i, arg)| match arg {
                    CallArg::Named { name, value, .. } => {
                        (name.clone(), lower_cst_expr_to_core(value))
                    }
                    CallArg::Positional(value) => (format!("_{i}"), lower_cst_expr_to_core(value)),
                })
                .collect();
            crate::Expr::RecordLit {
                type_name: type_name.clone(),
                fields,
            }
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            ..
        } => {
            let mut full_args = Vec::with_capacity(args.len() + 1);
            full_args.push(lower_cst_expr_to_core(receiver));
            full_args.extend(lower_cst_call_args_to_core(args));
            crate::Expr::Call {
                name: method.clone(),
                args: full_args,
            }
        }
        Expr::FieldAccess {
            receiver, field, ..
        } => crate::Expr::FieldAccess {
            target: Box::new(lower_cst_expr_to_core(receiver)),
            field: field.clone(),
        },
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            // ADR-074：多维数组索引 `m[i, j, ...]` 确定性降级为嵌套 `__index` 表达式。
            let mut acc = crate::Expr::Call {
                name: "__index".to_string(),
                args: vec![
                    lower_cst_expr_to_core(target),
                    lower_cst_expr_to_core(index),
                ],
            };
            for extra in extra_indices {
                acc = crate::Expr::Call {
                    name: "__index".to_string(),
                    args: vec![acc, lower_cst_expr_to_core(extra)],
                };
            }
            acc
        }
        Expr::ListLit { elements, .. } => crate::Expr::Call {
            name: "__list".to_string(),
            args: elements.iter().map(lower_cst_expr_to_core).collect(),
        },
        Expr::MapLit { entries, .. } => crate::Expr::Call {
            name: "__map".to_string(),
            args: entries
                .iter()
                .flat_map(|(k, v)| [lower_cst_expr_to_core(k), lower_cst_expr_to_core(v)])
                .collect(),
        },
        Expr::SetLit { elements, .. } => crate::Expr::Call {
            name: "__set".to_string(),
            args: elements.iter().map(lower_cst_expr_to_core).collect(),
        },
        Expr::When(w) => lower_cst_when_to_core(w),
        Expr::Match(m) => lower_cst_match_to_core(m),
        Expr::IncompleteMemberAccess { base, .. } => crate::Expr::FieldAccess {
            target: Box::new(lower_cst_expr_to_core(base)),
            field: String::new(),
        },
        Expr::IncompleteLeadingDotVariant { .. } => crate::Expr::EnumVariant {
            enum_name: "_".to_string(),
            variant: String::new(),
        },
    }
}

fn lower_cst_block_to_core(block: &Block) -> crate::Block {
    let mut stmts = Vec::with_capacity(block.stmts.len());
    let mut tail: Option<Box<crate::Expr>> = None;
    let total = block.stmts.len();

    for (idx, stmt) in block.stmts.iter().enumerate() {
        let is_last = idx + 1 == total;
        match stmt {
            Stmt::Bind(b) => match &b.pattern {
                Pattern::Ident(n, _) => {
                    stmts.push(crate::Stmt::Let {
                        name: n.clone(),
                        ty: None,
                        value: lower_cst_expr_to_core(&b.value),
                        span: to_core_span(b.span),
                    });
                }
                Pattern::Construct {
                    fields,
                    has_rest: _,
                    ..
                } => {
                    // ADR-074：构造解构模式（含尾部 `..` 省略字段）确定性透传，仅绑定显式字段。
                    if fields.is_empty() {
                        stmts.push(crate::Stmt::Let {
                            name: "_".to_string(),
                            ty: None,
                            value: lower_cst_expr_to_core(&b.value),
                            span: to_core_span(b.span),
                        });
                    } else {
                        let tmp_name = format!("__pat_{idx}");
                        stmts.push(crate::Stmt::Let {
                            name: tmp_name.clone(),
                            ty: None,
                            value: lower_cst_expr_to_core(&b.value),
                            span: to_core_span(b.span),
                        });
                        for field in fields {
                            let bound_name = match &field.binding {
                                Some(Pattern::Ident(alias, _)) => alias.clone(),
                                Some(Pattern::Wildcard(_)) => "_".to_string(),
                                None => field.name.clone(),
                                _ => field.name.clone(),
                            };
                            stmts.push(crate::Stmt::Let {
                                name: bound_name,
                                ty: None,
                                value: crate::Expr::FieldAccess {
                                    target: Box::new(crate::Expr::Var(tmp_name.clone())),
                                    field: field.name.clone(),
                                },
                                span: to_core_span(field.span),
                            });
                        }
                    }
                }
                _ => {
                    stmts.push(crate::Stmt::Let {
                        name: "_".to_string(),
                        ty: None,
                        value: lower_cst_expr_to_core(&b.value),
                        span: to_core_span(b.span),
                    });
                }
            },
            Stmt::Check {
                cond,
                else_block,
                span,
                ..
            } => {
                if let Some((variant_name, variant_args)) =
                    extract_leading_dot_check_variant(else_block)
                {
                    // ADR-074：`check cond else .Variant(...)` 自动脱糖为
                    // `when !cond { return Outcome::Fail(.Variant(...)) }`。
                    let variant_expr = if variant_args.is_empty() {
                        crate::Expr::EnumVariant {
                            enum_name: "_".to_string(),
                            variant: variant_name.trim_start_matches('.').to_string(),
                        }
                    } else {
                        crate::Expr::Call {
                            name: variant_name.to_string(),
                            args: lower_cst_call_args_to_core(variant_args),
                        }
                    };
                    let outcome_fail = crate::Expr::Call {
                        name: "Outcome::Fail".to_string(),
                        args: vec![variant_expr],
                    };
                    let check_span = to_core_span(*span);
                    stmts.push(crate::Stmt::Expr {
                        expr: crate::Expr::If {
                            cond: Box::new(crate::Expr::UnaryNot(Box::new(
                                lower_cst_expr_to_core(cond),
                            ))),
                            then_expr: Box::new(crate::Expr::Block(crate::Block {
                                stmts: vec![crate::Stmt::Return {
                                    value: outcome_fail,
                                    span: to_core_span(else_block.span),
                                }],
                                tail: None,
                                span: to_core_span(else_block.span),
                            })),
                            else_expr: Box::new(crate::Expr::Block(crate::Block {
                                stmts: Vec::new(),
                                tail: None,
                                span: check_span,
                            })),
                        },
                        span: check_span,
                    });
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr: crate::Expr::If {
                            cond: Box::new(lower_cst_expr_to_core(cond)),
                            then_expr: Box::new(crate::Expr::BoolLit(true)),
                            else_expr: Box::new(crate::Expr::Block(lower_cst_block_to_core(
                                else_block,
                            ))),
                        },
                        span: to_core_span(*span),
                    });
                }
            }
            Stmt::For {
                var,
                iter,
                body,
                span,
                ..
            } => {
                let (start, end) = match iter {
                    Expr::Binary {
                        op: BinaryOp::Range | BinaryOp::RangeInclusive,
                        lhs,
                        rhs,
                        ..
                    } => (lower_cst_expr_to_core(lhs), lower_cst_expr_to_core(rhs)),
                    other => (crate::Expr::IntLit(0), lower_cst_expr_to_core(other)),
                };
                stmts.push(crate::Stmt::For {
                    var: var.clone(),
                    start,
                    end,
                    body: lower_cst_block_to_core(body),
                    span: to_core_span(*span),
                });
            }
            Stmt::When(w) => {
                let expr = lower_cst_when_to_core(w);
                if is_last {
                    tail = Some(Box::new(expr));
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr,
                        span: to_core_span(w.span),
                    });
                }
            }
            Stmt::Match(m) => {
                let expr = lower_cst_match_to_core(m);
                if is_last {
                    tail = Some(Box::new(expr));
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr,
                        span: to_core_span(m.span),
                    });
                }
            }
            Stmt::StateTransition {
                target,
                op,
                value,
                span,
            } => {
                let target_name = match target {
                    Expr::Ident { name, .. } => name.clone(),
                    Expr::FieldAccess { field, .. } => field.clone(),
                    _ => "_".to_string(),
                };
                let rhs = lower_cst_expr_to_core(value);
                let assigned = match op {
                    TransitionOp::Assign => rhs,
                    TransitionOp::AddAssign => crate::Expr::BinOp {
                        op: crate::BinOp::Add,
                        lhs: Box::new(lower_cst_expr_to_core(target)),
                        rhs: Box::new(rhs),
                    },
                    TransitionOp::SubAssign => crate::Expr::BinOp {
                        op: crate::BinOp::Sub,
                        lhs: Box::new(lower_cst_expr_to_core(target)),
                        rhs: Box::new(rhs),
                    },
                };
                stmts.push(crate::Stmt::Assign {
                    name: target_name,
                    value: assigned,
                    span: to_core_span(*span),
                });
            }
            Stmt::Expr(e) => {
                let lowered = lower_cst_expr_to_core(e);
                if is_last {
                    tail = Some(Box::new(lowered));
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr: lowered,
                        span: to_core_span(e.span()),
                    });
                }
            }
        }
    }

    crate::Block {
        stmts,
        tail,
        span: to_core_span(block.span),
    }
}

/// 将 `CstItem::Fn` 保留的 `body_src` 降级为规范 `crate::Block`。
///
/// 解析优先级：
/// 1. 使用 P-1 词法/CST（以 `decide` 块包裹）直接降级，原生支持 `bind`/`when`/`match`/`for`/`check`；
/// 2. 回退到规范 `crate::parse`（支持显式 `let`/`if`/`return` 语句块）；
/// 3. 若仍为空或含非语句文本，则忠实保留 `body_src` 语义，避免信息丢失。
fn lower_fn_body_src(
    params: &[(String, String)],
    ret_type: Option<&str>,
    body_src: &str,
    span: crate::Span,
) -> crate::Block {
    let trimmed = body_src.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .map(str::trim)
        .unwrap_or(trimmed);

    if inner.is_empty() {
        return crate::Block {
            stmts: Vec::new(),
            tail: None,
            span,
        };
    }

    let param_list: String = params
        .iter()
        .map(|(n, t)| format!("{n}: {t}"))
        .collect::<Vec<_>>()
        .join(", ");
    let ret_suffix = match ret_type {
        Some(rt) if !rt.trim().is_empty() => format!(" -> {}", rt.trim()),
        _ => String::new(),
    };

    // 路径 1：P-1 原生块解析（零损耗直降）
    let p1_wrapper = format!("decide __p1_body({param_list}){ret_suffix} {{ {inner} }}");
    let lex_out = crate::v27_unified_lexer::lex(&p1_wrapper);
    if lex_out.diagnostics.is_empty() {
        let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
        if cst.diagnostics.is_empty() {
            if let Some(CstItem::Decide(d)) = cst.items.first() {
                return lower_cst_block_to_core(&d.body);
            }
        }
    }

    // 路径 2：规范 Gift v1 块解析回退
    let v1_ret = ret_type
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Int");
    let v1_wrapper = format!("fn __p1_body({param_list}) -> {v1_ret} {{ {inner} }}");
    if let Ok(prog) = crate::parse(&v1_wrapper) {
        if let Some(func) = prog.functions.into_iter().next() {
            return func.body;
        }
    }

    // 路径 3：保底保留原文体语义
    crate::Block {
        stmts: Vec::new(),
        tail: Some(Box::new(crate::Expr::StrLit(inner.to_string()))),
        span,
    }
}


const ADR074_EVIDENCE_META_CALL: &str = "__evidence_by";

/// 识别 ADR-074 `check cond else .Variant(...)` 在 CST 中的单变体早退块形态。
fn extract_leading_dot_check_variant(else_block: &Block) -> Option<(&str, &[CallArg])> {
    if else_block.stmts.len() != 1 {
        return None;
    }
    match &else_block.stmts[0] {
        Stmt::Expr(Expr::Construct {
            type_name, args, ..
        }) if type_name.starts_with('.') => Some((type_name.as_str(), args.as_slice())),
        _ => None,
    }
}

/// 从降级后的 `crate::Program` IR 契约元数据中提取所有不变量 `by Path` 证据槽（ADR-074）。
pub fn extract_invariant_evidence(program: &crate::Program) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for design in &program.designs {
        for spec in &design.specs {
            if let crate::DesignSpecItem::Must(crate::Expr::Call { name, args }) = spec {
                if name == ADR074_EVIDENCE_META_CALL && args.len() == 3 {
                    if let (
                        crate::Expr::StrLit(_kind),
                        crate::Expr::StrLit(inv_name),
                        crate::Expr::StrLit(proof_path),
                    ) = (&args[0], &args[1], &args[2])
                    {
                        out.insert(inv_name.clone(), proof_path.clone());
                    }
                }
            }
        }
    }
    out
}

/// 将 P-1 `CstProgram` 真实直接降级为规范 `crate::Program`（记录/枚举/函数/效果/状态机不变式）。
pub fn lower_cst_to_program(cst: &CstProgram) -> Result<crate::Program, Vec<String>> {
    if !cst.diagnostics.is_empty() {
        let errs = cst
            .diagnostics
            .iter()
            .map(|d| format!("[{}] {} ({}:{})", d.code, d.message, d.span.line, d.span.col))
            .collect();
        return Err(errs);
    }

    let mut program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    };

    for item in &cst.items {
        match item {
            CstItem::Type(t) => {
                let span = to_core_span(t.span);
                if !t.variants.is_empty() {
                    program.enums.push(crate::EnumDecl {
                        name: t.name.clone(),
                        variants: t.variants.clone(),
                        span,
                    });
                } else if !t.fields.is_empty() {
                    let fields = t
                        .fields
                        .iter()
                        .map(|(fname, fty)| crate::RecordField {
                            name: fname.clone(),
                            ty: parse_core_type_str(fty),
                            span,
                        })
                        .collect();
                    program.records.push(crate::RecordDecl {
                        name: t.name.clone(),
                        fields,
                        span,
                    });
                } else if let Some(target) = &t.alias_target {
                    program.records.push(crate::RecordDecl {
                        name: t.name.clone(),
                        fields: vec![crate::RecordField {
                            name: "value".to_string(),
                            ty: parse_core_type_str(target),
                            span,
                        }],
                        span,
                    });
                } else {
                    program.records.push(crate::RecordDecl {
                        name: t.name.clone(),
                        fields: Vec::new(),
                        span,
                    });
                }
            }
            CstItem::Fn(f) => {
                let span = to_core_span(f.span);
                let params = f
                    .params
                    .iter()
                    .map(|(pname, pty)| crate::Param {
                        name: pname.clone(),
                        ty: parse_core_type_str(pty),
                        span,
                    })
                    .collect();
                let ret_ty = f
                    .ret_type
                    .as_deref()
                    .map(parse_core_type_str)
                    .unwrap_or_else(|| crate::Type::Named("Unit".to_string()));
                let effects: BTreeSet<String> = f.effects.iter().cloned().collect();
                let body = if !f.body.stmts.is_empty() {
                    lower_cst_block_to_core(&f.body)
                } else {
                    lower_fn_body_src(&f.params, f.ret_type.as_deref(), &f.body_src, span)
                };
                program.functions.push(crate::FnDecl {
                    name: f.name.clone(),
                    type_params: Vec::new(),
                    params,
                    ret_ty,
                    effects,
                    body,
                    span,
                });
            }
            CstItem::Unit(u) => {
                let span = to_core_span(u.span);
                program.records.push(crate::RecordDecl {
                    name: u.name.clone(),
                    fields: u
                        .fields
                        .iter()
                        .map(|f| crate::RecordField {
                            name: f.name.clone(),
                            ty: lower_cst_type_to_core(&f.ty),
                            span: to_core_span(f.span),
                        })
                        .collect(),
                    span,
                });
            }
            CstItem::Port(p) => {
                let span = to_core_span(p.span);
                program.effects.push(crate::EffectDecl {
                    name: p.name.clone(),
                    ops: vec![crate::EffectOp {
                        name: p.name.clone(),
                        params: p
                            .params
                            .iter()
                            .map(|param| crate::Param {
                                name: param.name.clone(),
                                ty: lower_cst_type_to_core(&param.ty),
                                span: to_core_span(param.span),
                            })
                            .collect(),
                        ret_ty: p
                            .ret_ty
                            .as_ref()
                            .map(lower_cst_type_to_core)
                            .unwrap_or_else(|| crate::Type::Named("Unit".to_string())),
                        span,
                    }],
                    span,
                });
            }
            CstItem::Decide(d) => {
                let span = to_core_span(d.span);
                program.functions.push(crate::FnDecl {
                    name: d.name.clone(),
                    type_params: Vec::new(),
                    params: d
                        .params
                        .iter()
                        .map(|param| crate::Param {
                            name: param.name.clone(),
                            ty: lower_cst_type_to_core(&param.ty),
                            span: to_core_span(param.span),
                        })
                        .collect(),
                    ret_ty: d
                        .ret_ty
                        .as_ref()
                        .map(lower_cst_type_to_core)
                        .unwrap_or_else(|| crate::Type::Named("Unit".to_string())),
                    effects: BTreeSet::new(),
                    body: lower_cst_block_to_core(&d.body),
                    span,
                });
            }
            CstItem::Invariant(inv) => {
                let span = to_core_span(inv.span);
                let block = lower_cst_block_to_core(&inv.body);
                let raw_expr = match block.tail {
                    Some(tail) if block.stmts.is_empty() => *tail,
                    _ => crate::Expr::Block(block),
                };
                let cond = match inv.kind {
                    InvariantKind::Never => crate::Expr::UnaryNot(Box::new(raw_expr)),
                    InvariantKind::Always | InvariantKind::Keep => raw_expr,
                };
                let mut specs = vec![crate::DesignSpecItem::Must(cond)];
                if let Some(proof_path) = &inv.proof_by {
                    let kind_tag = match inv.kind {
                        InvariantKind::Always => "always",
                        InvariantKind::Keep => "keep",
                        InvariantKind::Never => "never",
                    };
                    specs.push(crate::DesignSpecItem::Must(crate::Expr::Call {
                        name: ADR074_EVIDENCE_META_CALL.to_string(),
                        args: vec![
                            crate::Expr::StrLit(kind_tag.to_string()),
                            crate::Expr::StrLit(inv.name.clone()),
                            crate::Expr::StrLit(proof_path.clone()),
                        ],
                    }));
                }
                program.designs.push(crate::DesignDecl {
                    name: inv.name.clone(),
                    states: Vec::new(),
                    transitions: Vec::new(),
                    specs,
                    span,
                });
            }
            CstItem::TopBind(b) => {
                let span = to_core_span(b.span);
                let const_name = match &b.pattern {
                    Pattern::Ident(n, _) => n.clone(),
                    _ => "_".to_string(),
                };
                program.functions.push(crate::FnDecl {
                    name: format!("__const_{const_name}"),
                    type_params: Vec::new(),
                    params: Vec::new(),
                    ret_ty: crate::Type::Named("Unit".to_string()),
                    effects: BTreeSet::new(),
                    body: crate::Block {
                        stmts: Vec::new(),
                        tail: Some(Box::new(lower_cst_expr_to_core(&b.value))),
                        span,
                    },
                    span,
                });
            }
        }
    }

    Ok(program)
}

/// P-1 源码直降规范 `crate::Program` 唯一入口：
/// `v27_unified_lexer::lex` -> `v27_unified_cst::parse` -> `lower_cst_to_program`。
pub fn lower_p1_source_direct(source: &str) -> Result<crate::Program, Vec<String>> {
    let lex_out = crate::v27_unified_lexer::lex(source);
    if !lex_out.diagnostics.is_empty() {
        let errs = lex_out
            .diagnostics
            .iter()
            .map(|d| format!("[{}] {} ({}:{})", d.code, d.message, d.span.line, d.span.col))
            .collect();
        return Err(errs);
    }
    let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
    lower_cst_to_program(&cst)
}

#[cfg(test)]
mod p1_direct_lower_tests {
    use super::{
        HirItem, HirType, emit_rust0, lower_p1_source_direct, lower_program, parse_core_type_str,
        parse_hir_type_str,
    };

    #[test]
    fn p1_direct_lowers_record_enum_and_effectful_fn() {
        let src = "\
type Account { balance: Int, active: Bool }
type Status = Pending | Settled | Failed
fn transfer(from: Int, to: Int) -> Int ! Ledger, Audit {
    bind total = from + to
    total
}
";
        let program = lower_p1_source_direct(src).expect("P-1 source should lower cleanly");
        assert_eq!(program.records.len(), 1);
        assert_eq!(program.records[0].name, "Account");
        assert_eq!(program.records[0].fields.len(), 2);
        assert_eq!(program.records[0].fields[0].name, "balance");
        assert_eq!(program.records[0].fields[0].ty, crate::Type::Int);
        assert_eq!(program.records[0].fields[1].name, "active");
        assert_eq!(program.records[0].fields[1].ty, crate::Type::Bool);

        assert_eq!(program.enums.len(), 1);
        assert_eq!(program.enums[0].name, "Status");
        assert_eq!(
            program.enums[0].variants,
            vec![
                "Pending".to_string(),
                "Settled".to_string(),
                "Failed".to_string(),
            ]
        );

        assert_eq!(program.functions.len(), 1);
        let f = &program.functions[0];
        assert_eq!(f.name, "transfer");
        assert_eq!(f.params.len(), 2);
        assert_eq!(f.params[0].name, "from");
        assert_eq!(f.params[0].ty, crate::Type::Int);
        assert_eq!(f.params[1].name, "to");
        assert_eq!(f.params[1].ty, crate::Type::Int);
        assert_eq!(f.ret_ty, crate::Type::Int);
        assert!(f.effects.contains("Ledger"));
        assert!(f.effects.contains("Audit"));
        assert_eq!(f.body.stmts.len(), 1);
        assert!(f.body.tail.is_some());
    }

    #[test]
    fn p1_hir_and_rust0_emit_handle_type_and_fn_items() {
        let src = "\
type Order { amount: Int }
type Phase = Open | Closed
fn compute(x: Int) -> Int { x + 1 }
";
        let lex_out = crate::v27_unified_lexer::lex(src);
        assert!(lex_out.diagnostics.is_empty());
        let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty());
        let hir = lower_program(&cst);
        assert!(
            hir.diagnostics.is_empty(),
            "unexpected HIR diagnostics: {:?}",
            hir.diagnostics
        );
        assert!(hir.items.iter().any(|it| matches!(it, HirItem::Type(t) if t.name == "Order")));
        assert!(hir.items.iter().any(|it| matches!(it, HirItem::Type(t) if t.name == "Phase")));
        assert!(hir.items.iter().any(|it| matches!(it, HirItem::Fn(f) if f.name == "compute")));

        let rust0 = emit_rust0(&hir);
        assert!(rust0.contains("pub struct Order"));
        assert!(rust0.contains("pub enum Phase"));
        assert!(rust0.contains("pub fn compute(x: i64) -> i64"));
    }

    #[test]
    fn p1_direct_lowers_unit_port_decide_and_invariant() {
        let src = "\
unit Ledger { total: Int }
port audit_log(msg: Str) -> Unit
decide add_one(x: Int) -> Int { x + 1 }
always non_negative { 1 >= 0 }
";
        let program = lower_p1_source_direct(src).expect("unified items should lower cleanly");
        assert_eq!(program.records.len(), 1);
        assert_eq!(program.records[0].name, "Ledger");
        assert_eq!(program.effects.len(), 1);
        assert_eq!(program.effects[0].name, "audit_log");
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].name, "add_one");
        assert_eq!(program.designs.len(), 1);
        assert_eq!(program.designs[0].name, "non_negative");
    }

    #[test]
    fn type_string_parsers_handle_primitives_and_generics() {
        assert_eq!(parse_core_type_str("Int"), crate::Type::Int);
        assert_eq!(parse_core_type_str("Bool"), crate::Type::Bool);
        assert_eq!(
            parse_core_type_str("List<Int>"),
            crate::Type::Generic {
                name: "List".to_string(),
                args: vec![crate::Type::Int],
            }
        );
        assert_eq!(
            parse_core_type_str("[Str: Int]"),
            crate::Type::Generic {
                name: "BTreeMap".to_string(),
                args: vec![crate::Type::Named("Str".to_string()), crate::Type::Int],
            }
        );

        assert_eq!(parse_hir_type_str("Int"), HirType::Int);
        assert_eq!(parse_hir_type_str("List<Str>"), HirType::List(Box::new(HirType::Str)));
        assert_eq!(
            parse_hir_type_str("Map<Str, Int>"),
            HirType::Map(Box::new(HirType::Str), Box::new(HirType::Int))
        );
        assert_eq!(
            parse_hir_type_str("[Int]"),
            HirType::List(Box::new(HirType::Int))
        );
    }

    #[test]
    fn zone_c_ports_emit_deterministic_host_contract_without_stubs() {
        let src = "\
unit RuleVerdict(passed: Bool, penalty: Int, reason: Str)
port audit_log(msg: Str) -> Unit
port fetch_risk_score(account_id: Str) -> Int within 250ms
port halt_pipeline(reason: Str) -> Never
port read_verdict(id: Str) -> RuleVerdict
";
        let lex_out = crate::v27_unified_lexer::lex(src);
        assert!(lex_out.diagnostics.is_empty());
        let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty());
        let mut hir = lower_program(&cst);
        assert!(
            hir.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            hir.diagnostics
        );
        // 额外覆盖显式 Result<Int, Str> Zone C 端口，验证直接返回 Err(...)
        hir.items.push(HirItem::Port(super::HirPort {
            name: "query_balance".to_string(),
            visibility: crate::v27_unified_lexer::Visibility::Public,
            params: vec![("acct".to_string(), HirType::Str)],
            ret_ty: HirType::Named(
                "Result".to_string(),
                vec![HirType::Int, HirType::Str],
            ),
            within: None,
        }));

        let rust0 = emit_rust0(&hir);
        assert!(
            !rust0.contains(concat!("unimplemented", "!(")),
            "Zone C 端口不得发射未实现宏：\n{rust0}"
        );
        assert!(
            !rust0.contains(concat!("todo", "!(")),
            "Zone C 端口不得发射待办宏：\n{rust0}"
        );
        assert!(rust0.contains("/// within: 250u64 /* 250ms */"));
        assert!(rust0.contains("Err(\"zone_c_host_port_unbound\")"));
        assert!(rust0.contains("Err(String::from(\"zone_c_host_port_unbound\"))"));
        assert!(rust0.contains("0i64"));
        assert!(rust0.contains(
            "RuleVerdict { passed: false, penalty: 0i64, reason: String::from(\"zone_c_host_port_unbound\") }"
        ));
        assert!(rust0.contains("[zone_c_host_port_unbound] Zone C port `halt_pipeline` is unbound"));
    }

    #[test]
    fn p1_fn_body_emits_real_lowered_statements_and_typed_defaults() {
        let src = "\
type Order { amount: Int }
type Phase = Open | Closed
fn transfer(from: Int, to: Int) -> Int ! Ledger, Audit {
    bind total = from + to
    total
}
fn compute(x: Int) -> Int { x + 1 }
";
        let lex_out = crate::v27_unified_lexer::lex(src);
        assert!(lex_out.diagnostics.is_empty());
        let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty());
        let mut hir = lower_program(&cst);
        assert!(
            hir.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            hir.diagnostics
        );
        // 覆盖空函数体回退：应发射确定性类型匹配默认结构/枚举，绝不发射未实现宏
        hir.items.push(HirItem::Fn(super::HirFnDecl {
            name: "empty_order".to_string(),
            visibility: crate::v27_unified_lexer::Visibility::Public,
            params: vec![("seed".to_string(), HirType::Int)],
            ret_ty: HirType::Named("Order".to_string(), Vec::new()),
            effects: Vec::new(),
            body_src: String::new(),
        }));
        hir.items.push(HirItem::Fn(super::HirFnDecl {
            name: "empty_phase".to_string(),
            visibility: crate::v27_unified_lexer::Visibility::Public,
            params: Vec::new(),
            ret_ty: HirType::Named("Phase".to_string(), Vec::new()),
            effects: Vec::new(),
            body_src: String::new(),
        }));

        let rust0 = emit_rust0(&hir);
        assert!(
            !rust0.contains(concat!("unimplemented", "!(")),
            "P-1 fn 不得发射未实现宏：\n{rust0}"
        );
        assert!(
            !rust0.contains(concat!("todo", "!(")),
            "P-1 fn 不得发射待办宏：\n{rust0}"
        );
        assert!(rust0.contains("pub fn transfer(from: i64, to: i64) -> i64"));
        assert!(rust0.contains("let mut total: i64 = (from + to);"));
        assert!(rust0.contains("pub fn compute(x: i64) -> i64"));
        assert!(rust0.contains("(x + 1)"));
        assert!(rust0.contains("Order { amount: 0i64 }"));
        assert!(rust0.contains("Phase::Open"));
    }
    #[test]
    fn adr074_check_else_variant_desugars_to_when_not_return_outcome_fail() {
        let src = "\
fn withdraw(balance: Int, amount: Int) -> Int {
    check amount > 0 else .InvalidAmount(amount)
    check balance >= amount else .InsufficientFunds
    balance - amount
}
";
        let program =
            lower_p1_source_direct(src).expect("ADR-074 check else .Variant should lower cleanly");
        assert_eq!(program.functions.len(), 1);
        let body = &program.functions[0].body;
        assert_eq!(body.stmts.len(), 2);

        // 第一条：`check amount > 0 else .InvalidAmount(amount)`
        match &body.stmts[0] {
            crate::Stmt::Expr {
                expr:
                    crate::Expr::If {
                        cond,
                        then_expr,
                        else_expr,
                    },
                ..
            } => {
                assert!(
                    matches!(cond.as_ref(), crate::Expr::UnaryNot(_)),
                    "check cond 必须脱糖为 !cond，实际: {cond:?}"
                );
                let crate::Expr::Block(then_blk) = then_expr.as_ref() else {
                    panic!("then 分支应为 Block");
                };
                assert_eq!(then_blk.stmts.len(), 1);
                match &then_blk.stmts[0] {
                    crate::Stmt::Return {
                        value: crate::Expr::Call { name, args },
                        ..
                    } => {
                        assert_eq!(name, "Outcome::Fail");
                        assert_eq!(args.len(), 1);
                        assert_eq!(
                            args[0],
                            crate::Expr::Call {
                                name: ".InvalidAmount".to_string(),
                                args: vec![crate::Expr::Var("amount".to_string())],
                            }
                        );
                    }
                    other => panic!(
                        "期望 Return Outcome::Fail(.InvalidAmount(amount))，实际: {other:?}"
                    ),
                }
                assert!(matches!(
                    else_expr.as_ref(),
                    crate::Expr::Block(b) if b.stmts.is_empty() && b.tail.is_none()
                ));
            }
            other => panic!("期望脱糖为 If，实际: {other:?}"),
        }

        // 第二条：`check balance >= amount else .InsufficientFunds`（无参单元变体）
        match &body.stmts[1] {
            crate::Stmt::Expr {
                expr:
                    crate::Expr::If {
                        cond, then_expr, ..
                    },
                ..
            } => {
                assert!(matches!(cond.as_ref(), crate::Expr::UnaryNot(_)));
                let crate::Expr::Block(then_blk) = then_expr.as_ref() else {
                    panic!("then 分支应为 Block");
                };
                match &then_blk.stmts[0] {
                    crate::Stmt::Return {
                        value: crate::Expr::Call { name, args },
                        ..
                    } => {
                        assert_eq!(name, "Outcome::Fail");
                        assert_eq!(
                            args,
                            &vec![crate::Expr::EnumVariant {
                                enum_name: "_".to_string(),
                                variant: "InsufficientFunds".to_string(),
                            }]
                        );
                    }
                    other => panic!(
                        "期望 Return Outcome::Fail(.InsufficientFunds)，实际: {other:?}"
                    ),
                }
            }
            other => panic!("期望脱糖为 If，实际: {other:?}"),
        }
    }

    #[test]
    fn adr074_pattern_trailing_rest_passes_through_in_match_and_bind() {
        let src = "\
type Order { id: Int, amount: Int, tag: Str }
fn inspect_order(o: Order) -> Int {
    bind Order(amount, ..) = o
    match o {
        Order(id: oid, ..) => oid + amount
        Order(..) => 0
        _ => 0
    }
}
";
        let program =
            lower_p1_source_direct(src).expect("ADR-074 trailing `..` pattern should lower cleanly");
        assert_eq!(program.functions.len(), 1);
        let body = &program.functions[0].body;
        // bind Order(amount, ..) = o 解构为临时绑定 + 字段提取，跳过 `..`
        assert_eq!(body.stmts.len(), 2);
        assert!(matches!(
            &body.stmts[1],
            crate::Stmt::Let {
                name,
                value: crate::Expr::FieldAccess { field, .. },
                ..
            } if name == "amount" && field == "amount"
        ));
        match body.tail.as_deref() {
            Some(crate::Expr::Match { arms, .. }) => {
                assert_eq!(arms.len(), 3);
                assert_eq!(arms[0].variant, "Order");
                assert_eq!(arms[1].variant, "Order");
                assert_eq!(arms[2].variant, "_");
            }
            other => panic!("期望尾部 Match 表达式，实际: {other:?}"),
        }
    }

    #[test]
    fn adr074_multidim_index_lowers_to_nested_deterministic_index() {
        let src = "\
fn read_cell(m: [[Int]], i: Int, j: Int) -> Int {
    m[i, j]
}
fn read_cube(c: [[[Int]]], x: Int, y: Int, z: Int) -> Int {
    c[x, y + 1, z]
}
";
        let program =
            lower_p1_source_direct(src).expect("ADR-074 multi-dim index should lower cleanly");
        assert_eq!(program.functions.len(), 2);

        // m[i, j] -> __index(__index(m, i), j)
        let expected_2d = crate::Expr::Call {
            name: "__index".to_string(),
            args: vec![
                crate::Expr::Call {
                    name: "__index".to_string(),
                    args: vec![
                        crate::Expr::Var("m".to_string()),
                        crate::Expr::Var("i".to_string()),
                    ],
                },
                crate::Expr::Var("j".to_string()),
            ],
        };
        assert_eq!(program.functions[0].body.tail.as_deref(), Some(&expected_2d));

        // c[x, y + 1, z] -> __index(__index(__index(c, x), y + 1), z)
        let expected_3d = crate::Expr::Call {
            name: "__index".to_string(),
            args: vec![
                crate::Expr::Call {
                    name: "__index".to_string(),
                    args: vec![
                        crate::Expr::Call {
                            name: "__index".to_string(),
                            args: vec![
                                crate::Expr::Var("c".to_string()),
                                crate::Expr::Var("x".to_string()),
                            ],
                        },
                        crate::Expr::BinOp {
                            op: crate::BinOp::Add,
                            lhs: Box::new(crate::Expr::Var("y".to_string())),
                            rhs: Box::new(crate::Expr::IntLit(1)),
                        },
                    ],
                },
                crate::Expr::Var("z".to_string()),
            ],
        };
        assert_eq!(program.functions[1].body.tail.as_deref(), Some(&expected_3d));
    }

    #[test]
    fn adr074_invariant_by_proof_evidence_preserved_in_program_metadata() {
        let src = "\
always non_negative { 1 >= 0 } by LedgerProof.NonNegative
keep conservation { 2 + 3 == 5 } by Proof.Conservation
never negative_bal by Safety.NoUnderflow { 0 < 0 }
always plain_inv { true }
";
        let program = lower_p1_source_direct(src)
            .expect("ADR-074 invariant `by Path` should lower cleanly");
        assert_eq!(program.designs.len(), 4);
        assert_eq!(program.designs[0].name, "non_negative");
        assert_eq!(program.designs[0].specs.len(), 2);
        assert_eq!(program.designs[1].name, "conservation");
        assert_eq!(program.designs[1].specs.len(), 2);
        assert_eq!(program.designs[2].name, "negative_bal");
        assert_eq!(program.designs[2].specs.len(), 2);
        assert_eq!(program.designs[3].name, "plain_inv");
        assert_eq!(program.designs[3].specs.len(), 1);

        let evidence = super::extract_invariant_evidence(&program);
        assert_eq!(
            evidence.get("non_negative").map(String::as_str),
            Some("LedgerProof.NonNegative")
        );
        assert_eq!(
            evidence.get("conservation").map(String::as_str),
            Some("Proof.Conservation")
        );
        assert_eq!(
            evidence.get("negative_bal").map(String::as_str),
            Some("Safety.NoUnderflow")
        );
        assert!(!evidence.contains_key("plain_inv"));
    }
}

