// SPDX-License-Identifier: MPL-2.0
//! Rust-0 expression emission, checked `i128` overflow-erasure helpers, and SSA use/inline analysis.

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::{CmpPred, TY_I64, TY_UNIT, UpqModule};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

use super::emit_fn::{FnEmitCtx, build_node_to_block};
use super::types::{default_value_for_rust_ty, map_rust_type, map_rust_type_named};
use super::{
    BorrowElidedSig, I64_MAX_128, I64_MIN_128, alloc_unique_name, sanitize_comment_token,
    sanitize_field_ident, sanitize_local_ident, to_snake_case_ascii,
};

/// Compiler-supplied closed integer interval metadata attached to a GPQ-SSA node.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct VerifiedRangeCert {
    pub node_id: u32,
    pub min: i128,
    pub max: i128,
    pub proof_cert_id: String,
}

/// Signed 64-bit integer arithmetic operations eligible for check erasure.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ArithOp {
    Add = 0,
    Sub = 1,
    Mul = 2,
    Div = 3,
    Rem = 4,
}

const ARITH_METHODS: [(&str, &str); 5] = [
    ("wrapping_add", "checked_add"),
    ("wrapping_sub", "checked_sub"),
    ("wrapping_mul", "checked_mul"),
    ("wrapping_div", "checked_div"),
    ("wrapping_rem", "checked_rem"),
];

impl ArithOp {
    /// Maps a GPQ-SSA [`OpCode`] to an [`ArithOp`], if applicable.
    #[must_use]
    pub const fn from_opcode(op: OpCode) -> Option<Self> {
        match op {
            OpCode::IAdd => Some(Self::Add),
            OpCode::ISub => Some(Self::Sub),
            OpCode::IMul => Some(Self::Mul),
            OpCode::IDivS => Some(Self::Div),
            OpCode::IRemS => Some(Self::Rem),
            _ => None,
        }
    }

    /// Returns the branchless `wrapping_*` method name used when proof-erased.
    #[must_use]
    pub const fn wrapping_method(self) -> &'static str {
        ARITH_METHODS[self as usize].0
    }

    /// Returns the fail-closed `checked_*` method name used when proof is absent.
    #[must_use]
    pub const fn checked_method(self) -> &'static str {
        ARITH_METHODS[self as usize].1
    }
}

#[must_use]
const fn interval_fits_i64(lo: i128, hi: i128) -> bool {
    lo <= hi && lo >= I64_MIN_128 && hi <= I64_MAX_128
}

/// Fail-closed `i128` interval arithmetic check for overflow-check erasure.
#[must_use]
pub fn can_erase_overflow(op: ArithOp, lhs: (i128, i128), rhs: (i128, i128)) -> bool {
    if lhs.0 > lhs.1 || rhs.0 > rhs.1 {
        return false;
    }
    let corners = |f: fn(i128, i128) -> Option<i128>| {
        let v = [
            f(lhs.0, rhs.0)?,
            f(lhs.0, rhs.1)?,
            f(lhs.1, rhs.0)?,
            f(lhs.1, rhs.1)?,
        ];
        Some((*v.iter().min()?, *v.iter().max()?))
    };
    let div_hazard =
        (rhs.0 <= 0 && rhs.1 >= 0) || (lhs.0 <= I64_MIN_128 && rhs.0 <= -1 && rhs.1 >= -1);
    let bounds = || -> Option<(i128, i128)> {
        match op {
            ArithOp::Add => Some((lhs.0.checked_add(rhs.0)?, lhs.1.checked_add(rhs.1)?)),
            ArithOp::Sub => Some((lhs.0.checked_sub(rhs.1)?, lhs.1.checked_sub(rhs.0)?)),
            ArithOp::Mul => corners(i128::checked_mul),
            ArithOp::Div => (!div_hazard).then(|| corners(i128::checked_div)).flatten(),
            ArithOp::Rem if !div_hazard => {
                let bound = rhs
                    .0
                    .checked_abs()?
                    .max(rhs.1.checked_abs()?)
                    .checked_sub(1)?;
                Some((bound.checked_neg()?, bound))
            }
            ArithOp::Rem => None,
        }
    };
    bounds().is_some_and(|(lo, hi)| interval_fits_i64(lo, hi))
}

/// Emits a proof-erased branchless `wrapping_*` expression when `certs` prove
/// overflow-freedom via [`can_erase_overflow`], or a fail-closed `checked_*`
/// expression returning `DomainError::ArithmeticOverflow` otherwise.
#[must_use]
pub fn emit_arith_expr(
    op: ArithOp,
    lhs_expr: &str,
    rhs_expr: &str,
    lhs_cert: Option<&VerifiedRangeCert>,
    rhs_cert: Option<&VerifiedRangeCert>,
    op_cert_id: Option<&str>,
) -> String {
    if let (Some(lc), Some(rc)) = (lhs_cert, rhs_cert)
        && can_erase_overflow(op, (lc.min, lc.max), (rc.min, rc.max))
    {
        return format_wrapping_arith(
            op,
            lhs_expr,
            rhs_expr,
            op_cert_id.unwrap_or(&lc.proof_cert_id),
        );
    }
    format!(
        "{lhs_expr}.{}({rhs_expr}).ok_or(DomainError::ArithmeticOverflow)?",
        op.checked_method()
    )
}

#[must_use]
fn format_wrapping_arith(op: ArithOp, lhs: &str, rhs: &str, cert_id: &str) -> String {
    format!(
        "{lhs}.{}({rhs}) /* proof_cert: {} */",
        op.wrapping_method(),
        sanitize_comment_token(cert_id)
    )
}

const INFIX_BITOPS: &[(OpCode, &str)] = &[
    (OpCode::BitAnd, "&"),
    (OpCode::BitOr, "|"),
    (OpCode::BitXor, "^"),
    (OpCode::ShrS, ">>"),
];

#[derive(Debug, Clone)]
pub(super) struct InlinedExpr {
    pub(super) expr: String,
    pub(super) depth: u8,
    pub(super) clear_ty: bool,
    pub(super) fallible: bool,
    pub(super) direct_result_qmark: bool,
    pub(super) needs_infix_parens: bool,
}

impl InlinedExpr {
    pub(super) const fn pure(expr: String, depth: u8, needs_infix_parens: bool) -> Self {
        Self {
            expr,
            depth,
            clear_ty: true,
            fallible: false,
            direct_result_qmark: false,
            needs_infix_parens,
        }
    }
}

pub(super) fn emit_binop_expr(
    ctx: &FnEmitCtx<'_>,
    node_id: u32,
    node: UpqNode,
    opcode: OpCode,
) -> Option<String> {
    if let Some(arith_op) = ArithOp::from_opcode(opcode) {
        let (lhs, rhs) = (ctx.val_receiver(node.a), ctx.val_expr(node.b));
        let (lc, rc, oc) = (
            ctx.certs.get(&node.a).copied(),
            ctx.certs.get(&node.b).copied(),
            ctx.certs.get(&node_id).copied(),
        );
        if let Some(c) = oc
            && interval_fits_i64(c.min, c.max)
            && is_div_rem_divisor_safe(arith_op, ctx, node.b, rc)
        {
            return Some(format_wrapping_arith(
                arith_op,
                &lhs,
                &rhs,
                &c.proof_cert_id,
            ));
        }
        let oc_id = oc.map(|c| c.proof_cert_id.as_str());
        let iv = |id, cert: Option<&VerifiedRangeCert>| {
            cert.map(|c| (c.min, c.max))
                .or_else(|| ctx.const_i64(id).map(|v| (i128::from(v), i128::from(v))))
        };
        if (lc.is_some() || rc.is_some())
            && let (Some(li), Some(ri)) = (iv(node.a, lc), iv(node.b, rc))
            && can_erase_overflow(arith_op, li, ri)
        {
            let cid = oc_id
                .or_else(|| lc.map(|c| c.proof_cert_id.as_str()))
                .or_else(|| rc.map(|c| c.proof_cert_id.as_str()))
                .unwrap_or("cert_unnamed");
            return Some(format_wrapping_arith(arith_op, &lhs, &rhs, cid));
        }
        return Some(emit_arith_expr(arith_op, &lhs, &rhs, lc, rc, oc_id));
    }
    if let Some(&(_, sym)) = INFIX_BITOPS.iter().find(|&&(op, _)| op == opcode) {
        return Some(format!(
            "{} {sym} {}",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        ));
    }
    match opcode {
        OpCode::INeg => {
            let (lhs, oc) = (ctx.val_receiver(node.a), ctx.certs.get(&node_id).copied());
            let cid = oc
                .filter(|c| {
                    interval_fits_i64(c.min, c.max) && ctx.const_i64(node.a) != Some(i64::MIN)
                })
                .map(|c| c.proof_cert_id.as_str())
                .or_else(|| {
                    ctx.certs
                        .get(&node.a)
                        .copied()
                        .filter(|lc| {
                            lc.min > I64_MIN_128 && lc.min <= lc.max && lc.max <= I64_MAX_128
                        })
                        .map(|lc| {
                            oc.map_or(lc.proof_cert_id.as_str(), |c| c.proof_cert_id.as_str())
                        })
                });
            Some(cid.map_or_else(
                || format!("{lhs}.checked_neg().ok_or(DomainError::ArithmeticOverflow)?"),
                |id| {
                    format!(
                        "{lhs}.wrapping_neg() /* proof_cert: {} */",
                        sanitize_comment_token(id)
                    )
                },
            ))
        }
        OpCode::BitNot => Some(format!("!{}", ctx.val_operand(node.a))),
        OpCode::Shl => Some(format!(
            "{}.wrapping_shl(({} & 63) as u32)",
            ctx.val_receiver(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::ShrU => Some(format!(
            "(({} as u64) >> {}) as i64",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::IDivU => Some(format!(
            "({} as u64).checked_div({} as u64).map(|q| q as i64).ok_or(DomainError::DivisionByZero)?",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::IRemU => Some(format!(
            "({} as u64).checked_rem({} as u64).map(|r| r as i64).ok_or(DomainError::DivisionByZero)?",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::FAdd => Some(format!(
            "{} + {}",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::FSub => Some(format!(
            "{} - {}",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::FMul => Some(format!(
            "{} * {}",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::FDiv => Some(format!(
            "{} / {}",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::FRem => Some(format!(
            "{} % {}",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::FNeg => Some(format!("-{}", ctx.val_operand(node.a))),
        _ => None,
    }
}

#[must_use]
fn is_castable_scalar_ty(ty: &str) -> bool {
    matches!(
        ty,
        "bool"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "f32"
            | "f64"
    )
}

pub(super) fn emit_cast_expr(
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
    opcode: OpCode,
) -> Option<(String, String)> {
    let dst_ty = ctx.node_ty(idx, node);
    let src_ty = ctx
        .arena
        .nodes
        .get(node.a as usize)
        .map_or_else(|| String::from("i64"), |&n| ctx.node_ty(node.a as usize, n));
    match opcode {
        OpCode::IntToFloat => Some((
            String::from("f64"),
            if src_ty == "f64" {
                ctx.val_expr(node.a)
            } else {
                format!("({} as f64)", ctx.val_operand(node.a))
            },
        )),
        OpCode::FloatToInt => Some((
            String::from("i64"),
            if src_ty == "i64" {
                ctx.val_expr(node.a)
            } else {
                format!("({} as i64)", ctx.val_operand(node.a))
            },
        )),
        OpCode::BitCast => {
            let expr = if dst_ty == src_ty {
                ctx.val_expr(node.a)
            } else if dst_ty == "f64" && src_ty == "u64" {
                format!("f64::from_bits({})", ctx.val_expr(node.a))
            } else if dst_ty == "f64" && src_ty == "i64" {
                format!("f64::from_bits(({}) as u64)", ctx.val_operand(node.a))
            } else if dst_ty == "u64" && src_ty == "f64" {
                format!("{}.to_bits()", ctx.val_receiver(node.a))
            } else if dst_ty == "i64" && src_ty == "f64" {
                format!("({}.to_bits() as i64)", ctx.val_receiver(node.a))
            } else if is_castable_scalar_ty(&dst_ty) && is_castable_scalar_ty(&src_ty) {
                format!("({} as {dst_ty})", ctx.val_operand(node.a))
            } else {
                ctx.val_expr(node.a)
            };
            Some((dst_ty, expr))
        }
        OpCode::SExt | OpCode::ZExt | OpCode::Trunc => {
            let expr = if dst_ty == src_ty {
                ctx.val_expr(node.a)
            } else if is_castable_scalar_ty(&dst_ty) && is_castable_scalar_ty(&src_ty) {
                format!("({} as {dst_ty})", ctx.val_operand(node.a))
            } else {
                ctx.val_expr(node.a)
            };
            Some((dst_ty, expr))
        }
        _ => None,
    }
}

#[must_use]
pub(super) fn emit_cmp_expr(ctx: &FnEmitCtx<'_>, node: UpqNode, invert: bool) -> String {
    format!(
        "{} {} {}",
        ctx.val_operand(node.a),
        icmp_op_str(node.c, invert),
        ctx.val_operand(node.b)
    )
}

pub(super) fn emit_call_expr<'a>(ctx: &FnEmitCtx<'a>, node: UpqNode) -> Option<(String, &'a str)> {
    let &callee = ctx.fn_map.get(&u64::from(node.a))?;
    let args = call_arg_node_ids(ctx.arena, node, callee.params.len());
    let arg_list = callee
        .params
        .iter()
        .enumerate()
        .map(|(i, (_, pty))| {
            args.get(i)
                .map_or_else(|| default_value_for_rust_ty(pty), |&id| ctx.val_expr(id))
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some((
        format!("{}({arg_list})", callee.rust_name),
        callee.ret_ty.as_str(),
    ))
}

#[must_use]
fn is_div_rem_divisor_safe(
    op: ArithOp,
    ctx: &FnEmitCtx<'_>,
    rhs_id: u32,
    rhs_cert: Option<&VerifiedRangeCert>,
) -> bool {
    !matches!(op, ArithOp::Div | ArithOp::Rem)
        || (ctx.const_i64(rhs_id) != Some(0)
            && !rhs_cert.is_some_and(|rc| rc.min <= 0 && rc.max >= 0))
}

#[must_use]
pub(super) fn idx_u32(idx: usize) -> u32 {
    u32::try_from(idx).unwrap_or(u32::MAX)
}

#[must_use]
pub(super) fn node_imm_i64(node: UpqNode) -> i64 {
    i64::from_ne_bytes(node.imm64().unwrap_or(u64::from(node.a)).to_ne_bytes())
}

#[must_use]
pub(super) const fn is_int_arith_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::IAdd | OpCode::ISub | OpCode::IMul | OpCode::IDivS | OpCode::IRemS | OpCode::INeg
    )
}

#[must_use]
pub(super) const fn is_bitwise_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::BitNot
            | OpCode::Shl
            | OpCode::ShrS
            | OpCode::ShrU
    )
}

#[must_use]
pub(super) const fn is_float_arith_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::FAdd | OpCode::FSub | OpCode::FMul | OpCode::FDiv | OpCode::FNeg | OpCode::FRem
    )
}

#[must_use]
pub(super) const fn is_leaf_atom_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::Nop
            | OpCode::Param
            | OpCode::ConstInt
            | OpCode::ConstFloat
            | OpCode::ConstBool
            | OpCode::ConstUnit
            | OpCode::ZeroInit
    )
}

#[must_use]
pub(super) const fn is_terminator_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::Branch
            | OpCode::Jump
            | OpCode::Switch
            | OpCode::Return
            | OpCode::TailCall
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::EffAbort
    )
}

#[must_use]
pub(super) const fn is_root_op(op: OpCode) -> bool {
    is_int_arith_op(op)
        || matches!(
            op,
            OpCode::IDivU
                | OpCode::IRemU
                | OpCode::Return
                | OpCode::Branch
                | OpCode::Switch
                | OpCode::Call
                | OpCode::TailCall
                | OpCode::Assert
                | OpCode::Store
                | OpCode::SliceSet
                | OpCode::MemCopy
                | OpCode::Trap
                | OpCode::EffAbort
        )
}

#[must_use]
const fn icmp_op_str(raw_pred: u32, invert: bool) -> &'static str {
    let (n, inv) = match CmpPred::from_u32(raw_pred) {
        Some(CmpPred::Ne) => ("!=", "=="),
        Some(CmpPred::LtS | CmpPred::LtU) => ("<", ">="),
        Some(CmpPred::LeS | CmpPred::LeU) => ("<=", ">"),
        Some(CmpPred::GtS | CmpPred::GtU) => (">", "<="),
        Some(CmpPred::GeS | CmpPred::GeU) => (">=", "<"),
        Some(CmpPred::Eq) | None => ("==", "!="),
    };
    if invert { inv } else { n }
}

#[must_use]
fn format_i64_literal(v: i64, force_suffix: bool) -> String {
    if v == i64::MIN {
        String::from("i64::MIN")
    } else if !force_suffix && i32::try_from(v).is_ok() {
        format!("{v}")
    } else {
        format!("{v}i64")
    }
}

pub(super) fn inline_atom_expr_with_mode(
    ctx: &FnEmitCtx<'_>,
    node_id: u32,
    force_i64_suffix: bool,
) -> Option<String> {
    let idx = node_id as usize;
    let node = *ctx.arena.nodes.get(idx)?;
    match node.opcode()? {
        OpCode::Param => Some(ctx.sig.params.get(node.a as usize).map_or_else(
            || String::from(if force_i64_suffix { "0i64" } else { "0" }),
            |(p, _)| p.clone(),
        )),
        OpCode::ConstInt => Some(format_i64_literal(node_imm_i64(node), force_i64_suffix)),
        OpCode::ConstFloat => Some(format!(
            "f64::from_bits(0x{:016x}_u64)",
            node.imm64().unwrap_or(u64::from(node.a))
        )),
        OpCode::ConstBool => Some(String::from(if node.a != 0 { "true" } else { "false" })),
        OpCode::ConstUnit => Some(String::from("()")),
        OpCode::ZeroInit => {
            let ty = map_rust_type_named(
                ctx.type_names,
                ctx.arena.types.get(idx).copied().unwrap_or(TY_I64),
                false,
            );
            Some(if force_i64_suffix && ty == "i64" {
                String::from("0i64")
            } else {
                default_value_for_rust_ty(&ty)
            })
        }
        _ => None,
    }
}

pub(super) fn inline_atom_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> Option<String> {
    inline_atom_expr_with_mode(ctx, node_id, false)
}

#[must_use]
pub(super) fn expr_has_clear_ty(ctx: &FnEmitCtx<'_>, id: u32) -> bool {
    if let Some(inlined) = ctx.inlined_exprs.get(&id) {
        return inlined.clear_ty;
    }
    let Some(&node) = ctx.arena.nodes.get(id as usize) else {
        return false;
    };
    match node.opcode() {
        Some(OpCode::ConstInt) => {
            let v = node_imm_i64(node);
            v == i64::MIN || i32::try_from(v).is_err()
        }
        Some(OpCode::ZeroInit) => {
            map_rust_type(
                ctx.arena.types.get(id as usize).copied().unwrap_or(TY_I64),
                false,
            ) != "i64"
        }
        Some(_) => true,
        None => false,
    }
}

#[must_use]
pub(super) fn phi_has_clear_ty(ctx: &FnEmitCtx<'_>, node: UpqNode) -> bool {
    phi_incoming_pairs(ctx.arena, node)
        .iter()
        .any(|&(_, v)| expr_has_clear_ty(ctx, v))
}

type SingleUseConsumer = (u32, OpCode, u32, usize, bool);

fn collect_single_use_consumers(
    base_ctx: &FnEmitCtx<'_>,
    spans: &[(usize, usize)],
    node_to_block: &[u32],
    allow_phi_edge_inline: bool,
) -> BTreeMap<u32, SingleUseConsumer> {
    let (mut consumers, mut scratch) = (BTreeMap::new(), Vec::new());
    for (idx, &node) in base_ctx.arena.nodes.iter().enumerate() {
        let use_id = idx_u32(idx);
        let Some(op) = node.opcode() else { continue };
        if !base_ctx.is_live(use_id, op) {
            continue;
        }
        if op == OpCode::Phi {
            if !allow_phi_edge_inline {
                continue;
            }
            for (pred_bb, val_id) in phi_incoming_pairs(base_ctx.arena, node) {
                if base_ctx.use_counts.get(&val_id).copied().unwrap_or(0) == 1
                    && let Some(&(_, pred_end)) = spans.get(pred_bb as usize)
                {
                    consumers.insert(val_id, (use_id, op, pred_bb, pred_end, false));
                }
            }
            continue;
        }
        let use_bb = node_to_block.get(idx).copied().unwrap_or(u32::MAX);
        base_ctx.push_operands(node, &mut scratch);
        for &op_id in &scratch {
            if base_ctx.use_counts.get(&op_id).copied().unwrap_or(0) == 1 {
                consumers.insert(
                    op_id,
                    (
                        use_id,
                        op,
                        use_bb,
                        idx,
                        is_int_arith_op(op) && node.a == op_id,
                    ),
                );
            }
        }
    }
    consumers
}

pub(super) fn collect_inlined_exprs(
    base_ctx: &FnEmitCtx<'_>,
    hoisted: &BTreeSet<u32>,
    allow_phi_edge_inline: bool,
) -> BTreeMap<u32, InlinedExpr> {
    const MAX_INLINE_DEPTH: u8 = 2;
    const MAX_INLINE_LEN: usize = 96;

    let (spans, node_to_block) = if base_ctx.arena.block_spans.is_empty() {
        (
            vec![(0usize, base_ctx.arena.nodes.len())],
            vec![0u32; base_ctx.arena.nodes.len()],
        )
    } else {
        build_node_to_block(base_ctx.arena)
    };
    let consumers =
        collect_single_use_consumers(base_ctx, &spans, &node_to_block, allow_phi_edge_inline);
    let mut scratch = Vec::new();
    let mut ctx = FnEmitCtx {
        use_counts: base_ctx.use_counts.clone(),
        node_names: base_ctx.node_names.clone(),
        inlined_exprs: BTreeMap::new(),
        ..*base_ctx
    };

    for (idx, &node) in base_ctx.arena.nodes.iter().enumerate() {
        let id = idx_u32(idx);
        if !ctx.used_nodes.contains(&id) || hoisted.contains(&id) {
            continue;
        }
        let Some(op) = node.opcode() else { continue };
        let has_local_name = ctx.module.local_name(ctx.sig.fn_def_id, id).is_some();
        // Always inline pure field projections `base.field` unless explicitly bound by a user `bind` name.
        if op == OpCode::StructProj && !has_local_name {
            if let Some((_, expr)) = emit_struct_proj_expr(&ctx, idx, node) {
                ctx.inlined_exprs
                    .insert(id, InlinedExpr::pure(expr, 0, false));
            }
            continue;
        }
        // Preserve explicit user `bind` names unless it is a single-use tail return.
        if has_local_name
            && !consumers
                .get(&id)
                .is_some_and(|&(_, cop, _, _, _)| cop == OpCode::Return)
        {
            continue;
        }
        if op == OpCode::ICmp {
            if let Some(&(_, cop, cbb, cpos, _)) = consumers.get(&id)
                && matches!(cop, OpCode::Assert | OpCode::Branch)
                && node_to_block.get(idx).copied() == Some(cbb)
                && idx < cpos
            {
                let expr = emit_cmp_expr(&ctx, node, false);
                if expr.len() <= MAX_INLINE_LEN {
                    ctx.inlined_exprs
                        .insert(id, InlinedExpr::pure(expr, 1, true));
                }
            }
            continue;
        }
        let (is_arith, is_bit) = (is_int_arith_op(op), is_bitwise_op(op));
        if !is_arith && !is_bit {
            continue;
        }
        let Some(&(consumer_id, consumer_op, consumer_bb, consumer_pos, is_recv)) =
            consumers.get(&id)
        else {
            continue;
        };
        let def_bb = node_to_block.get(idx).copied().unwrap_or(u32::MAX);
        if def_bb == u32::MAX || def_bb != consumer_bb || idx >= consumer_pos {
            continue;
        }
        let Some(expr) = emit_binop_expr(&ctx, id, node, op) else {
            continue;
        };
        if expr.len() > MAX_INLINE_LEN {
            continue;
        }

        let op_info = |op_id: u32| {
            ctx.inlined_exprs
                .get(&op_id)
                .map_or((0, false), |e| (e.depth, e.fallible))
        };
        let (d1, f1) = op_info(node.a);
        let (sub_depth, sub_fallible) = if matches!(op, OpCode::INeg | OpCode::BitNot) {
            (d1, f1)
        } else {
            let (d2, f2) = op_info(node.b);
            (d1.max(d2), f1 || f2)
        };
        let depth = sub_depth.saturating_add(1);
        let direct_result_qmark =
            is_arith && expr.ends_with(".ok_or(DomainError::ArithmeticOverflow)?");
        let fallible = sub_fallible || direct_result_qmark || expr.contains('?');
        let clear_ty = is_arith
            || expr_has_clear_ty(&ctx, node.a)
            || (op != OpCode::BitNot && expr_has_clear_ty(&ctx, node.b));
        if depth > MAX_INLINE_DEPTH || (fallible && depth > 1) || (is_recv && !clear_ty) {
            continue;
        }

        if fallible {
            let intervening_ok = (idx + 1..consumer_pos).all(|mid| {
                let mid_id = idx_u32(mid);
                ctx.arena.nodes[mid].opcode().is_none_or(|mid_op| {
                    is_leaf_atom_op(mid_op)
                        || is_terminator_op(mid_op)
                        || !ctx.is_live(mid_id, mid_op)
                        || ctx.inlined_exprs.get(&mid_id).is_some_and(|e| !e.fallible)
                })
            });
            if !intervening_ok {
                continue;
            }
            if consumer_op != OpCode::Phi
                && let Some(&cnode) = ctx.arena.nodes.get(consumer_id as usize)
            {
                ctx.push_operands(cnode, &mut scratch);
                let my_pos = scratch.iter().position(|&x| x == id).unwrap_or(0);
                if scratch[..my_pos].iter().any(|&prev| {
                    prev > id && ctx.inlined_exprs.get(&prev).is_some_and(|e| e.fallible)
                }) {
                    continue;
                }
            }
        }
        ctx.inlined_exprs.insert(
            id,
            InlinedExpr {
                expr,
                depth,
                clear_ty,
                fallible,
                direct_result_qmark,
                needs_infix_parens: is_bit,
            },
        );
    }
    ctx.inlined_exprs
}

fn call_arg_node_ids(arena: &UpqFunctionArena, node: UpqNode, expected: usize) -> Vec<u32> {
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
        return arena.ext_slice(node.b, node.c).map_or_else(Vec::new, |s| {
            s.iter()
                .copied()
                .filter(|&id| id != NodeId::NONE.raw())
                .collect()
        });
    }
    [node.b, node.c]
        .into_iter()
        .take(expected)
        .filter(|&id| id != NodeId::NONE.raw())
        .collect()
}

pub(super) fn phi_incoming_pairs(arena: &UpqFunctionArena, node: UpqNode) -> Vec<(u32, u32)> {
    let (mut pairs, mut seen) = (Vec::new(), BTreeSet::new());
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
        && let Some(raw) = arena.ext_slice(node.a, node.b)
    {
        for &[pred, val] in raw.as_chunks::<2>().0 {
            if val != NodeId::NONE.raw() && seen.insert(pred) {
                pairs.push((pred, val));
            }
        }
    }
    pairs
}

pub(super) fn push_node_operands(
    arena: &UpqFunctionArena,
    node: UpqNode,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
    out: &mut Vec<u32>,
) {
    let Some(op) = node.opcode() else { return };
    match op {
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::FAdd
        | OpCode::FSub
        | OpCode::FMul
        | OpCode::FDiv
        | OpCode::FRem
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrS
        | OpCode::ShrU
        | OpCode::ICmp
        | OpCode::FCmp
        | OpCode::IndexAddr
        | OpCode::SliceNew
        | OpCode::SliceGet
        | OpCode::VecBinOp
        | OpCode::VecShuffle => out.extend([node.a, node.b]),
        OpCode::INeg
        | OpCode::FNeg
        | OpCode::BitNot
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt
        | OpCode::Branch
        | OpCode::Switch
        | OpCode::StructProj
        | OpCode::TupleProj
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::FieldAddr
        | OpCode::Assert
        | OpCode::VecSplat
        | OpCode::VecLoad
        | OpCode::VecReduce => out.push(node.a),
        OpCode::Assume
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::EndLoan
        | OpCode::Dup
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::CowCheck
        | OpCode::CtDeclassify
        | OpCode::ZoneBridge
        | OpCode::EffResume
        | OpCode::ClosureEnv => {
            if node.a != NodeId::NONE.raw() {
                out.push(node.a);
            }
        }
        OpCode::Store | OpCode::VecStore => out.push(node.b),
        OpCode::MemCopy => {
            if node.a != NodeId::NONE.raw() {
                out.push(node.a);
            }
            if node.b != NodeId::NONE.raw() {
                out.push(node.b);
            }
        }
        OpCode::StructNew | OpCode::TupleNew | OpCode::ClosureNew | OpCode::ReuseConstruct => {
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(raw) = arena.ext_slice(node.a, node.b)
            {
                out.extend(raw.iter().copied().filter(|&id| id != NodeId::NONE.raw()));
            }
        }
        OpCode::ArrayNew | OpCode::EnumNew => {
            if let Ok(ops) = crate::backend_common::decode_agg_or_enum_operands(arena, node, op) {
                out.extend(ops);
            }
        }
        OpCode::Return => {
            if ret_ty != "()" && node.a != NodeId::NONE.raw() {
                out.push(node.a);
            }
        }
        OpCode::Select | OpCode::CtSelect | OpCode::SliceSet => {
            out.extend([node.a, node.b, node.c]);
        }
        OpCode::Phi => out.extend(phi_incoming_pairs(arena, node).into_iter().map(|(_, v)| v)),
        OpCode::Call | OpCode::TailCall => {
            if let Some(c) = fn_map.get(&u64::from(node.a)) {
                out.extend(call_arg_node_ids(arena, node, c.params.len()));
            }
        }
        OpCode::CallIndirect => {
            if node.a != NodeId::NONE.raw() {
                out.push(node.a);
            }
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(raw) = arena.ext_slice(node.b, node.c)
            {
                out.extend(raw.iter().copied().filter(|&id| id != NodeId::NONE.raw()));
            }
        }
        OpCode::Nop
        | OpCode::Param
        | OpCode::Jump
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::ConstInt
        | OpCode::ConstFloat
        | OpCode::ConstBool
        | OpCode::ConstSym
        | OpCode::ConstUnit
        | OpCode::ZeroInit
        | OpCode::StackSlot
        | OpCode::Load
        | OpCode::Alloc
        | OpCode::Fence
        | OpCode::EffPerform
        | OpCode::EffHandle
        | OpCode::EffAbort
        | OpCode::EvidenceGet
        | OpCode::EvidencePush
        | OpCode::EvidencePop
        | OpCode::EpochBarrier
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CostTick
        | OpCode::PotentialShift => {}
    }
}

pub(super) fn collect_used_node_ids(
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
) -> BTreeSet<u32> {
    let (limit, mut used, mut wl, mut scratch) = (
        idx_u32(arena.nodes.len()),
        BTreeSet::new(),
        Vec::new(),
        Vec::new(),
    );
    let mut enq = |n: UpqNode, used: &mut BTreeSet<u32>, wl: &mut Vec<u32>| {
        scratch.clear();
        push_node_operands(arena, n, fn_map, ret_ty, &mut scratch);
        for &id in &scratch {
            if id < limit && used.insert(id) {
                wl.push(id);
            }
        }
    };
    for &n in &arena.nodes {
        if n.opcode().is_some_and(is_root_op) {
            enq(n, &mut used, &mut wl);
        }
    }
    while let Some(id) = wl.pop() {
        if let Some(&n) = arena.nodes.get(id as usize) {
            enq(n, &mut used, &mut wl);
        }
    }
    used
}

pub(super) fn collect_node_use_counts(
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
    used: &BTreeSet<u32>,
) -> BTreeMap<u32, u32> {
    let (mut counts, mut scratch) = (BTreeMap::new(), Vec::new());
    for (idx, &n) in arena.nodes.iter().enumerate() {
        if !used.contains(&idx_u32(idx)) && !n.opcode().is_some_and(is_root_op) {
            continue;
        }
        scratch.clear();
        push_node_operands(arena, n, fn_map, ret_ty, &mut scratch);
        for &id in &scratch {
            *counts.entry(id).or_insert(0) += 1;
        }
    }
    counts
}

pub(super) fn collect_hoisted_nodes(ctx: &FnEmitCtx<'_>) -> BTreeSet<u32> {
    let (spans, node_to_block) = build_node_to_block(ctx.arena);
    let (mut hoisted, mut scratch) = (BTreeSet::new(), Vec::new());
    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        let bb_id = idx_u32(bb_idx);
        for use_idx in start..end {
            let n = ctx.arena.nodes[use_idx];
            let Some(op) = n.opcode() else { continue };
            if !ctx.is_live(idx_u32(use_idx), op) {
                continue;
            }
            ctx.push_operands(n, &mut scratch);
            for &def_id in &scratch {
                if !ctx.used_nodes.contains(&def_id) || inline_atom_expr(ctx, def_id).is_some() {
                    continue;
                }
                let def_bb = node_to_block
                    .get(def_id as usize)
                    .copied()
                    .unwrap_or(u32::MAX);
                if def_bb != bb_id || (def_id as usize) >= use_idx || op == OpCode::Phi {
                    hoisted.insert(def_id);
                }
            }
        }
    }
    hoisted
}

pub(super) fn collect_used_param_indices(
    arena: &UpqFunctionArena,
    used: &BTreeSet<u32>,
) -> BTreeSet<u32> {
    arena
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            (n.opcode() == Some(OpCode::Param) && used.contains(&idx_u32(i))).then_some(n.a)
        })
        .collect()
}

const OP_SEMANTIC_HINTS: &[(OpCode, &str)] = &[
    (OpCode::StructProj, "field_val"),
    (OpCode::IAdd, "sum"),
    (OpCode::ISub, "diff"),
    (OpCode::IMul, "prod"),
    (OpCode::IDivS, "quot"),
    (OpCode::IRemS, "rem"),
    (OpCode::INeg, "neg"),
    (OpCode::BitAnd, "bits"),
    (OpCode::BitOr, "bits"),
    (OpCode::BitXor, "bits"),
    (OpCode::BitNot, "bits"),
    (OpCode::Shl, "shifted"),
    (OpCode::ShrS, "shifted"),
    (OpCode::ShrU, "shifted"),
    (OpCode::IDivU, "uquot"),
    (OpCode::IRemU, "urem"),
    (OpCode::FAdd, "fsum"),
    (OpCode::FSub, "fdiff"),
    (OpCode::FMul, "fprod"),
    (OpCode::FDiv, "fquot"),
    (OpCode::FRem, "frem"),
    (OpCode::FNeg, "fneg"),
    (OpCode::SExt, "sext"),
    (OpCode::ZExt, "zext"),
    (OpCode::Trunc, "trunc"),
    (OpCode::BitCast, "bits"),
    (OpCode::IntToFloat, "fval"),
    (OpCode::FloatToInt, "ival"),
    (OpCode::ICmp, "cond"),
    (OpCode::FCmp, "fcond"),
    (OpCode::Select, "selected"),
    (OpCode::CtSelect, "ct_selected"),
    (OpCode::Phi, "merged"),
];

pub(super) fn build_semantic_node_names(
    module: &UpqModule,
    type_names: &BTreeMap<u32, String>,
    sig: &BorrowElidedSig,
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    used_nodes: &BTreeSet<u32>,
) -> BTreeMap<u32, String> {
    let mut reserved: BTreeSet<String> = sig.params.iter().map(|(p, _)| p.clone()).collect();
    reserved.insert(sig.rust_name.clone());
    let mut names = BTreeMap::new();
    let mut alloc =
        |base: String| alloc_unique_name(&mut reserved, base, |b, n| format!("{b}_{}", n + 2));

    // Pass 1: explicit user `bind` source names always win their exact names.
    for idx in 0..arena.nodes.len() {
        let id = idx_u32(idx);
        if used_nodes.contains(&id)
            && let Some(raw) = module.local_name(sig.fn_def_id, id)
        {
            names.insert(id, alloc(sanitize_local_ident(raw)));
        }
    }
    // Pass 2: clean semantic names for compiler temporaries (zero `v0`/`v7` noise).
    for (idx, &node) in arena.nodes.iter().enumerate() {
        let id = idx_u32(idx);
        if !used_nodes.contains(&id) || names.contains_key(&id) {
            continue;
        }
        let Some(op) = node.opcode() else { continue };
        if is_leaf_atom_op(op) || is_terminator_op(op) {
            continue;
        }
        let hint = match op {
            OpCode::Call => fn_map.get(&u64::from(node.a)).map_or_else(
                || String::from("call_res"),
                |c| format!("{}_val", c.rust_name),
            ),
            OpCode::StructNew => arena
                .types
                .get(idx)
                .and_then(|t| type_names.get(&t.raw()))
                .map_or_else(|| String::from("record"), |t| to_snake_case_ascii(t)),
            _ => String::from(
                OP_SEMANTIC_HINTS
                    .iter()
                    .find(|&&(k, _)| k == op)
                    .map_or("val", |&(_, h)| h),
            ),
        };
        names.insert(id, alloc(sanitize_local_ident(&hint)));
    }
    names
}

pub(super) fn emit_struct_new_expr(
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
) -> Option<(String, String)> {
    let ty_id = ctx.arena.types.get(idx).copied().unwrap_or(TY_UNIT);
    let (ty_name, fields) = (
        ctx.type_names.get(&ty_id.raw())?,
        ctx.module.fields_of(ty_id)?,
    );
    let vals = if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
        ctx.arena.ext_slice(node.a, node.b).unwrap_or(&[])
    } else {
        &[]
    };
    let init_parts: Vec<String> = fields
        .iter()
        .enumerate()
        .map(|(i, (raw, fty))| {
            let expr = vals
                .get(i)
                .filter(|&&vid| vid != NodeId::NONE.raw())
                .map_or_else(
                    || default_value_for_rust_ty(&map_rust_type_named(ctx.type_names, *fty, false)),
                    |&vid| ctx.val_expr(vid),
                );
            format!("{}: {expr}", sanitize_field_ident(raw, i))
        })
        .collect();
    Some((
        ty_name.clone(),
        format!("{ty_name} {{ {} }}", init_parts.join(", ")),
    ))
}

pub(super) fn emit_struct_proj_expr(
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
) -> Option<(String, String)> {
    let base_ty = ctx
        .arena
        .types
        .get(node.a as usize)
        .copied()
        .unwrap_or(TY_UNIT);
    let (raw_fname, fty) = ctx.module.fields_of(base_ty)?.get(node.b as usize)?;
    let rty = map_rust_type_named(
        ctx.type_names,
        ctx.arena.types.get(idx).copied().unwrap_or(*fty),
        false,
    );
    Some((
        rty,
        format!(
            "{}.{}",
            ctx.val_receiver(node.a),
            sanitize_field_ident(raw_fname, node.b as usize)
        ),
    ))
}
