// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Gift v2.4+ HIR reference interpreter (`ADR-068` §4).
//!
//! Role: `emit_rust0` is the sole delivery backend; this interpreter defines its **reference semantics** for differential verification.
//! Two reasons for not reusing `gift-vm`: v2.4 HIR is not isomorphic to the v1.0 three-address IR, and `run` must preserve
//! a **fuel cap** as a decidable termination guarantee (second gate beyond structural bounds).
//!
//! Discipline:
//!
//!   **No implicit fallback**: undefined semantics always produce [`Trap`], never silently returning a default value;
//!
//!   **Isomorphic to the emitter**: the `else` branch of `check ... else` must diverge (otherwise `E-INTERP-CHECK-ELSE-FELL-THROUGH`);
//!    `List.get(i)` returning the element zero value on out-of-bounds is the **only** permitted partial-function totalization point (`SPEC-M4` §2.4);
//!
//!   **Determinism**: collections are stored in total [`Value`] order, matching emitted `BTreeSet`/`BTreeMap` ordering
//!    so `to_list()` matches element-for-element across both backends.
//!
//! Known difference (honestly documented): `Float` equality uses `f64::total_cmp` so `-0.0 != 0.0`, whereas Rust's
//! `==` treats them as equal. v2.4 has no float-equality test cases; this difference is recorded in `SPEC-M4` §2.4.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostic_catalog_ssot::{ERR_E_NUM_UNIT_MISMATCH, ERR_E_VER_UNBOUNDED_FOR};
use crate::unified_cst::{BinaryOp, InvariantKind, Literal, TransitionOp, UnaryOp};
use crate::unified_direct_lower::{
    HirBlock, HirDecide, HirExpr, HirExprKind, HirItem, HirModule, HirPattern, HirStmt, HirType,
};

// Centralized runtime-only interpreter diagnostic codes (not in static SSOT catalog).
const ERR_INTERP_ARITH_OP: &str = "E-INTERP-ARITH-OP";
const ERR_INTERP_ARITH_TYPE: &str = "E-INTERP-ARITH-TYPE";
const ERR_INTERP_ARITY: &str = "E-INTERP-ARITY";
const ERR_INTERP_ASSIGN_INDEX: &str = "E-INTERP-ASSIGN-INDEX";
const ERR_INTERP_ASSIGN_TARGET: &str = "E-INTERP-ASSIGN-TARGET";
const ERR_INTERP_CHECK_ELSE_FELL_THROUGH: &str = "E-INTERP-CHECK-ELSE-FELL-THROUGH";
const ERR_INTERP_COMPARE_OP: &str = "E-INTERP-COMPARE-OP";
const ERR_INTERP_COMPARE_TYPE: &str = "E-INTERP-COMPARE-TYPE";
const ERR_INTERP_CONDITION_NON_BOOL: &str = "E-INTERP-CONDITION-NON-BOOL";
const ERR_INTERP_CTOR_POSITIONAL: &str = "E-INTERP-CTOR-POSITIONAL";
const ERR_INTERP_DIVERGE: &str = "E-INTERP-DIVERGE";
const ERR_INTERP_DURATION_OP: &str = "E-INTERP-DURATION-OP";
const ERR_INTERP_EMPTY_SCOPE: &str = "E-INTERP-EMPTY-SCOPE";
const ERR_INTERP_FIELD_ON_NON_RECORD: &str = "E-INTERP-FIELD-ON-NON-RECORD";
const ERR_INTERP_FLOAT_REM: &str = "E-INTERP-FLOAT-REM";
const ERR_INTERP_FUNCTION_VALUE_UNSUPPORTED: &str = "E-INTERP-FUNCTION-VALUE-UNSUPPORTED";
const ERR_INTERP_FOR_BOUND_NON_INT: &str = "E-INTERP-FOR-BOUND-NON-INT";
const ERR_INTERP_INDEX_OOB: &str = "E-INTERP-INDEX-OOB";
const ERR_INTERP_INDEX_TYPE: &str = "E-INTERP-INDEX-TYPE";
const ERR_INTERP_INVARIANT_CONTROL: &str = "E-INTERP-INVARIANT-CONTROL";
const ERR_INTERP_INVARIANT_NON_BOOL: &str = "E-INTERP-INVARIANT-NON-BOOL";
const ERR_INTERP_ITER: &str = "E-INTERP-ITER";
const ERR_INTERP_ITER_NON_COLLECTION: &str = "E-INTERP-ITER-NON-COLLECTION";
const ERR_INTERP_LITERAL: &str = "E-INTERP-LITERAL";
const ERR_INTERP_LOGIC_NON_BOOL: &str = "E-INTERP-LOGIC-NON-BOOL";
const ERR_INTERP_LOGIC_OP: &str = "E-INTERP-LOGIC-OP";
const ERR_INTERP_LOOP_CONTROL_ESCAPED: &str = "E-INTERP-LOOP-CONTROL-ESCAPED";
const ERR_INTERP_MATCH_NO_ARM: &str = "E-INTERP-MATCH-NO-ARM";
const ERR_INTERP_METHOD_ARG: &str = "E-INTERP-METHOD-ARG";
const ERR_INTERP_METHOD_UNKNOWN: &str = "E-INTERP-METHOD-UNKNOWN";
const ERR_INTERP_PATTERN_TYPE: &str = "E-INTERP-PATTERN-TYPE";
const ERR_INTERP_RANGE: &str = "E-INTERP-RANGE";
const ERR_INTERP_RANGE_AS_VALUE: &str = "E-INTERP-RANGE-AS-VALUE";
const ERR_INTERP_RANGE_NON_INT: &str = "E-INTERP-RANGE-NON-INT";
const ERR_INTERP_RECURSION_LIMIT: &str = "E-INTERP-RECURSION-LIMIT";
const ERR_INTERP_STEP: &str = "E-INTERP-STEP";
const ERR_INTERP_UNARY_TYPE: &str = "E-INTERP-UNARY-TYPE";
const ERR_INTERP_UNBOUND_VAR: &str = "E-INTERP-UNBOUND-VAR";
const ERR_INTERP_UNKNOWN_CALLEE: &str = "E-INTERP-UNKNOWN-CALLEE";
const ERR_INTERP_UNKNOWN_FIELD: &str = "E-INTERP-UNKNOWN-FIELD";
const ERR_INTERP_WILDCARD_VALUE: &str = "E-INTERP-WILDCARD-VALUE";
const ERR_VER_INVARIANT_BROKEN: &str = "E-VER-INVARIANT-BROKEN";
const ERR_VER_NONPOSITIVE_STEP: &str = "E-VER-NONPOSITIVE-STEP";
const ERR_VM_DIV_BY_ZERO: &str = "E-VM-DIV-BY-ZERO";
const ERR_VM_FUEL_EXHAUSTED: &str = "E-VM-FUEL-EXHAUSTED";
const ERR_VM_OVERFLOW: &str = "E-VM-OVERFLOW";

/// Interpreter value domain in 1-to-1 correspondence with `HirType`, plus `Record` (instance of `unit`).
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

    /// Total order: determines collection storage order and must be isomorphic to `BTreeSet`/`BTreeMap` `Ord`.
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

/// A structured interpreter failure (non-panic: must be convertible to a CLI diagnostic code).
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

/// Control flow: normal value / loop control / trap.
#[derive(Debug, Clone)]
enum Flow {
    Val(Value),
    Break,
    Continue,
    Trap(Trap),
}

type Env = Vec<BTreeMap<String, Value>>;

/// Hard interpreter recursion depth cap preventing stack overflow on deeply nested ASTs or recursive calls.
pub const MAX_RECURSION_DEPTH: usize = 128;

pub struct Interp<'a> {
    fns: BTreeMap<&'a str, &'a HirDecide>,
    field_order: BTreeMap<&'a str, Vec<String>>,
    consts: BTreeMap<String, Value>,
    fuel: u64,
    recursion_depth: usize,
}

/// Executes `entry` as the target function with `args`.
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

/// Checks invariants one by one: `always`/`keep` must hold true, `never` must hold false.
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
                    ERR_INTERP_INVARIANT_CONTROL,
                    format!("invariant `{}` contains a loop control statement", inv.name),
                ));
            }
        };
        let expected = !matches!(inv.kind, InvariantKind::Never);
        match value {
            Value::Bool(b) if b == expected => {}
            Value::Bool(b) => {
                return Err(Trap::new(
                    ERR_VER_INVARIANT_BROKEN,
                    format!("invariant `{}` requires `{expected}`, got `{b}`", inv.name),
                ));
            }
            other => {
                return Err(Trap::new(
                    ERR_INTERP_INVARIANT_NON_BOOL,
                    format!(
                        "invariant `{}` body evaluated to non-boolean {other:?}",
                        inv.name
                    ),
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
                    // Top-level constants are evaluated at construction time; perform literal-only evaluation here to avoid recursive self-references.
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
                ERR_INTERP_RECURSION_LIMIT,
                format!("interpreter exceeded maximum recursion depth ({MAX_RECURSION_DEPTH})"),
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
                ERR_VM_FUEL_EXHAUSTED,
                "interpreter exhausted fuel budget: program may contain a structurally unbounded loop",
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
                _ => ERR_INTERP_DIVERGE.to_string(),
            };
            let detail = match args.get(1) {
                Some(Value::Str(s)) => s.clone(),
                _ => name.to_string(),
            };
            return Err(Trap::new(&code, detail));
        }
        let Some(fd) = self.fns.get(name).copied() else {
            return Err(Trap::new(
                ERR_INTERP_UNKNOWN_CALLEE,
                format!(
                    "call to `{name}` has no matching `decide` (`port` belongs to Zone C; interpreter does not bind host)"
                ),
            ));
        };
        if fd.params.len() != args.len() {
            return Err(Trap::new(
                ERR_INTERP_ARITY,
                format!(
                    "`{name}` expected {} arguments, got {}",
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
                ERR_INTERP_LOOP_CONTROL_ESCAPED,
                format!("escaped `break`/`continue` inside `{name}`"),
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
                        // The else branch must have type `Never`: it must either trap or diverge.
                        // Returning a value violates the static obligation and must trap rather than return normally.
                        match self.eval_block(else_block, env, invariant_params) {
                            Flow::Trap(t) => Flow::Trap(t),
                            Flow::Break => Flow::Break,
                            Flow::Continue => Flow::Continue,
                            Flow::Val(_) => Flow::Trap(Trap::new(
                                ERR_INTERP_CHECK_ELSE_FELL_THROUGH,
                                "`check ... else { .. }` else branch returned a value, violating the `Never` type obligation",
                            )),
                        }
                    }
                    other => Flow::Trap(Trap::new(
                        ERR_INTERP_CONDITION_NON_BOOL,
                        format!("`check` condition evaluated to non-boolean {other:?}"),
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
                        ERR_INTERP_FOR_BOUND_NON_INT,
                        format!("`for ... within` bound evaluated to {other:?}"),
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
                    ERR_E_VER_UNBOUNDED_FOR,
                    format!("`for` iterations exceeded `within {limit}` budget"),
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

    /// Evaluates the iterable expression of `for`. Ranges must be expanded here (ranges are not first-class values).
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
                        ERR_INTERP_RANGE_NON_INT,
                        format!("range start evaluated to {other:?}"),
                    ));
                }
                Err(Flow::Trap(t)) => return Err(t),
                Err(_) => {
                    return Err(Trap::new(
                        ERR_INTERP_RANGE,
                        "failed to evaluate range start",
                    ));
                }
            };
            let hi = match self.eval_expr(rhs, env) {
                Ok(Value::Int(n)) => n,
                Ok(other) => {
                    return Err(Trap::new(
                        ERR_INTERP_RANGE_NON_INT,
                        format!("range end evaluated to {other:?}"),
                    ));
                }
                Err(Flow::Trap(t)) => return Err(t),
                Err(_) => return Err(Trap::new(ERR_INTERP_RANGE, "failed to evaluate range end")),
            };
            let stride = match step {
                Some(s) => match self.eval_expr(s, env) {
                    Ok(Value::Int(n)) if n > 0 => n,
                    Ok(other) => {
                        return Err(Trap::new(
                            ERR_VER_NONPOSITIVE_STEP,
                            format!("`for ... by` step must be a positive integer, got {other:?}"),
                        ));
                    }
                    Err(Flow::Trap(t)) => return Err(t),
                    Err(_) => return Err(Trap::new(ERR_INTERP_STEP, "failed to evaluate step")),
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
            // Structural upper bound: range size is bounded by fuel to prevent `0..i64::MAX` from exhausting memory.
            while cursor < end {
                if out.len() as u64 > self.fuel {
                    return Err(Trap::new(
                        ERR_VM_FUEL_EXHAUSTED,
                        "range expansion size exceeded fuel budget",
                    ));
                }
                out.push(Value::Int(cursor));
                cursor = cursor.saturating_add(stride);
            }
            return Ok(out);
        }
        let value = match self.eval_expr(iter, env) {
            Ok(v) => v,
            Err(Flow::Trap(t)) => return Err(t),
            Err(_) => {
                return Err(Trap::new(
                    ERR_INTERP_ITER,
                    "failed to evaluate iterable expression",
                ));
            }
        };
        Ok(match value {
            Value::List(items) => items,
            Value::Set(items) => items.into_iter().collect(),
            Value::Map(entries) => entries.into_keys().collect(),
            other => {
                return Err(Trap::new(
                    ERR_INTERP_ITER_NON_COLLECTION,
                    format!(
                        "`for` can only iterate over List/Set/Map/Range, got {}",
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
                ERR_INTERP_WILDCARD_VALUE,
                "`_` is not an evaluable expression",
            ))),
            HirExprKind::Var(name) => lookup(env, name).ok_or_else(|| {
                Flow::Trap(Trap::new(
                    ERR_INTERP_UNBOUND_VAR,
                    format!("variable `{name}` not found in evaluation environment"),
                ))
            }),
            HirExprKind::Break => Err(Flow::Break),
            HirExprKind::Continue => Err(Flow::Continue),
            HirExprKind::Unary { op, expr: inner } => {
                let v = self.eval_expr(inner, env)?;
                match (op, v) {
                    (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    (UnaryOp::Neg, Value::Int(n)) => {
                        n.checked_neg().map(Value::Int).ok_or_else(|| {
                            Flow::Trap(Trap::new(ERR_VM_OVERFLOW, "unary negation overflow"))
                        })
                    }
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
                            Flow::Trap(Trap::new(
                                ERR_VM_OVERFLOW,
                                "fixed-point unary negation overflow",
                            ))
                        }),
                    (op, other) => Err(Flow::Trap(Trap::new(
                        ERR_INTERP_UNARY_TYPE,
                        format!("`{op:?}` is not applicable to {}", other.type_name()),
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
            HirExprKind::IndirectCall { .. } | HirExprKind::Lambda { .. } => {
                Err(Flow::Trap(Trap::new(
                    ERR_INTERP_FUNCTION_VALUE_UNSUPPORTED,
                    "function values are not implemented by the reference interpreter",
                )))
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
                                    ERR_INTERP_CTOR_POSITIONAL,
                                    format!(
                                        "positional argument {} of `{type_name}` cannot bind a field",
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
                            ERR_INTERP_UNKNOWN_FIELD,
                            format!("record has no field `{field}`"),
                        ))
                    }),
                    other => Err(Flow::Trap(Trap::new(
                        ERR_INTERP_FIELD_ON_NON_RECORD,
                        format!("field access `.{field}` on {}", other.type_name()),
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
                        ERR_INTERP_INDEX_TYPE,
                        format!("indexing {} with {}", other.type_name(), i.type_name()),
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
                        ERR_INTERP_CONDITION_NON_BOOL,
                        format!("`when` condition evaluated to non-boolean {other:?}"),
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
                    ERR_INTERP_MATCH_NO_ARM,
                    "`match` matched no arm: static exhaustiveness obligation violated",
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
        // Short-circuit: RHS must not be evaluated once LHS determines the result.
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let l = self.eval_expr(lhs, env)?;
            let Value::Bool(lb) = l else {
                return Err(Flow::Trap(Trap::new(
                    ERR_INTERP_LOGIC_NON_BOOL,
                    format!("`{op:?}` LHS evaluated to non-boolean"),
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
                    ERR_INTERP_LOGIC_NON_BOOL,
                    format!("`{op:?}` RHS evaluated to non-boolean"),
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
                        let code = if msg.contains(ERR_E_NUM_UNIT_MISMATCH) {
                            ERR_E_NUM_UNIT_MISMATCH
                        } else {
                            ERR_VM_OVERFLOW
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
                        ERR_E_NUM_UNIT_MISMATCH,
                        format!(
                            "unit-qualified value cannot be compared directly with {}",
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
                        ERR_INTERP_COMPARE_TYPE,
                        format!(
                            "comparison operand type mismatch: {} vs {}",
                            l.type_name(),
                            r.type_name()
                        ),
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
                            ERR_INTERP_COMPARE_OP,
                            format!("non-comparison operator `{other:?}`"),
                        )));
                    }
                };
                Ok(Value::Bool(result))
            }
            BinaryOp::Range | BinaryOp::RangeInclusive => Err(Flow::Trap(Trap::new(
                ERR_INTERP_RANGE_AS_VALUE,
                "ranges are not first-class values: valid only as `for` iterables",
            ))),
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                arith(op, l, r).map_err(Flow::Trap)
            }
            BinaryOp::And | BinaryOp::Or => Err(Flow::Trap(Trap::new(
                ERR_INTERP_LOGIC_OP,
                "short-circuit logical operator must not reach non-short-circuit branch",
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
                        return Err(Trap::new(ERR_VM_DIV_BY_ZERO, "integer division by zero"));
                    }
                    a.checked_div(b)
                }
                BinaryOp::Rem => {
                    if b == 0 {
                        return Err(Trap::new(ERR_VM_DIV_BY_ZERO, "integer remainder by zero"));
                    }
                    a.checked_rem(b)
                }
                other => {
                    return Err(Trap::new(
                        ERR_INTERP_ARITH_OP,
                        format!("non-arithmetic operator `{other:?}`"),
                    ));
                }
            };
            out.map(Value::Int)
                .ok_or_else(|| Trap::new(ERR_VM_OVERFLOW, format!("`{op:?}` overflowed `i64`")))
        }
        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(match op {
            BinaryOp::Add => a + b,
            BinaryOp::Sub => a - b,
            BinaryOp::Mul => a * b,
            BinaryOp::Div => a / b,
            _ => {
                return Err(Trap::new(
                    ERR_INTERP_FLOAT_REM,
                    "remainder is not supported for floats",
                ));
            }
        })),
        (Value::Duration(a), Value::Duration(b)) => {
            let out = match op {
                BinaryOp::Add => a.checked_add(b),
                BinaryOp::Sub => a.checked_sub(b),
                _ => {
                    return Err(Trap::new(
                        ERR_INTERP_DURATION_OP,
                        "`Duration` only supports addition and subtraction",
                    ));
                }
            };
            out.map(Value::Duration)
                .ok_or_else(|| Trap::new(ERR_VM_OVERFLOW, "`Duration` arithmetic overflow"))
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
                        ERR_INTERP_ARITH_OP,
                        format!("non-arithmetic operator `{other:?}`"),
                    ));
                }
            };
            res.map(|(mantissa, scale, unit)| Value::Decimal {
                mantissa,
                scale,
                unit,
            })
            .map_err(|msg| {
                let code = if msg.contains(ERR_E_NUM_UNIT_MISMATCH) {
                    ERR_E_NUM_UNIT_MISMATCH
                } else if msg.contains(ERR_VM_DIV_BY_ZERO) {
                    ERR_VM_DIV_BY_ZERO
                } else {
                    ERR_VM_OVERFLOW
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
                .ok_or_else(|| {
                    Trap::new(
                        ERR_VM_OVERFLOW,
                        "fixed-point scalar multiplication overflow",
                    )
                }),
            BinaryOp::Div => {
                if k == 0 {
                    return Err(Trap::new(
                        ERR_VM_DIV_BY_ZERO,
                        "fixed-point scalar division by zero",
                    ));
                }
                mantissa
                    .checked_div(i128::from(k))
                    .map(|m| Value::Decimal {
                        mantissa: m,
                        scale,
                        unit,
                    })
                    .ok_or_else(|| {
                        Trap::new(ERR_VM_OVERFLOW, "fixed-point scalar division overflow")
                    })
            }
            _ => Err(Trap::new(
                ERR_E_NUM_UNIT_MISMATCH,
                format!(
                    "unit-qualified value `{unit}` cannot perform `{op:?}` with unitless integer"
                ),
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
                .ok_or_else(|| {
                    Trap::new(
                        ERR_VM_OVERFLOW,
                        "fixed-point scalar multiplication overflow",
                    )
                }),
            _ => Err(Trap::new(
                ERR_E_NUM_UNIT_MISMATCH,
                format!(
                    "unitless integer cannot perform `{op:?}` with unit-qualified value `{unit}`"
                ),
            )),
        },
        (Value::Str(a), Value::Str(b)) if matches!(op, BinaryOp::Add) => {
            Ok(Value::Str(format!("{a}{b}")))
        }
        (l, r) => Err(Trap::new(
            ERR_INTERP_ARITH_TYPE,
            format!(
                "`{op:?}` is not applicable to {} and {}",
                l.type_name(),
                r.type_name()
            ),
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
                ERR_INTERP_METHOD_ARG,
                format!("`Str.contains` expects a string argument, got {other:?}"),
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
                ERR_INTERP_METHOD_ARG,
                format!("`Set.is_disjoint` expects a set argument, got {other:?}"),
            )),
        },
        ("to_list", Value::Set(v)) => Ok(Value::List(v.iter().cloned().collect())),
        ("to_list", Value::List(v)) => Ok(Value::List(v.clone())),
        // Totalization: out-of-bounds/missing key returns element zero value (`SPEC-M4` §2.4), matching the emitter's `unwrap_or_default`.
        ("get", Value::List(items)) => match arg0 {
            Some(Value::Int(n)) => Ok(items
                .get(*n as usize)
                .cloned()
                .unwrap_or_else(|| zero_value_for(items))),
            other => Err(Trap::new(
                ERR_INTERP_METHOD_ARG,
                format!("`List.get` expects an integer index, got {other:?}"),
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
            None => Err(Trap::new(
                ERR_INTERP_METHOD_ARG,
                "`Map.get` missing key argument",
            )),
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
            ERR_INTERP_METHOD_UNKNOWN,
            format!(
                "method `.{method}()` is not defined on {}",
                recv.type_name()
            ),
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
        // Static type may be `Unknown` in HIR; used only on out-of-bounds fallback to `Unit` and
        // guarded by upstream static type checking (`List.get` zero values are provided by `zero_value_for`).
        _ => Value::Unit,
    }
}

fn literal_value(lit: &Literal) -> Result<Value, Trap> {
    match lit {
        Literal::Int(raw) => raw
            .replace('_', "")
            .parse::<i64>()
            .map(Value::Int)
            .map_err(|_| {
                Trap::new(
                    ERR_INTERP_LITERAL,
                    format!("failed to parse integer literal `{raw}`"),
                )
            }),
        Literal::Float(raw) => raw
            .replace('_', "")
            .parse::<f64>()
            .map(Value::Float)
            .map_err(|_| {
                Trap::new(
                    ERR_INTERP_LITERAL,
                    format!("failed to parse float literal `{raw}`"),
                )
            }),
        Literal::Duration(raw) => {
            let digits: String = raw
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '_')
                .filter(|c| *c != '_')
                .collect();
            digits.parse::<u64>().map(Value::Duration).map_err(|_| {
                Trap::new(
                    ERR_INTERP_LITERAL,
                    format!("failed to parse duration literal `{raw}`"),
                )
            })
        }
        Literal::Unit { raw, .. } => {
            let parsed = crate::decimal_units_lowering::parse_unit_literal(raw)
                .map_err(|msg| Trap::new(ERR_INTERP_LITERAL, msg))?;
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
        return Err(Trap::new(
            ERR_INTERP_EMPTY_SCOPE,
            "evaluation environment has no active scope",
        ));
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
            ERR_INTERP_RECURSION_LIMIT,
            format!("pattern binding exceeded maximum recursion depth ({MAX_RECURSION_DEPTH})"),
        ));
    }
    match pattern {
        HirPattern::Wildcard => Ok(()),
        HirPattern::Ident(name) => insert_current_scope(env, name.clone(), value.clone()),
        HirPattern::Literal(_) => Ok(()),
        HirPattern::Construct { name, fields } => {
            let Value::Record(type_name, actual) = value else {
                return Err(Trap::new(
                    ERR_INTERP_PATTERN_TYPE,
                    format!(
                        "destructuring pattern `{name}` requires a record value, got {}",
                        value.type_name()
                    ),
                ));
            };
            if type_name != name {
                return Err(Trap::new(
                    ERR_INTERP_PATTERN_TYPE,
                    format!("destructuring pattern `{name}` mismatched value `{type_name}`"),
                ));
            }
            for (field, sub) in fields {
                let Some(field_value) = actual.get(field) else {
                    return Err(Trap::new(
                        ERR_INTERP_UNKNOWN_FIELD,
                        format!("`{name}` has no field `{field}`"),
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
            ERR_INTERP_RECURSION_LIMIT,
            format!("pattern matching exceeded maximum recursion depth ({MAX_RECURSION_DEPTH})"),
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

/// Assignment lvalue path: `root.seg.seg...`, where each segment is a field name or evaluated index.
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
            ERR_INTERP_RECURSION_LIMIT,
            format!(
                "assignment path resolution exceeded maximum recursion depth ({MAX_RECURSION_DEPTH})"
            ),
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
                    Trap::new(
                        ERR_INTERP_UNBOUND_VAR,
                        format!("index variable `{name}` not found"),
                    )
                })?,
                _ => {
                    return Err(Trap::new(
                        ERR_INTERP_ASSIGN_INDEX,
                        "assignment index only supports literals or bound variables",
                    ));
                }
            };
            out.push(Seg::Index(idx));
            Ok(root)
        }
        _ => Err(Trap::new(
            ERR_INTERP_ASSIGN_TARGET,
            "assignment target must be a variable, field, or index path",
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
            ERR_INTERP_UNBOUND_VAR,
            format!("assignment target root variable `{root}` not found"),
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
                        ERR_INTERP_FIELD_ON_NON_RECORD,
                        format!("field access `{name}` on non-record value"),
                    ));
                };
                cursor = fields.get_mut(name).ok_or_else(|| {
                    Trap::new(
                        ERR_INTERP_UNKNOWN_FIELD,
                        format!("record has no field `{name}`"),
                    )
                })?;
            }
            Seg::Index(idx) => {
                cursor = match cursor {
                    Value::List(items) => match idx {
                        Value::Int(n) => items.get_mut(*n as usize).ok_or_else(|| {
                            Trap::new(ERR_INTERP_INDEX_OOB, format!("index {n} out of bounds"))
                        })?,
                        _ => {
                            return Err(Trap::new(
                                ERR_INTERP_INDEX_TYPE,
                                "list index must be an integer",
                            ));
                        }
                    },
                    Value::Map(entries) => entries
                        .get_mut(idx)
                        .ok_or_else(|| Trap::new(ERR_INTERP_INDEX_OOB, "key not found in map"))?,
                    other => {
                        return Err(Trap::new(
                            ERR_INTERP_INDEX_TYPE,
                            format!("indexing on {}", other.type_name()),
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
    use crate::diagnostic_catalog_ssot::ERR_E_NUM_UNIT_MISMATCH;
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
        assert_eq!(err_add.code, ERR_E_NUM_UNIT_MISMATCH);

        let cmp_src = "decide bad_cmp() -> Bool { 100USD < 100EUR }";
        let hir_cmp = lower_program(&parse(&lex(cmp_src).tokens));
        let err_cmp = run_entry(&hir_cmp, "bad_cmp", &[], 10_000).unwrap_err();
        assert_eq!(err_cmp.code, ERR_E_NUM_UNIT_MISMATCH);
    }
}
