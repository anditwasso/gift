//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Pass 2: Global Value Numbering (GVN) via canonical `BTreeMap` expression keys.

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Block, Expr, FnDecl, Span, Stmt};

use super::P1MirOptimizationReport;
use super::analysis::{
    collect_assigned_vars_block, collect_assigned_vars_expr, is_expr_pure, is_nonzero_const_int,
};

// ============================================================================
// Pass 2: GVN (Global Value Numbering via Canonical BTreeMap Keys, O(N log N))
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ValueId(u64);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum GvnKey {
    ConstInt(i128),
    ConstDecimal(i128, u8),
    ConstDuration(i128),
    ConstBool(bool),
    ConstStr(String),
    ConstEnum(String, String),
    UnaryNeg(ValueId),
    UnaryNot(ValueId),
    Binary(BinOp, ValueId, ValueId),
    FieldAccess(ValueId, String),
    RecordLit(String, Vec<(String, ValueId)>),
    PureCall(String, Vec<ValueId>),
}

fn is_commutative_binop(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Add
            | BinOp::CheckedAdd
            | BinOp::Mul
            | BinOp::CheckedMul
            | BinOp::Eq
            | BinOp::Ne
            | BinOp::And
            | BinOp::Or
    )
}

#[derive(Debug, Clone)]
struct GvnState {
    next_id: u64,
    next_temp: u64,
    var_to_vn: BTreeMap<String, ValueId>,
    expr_to_vn: BTreeMap<GvnKey, ValueId>,
    vn_to_leader: BTreeMap<ValueId, String>,
}

impl GvnState {
    fn new(params: &[crate::Param]) -> Self {
        let mut st = Self {
            next_id: 0,
            next_temp: 0,
            var_to_vn: BTreeMap::new(),
            expr_to_vn: BTreeMap::new(),
            vn_to_leader: BTreeMap::new(),
        };
        for p in params {
            let id = st.fresh_id();
            st.var_to_vn.insert(p.name.clone(), id);
            st.vn_to_leader.insert(id, p.name.clone());
        }
        st
    }

    fn fresh_id(&mut self) -> ValueId {
        let id = ValueId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn fresh_temp_name(&mut self) -> String {
        let name = format!("__gvn_{}", self.next_temp);
        self.next_temp = self.next_temp.saturating_add(1);
        name
    }

    fn valid_leader(&self, vn: ValueId) -> Option<String> {
        if let Some(leader) = self.vn_to_leader.get(&vn)
            && self.var_to_vn.get(leader).copied() == Some(vn)
        {
            return Some(leader.clone());
        }
        // Deterministic BTreeMap fallback: if the primary leader was reassigned,
        // select the lexicographically smallest in-scope alias still holding `vn`.
        for (var, &cur_vn) in &self.var_to_vn {
            if cur_vn == vn {
                return Some(var.clone());
            }
        }
        None
    }

    fn invalidate_var(&mut self, name: &str) {
        self.vn_to_leader.retain(|_, leader| leader != name);
        let fresh = self.fresh_id();
        self.var_to_vn.insert(name.to_string(), fresh);
        self.vn_to_leader.insert(fresh, name.to_string());
    }

    fn intern_key(&mut self, key: GvnKey) -> (ValueId, bool) {
        if let Some(&existing) = self.expr_to_vn.get(&key) {
            (existing, true)
        } else {
            let id = self.fresh_id();
            self.expr_to_vn.insert(key, id);
            (id, false)
        }
    }

    fn bind_var(&mut self, name: &str, vn: ValueId) {
        // Remove any previous leader mapping pointing to `name` under an old VN.
        self.vn_to_leader
            .retain(|&old_vn, leader| !(leader == name && old_vn != vn));
        self.var_to_vn.insert(name.to_string(), vn);
        self.vn_to_leader
            .entry(vn)
            .or_insert_with(|| name.to_string());
    }
}

fn wrap_hoisted_temps(expr: &mut Expr, hoisted_temps: Vec<Stmt>) {
    if hoisted_temps.is_empty() {
        return;
    }
    let orig = std::mem::replace(expr, Expr::IntLit(0));
    *expr = Expr::Block(Block {
        stmts: hoisted_temps,
        tail: Some(Box::new(orig)),
        span: Span::zero(),
    });
}

fn gvn_expr(
    expr: &mut Expr,
    state: &mut GvnState,
    pure_fns: &BTreeSet<String>,
    hoisted_temps: &mut Vec<Stmt>,
    eliminated: &mut usize,
) -> ValueId {
    match expr {
        Expr::IntLit(v) => state.intern_key(GvnKey::ConstInt(*v)).0,
        Expr::DecimalLit {
            mantissa, scale, ..
        } => state.intern_key(GvnKey::ConstDecimal(*mantissa, *scale)).0,
        Expr::DurationLit { millis, .. } => state.intern_key(GvnKey::ConstDuration(*millis)).0,
        Expr::BoolLit(b) => state.intern_key(GvnKey::ConstBool(*b)).0,
        Expr::StrLit(s) => state.intern_key(GvnKey::ConstStr(s.clone())).0,
        Expr::EnumVariant { enum_name, variant } => {
            state
                .intern_key(GvnKey::ConstEnum(enum_name.clone(), variant.clone()))
                .0
        }
        Expr::Var(name) => {
            if let Some(&vn) = state.var_to_vn.get(name) {
                vn
            } else {
                let vn = state.fresh_id();
                state.var_to_vn.insert(name.clone(), vn);
                state.vn_to_leader.insert(vn, name.clone());
                vn
            }
        }
        Expr::UnaryNeg(inner) => {
            let inner_vn = gvn_expr(inner, state, pure_fns, hoisted_temps, eliminated);
            let key = GvnKey::UnaryNeg(inner_vn);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated = eliminated.saturating_add(1);
            }
            vn
        }
        Expr::UnaryNot(inner) => {
            let inner_vn = gvn_expr(inner, state, pure_fns, hoisted_temps, eliminated);
            let key = GvnKey::UnaryNot(inner_vn);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated = eliminated.saturating_add(1);
            }
            vn
        }
        Expr::BinOp { op, lhs, rhs } => {
            let op_copy = *op;
            let l_vn = gvn_expr(lhs, state, pure_fns, hoisted_temps, eliminated);
            let r_vn = gvn_expr(rhs, state, pure_fns, hoisted_temps, eliminated);
            if matches!(op_copy, BinOp::CheckedDiv | BinOp::CheckedMod)
                && !is_nonzero_const_int(rhs)
            {
                return state.fresh_id();
            }
            let (norm_l, norm_r) = if is_commutative_binop(op_copy) && r_vn < l_vn {
                (r_vn, l_vn)
            } else {
                (l_vn, r_vn)
            };
            let key = GvnKey::Binary(op_copy, norm_l, norm_r);
            let (vn, hit) = state.intern_key(key);
            if hit {
                if let Some(leader) = state.valid_leader(vn) {
                    *expr = Expr::Var(leader);
                    *eliminated = eliminated.saturating_add(1);
                } else if is_expr_pure(expr, pure_fns) {
                    let temp = state.fresh_temp_name();
                    state.bind_var(&temp, vn);
                    let orig = std::mem::replace(expr, Expr::Var(temp.clone()));
                    hoisted_temps.push(Stmt::Let {
                        name: temp,
                        ty: None,
                        value: orig,
                        span: Span::zero(),
                    });
                    *eliminated = eliminated.saturating_add(1);
                }
            }
            vn
        }
        Expr::FieldAccess { target, field } => {
            let field_name = field.clone();
            let t_vn = gvn_expr(target, state, pure_fns, hoisted_temps, eliminated);
            let key = GvnKey::FieldAccess(t_vn, field_name);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated = eliminated.saturating_add(1);
            }
            vn
        }
        Expr::RecordLit { type_name, fields } => {
            let ty = type_name.clone();
            let mut field_vns = Vec::with_capacity(fields.len());
            for (fname, fexpr) in fields.iter_mut() {
                let fvn = gvn_expr(fexpr, state, pure_fns, hoisted_temps, eliminated);
                field_vns.push((fname.clone(), fvn));
            }
            field_vns.sort();
            let key = GvnKey::RecordLit(ty, field_vns);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated = eliminated.saturating_add(1);
            }
            vn
        }
        Expr::Call { name, args } => {
            let mut arg_vns = Vec::with_capacity(args.len());
            for arg in args.iter_mut() {
                arg_vns.push(gvn_expr(arg, state, pure_fns, hoisted_temps, eliminated));
            }
            if pure_fns.contains(name.as_str()) {
                let key = GvnKey::PureCall(name.clone(), arg_vns);
                let (vn, hit) = state.intern_key(key);
                if hit && let Some(leader) = state.valid_leader(vn) {
                    *expr = Expr::Var(leader);
                    *eliminated = eliminated.saturating_add(1);
                }
                vn
            } else {
                state.fresh_id()
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args.iter_mut() {
                gvn_expr(arg, state, pure_fns, hoisted_temps, eliminated);
            }
            state.fresh_id()
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let _ = gvn_expr(cond, state, pure_fns, hoisted_temps, eliminated);
            let mut then_state = state.clone();
            let mut then_temps = Vec::new();
            let _ = gvn_expr(
                then_expr,
                &mut then_state,
                pure_fns,
                &mut then_temps,
                eliminated,
            );
            wrap_hoisted_temps(then_expr, then_temps);

            let mut else_state = state.clone();
            else_state.next_id = then_state.next_id;
            else_state.next_temp = then_state.next_temp;
            let mut else_temps = Vec::new();
            let _ = gvn_expr(
                else_expr,
                &mut else_state,
                pure_fns,
                &mut else_temps,
                eliminated,
            );
            wrap_hoisted_temps(else_expr, else_temps);

            state.next_id = else_state.next_id;
            state.next_temp = else_state.next_temp;

            let mut mutated = BTreeSet::new();
            collect_assigned_vars_expr(then_expr, &mut mutated);
            collect_assigned_vars_expr(else_expr, &mut mutated);
            for m in mutated {
                state.invalidate_var(&m);
            }
            state.fresh_id()
        }
        Expr::Match { scrutinee, arms } => {
            let _ = gvn_expr(scrutinee, state, pure_fns, hoisted_temps, eliminated);
            let mut mutated = BTreeSet::new();
            for arm in arms.iter_mut() {
                let mut arm_state = state.clone();
                let mut arm_temps = Vec::new();
                let _ = gvn_expr(
                    &mut arm.body,
                    &mut arm_state,
                    pure_fns,
                    &mut arm_temps,
                    eliminated,
                );
                wrap_hoisted_temps(&mut arm.body, arm_temps);
                state.next_id = arm_state.next_id;
                state.next_temp = arm_state.next_temp;
                collect_assigned_vars_expr(&arm.body, &mut mutated);
            }
            for m in mutated {
                state.invalidate_var(&m);
            }
            state.fresh_id()
        }
        Expr::Block(block) => {
            let mut inner_state = state.clone();
            gvn_block(block, &mut inner_state, pure_fns, eliminated);
            state.next_id = inner_state.next_id;
            state.next_temp = inner_state.next_temp;
            let mut mutated = BTreeSet::new();
            collect_assigned_vars_block(block, &mut mutated);
            for m in mutated {
                state.invalidate_var(&m);
            }
            state.fresh_id()
        }
    }
}

fn gvn_block(
    block: &mut Block,
    state: &mut GvnState,
    pure_fns: &BTreeSet<String>,
    eliminated: &mut usize,
) {
    let mut new_stmts = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts) {
        let mut hoisted_temps = Vec::new();
        match &mut stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                let vn = gvn_expr(value, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                state.bind_var(name, vn);
                new_stmts.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                let vn = gvn_expr(value, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                state.bind_var(name, vn);
                new_stmts.push(stmt);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let _ = gvn_expr(start, state, pure_fns, &mut hoisted_temps, eliminated);
                let _ = gvn_expr(end, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);

                // Invalidate loop-mutated variables and bind fresh VN for loop induction var.
                let mut mutated = BTreeSet::new();
                collect_assigned_vars_block(body, &mut mutated);
                for m in &mutated {
                    state.invalidate_var(m);
                }
                let mut loop_state = state.clone();
                loop_state.invalidate_var(var);
                gvn_block(body, &mut loop_state, pure_fns, eliminated);

                state.next_id = loop_state.next_id;
                state.next_temp = loop_state.next_temp;
                for m in &mutated {
                    state.invalidate_var(m);
                }
                new_stmts.push(stmt);
            }
            Stmt::Return { value, .. } => {
                let _ = gvn_expr(value, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                new_stmts.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                let _ = gvn_expr(expr, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                new_stmts.push(stmt);
            }
        }
    }
    if let Some(tail) = block.tail.as_deref_mut() {
        let mut hoisted_temps = Vec::new();
        let _ = gvn_expr(tail, state, pure_fns, &mut hoisted_temps, eliminated);
        new_stmts.extend(hoisted_temps);
    }
    block.stmts = new_stmts;
}

pub(super) fn run_gvn_fn(
    func: &FnDecl,
    body: &mut Block,
    pure_fns: &BTreeSet<String>,
    report: &mut P1MirOptimizationReport,
) {
    let mut state = GvnState::new(&func.params);
    gvn_block(body, &mut state, pure_fns, &mut report.gvn_eliminated);
}
