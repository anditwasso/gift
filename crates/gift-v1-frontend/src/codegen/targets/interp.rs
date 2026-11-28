// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Gift v2.4+ HIR 参考解释器（`ADR-068` §4）。
//!
//! 定位：`emit_rust0` 是唯一交付后端，本解释器是它的**参考语义**，两者互为对拍对象。
//! 不复用 `gift-vm` 的原因有二：v2.4 的 HIR 与 v1.0 三地址码 IR 不同构；`run` 必须保留
//! **燃料上限**这一可判定终止性保证（结构性上界之外的第二道闸）。
//!
//! 纪律：
//!
//!   **无隐式兜底**：语义未定义处一律 [`Trap`]，绝不返回"默认值"蒙混过关；
//!
//!   **与发射器同构**：`check ... else` 的 else 分支必须发散（否则 `E-INTERP-CHECK-ELSE-FELL-THROUGH`）；
//!    `List.get(i)` 越界返回元素零值是**唯一**允许的偏函数全化点（`SPEC-M4` §2.4）；
//!
//!   **确定性**：集合按 [`Value`] 的全序存放，与发射出的 `BTreeSet`/`BTreeMap` 同序，
//!    使 `to_list()` 在两个后端逐元素一致。
//!
//! 已知差异（诚实记录）：`Float` 相等按 `f64::total_cmp` 判定，故 `-0.0 != 0.0`，而 Rust 的
//! `==` 认为二者相等。v2.4 无浮点相等用例；该差异登记于 `SPEC-M4` §2.4。

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::unified_cst::{BinaryOp, InvariantKind, Literal, TransitionOp, UnaryOp};
use crate::unified_direct_lower::{
    HirBlock, HirDecide, HirExpr, HirExprKind, HirItem, HirModule, HirPattern, HirStmt, HirType,
};

/// 解释器值域，与 `HirType` 一一对应，外加 `Record`（`unit` 的实例）。
#[derive(Debug, Clone)]
pub enum Value {
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Duration(u64),
    Decimal {
        mantissa: i128,
        scale: u8,
        unit: String,
    },
    List(Vec<Value>),
    Set(BTreeSet<Value>),
    Map(BTreeMap<Value, Value>),
    Record(String, BTreeMap<String, Value>),
}

impl Value {
    fn tag(&self) -> u8 {
        match self {
            Self::Unit => 0,
            Self::Bool(_) => 1,
            Self::Int(_) => 2,
            Self::Duration(_) => 3,
            Self::Float(_) => 4,
            Self::Str(_) => 5,
            Self::List(_) => 6,
            Self::Set(_) => 7,
            Self::Map(_) => 8,
            Self::Record(..) => 9,
            Self::Decimal { .. } => 10,
        }
    }

    /// 全序：集合的存放序由此确定，必须与 `BTreeSet`/`BTreeMap` 的 `Ord` 同构。
    fn cmp_total(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Unit, Self::Unit) => Ordering::Equal,
            (Self::Bool(a), Self::Bool(b)) => a.cmp(b),
            (Self::Int(a), Self::Int(b)) => a.cmp(b),
            (Self::Duration(a), Self::Duration(b)) => a.cmp(b),
            (
                Self::Decimal {
                    mantissa: a,
                    scale: sa,
                    unit: ua,
                },
                Self::Decimal {
                    mantissa: b,
                    scale: sb,
                    unit: ub,
                },
            ) => ua.cmp(ub).then_with(|| {
                crate::decimal_units_lowering::checked_unit_cmp((*a, *sa, ua), (*b, *sb, ub))
                    .unwrap_or_else(|_| a.cmp(b))
            }),
            (Self::Float(a), Self::Float(b)) => a.total_cmp(b),
            (Self::Str(a), Self::Str(b)) => a.cmp(b),
            (Self::List(a), Self::List(b)) => cmp_seq(a, b),
            (Self::Set(a), Self::Set(b)) => cmp_seq(
                &a.iter().cloned().collect::<Vec<_>>(),
                &b.iter().cloned().collect::<Vec<_>>(),
            ),
            (Self::Map(a), Self::Map(b)) => cmp_seq(&flatten_pairs(a), &flatten_pairs(b)),
            (Self::Record(ta, fa), Self::Record(tb, fb)) => ta
                .cmp(tb)
                .then_with(|| cmp_seq(&flatten_named(fa), &flatten_named(fb))),
            _ => self.tag().cmp(&other.tag()),
        }
    }

    fn type_name(&self) -> &'static str {
        match self {
            Self::Unit => "Unit",
            Self::Int(_) => "Int",
            Self::Float(_) => "Float",
            Self::Bool(_) => "Bool",
            Self::Str(_) => "Str",
            Self::Duration(_) => "Duration",
            Self::Decimal { .. } => "Decimal",
            Self::List(_) => "List",
            Self::Set(_) => "Set",
            Self::Map(_) => "Map",
            Self::Record(..) => "unit",
        }
    }
}

fn flatten_pairs(m: &BTreeMap<Value, Value>) -> Vec<Value> {
    m.iter().flat_map(|(k, v)| [k.clone(), v.clone()]).collect()
}

fn flatten_named(m: &BTreeMap<String, Value>) -> Vec<Value> {
    m.iter()
        .flat_map(|(k, v)| [Value::Str(k.clone()), v.clone()])
        .collect()
}

fn cmp_seq(a: &[Value], b: &[Value]) -> Ordering {
    for (x, y) in a.iter().zip(b.iter()) {
        let ord = x.cmp_total(y);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.cmp_total(other) == Ordering::Equal
    }
}
impl Eq for Value {}
impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Value {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_total(other)
    }
}

/// 一次可解释的失败（非 panic：必须可被 CLI 转成诊断码）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trap {
    pub code: String,
    pub message: String,
}

impl Trap {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

/// 控制流：正常值 / 循环控制 / 陷入。
#[derive(Debug, Clone)]
enum Flow {
    Val(Value),
    Break,
    Continue,
    Trap(Trap),
}

type Env = Vec<BTreeMap<String, Value>>;

/// 解释器硬递归深度上限，防止深嵌套 AST 或递归调用导致栈溢出。
pub const MAX_RECURSION_DEPTH: usize = 128;

pub struct Interp<'a> {
    fns: BTreeMap<&'a str, &'a HirDecide>,
    field_order: BTreeMap<&'a str, Vec<String>>,
    consts: BTreeMap<String, Value>,
    fuel: u64,
    recursion_depth: usize,
}

/// 以 `entry` 为被调函数执行；`args` 为实参。
pub fn run_entry(
    module: &HirModule,
    entry: &str,
    args: &[Value],
    fuel: u64,
) -> Result<Value, Trap> {
    let mut interp = Interp::new(module, fuel)?;
    let mut env: Env = vec![interp.consts.clone()];
    interp.call(entry, args, &mut env)
}

/// 逐条校验不变式：`always`/`keep` 须为真，`never` 须为假。
pub fn check_invariants(module: &HirModule, fuel: u64) -> Result<(), Trap> {
    let mut interp = Interp::new(module, fuel)?;
    let mut env: Env = vec![interp.consts.clone()];
    let irrelevant = Vec::new();
    for item in &module.items {
        let HirItem::Invariant(inv) = item else {
            continue;
        };
        let value = match interp.eval_block(&inv.body, &mut env, &irrelevant) {
            Flow::Val(v) => v,
            Flow::Trap(t) => return Err(t),
            Flow::Break | Flow::Continue => {
                return Err(Trap::new(
                    "E-INTERP-INVARIANT-CONTROL",
                    format!("不变式 `{}` 内含循环控制语句", inv.name),
                ));
            }
        };
        let expected = !matches!(inv.kind, InvariantKind::Never);
        match value {
            Value::Bool(b) if b == expected => {}
            Value::Bool(b) => {
                return Err(Trap::new(
                    "E-VER-INVARIANT-BROKEN",
                    format!("不变式 `{}` 要求 `{expected}`，实际为 `{b}`", inv.name),
                ));
            }
            other => {
                return Err(Trap::new(
                    "E-INTERP-INVARIANT-NON-BOOL",
                    format!("不变式 `{}` 的体求值为非布尔值 {other:?}", inv.name),
                ));
            }
        }
    }
    Ok(())
}

impl<'a> Interp<'a> {
    fn new(module: &'a HirModule, fuel: u64) -> Result<Self, Trap> {
        let mut fns = BTreeMap::new();
        let mut field_order = BTreeMap::new();
        let mut consts = BTreeMap::new();
        for item in &module.items {
            match item {
                HirItem::Decide(d) => {
                    fns.insert(d.name.as_str(), d);
                }
                HirItem::Unit(u) => {
                    field_order.insert(
                        u.name.as_str(),
                        u.fields.iter().map(|(n, _)| n.clone()).collect(),
                    );
                }
                HirItem::TopConst { name, value, .. } => {
                    // 顶层常量在构造期求值；此处只做语法级字面量求值，避免递归调用需要自身。
                    if let HirExprKind::Literal(lit) = &value.kind {
                        consts.insert(name.clone(), literal_value(lit)?);
                    }
                }
                _ => {}
            }
        }
        Ok(Self {
            fns,
            field_order,
            consts,
            fuel,
            recursion_depth: 0,
        })
    }

    fn enter_recursion(&mut self) -> Result<(), Trap> {
        if self.recursion_depth >= MAX_RECURSION_DEPTH {
            return Err(Trap::new(
                "E-INTERP-RECURSION-LIMIT",
                format!("解释执行超过最大递归深度上限 ({MAX_RECURSION_DEPTH})"),
            ));
        }
        self.recursion_depth += 1;
        Ok(())
    }

    fn leave_recursion(&mut self) {
        self.recursion_depth = self.recursion_depth.saturating_sub(1);
    }

    fn burn(&mut self, amount: u64) -> Result<(), Trap> {
        if self.fuel < amount {
            return Err(Trap::new(
                "E-VM-FUEL-EXHAUSTED",
                "解释执行耗尽燃料预算：程序可能存在结构性无界循环",
            ));
        }
        self.fuel -= amount;
        Ok(())
    }

    fn call(&mut self, name: &str, args: &[Value], env: &mut Env) -> Result<Value, Trap> {
        self.enter_recursion()?;
        let res = self.call_inner(name, args, env);
        self.leave_recursion();
        res
    }

    fn call_inner(&mut self, name: &str, args: &[Value], env: &mut Env) -> Result<Value, Trap> {
        self.burn(1)?;
        if matches!(name, "reject" | "abort" | "halt" | "fail") {
            let code = match args.first() {
                Some(Value::Str(s)) => s.clone(),
                _ => "E-INTERP-DIVERGE".to_string(),
            };
            let detail = match args.get(1) {
                Some(Value::Str(s)) => s.clone(),
                _ => name.to_string(),
            };
            return Err(Trap::new(&code, detail));
        }
        let Some(fd) = self.fns.get(name).copied() else {
            return Err(Trap::new(
                "E-INTERP-UNKNOWN-CALLEE",
                format!("调用 `{name}` 无对应 `decide`（`port` 属 Zone C，解释器不绑定宿主）"),
            ));
        };
        if fd.params.len() != args.len() {
            return Err(Trap::new(
                "E-INTERP-ARITY",
                format!(
                    "`{name}` 期望 {} 个实参，实际 {}",
                    fd.params.len(),
                    args.len()
                ),
            ));
        }
        let depth = env.len();
        let mut frame = BTreeMap::new();
        for ((pname, _), value) in fd.params.iter().zip(args.iter()) {
            frame.insert(pname.clone(), value.clone());
        }
        env.push(frame);
        let result = self.eval_block(&fd.body, env, &[]);
        env.truncate(depth);
        match result {
            Flow::Val(v) => Ok(v),
            Flow::Trap(t) => Err(t),
            Flow::Break | Flow::Continue => Err(Trap::new(
                "E-INTERP-LOOP-CONTROL-ESCAPED",
                format!("`{name}` 内出现逃逸的 `break`/`continue`"),
            )),
        }
    }

    fn eval_block(
        &mut self,
        block: &HirBlock,
        env: &mut Env,
        invariant_params: &[(String, Value)],
    ) -> Flow {
        if let Err(t) = self.enter_recursion() {
            return Flow::Trap(t);
        }
        let flow = self.eval_block_inner(block, env, invariant_params);
        self.leave_recursion();
        flow
    }

    fn eval_block_inner(
        &mut self,
        block: &HirBlock,
        env: &mut Env,
        invariant_params: &[(String, Value)],
    ) -> Flow {
        let depth = env.len();
        let mut frame = BTreeMap::new();
        for (k, v) in invariant_params {
            frame.insert(k.clone(), v.clone());
        }
        env.push(frame);
        let mut last = Value::Unit;
        let total = block.stmts.len();
        for (idx, stmt) in block.stmts.iter().enumerate() {
            let is_last = idx + 1 == total;
            match self.eval_stmt(stmt, env, is_last, invariant_params) {
                Flow::Val(v) => {
                    if is_last && block.ty != HirType::Unit {
                        last = v;
                    }
                }
                other => {
                    env.truncate(depth);
                    return other;
                }
            }
        }
        env.truncate(depth);
        Flow::Val(last)
    }

    fn eval_stmt(
        &mut self,
        stmt: &HirStmt,
        env: &mut Env,
        _is_last: bool,
        invariant_params: &[(String, Value)],
    ) -> Flow {
        if let Err(t) = self.burn(1) {
            return Flow::Trap(t);
        }
        match stmt {
            HirStmt::Bind { pattern, value, .. } => {
                let v = match self.eval_expr(value, env) {
                    Ok(v) => v,
                    Err(Flow::Trap(t)) => return Flow::Trap(t),
                    Err(other) => return other,
                };
                if let Err(t) = bind_pattern(pattern, &v, env, 0) {
                    return Flow::Trap(t);
                }
                Flow::Val(Value::Unit)
            }
            HirStmt::Check {
                cond, else_block, ..
            } => {
                let c = match self.eval_expr(cond, env) {
                    Ok(v) => v,
                    Err(other) => return other,
                };
                match c {
                    Value::Bool(true) => Flow::Val(Value::Unit),
                    Value::Bool(false) => {
                        // else 分支的类型必须是 `Never`：它要么陷入、要么发散。
                        // 若它返回了值，说明静态义务被违反，这里必须报错而不是当作正常返回。
                        match self.eval_block(else_block, env, invariant_params) {
                            Flow::Trap(t) => Flow::Trap(t),
                            Flow::Break => Flow::Break,
                            Flow::Continue => Flow::Continue,
                            Flow::Val(_) => Flow::Trap(Trap::new(
                                "E-INTERP-CHECK-ELSE-FELL-THROUGH",
                                "`check ... else { .. }` 的 else 分支返回了值，违反 `Never` 类型义务",
                            )),
                        }
                    }
                    other => Flow::Trap(Trap::new(
                        "E-INTERP-CONDITION-NON-BOOL",
                        format!("`check` 条件求值为非布尔值 {other:?}"),
                    )),
                }
            }
            HirStmt::BoundedFor {
                var,
                iter,
                step,
                fuel_bound,
                body,
            } => self.eval_for(
                var,
                iter,
                step.as_ref(),
                fuel_bound.as_ref(),
                body,
                env,
                invariant_params,
            ),
            HirStmt::StateTransition { target, op, value } => {
                let v = match self.eval_expr(value, env) {
                    Ok(v) => v,
                    Err(other) => return other,
                };
                match assign_place(target, *op, v, env) {
                    Ok(()) => Flow::Val(Value::Unit),
                    Err(t) => Flow::Trap(t),
                }
            }
            HirStmt::Expr(e) => match self.eval_expr(e, env) {
                Ok(v) => Flow::Val(v),
                Err(other) => other,
            },
        }
    }

    fn eval_for(
        &mut self,
        var: &str,
        iter: &HirExpr,
        step: Option<&HirExpr>,
        fuel_bound: Option<&HirExpr>,
        body: &HirBlock,
        env: &mut Env,
        invariant_params: &[(String, Value)],
    ) -> Flow {
        let elements = match self.iterate(iter, step, env) {
            Ok(v) => v,
            Err(t) => return Flow::Trap(t),
        };
        let cap = match fuel_bound {
            Some(expr) => match self.eval_expr(expr, env) {
                Ok(Value::Int(n)) if n >= 0 => Some(n as u64),
                Ok(Value::Duration(n)) => Some(n),
                Ok(other) => {
                    return Flow::Trap(Trap::new(
                        "E-INTERP-FOR-BOUND-NON-INT",
                        format!("`for ... within` 的上界求值为 {other:?}"),
                    ));
                }
                Err(other) => return other,
            },
            None => None,
        };
        for (consumed, element) in elements.into_iter().enumerate() {
            let consumed = consumed as u64;
            if let Some(limit) = cap
                && consumed >= limit
            {
                return Flow::Trap(Trap::new(
                    "E-VER-UNBOUNDED-FOR",
                    format!("`for` 迭代数超过 `within {limit}` 预算"),
                ));
            }
            if let Err(t) = self.burn(1) {
                return Flow::Trap(t);
            }
            let depth = env.len();
            let mut frame = BTreeMap::new();
            frame.insert(var.to_string(), element);
            env.push(frame);
            let flow = self.eval_block(body, env, invariant_params);
            env.truncate(depth);
            match flow {
                Flow::Val(_) => {}
                Flow::Continue => {}
                Flow::Break => return Flow::Val(Value::Unit),
                Flow::Trap(t) => return Flow::Trap(t),
            }
        }
        Flow::Val(Value::Unit)
    }

    /// 求值 `for` 的被迭代表达式。区间必须在此处展开（区间不是一等值）。
    fn iterate(
        &mut self,
        iter: &HirExpr,
        step: Option<&HirExpr>,
        env: &mut Env,
    ) -> Result<Vec<Value>, Trap> {
        if let HirExprKind::Binary { op, lhs, rhs } = &iter.kind
            && matches!(op, BinaryOp::Range | BinaryOp::RangeInclusive)
        {
            let lo = match self.eval_expr(lhs, env) {
                Ok(Value::Int(n)) => n,
                Ok(other) => {
                    return Err(Trap::new(
                        "E-INTERP-RANGE-NON-INT",
                        format!("区间起点为 {other:?}"),
                    ));
                }
                Err(Flow::Trap(t)) => return Err(t),
                Err(_) => return Err(Trap::new("E-INTERP-RANGE", "区间起点求值失败")),
            };
            let hi = match self.eval_expr(rhs, env) {
                Ok(Value::Int(n)) => n,
                Ok(other) => {
                    return Err(Trap::new(
                        "E-INTERP-RANGE-NON-INT",
                        format!("区间终点为 {other:?}"),
                    ));
                }
                Err(Flow::Trap(t)) => return Err(t),
                Err(_) => return Err(Trap::new("E-INTERP-RANGE", "区间终点求值失败")),
            };
            let stride = match step {
                Some(s) => match self.eval_expr(s, env) {
                    Ok(Value::Int(n)) if n > 0 => n,
                    Ok(other) => {
                        return Err(Trap::new(
                            "E-VER-NONPOSITIVE-STEP",
                            format!("`for ... by` 的步长必须为正整数，实际 {other:?}"),
                        ));
                    }
                    Err(Flow::Trap(t)) => return Err(t),
                    Err(_) => return Err(Trap::new("E-INTERP-STEP", "步长求值失败")),
                },
                None => 1,
            };
            let end = if matches!(op, BinaryOp::RangeInclusive) {
                hi + 1
            } else {
                hi
            };
            let mut out = Vec::new();
            let mut cursor = lo;
            // 结构性上界：范围本身的规模受 fuel 约束，防止 `0..i64::MAX` 直接撑爆内存。
            while cursor < end {
                if out.len() as u64 > self.fuel {
                    return Err(Trap::new("E-VM-FUEL-EXHAUSTED", "区间展开规模超过燃料预算"));
                }
                out.push(Value::Int(cursor));
                cursor = cursor.saturating_add(stride);
            }
            return Ok(out);
        }
        let value = match self.eval_expr(iter, env) {
            Ok(v) => v,
            Err(Flow::Trap(t)) => return Err(t),
            Err(_) => return Err(Trap::new("E-INTERP-ITER", "被迭代表达式求值失败")),
        };
        Ok(match value {
            Value::List(items) => items,
            Value::Set(items) => items.into_iter().collect(),
            Value::Map(entries) => entries.into_keys().collect(),
            other => {
                return Err(Trap::new(
                    "E-INTERP-ITER-NON-COLLECTION",
                    format!(
                        "`for` 只能迭代 List/Set/Map/区间，实际为 {}",
                        other.type_name()
                    ),
                ));
            }
        })
    }

    fn eval_expr(&mut self, expr: &HirExpr, env: &mut Env) -> Result<Value, Flow> {
        if let Err(t) = self.enter_recursion() {
            return Err(Flow::Trap(t));
        }
        let res = self.eval_expr_inner(expr, env);
        self.leave_recursion();
        res
    }

    fn eval_expr_inner(&mut self, expr: &HirExpr, env: &mut Env) -> Result<Value, Flow> {
        if let Err(t) = self.burn(1) {
            return Err(Flow::Trap(t));
        }
        match &expr.kind {
            HirExprKind::Literal(lit) => literal_value(lit).map_err(Flow::Trap),
            HirExprKind::Wildcard => Err(Flow::Trap(Trap::new(
                "E-INTERP-WILDCARD-VALUE",
                "`_` 不是可求值的表达式",
            ))),
            HirExprKind::Var(name) => lookup(env, name).ok_or_else(|| {
                Flow::Trap(Trap::new(
                    "E-INTERP-UNBOUND-VAR",
                    format!("变量 `{name}` 在求值环境中不存在"),
                ))
            }),
            HirExprKind::Break => Err(Flow::Break),
            HirExprKind::Continue => Err(Flow::Continue),
            HirExprKind::Unary { op, expr: inner } => {
                let v = self.eval_expr(inner, env)?;
                match (op, v) {
                    (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    (UnaryOp::Neg, Value::Int(n)) => n
                        .checked_neg()
                        .map(Value::Int)
                        .ok_or_else(|| Flow::Trap(Trap::new("E-VM-OVERFLOW", "一元取负溢出"))),
                    (UnaryOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
                    (
                        UnaryOp::Neg,
                        Value::Decimal {
                            mantissa,
                            scale,
                            unit,
                        },
                    ) => mantissa
                        .checked_neg()
                        .map(|m| Value::Decimal {
                            mantissa: m,
                            scale,
                            unit,
                        })
                        .ok_or_else(|| {
                            Flow::Trap(Trap::new("E-VM-OVERFLOW", "定点数值一元取负溢出"))
                        }),
                    (op, other) => Err(Flow::Trap(Trap::new(
                        "E-INTERP-UNARY-TYPE",
                        format!("`{op:?}` 不适用于 {}", other.type_name()),
                    ))),
                }
            }
            HirExprKind::Binary { op, lhs, rhs } => self.eval_binary(*op, lhs, rhs, env),
            HirExprKind::Call { callee, args } => {
                let mut evaluated = Vec::with_capacity(args.len());
                for (_, a) in args {
                    evaluated.push(self.eval_expr(a, env)?);
                }
                self.call(callee, &evaluated, env).map_err(Flow::Trap)
            }
            HirExprKind::Construct { type_name, fields } => {
                let order = self.field_order.get(type_name.as_str()).cloned();
                let mut built = BTreeMap::new();
                for (idx, (name, e)) in fields.iter().enumerate() {
                    let v = self.eval_expr(e, env)?;
                    let key = match name {
                        Some(n) => n.clone(),
                        None => match order.as_ref().and_then(|o| o.get(idx)) {
                            Some(n) => n.clone(),
                            None => {
                                return Err(Flow::Trap(Trap::new(
                                    "E-INTERP-CTOR-POSITIONAL",
                                    format!(
                                        "`{type_name}` 的第 {} 个位置实参无法绑定字段",
                                        idx + 1
                                    ),
                                )));
                            }
                        },
                    };
                    built.insert(key, v);
                }
                Ok(Value::Record(type_name.clone(), built))
            }
            HirExprKind::PureMethodCall {
                receiver,
                method,
                args,
            } => {
                let recv = self.eval_expr(receiver, env)?;
                let mut evaluated = Vec::with_capacity(args.len());
                for (_, a) in args {
                    evaluated.push(self.eval_expr(a, env)?);
                }
                eval_method(&recv, method, &evaluated).map_err(Flow::Trap)
            }
            HirExprKind::FieldAccess { receiver, field } => {
                let recv = self.eval_expr(receiver, env)?;
                match recv {
                    Value::Record(_, fields) => fields.get(field).cloned().ok_or_else(|| {
                        Flow::Trap(Trap::new(
                            "E-INTERP-UNKNOWN-FIELD",
                            format!("记录没有字段 `{field}`"),
                        ))
                    }),
                    other => Err(Flow::Trap(Trap::new(
                        "E-INTERP-FIELD-ON-NON-RECORD",
                        format!("对 {} 取字段 `{field}`", other.type_name()),
                    ))),
                }
            }
            HirExprKind::Index { target, index } => {
                let t = self.eval_expr(target, env)?;
                let i = self.eval_expr(index, env)?;
                match (t, i) {
                    (Value::List(items), Value::Int(n)) => Ok(items
                        .get(n as usize)
                        .cloned()
                        .unwrap_or_else(|| zero_of(&expr.ty))),
                    (Value::Map(entries), key) => Ok(entries
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| zero_of(&expr.ty))),
                    (other, i) => Err(Flow::Trap(Trap::new(
                        "E-INTERP-INDEX-TYPE",
                        format!("对 {} 使用 {} 下标", other.type_name(), i.type_name()),
                    ))),
                }
            }
            HirExprKind::ListLit(items) => {
                let mut out = Vec::with_capacity(items.len());
                for i in items {
                    out.push(self.eval_expr(i, env)?);
                }
                Ok(Value::List(out))
            }
            HirExprKind::SetLit(items) => {
                let mut out = BTreeSet::new();
                for i in items {
                    out.insert(self.eval_expr(i, env)?);
                }
                Ok(Value::Set(out))
            }
            HirExprKind::MapLit(entries) => {
                let mut out = BTreeMap::new();
                for (k, v) in entries {
                    let kv = self.eval_expr(k, env)?;
                    let vv = self.eval_expr(v, env)?;
                    out.insert(kv, vv);
                }
                Ok(Value::Map(out))
            }
            HirExprKind::When {
                cond,
                then_block,
                else_block,
            } => {
                let c = self.eval_expr(cond, env)?;
                match c {
                    Value::Bool(true) => match self.eval_block(then_block, env, &[]) {
                        Flow::Val(v) => Ok(v),
                        other => Err(other),
                    },
                    Value::Bool(false) => match else_block {
                        Some(eb) => match self.eval_block(eb, env, &[]) {
                            Flow::Val(v) => Ok(v),
                            other => Err(other),
                        },
                        None => Ok(Value::Unit),
                    },
                    other => Err(Flow::Trap(Trap::new(
                        "E-INTERP-CONDITION-NON-BOOL",
                        format!("`when` 条件求值为非布尔值 {other:?}"),
                    ))),
                }
            }
            HirExprKind::Match { scrutinee, arms } => {
                let subject = self.eval_expr(scrutinee, env)?;
                for arm in arms {
                    let depth = env.len();
                    env.push(BTreeMap::new());
                    let matched = match_pattern(&arm.pattern, &subject, env, 0);
                    match matched {
                        Ok(true) => {
                            let flow = self.eval_block(&arm.body, env, &[]);
                            env.truncate(depth);
                            return match flow {
                                Flow::Val(v) => Ok(v),
                                other => Err(other),
                            };
                        }
                        Ok(false) => {
                            env.truncate(depth);
                        }
                        Err(t) => {
                            env.truncate(depth);
                            return Err(Flow::Trap(t));
                        }
                    }
                }
                Err(Flow::Trap(Trap::new(
                    "E-INTERP-MATCH-NO-ARM",
                    "`match` 无分支命中：静态穷尽性义务被违反",
                )))
            }
        }
    }

    fn eval_binary(
        &mut self,
        op: BinaryOp,
        lhs: &HirExpr,
        rhs: &HirExpr,
        env: &mut Env,
    ) -> Result<Value, Flow> {
        // 短路：右侧不得在左侧已决定时求值。
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let l = self.eval_expr(lhs, env)?;
            let Value::Bool(lb) = l else {
                return Err(Flow::Trap(Trap::new(
                    "E-INTERP-LOGIC-NON-BOOL",
                    format!("`{op:?}` 左侧求值为非布尔值"),
                )));
            };
            if matches!(op, BinaryOp::And) && !lb {
                return Ok(Value::Bool(false));
            }
            if matches!(op, BinaryOp::Or) && lb {
                return Ok(Value::Bool(true));
            }
            let r = self.eval_expr(rhs, env)?;
            return match r {
                Value::Bool(rb) => Ok(Value::Bool(rb)),
                _ => Err(Flow::Trap(Trap::new(
                    "E-INTERP-LOGIC-NON-BOOL",
                    format!("`{op:?}` 右侧求值为非布尔值"),
                ))),
            };
        }
        let l = self.eval_expr(lhs, env)?;
        let r = self.eval_expr(rhs, env)?;
        if matches!(
            op,
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
        ) && (matches!(l, Value::Decimal { .. }) || matches!(r, Value::Decimal { .. }))
        {
            match (&l, &r) {
                (
                    Value::Decimal {
                        mantissa: a,
                        scale: sa,
                        unit: ua,
                    },
                    Value::Decimal {
                        mantissa: b,
                        scale: sb,
                        unit: ub,
                    },
                ) => {
                    let ord = crate::decimal_units_lowering::checked_unit_cmp(
                        (*a, *sa, ua),
                        (*b, *sb, ub),
                    )
                    .map_err(|msg| {
                        let code = if msg.contains("E-NUM-UNIT-MISMATCH") {
                            "E-NUM-UNIT-MISMATCH"
                        } else {
                            "E-VM-OVERFLOW"
                        };
                        Flow::Trap(Trap::new(code, msg))
                    })?;
                    let result = match op {
                        BinaryOp::Eq => ord == Ordering::Equal,
                        BinaryOp::Ne => ord != Ordering::Equal,
                        BinaryOp::Lt => ord == Ordering::Less,
                        BinaryOp::Le => ord != Ordering::Greater,
                        BinaryOp::Gt => ord == Ordering::Greater,
                        BinaryOp::Ge => ord != Ordering::Less,
                        _ => false,
                    };
                    return Ok(Value::Bool(result));
                }
                _ => {
                    return Err(Flow::Trap(Trap::new(
                        "E-NUM-UNIT-MISMATCH",
                        format!(
                            "带单位数值不能与 {} 直接比较",
                            if matches!(l, Value::Decimal { .. }) {
                                r.type_name()
                            } else {
                                l.type_name()
                            }
                        ),
                    )));
                }
            }
        }
        match op {
            BinaryOp::Eq => Ok(Value::Bool(l == r)),
            BinaryOp::Ne => Ok(Value::Bool(l != r)),
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                if l.tag() != r.tag() {
                    return Err(Flow::Trap(Trap::new(
                        "E-INTERP-COMPARE-TYPE",
                        format!("比较两侧类型不同：{} 与 {}", l.type_name(), r.type_name()),
                    )));
                }
                let ord = l.cmp_total(&r);
                let result = match op {
                    BinaryOp::Lt => ord == Ordering::Less,
                    BinaryOp::Le => ord != Ordering::Greater,
                    BinaryOp::Gt => ord == Ordering::Greater,
                    BinaryOp::Ge => ord != Ordering::Less,
                    other => {
                        return Err(Flow::Trap(Trap::new(
                            "E-INTERP-COMPARE-OP",
                            format!("非比较运算符 `{other:?}`"),
                        )));
                    }
                };
                Ok(Value::Bool(result))
            }
            BinaryOp::Range | BinaryOp::RangeInclusive => Err(Flow::Trap(Trap::new(
                "E-INTERP-RANGE-AS-VALUE",
                "区间不是一等值：只能作为 `for` 的被迭代表达式",
            ))),
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                arith(op, l, r).map_err(Flow::Trap)
            }
            BinaryOp::And | BinaryOp::Or => Err(Flow::Trap(Trap::new(
                "E-INTERP-LOGIC-OP",
                "逻辑短路运算符不应到达非短路分支",
            ))),
        }
    }
}

fn arith(op: BinaryOp, l: Value, r: Value) -> Result<Value, Trap> {
    match (l, r) {
        (Value::Int(a), Value::Int(b)) => {
            let out = match op {
                BinaryOp::Add => a.checked_add(b),
                BinaryOp::Sub => a.checked_sub(b),
                BinaryOp::Mul => a.checked_mul(b),
                BinaryOp::Div => {
                    if b == 0 {
                        return Err(Trap::new("E-VM-DIV-BY-ZERO", "整数除以零"));
                    }
                    a.checked_div(b)
                }
                BinaryOp::Rem => {
                    if b == 0 {
                        return Err(Trap::new("E-VM-DIV-BY-ZERO", "整数取模零"));
                    }
                    a.checked_rem(b)
                }
                other => {
                    return Err(Trap::new(
                        "E-INTERP-ARITH-OP",
                        format!("非算术运算符 `{other:?}`"),
                    ));
                }
            };
            out.map(Value::Int)
                .ok_or_else(|| Trap::new("E-VM-OVERFLOW", format!("`{op:?}` 溢出 `i64`")))
        }
        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(match op {
            BinaryOp::Add => a + b,
            BinaryOp::Sub => a - b,
            BinaryOp::Mul => a * b,
            BinaryOp::Div => a / b,
            _ => return Err(Trap::new("E-INTERP-FLOAT-REM", "浮点不支持取模")),
        })),
        (Value::Duration(a), Value::Duration(b)) => {
            let out = match op {
                BinaryOp::Add => a.checked_add(b),
                BinaryOp::Sub => a.checked_sub(b),
                _ => return Err(Trap::new("E-INTERP-DURATION-OP", "`Duration` 仅支持加减")),
            };
            out.map(Value::Duration)
                .ok_or_else(|| Trap::new("E-VM-OVERFLOW", "`Duration` 运算溢出"))
        }
        (
            Value::Decimal {
                mantissa: a,
                scale: sa,
                unit: ua,
            },
            Value::Decimal {
                mantissa: b,
                scale: sb,
                unit: ub,
            },
        ) => {
            let res = match op {
                BinaryOp::Add => {
                    crate::decimal_units_lowering::checked_unit_add((a, sa, &ua), (b, sb, &ub))
                }
                BinaryOp::Sub => {
                    crate::decimal_units_lowering::checked_unit_sub((a, sa, &ua), (b, sb, &ub))
                }
                BinaryOp::Mul => {
                    crate::decimal_units_lowering::checked_unit_mul((a, sa, &ua), (b, sb, &ub))
                }
                BinaryOp::Div => {
                    crate::decimal_units_lowering::checked_unit_div((a, sa, &ua), (b, sb, &ub))
                }
                BinaryOp::Rem => {
                    crate::decimal_units_lowering::checked_unit_rem((a, sa, &ua), (b, sb, &ub))
                }
                other => {
                    return Err(Trap::new(
                        "E-INTERP-ARITH-OP",
                        format!("非算术运算符 `{other:?}`"),
                    ));
                }
            };
            res.map(|(mantissa, scale, unit)| Value::Decimal {
                mantissa,
                scale,
                unit,
            })
            .map_err(|msg| {
                let code = if msg.contains("E-NUM-UNIT-MISMATCH") {
                    "E-NUM-UNIT-MISMATCH"
                } else if msg.contains("E-VM-DIV-BY-ZERO") {
                    "E-VM-DIV-BY-ZERO"
                } else {
                    "E-VM-OVERFLOW"
                };
                Trap::new(code, msg)
            })
        }
        (
            Value::Decimal {
                mantissa,
                scale,
                unit,
            },
            Value::Int(k),
        ) => match op {
            BinaryOp::Mul => mantissa
                .checked_mul(i128::from(k))
                .map(|m| Value::Decimal {
                    mantissa: m,
                    scale,
                    unit,
                })
                .ok_or_else(|| Trap::new("E-VM-OVERFLOW", "定点标量乘法溢出")),
            BinaryOp::Div => {
                if k == 0 {
                    return Err(Trap::new("E-VM-DIV-BY-ZERO", "定点标量除以零"));
                }
                mantissa
                    .checked_div(i128::from(k))
                    .map(|m| Value::Decimal {
                        mantissa: m,
                        scale,
                        unit,
                    })
                    .ok_or_else(|| Trap::new("E-VM-OVERFLOW", "定点标量除法溢出"))
            }
            _ => Err(Trap::new(
                "E-NUM-UNIT-MISMATCH",
                format!("带单位数值 `{unit}` 不能与无单位整数执行 `{op:?}` 运算"),
            )),
        },
        (
            Value::Int(k),
            Value::Decimal {
                mantissa,
                scale,
                unit,
            },
        ) => match op {
            BinaryOp::Mul => i128::from(k)
                .checked_mul(mantissa)
                .map(|m| Value::Decimal {
                    mantissa: m,
                    scale,
                    unit,
                })
                .ok_or_else(|| Trap::new("E-VM-OVERFLOW", "定点标量乘法溢出")),
            _ => Err(Trap::new(
                "E-NUM-UNIT-MISMATCH",
                format!("无单位整数不能与带单位数值 `{unit}` 执行 `{op:?}` 运算"),
            )),
        },
        (Value::Str(a), Value::Str(b)) if matches!(op, BinaryOp::Add) => {
            Ok(Value::Str(format!("{a}{b}")))
        }
        (l, r) => Err(Trap::new(
            "E-INTERP-ARITH-TYPE",
            format!("`{op:?}` 不适用于 {} 与 {}", l.type_name(), r.type_name()),
        )),
    }
}

fn eval_method(recv: &Value, method: &str, args: &[Value]) -> Result<Value, Trap> {
    let arg0 = args.first();
    match (method, recv) {
        ("contains", Value::Set(items)) => Ok(Value::Bool(
            arg0.map(|a| items.contains(a)).unwrap_or(false),
        )),
        ("contains", Value::List(items)) => Ok(Value::Bool(
            arg0.map(|a| items.contains(a)).unwrap_or(false),
        )),
        ("contains", Value::Map(entries)) => Ok(Value::Bool(
            arg0.map(|a| entries.contains_key(a)).unwrap_or(false),
        )),
        ("contains", Value::Str(hay)) => match arg0 {
            Some(Value::Str(needle)) => Ok(Value::Bool(hay.contains(needle.as_str()))),
            other => Err(Trap::new(
                "E-INTERP-METHOD-ARG",
                format!("`Str.contains` 期望串实参，实际 {other:?}"),
            )),
        },
        ("is_empty", Value::Set(v)) => Ok(Value::Bool(v.is_empty())),
        ("is_empty", Value::List(v)) => Ok(Value::Bool(v.is_empty())),
        ("is_empty", Value::Map(v)) => Ok(Value::Bool(v.is_empty())),
        ("is_empty", Value::Str(v)) => Ok(Value::Bool(v.is_empty())),
        ("len", Value::Set(v)) => Ok(Value::Int(v.len() as i64)),
        ("len", Value::List(v)) => Ok(Value::Int(v.len() as i64)),
        ("len", Value::Map(v)) => Ok(Value::Int(v.len() as i64)),
        ("len", Value::Str(v)) => Ok(Value::Int(v.chars().count() as i64)),
        ("is_disjoint", Value::Set(a)) => match arg0 {
            Some(Value::Set(b)) => Ok(Value::Bool(a.is_disjoint(b))),
            other => Err(Trap::new(
                "E-INTERP-METHOD-ARG",
                format!("`Set.is_disjoint` 期望集合实参，实际 {other:?}"),
            )),
        },
        ("to_list", Value::Set(v)) => Ok(Value::List(v.iter().cloned().collect())),
        ("to_list", Value::List(v)) => Ok(Value::List(v.clone())),
        // 全函数化：越界/缺键返回元素零值（`SPEC-M4` §2.4），与发射器的 `unwrap_or_default` 同构。
        ("get", Value::List(items)) => match arg0 {
            Some(Value::Int(n)) => Ok(items
                .get(*n as usize)
                .cloned()
                .unwrap_or_else(|| zero_value_for(items))),
            other => Err(Trap::new(
                "E-INTERP-METHOD-ARG",
                format!("`List.get` 期望整数下标，实际 {other:?}"),
            )),
        },
        ("get", Value::Map(entries)) => match arg0 {
            Some(k) => Ok(entries.get(k).cloned().unwrap_or_else(|| {
                entries
                    .values()
                    .next()
                    .map(zero_like)
                    .unwrap_or(Value::Unit)
            })),
            None => Err(Trap::new("E-INTERP-METHOD-ARG", "`Map.get` 缺少键实参")),
        },
        ("to_string", Value::Str(s)) => Ok(Value::Str(s.clone())),
        ("to_string", Value::Int(n)) => Ok(Value::Str(n.to_string())),
        ("to_string", Value::Bool(b)) => Ok(Value::Str(b.to_string())),
        ("to_string", Value::Float(f)) => Ok(Value::Str(f.to_string())),
        ("to_string", Value::Duration(d)) => Ok(Value::Str(format!("{d}ms"))),
        (
            "to_string",
            Value::Decimal {
                mantissa,
                scale,
                unit,
            },
        ) => Ok(Value::Str(
            crate::decimal_units_lowering::format_decimal_value(*mantissa, *scale, unit),
        )),
        (method, recv) => Err(Trap::new(
            "E-INTERP-METHOD-UNKNOWN",
            format!("方法 `.{method}()` 未在 {} 上定义", recv.type_name()),
        )),
    }
}

fn zero_like(v: &Value) -> Value {
    match v {
        Value::Unit => Value::Unit,
        Value::Int(_) => Value::Int(0),
        Value::Float(_) => Value::Float(0.0),
        Value::Bool(_) => Value::Bool(false),
        Value::Str(_) => Value::Str(String::new()),
        Value::Duration(_) => Value::Duration(0),
        Value::Decimal { scale, unit, .. } => Value::Decimal {
            mantissa: 0,
            scale: *scale,
            unit: unit.clone(),
        },
        Value::List(_) => Value::List(Vec::new()),
        Value::Set(_) => Value::Set(BTreeSet::new()),
        Value::Map(_) => Value::Map(BTreeMap::new()),
        Value::Record(name, fields) => Value::Record(
            name.clone(),
            fields
                .iter()
                .map(|(k, v)| (k.clone(), zero_like(v)))
                .collect(),
        ),
    }
}

fn zero_value_for(items: &[Value]) -> Value {
    items.first().map(zero_like).unwrap_or(Value::Unit)
}

fn zero_of(ty: &HirType) -> Value {
    match ty {
        HirType::Decimal { unit, scale } => Value::Decimal {
            mantissa: 0,
            scale: *scale,
            unit: unit.clone(),
        },
        // 静态类型在 HIR 中可能为 `Unknown`；此处只在越界路径使用，按 `Unit` 兜底并由
        // 出发点的静态类型检查保证不会真的取到（`List.get` 的零值由 `zero_value_for` 负责）。
        _ => Value::Unit,
    }
}

fn literal_value(lit: &Literal) -> Result<Value, Trap> {
    match lit {
        Literal::Int(raw) => raw
            .replace('_', "")
            .parse::<i64>()
            .map(Value::Int)
            .map_err(|_| Trap::new("E-INTERP-LITERAL", format!("整数常量 `{raw}` 无法解析"))),
        Literal::Float(raw) => raw
            .replace('_', "")
            .parse::<f64>()
            .map(Value::Float)
            .map_err(|_| Trap::new("E-INTERP-LITERAL", format!("浮点常量 `{raw}` 无法解析"))),
        Literal::Duration(raw) => {
            let digits: String = raw
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '_')
                .filter(|c| *c != '_')
                .collect();
            digits
                .parse::<u64>()
                .map(Value::Duration)
                .map_err(|_| Trap::new("E-INTERP-LITERAL", format!("时长常量 `{raw}` 无法解析")))
        }
        Literal::Unit { raw, .. } => {
            let parsed = crate::decimal_units_lowering::parse_unit_literal(raw)
                .map_err(|msg| Trap::new("E-INTERP-LITERAL", msg))?;
            Ok(Value::Decimal {
                mantissa: parsed.mantissa,
                scale: parsed.scale,
                unit: parsed.unit,
            })
        }
        Literal::Str(s) => Ok(Value::Str(s.clone())),
        Literal::Bool(b) => Ok(Value::Bool(*b)),
    }
}

fn lookup(env: &Env, name: &str) -> Option<Value> {
    env.iter().rev().find_map(|scope| scope.get(name).cloned())
}

fn insert_current_scope(env: &mut Env, name: String, value: Value) -> Result<(), Trap> {
    let Some(scope) = env.last_mut() else {
        return Err(Trap::new("E-INTERP-EMPTY-SCOPE", "求值环境缺少活动作用域"));
    };
    scope.insert(name, value);
    Ok(())
}

fn bind_pattern(
    pattern: &HirPattern,
    value: &Value,
    env: &mut Env,
    depth: usize,
) -> Result<(), Trap> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(Trap::new(
            "E-INTERP-RECURSION-LIMIT",
            format!("模式绑定超过最大递归深度上限 ({MAX_RECURSION_DEPTH})"),
        ));
    }
    match pattern {
        HirPattern::Wildcard => Ok(()),
        HirPattern::Ident(name) => insert_current_scope(env, name.clone(), value.clone()),
        HirPattern::Literal(_) => Ok(()),
        HirPattern::Construct { name, fields } => {
            let Value::Record(type_name, actual) = value else {
                return Err(Trap::new(
                    "E-INTERP-PATTERN-TYPE",
                    format!("解构模式 `{name}` 需要记录值，实际为 {}", value.type_name()),
                ));
            };
            if type_name != name {
                return Err(Trap::new(
                    "E-INTERP-PATTERN-TYPE",
                    format!("解构模式为 `{name}`，值为 `{type_name}`"),
                ));
            }
            for (field, sub) in fields {
                let Some(field_value) = actual.get(field) else {
                    return Err(Trap::new(
                        "E-INTERP-UNKNOWN-FIELD",
                        format!("`{name}` 没有字段 `{field}`"),
                    ));
                };
                match sub {
                    Some(p) => bind_pattern(p, field_value, env, depth + 1)?,
                    None => insert_current_scope(env, field.clone(), field_value.clone())?,
                }
            }
            Ok(())
        }
    }
}

fn match_pattern(
    pattern: &HirPattern,
    value: &Value,
    env: &mut Env,
    depth: usize,
) -> Result<bool, Trap> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(Trap::new(
            "E-INTERP-RECURSION-LIMIT",
            format!("模式匹配超过最大递归深度上限 ({MAX_RECURSION_DEPTH})"),
        ));
    }
    match pattern {
        HirPattern::Wildcard => Ok(true),
        HirPattern::Ident(name) => {
            insert_current_scope(env, name.clone(), value.clone())?;
            Ok(true)
        }
        HirPattern::Literal(lit) => Ok(literal_value(lit)? == *value),
        HirPattern::Construct { name, fields } => {
            let Value::Record(type_name, actual) = value else {
                return Ok(false);
            };
            if type_name != name {
                return Ok(false);
            }
            for (field, sub) in fields {
                let Some(field_value) = actual.get(field) else {
                    return Ok(false);
                };
                match sub {
                    Some(p) => {
                        if !match_pattern(p, field_value, env, depth + 1)? {
                            return Ok(false);
                        }
                    }
                    None => insert_current_scope(env, field.clone(), field_value.clone())?,
                }
            }
            Ok(true)
        }
    }
}

/// 赋值的左值路径：`root.seg.seg…`，段为字段名或已求值的下标。
enum Seg {
    Field(String),
    Index(Value),
}

fn decompose(
    expr: &HirExpr,
    env: &mut Env,
    out: &mut Vec<Seg>,
    depth: usize,
) -> Result<String, Trap> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(Trap::new(
            "E-INTERP-RECURSION-LIMIT",
            format!("赋值路径解析超过最大递归深度上限 ({MAX_RECURSION_DEPTH})"),
        ));
    }
    match &expr.kind {
        HirExprKind::Var(name) => Ok(name.clone()),
        HirExprKind::FieldAccess { receiver, field } => {
            let root = decompose(receiver, env, out, depth + 1)?;
            out.push(Seg::Field(field.clone()));
            Ok(root)
        }
        HirExprKind::Index { target, index } => {
            let root = decompose(target, env, out, depth + 1)?;
            let idx = match &index.kind {
                HirExprKind::Literal(lit) => literal_value(lit)?,
                HirExprKind::Var(name) => lookup(env, name).ok_or_else(|| {
                    Trap::new("E-INTERP-UNBOUND-VAR", format!("下标变量 `{name}` 不存在"))
                })?,
                _ => {
                    return Err(Trap::new(
                        "E-INTERP-ASSIGN-INDEX",
                        "赋值下标只支持字面量或已绑定变量",
                    ));
                }
            };
            out.push(Seg::Index(idx));
            Ok(root)
        }
        _ => Err(Trap::new(
            "E-INTERP-ASSIGN-TARGET",
            "赋值目标必须是变量、字段或下标路径",
        )),
    }
}

fn assign_place(
    target: &HirExpr,
    op: TransitionOp,
    value: Value,
    env: &mut Env,
) -> Result<(), Trap> {
    let mut segs = Vec::new();
    let root = decompose(target, env, &mut segs, 0)?;
    let Some(slot) = env.iter_mut().rev().find_map(|scope| scope.get_mut(&root)) else {
        return Err(Trap::new(
            "E-INTERP-UNBOUND-VAR",
            format!("赋值目标根变量 `{root}` 不存在"),
        ));
    };
    let leaf = navigate(slot, &segs)?;
    match op {
        TransitionOp::Assign => *leaf = value,
        TransitionOp::AddAssign | TransitionOp::SubAssign => {
            let updated = arith(
                if matches!(op, TransitionOp::AddAssign) {
                    BinaryOp::Add
                } else {
                    BinaryOp::Sub
                },
                leaf.clone(),
                value,
            )?;
            *leaf = updated;
        }
    }
    Ok(())
}

fn navigate<'v>(mut cursor: &'v mut Value, segs: &[Seg]) -> Result<&'v mut Value, Trap> {
    for seg in segs {
        match seg {
            Seg::Field(name) => {
                let Value::Record(_, fields) = cursor else {
                    return Err(Trap::new(
                        "E-INTERP-FIELD-ON-NON-RECORD",
                        format!("对非记录值取字段 `{name}`"),
                    ));
                };
                cursor = fields.get_mut(name).ok_or_else(|| {
                    Trap::new("E-INTERP-UNKNOWN-FIELD", format!("记录没有字段 `{name}`"))
                })?;
            }
            Seg::Index(idx) => {
                cursor = match cursor {
                    Value::List(items) => match idx {
                        Value::Int(n) => items.get_mut(*n as usize).ok_or_else(|| {
                            Trap::new("E-INTERP-INDEX-OOB", format!("下标 {n} 越界"))
                        })?,
                        _ => {
                            return Err(Trap::new("E-INTERP-INDEX-TYPE", "列表下标必须为整数"));
                        }
                    },
                    Value::Map(entries) => entries
                        .get_mut(idx)
                        .ok_or_else(|| Trap::new("E-INTERP-INDEX-OOB", "映射中不存在该键"))?,
                    other => {
                        return Err(Trap::new(
                            "E-INTERP-INDEX-TYPE",
                            format!("对 {} 使用下标", other.type_name()),
                        ));
                    }
                };
            }
        }
    }
    Ok(cursor)
}

#[cfg(test)]
mod gap01_interp_unit_tests {
    use super::{Value, run_entry};
    use crate::unified_cst::parse;
    use crate::unified_direct_lower::lower_program;
    use crate::unified_lexer::lex;

    #[test]
    fn evaluates_unit_suffixed_decimal_literals_and_scale_aligned_arithmetic() {
        let src = "\
decide calc_total() -> Decimal<USD, 2> {
  bind principal = 100USD
  bind fee = 10.50USD
  principal + fee
}
decide calc_fee() -> Decimal<USD, 0> {
  bind gross = 8000USD
  bind rate = 20bps
  (gross * rate) / 10000bps
}
decide cmp_scaled() -> Bool {
  100USD == 100.00USD && 10.50d > 10.25d
}
decide fmt_usd() -> Str {
  bind price = 10.50USD
  price.to_string()
}
";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let hir = lower_program(&cst);
        assert!(hir.diagnostics.is_empty(), "{:?}", hir.diagnostics);

        let total = run_entry(&hir, "calc_total", &[], 10_000).expect("calc_total");
        assert_eq!(
            total,
            Value::Decimal {
                mantissa: 11_050,
                scale: 2,
                unit: "USD".to_string(),
            }
        );

        let fee = run_entry(&hir, "calc_fee", &[], 10_000).expect("calc_fee");
        assert_eq!(
            fee,
            Value::Decimal {
                mantissa: 16,
                scale: 0,
                unit: "USD".to_string(),
            }
        );

        let cmp = run_entry(&hir, "cmp_scaled", &[], 10_000).expect("cmp_scaled");
        assert_eq!(cmp, Value::Bool(true));

        let formatted = run_entry(&hir, "fmt_usd", &[], 10_000).expect("fmt_usd");
        assert_eq!(formatted, Value::Str("10.50USD".to_string()));
    }

    #[test]
    fn traps_with_e_num_unit_mismatch_on_incompatible_units() {
        let add_src = "decide bad_add() -> Decimal<USD, 0> { 100USD + 100EUR }";
        let hir_add = lower_program(&parse(&lex(add_src).tokens));
        let err_add = run_entry(&hir_add, "bad_add", &[], 10_000).unwrap_err();
        assert_eq!(err_add.code, "E-NUM-UNIT-MISMATCH");

        let cmp_src = "decide bad_cmp() -> Bool { 100USD < 100EUR }";
        let hir_cmp = lower_program(&parse(&lex(cmp_src).tokens));
        let err_cmp = run_entry(&hir_cmp, "bad_cmp", &[], 10_000).unwrap_err();
        assert_eq!(err_cmp.code, "E-NUM-UNIT-MISMATCH");
    }
}
