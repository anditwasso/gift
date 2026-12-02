// SPDX-License-Identifier: MPL-2.0
//! Rust-0 function body lowering, structured CFG emission, and `main()` entry-point synthesis.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::{TY_I64, UpqModule};
use gift_ir::upq::{NodeId, OpCode, UpqFunctionArena, UpqNode};

use super::emit_expr::{
    InlinedExpr, VerifiedRangeCert, build_semantic_node_names, collect_hoisted_nodes,
    collect_inlined_exprs, collect_node_use_counts, collect_used_node_ids,
    collect_used_param_indices, emit_binop_expr, emit_call_expr, emit_cast_expr, emit_cmp_expr,
    emit_struct_new_expr, emit_struct_proj_expr, expr_has_clear_ty, idx_u32, inline_atom_expr,
    inline_atom_expr_with_mode, is_bitwise_op, is_float_arith_op, is_int_arith_op, is_leaf_atom_op,
    is_root_op, is_terminator_op, node_imm_i64, phi_has_clear_ty, phi_incoming_pairs,
    push_node_operands,
};
use super::types::{default_value_for_rust_ty, map_rust_type_named};
use super::{BorrowElidedSig, MUST_USE_ATTR, sanitize_type_ident};

pub(super) struct FnEmitCtx<'a> {
    pub(super) module: &'a UpqModule,
    pub(super) type_names: &'a BTreeMap<u32, String>,
    pub(super) sig: &'a BorrowElidedSig,
    pub(super) arena: &'a UpqFunctionArena,
    pub(super) certs: &'a BTreeMap<u32, &'a VerifiedRangeCert>,
    pub(super) fn_map: &'a BTreeMap<u64, &'a BorrowElidedSig>,
    pub(super) used_nodes: &'a BTreeSet<u32>,
    pub(super) use_counts: BTreeMap<u32, u32>,
    pub(super) node_names: BTreeMap<u32, String>,
    pub(super) inlined_exprs: BTreeMap<u32, InlinedExpr>,
}

impl FnEmitCtx<'_> {
    pub(super) fn is_live(&self, id: u32, op: OpCode) -> bool {
        self.used_nodes.contains(&id) || is_root_op(op)
    }

    pub(super) fn push_operands(&self, node: UpqNode, out: &mut Vec<u32>) {
        out.clear();
        push_node_operands(self.arena, node, self.fn_map, &self.sig.ret_ty, out);
    }

    pub(super) fn node_var(&self, id: u32) -> String {
        self.node_names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("val_{id}"))
    }

    pub(super) fn const_i64(&self, id: u32) -> Option<i64> {
        self.arena
            .nodes
            .get(id as usize)
            .filter(|n| n.opcode() == Some(OpCode::ConstInt))
            .map(|&n| node_imm_i64(n))
    }

    pub(super) fn inlined_str(&self, id: u32, wrap: bool) -> Option<String> {
        let e = self.inlined_exprs.get(&id)?;
        Some(if wrap && e.needs_infix_parens {
            format!("({})", e.expr)
        } else {
            e.expr.clone()
        })
    }

    pub(super) fn val_expr(&self, id: u32) -> String {
        inline_atom_expr_with_mode(self, id, false)
            .or_else(|| self.inlined_str(id, false))
            .unwrap_or_else(|| self.node_var(id))
    }

    pub(super) fn val_operand(&self, id: u32) -> String {
        self.inlined_str(id, true)
            .unwrap_or_else(|| self.val_expr(id))
    }

    pub(super) fn val_receiver(&self, id: u32) -> String {
        if let Some(atom) = inline_atom_expr_with_mode(self, id, true) {
            return if atom.starts_with('-') {
                format!("({atom})")
            } else {
                atom
            };
        }
        self.inlined_str(id, true)
            .unwrap_or_else(|| self.node_var(id))
    }
    pub(super) fn node_ty(&self, idx: usize, node: UpqNode) -> String {
        match node.opcode() {
            Some(OpCode::ICmp | OpCode::FCmp | OpCode::ConstBool) => String::from("bool"),
            Some(OpCode::ConstUnit) => String::from("()"),
            Some(OpCode::ConstSym) => String::from("&'static str"),
            Some(OpCode::ConstFloat | OpCode::IntToFloat) => String::from("f64"),
            Some(op) if is_float_arith_op(op) => String::from("f64"),
            Some(OpCode::Param) => self
                .sig
                .params
                .get(node.a as usize)
                .map_or_else(|| String::from("i64"), |(_, ty)| ty.clone()),
            Some(OpCode::Call | OpCode::TailCall) => self
                .fn_map
                .get(&u64::from(node.a))
                .map_or_else(|| String::from("i64"), |c| c.ret_ty.clone()),
            Some(op)
                if matches!(
                    op,
                    OpCode::ConstInt | OpCode::IDivU | OpCode::IRemU | OpCode::FloatToInt
                ) || is_int_arith_op(op)
                    || is_bitwise_op(op) =>
            {
                String::from("i64")
            }
            _ => map_rust_type_named(
                self.type_names,
                self.arena.types.get(idx).copied().unwrap_or(TY_I64),
                false,
            ),
        }
    }
}

pub(super) fn emit_lowered_function(
    out: &mut String,
    module: &UpqModule,
    type_names: &BTreeMap<u32, String>,
    sig: &BorrowElidedSig,
    arena: Option<&UpqFunctionArena>,
    certs: &BTreeMap<u32, &VerifiedRangeCert>,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
) {
    let used_nodes = arena.map_or_else(BTreeSet::new, |a| {
        collect_used_node_ids(a, fn_map, &sig.ret_ty)
    });
    let used_params = arena.map_or_else(BTreeSet::new, |a| {
        collect_used_param_indices(a, &used_nodes)
    });
    let mut_params: BTreeSet<u32> = arena.map_or_else(BTreeSet::new, |a| {
        a.nodes
            .iter()
            .filter(|n| n.opcode() == Some(OpCode::SliceSet))
            .filter_map(|n| a.nodes.get(n.a as usize))
            .filter(|t| t.opcode() == Some(OpCode::Param))
            .map(|t| t.a)
            .collect()
    });
    let params_str = sig
        .params
        .iter()
        .enumerate()
        .map(|(i, (p, ty))| {
            let p_idx = idx_u32(i);
            let mut_kw = if mut_params.contains(&p_idx) {
                "mut "
            } else {
                ""
            };
            format!(
                "{mut_kw}{}{p}: {ty}",
                if used_params.contains(&p_idx) {
                    ""
                } else {
                    "_"
                }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let const_kw = if sig.is_const_candidate { "const " } else { "" };
    let _ = writeln!(
        out,
        "/// Lowered Zone A function `{}`.\n#[inline]\n{MUST_USE_ATTR}\npub {const_kw}fn {}({params_str}) -> Result<{}, DomainError> {{",
        sig.rust_name, sig.rust_name, sig.ret_ty
    );

    let Some(arena) = arena else {
        let _ = writeln!(
            out,
            "    Ok({})\n}}\n",
            default_value_for_rust_ty(&sig.ret_ty)
        );
        return;
    };
    let mut ctx = FnEmitCtx {
        module,
        type_names,
        sig,
        arena,
        certs,
        fn_map,
        used_nodes: &used_nodes,
        use_counts: collect_node_use_counts(arena, fn_map, &sig.ret_ty, &used_nodes),
        node_names: build_semantic_node_names(module, type_names, sig, arena, fn_map, &used_nodes),
        inlined_exprs: BTreeMap::new(),
    };
    ctx.inlined_exprs = collect_inlined_exprs(&ctx, &BTreeSet::new(), true);
    for (s_idx, &s_node) in arena.nodes.iter().enumerate() {
        let sid = idx_u32(s_idx);
        if s_node.opcode() == Some(OpCode::StackSlot)
            && arena
                .nodes
                .iter()
                .any(|n| matches!(n.opcode(), Some(OpCode::Load | OpCode::Store)) && n.a == sid)
        {
            let _ = writeln!(out, "    let mut __slot_{sid}: i64 = 0;");
        }
    }
    let multi = arena.block_spans.len() > 1
        || (!arena.block_spans.is_empty()
            && arena.nodes.iter().any(|n| {
                matches!(
                    n.opcode(),
                    Some(OpCode::Branch | OpCode::Jump | OpCode::Phi)
                )
            }));
    if multi {
        if !try_emit_structured_cfg_body(out, &ctx) {
            emit_multiblock_cfg_body(out, &mut ctx);
        }
    } else {
        emit_straight_line_body(out, &ctx);
    }
    out.push_str("}\n\n");
}

fn emit_binding_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    indent: &str,
    id: u32,
    ty: &str,
    expr: &str,
    hoisted: bool,
    clear_ty: bool,
) {
    let vname = ctx.node_var(id);
    let is_mut = ctx
        .arena
        .nodes
        .iter()
        .any(|n| n.opcode() == Some(OpCode::SliceSet) && n.a == id);
    let mut_kw = if is_mut { "mut " } else { "" };
    let _ = match (hoisted, clear_ty) {
        (true, _) => writeln!(out, "{indent}{vname} = {expr};"),
        (false, true) => writeln!(out, "{indent}let {mut_kw}{vname} = {expr};"),
        (false, false) => writeln!(out, "{indent}let {mut_kw}{vname}: {ty} = {expr};"),
    };
}

fn emit_tail_or_ret(out: &mut String, indent: &str, expr: &str, in_tail: bool) {
    let (pre, suf) = if in_tail { ("", "") } else { ("return ", ";") };
    let _ = writeln!(out, "{indent}{pre}{expr}{suf}");
}

fn emit_return_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    val_id: Option<u32>,
    indent: &str,
    in_tail: bool,
) {
    if let Some(id) = val_id
        && ctx.sig.ret_ty == "i64"
        && let Some(inlined) = ctx.inlined_exprs.get(&id)
        && inlined.direct_result_qmark
        && let Some(stripped) = inlined.expr.strip_suffix('?')
    {
        emit_tail_or_ret(out, indent, stripped, in_tail);
        return;
    }
    let expr = val_id.map_or_else(
        || default_value_for_rust_ty(&ctx.sig.ret_ty),
        |id| ctx.val_expr(id),
    );
    emit_tail_or_ret(out, indent, &format!("Ok({expr})"), in_tail);
}

fn emit_tail_call_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    node: UpqNode,
    indent: &str,
    in_tail: bool,
) {
    if let Some((call_expr, ret_ty)) = emit_call_expr(ctx, node) {
        if ret_ty == ctx.sig.ret_ty {
            emit_tail_or_ret(out, indent, &call_expr, in_tail);
            return;
        }
        let _ = writeln!(out, "{indent}let _ = {call_expr}?;");
    }
    emit_return_stmt(out, ctx, None, indent, in_tail);
}

fn try_emit_common_term(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    node: UpqNode,
    op: OpCode,
    indent: &str,
    in_tail: bool,
) -> bool {
    match op {
        OpCode::TailCall => emit_tail_call_stmt(out, ctx, node, indent, in_tail),
        OpCode::Return => emit_return_stmt(
            out,
            ctx,
            (ctx.sig.ret_ty != "()" && node.a != NodeId::NONE.raw()).then_some(node.a),
            indent,
            in_tail,
        ),
        OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => emit_tail_or_ret(
            out,
            indent,
            "Err(DomainError::contract_violation())",
            in_tail,
        ),
        _ => return false,
    }
    true
}

#[must_use]
fn is_str_operand(ctx: &FnEmitCtx<'_>, raw_id: u32) -> bool {
    let idx = raw_id as usize;
    let Some(&n) = ctx.arena.nodes.get(idx) else {
        return false;
    };
    if matches!(n.opcode(), Some(OpCode::ConstSym)) {
        return true;
    }
    if matches!(n.opcode(), Some(OpCode::IndexAddr | OpCode::SliceNew)) {
        return is_str_operand(ctx, n.a);
    }
    matches!(ctx.node_ty(idx, n).as_str(), "&'static str" | "&str")
}

fn emit_non_term_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
    indent: &str,
    hoisted: Option<&BTreeSet<u32>>,
) {
    let Some(opcode) = node.opcode() else { return };
    let node_id = idx_u32(idx);
    if is_leaf_atom_op(opcode) || ctx.inlined_exprs.contains_key(&node_id) {
        return;
    }
    let (is_used, is_hoisted) = (
        ctx.used_nodes.contains(&node_id),
        hoisted.is_some_and(|h| h.contains(&node_id)),
    );

    let emitted: Option<(String, String, bool, bool)> = match opcode {
        OpCode::Phi => is_used.then(|| {
            (
                ctx.node_ty(idx, node),
                format_phi_expr(ctx, idx, node),
                false,
                phi_has_clear_ty(ctx, node),
            )
        }),
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::INeg => emit_binop_expr(ctx, node_id, node, opcode)
            .map(|e| (String::from("i64"), e, true, true)),
        OpCode::FAdd | OpCode::FSub | OpCode::FMul | OpCode::FDiv | OpCode::FNeg | OpCode::FRem => {
            if is_used {
                emit_binop_expr(ctx, node_id, node, opcode)
                    .map(|e| (String::from("f64"), e, false, true))
            } else {
                None
            }
        }
        OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::BitNot
        | OpCode::Shl
        | OpCode::ShrS
        | OpCode::ShrU => {
            if is_used {
                emit_binop_expr(ctx, node_id, node, opcode).map(|e| {
                    (
                        String::from("i64"),
                        e,
                        false,
                        expr_has_clear_ty(ctx, node.a)
                            || (opcode != OpCode::BitNot && expr_has_clear_ty(ctx, node.b)),
                    )
                })
            } else {
                None
            }
        }
        OpCode::ICmp | OpCode::FCmp => is_used.then(|| {
            (
                String::from("bool"),
                emit_cmp_expr(ctx, node, false),
                false,
                true,
            )
        }),
        OpCode::Select | OpCode::CtSelect => is_used.then(|| {
            (
                ctx.node_ty(idx, node),
                format!(
                    "if {} {{ {} }} else {{ {} }}",
                    ctx.val_expr(node.a),
                    ctx.val_expr(node.b),
                    ctx.val_expr(node.c)
                ),
                false,
                expr_has_clear_ty(ctx, node.b) || expr_has_clear_ty(ctx, node.c),
            )
        }),
        OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt => {
            if is_used {
                emit_cast_expr(ctx, idx, node, opcode).map(|(ty, e)| (ty, e, false, true))
            } else {
                None
            }
        }
        OpCode::StructNew | OpCode::TupleNew | OpCode::StructProj | OpCode::TupleProj => {
            if is_used {
                let pair = if matches!(opcode, OpCode::StructNew | OpCode::TupleNew) {
                    emit_struct_new_expr(ctx, idx, node)
                } else {
                    emit_struct_proj_expr(ctx, idx, node)
                };
                pair.map(|(ty, e)| (ty, e, false, true))
            } else {
                None
            }
        }
        OpCode::EnumNew => is_used.then(|| {
            let ty_id = ctx.arena.types.get(idx).copied().unwrap_or(TY_I64);
            if let Some(gift_ir::types::IrCompoundLayout::Enum { variants, .. }) =
                ctx.module.compound_layout_of(ty_id)
                && variants.iter().any(|v| !v.payload_fields.is_empty())
                && let Some(ty_name) = ctx.type_names.get(&ty_id.raw())
                && let Some(var) = variants.iter().find(|v| v.tag == node.a)
            {
                let payloads = crate::backend_common::decode_agg_or_enum_operands(
                    ctx.arena,
                    node,
                    OpCode::EnumNew,
                )
                .unwrap_or_default();
                let vident = sanitize_type_ident(&var.name);
                let expr = if payloads.is_empty() {
                    format!("{ty_name}::{vident}")
                } else {
                    let args: Vec<String> =
                        payloads.into_iter().map(|id| ctx.val_expr(id)).collect();
                    format!("{ty_name}::{vident}({})", args.join(", "))
                };
                (ty_name.clone(), expr, false, true)
            } else {
                (
                    String::from("i64"),
                    format!("{}i64", node.a),
                    false,
                    true,
                )
            }
        }),
        OpCode::EnumTag => is_used.then(|| {
            let scrut_ty = ctx
                .arena
                .types
                .get(node.a as usize)
                .copied()
                .unwrap_or(TY_I64);
            let is_payload = ctx
                .module
                .compound_layout_of(scrut_ty)
                .is_some_and(|l| matches!(l, gift_ir::types::IrCompoundLayout::Enum { variants, .. } if variants.iter().any(|v| !v.payload_fields.is_empty())));
            let expr = if is_payload {
                format!("{}.discriminant_i64()", ctx.val_receiver(node.a))
            } else {
                ctx.val_expr(node.a)
            };
            (String::from("i64"), expr, false, true)
        }),
        OpCode::EnumPayload => is_used.then(|| {
            let scrut_ty = ctx
                .arena
                .types
                .get(node.a as usize)
                .copied()
                .unwrap_or(TY_I64);
            let res_ty = ctx.node_ty(idx, node);
            let def_val = default_value_for_rust_ty(&res_ty);
            let mut arms = Vec::new();
            let mut variant_count = 0usize;
            if let Some(gift_ir::types::IrCompoundLayout::Enum { variants, .. }) =
                ctx.module.compound_layout_of(scrut_ty)
                && let Some(ty_name) = ctx.type_names.get(&scrut_ty.raw())
            {
                variant_count = variants.len();
                let slot = node.b as usize;
                for var in &variants {
                    if slot < var.payload_fields.len() {
                        let vident = sanitize_type_ident(&var.name);
                        let pats: Vec<String> = (0..var.payload_fields.len())
                            .map(|i| if i == slot { String::from("__p") } else { String::from("_") })
                            .collect();
                        let copy_expr = if matches!(
                            res_ty.as_str(),
                            "()" | "bool" | "i8" | "i16" | "i32" | "i64" | "i128"
                                | "u8" | "u16" | "u32" | "u64" | "u128" | "f32" | "f64"
                                | "&'static str" | "&str"
                        ) {
                            "*__p"
                        } else {
                            "__p.clone()"
                        };
                        arms.push(format!(
                            "{ty_name}::{vident}({}) => {copy_expr}",
                            pats.join(", ")
                        ));
                    }
                }
            }
            let expr = if arms.is_empty() {
                def_val
            } else if arms.len() >= variant_count && variant_count > 0 {
                format!(
                    "match &({}) {{ {} }}",
                    ctx.val_expr(node.a),
                    arms.join(", ")
                )
            } else {
                format!(
                    "match &({}) {{ {}, _ => {def_val} }}",
                    ctx.val_expr(node.a),
                    arms.join(", ")
                )
            };
            (res_ty, expr, false, true)
        }),
        OpCode::ArrayNew => is_used.then(|| {
            let elems = crate::backend_common::decode_agg_or_enum_operands(
                ctx.arena,
                node,
                OpCode::ArrayNew,
            )
            .unwrap_or_default();
            let ty = ctx.node_ty(idx, node);
            let elem_exprs: Vec<String> = elems.into_iter().map(|id| ctx.val_expr(id)).collect();
            let expr = if elem_exprs.is_empty() {
                String::from("GiftSlice::new()")
            } else {
                format!("GiftSlice::from_items(&[{}])", elem_exprs.join(", "))
            };
            (ty, expr, false, false)
        }),
        OpCode::IndexAddr => is_used.then(|| {
            let is_str = is_str_operand(ctx, node.a);
            let ty = if is_str {
                String::from("&str")
            } else {
                ctx.node_ty(idx, node)
            };
            let expr = if is_str {
                format!(
                    "{}.get(({}) as usize..).ok_or(DomainError::overflow())?",
                    ctx.val_receiver(node.a),
                    ctx.val_expr(node.b)
                )
            } else {
                format!(
                    "{}.tail_from(({}) as usize).ok_or(DomainError::overflow())?",
                    ctx.val_receiver(node.a),
                    ctx.val_expr(node.b)
                )
            };
            (ty, expr, true, true)
        }),
        OpCode::SliceNew => is_used.then(|| {
            let is_str = is_str_operand(ctx, node.a);
            let ty = if is_str {
                String::from("&str")
            } else {
                ctx.node_ty(idx, node)
            };
            let expr = if is_str {
                format!(
                    "{}.get(0..({}) as usize).ok_or(DomainError::overflow())?",
                    ctx.val_receiver(node.a),
                    ctx.val_expr(node.b)
                )
            } else {
                format!(
                    "{}.subslice(0, ({}) as usize).ok_or(DomainError::overflow())?",
                    ctx.val_receiver(node.a),
                    ctx.val_expr(node.b)
                )
            };
            (ty, expr, true, is_str)
        }),
        OpCode::SliceLen => is_used.then(|| {
            let expr = if is_str_operand(ctx, node.a) {
                format!("{}.len() as i64", ctx.val_receiver(node.a))
            } else {
                format!("{}.len_i64()", ctx.val_receiver(node.a))
            };
            (String::from("i64"), expr, false, true)
        }),
        OpCode::SliceGet => is_used.then(|| {
            let res_ty = ctx.node_ty(idx, node);
            let expr = if is_str_operand(ctx, node.a) {
                format!(
                    "{}.as_bytes().get(({}) as usize).copied().map(i64::from).ok_or(DomainError::overflow())?",
                    ctx.val_receiver(node.a),
                    ctx.val_expr(node.b)
                )
            } else {
                format!(
                    "{}.get_copy(({}) as usize).ok_or(DomainError::overflow())?",
                    ctx.val_receiver(node.a),
                    ctx.val_expr(node.b)
                )
            };
            (res_ty, expr, true, true)
        }),
        OpCode::SliceSet => {
            let var = ctx.node_var(node.a);
            let idx_e = ctx.val_expr(node.b);
            let val_e = ctx.val_expr(node.c);
            let _ = writeln!(
                out,
                "{indent}if !{var}.set_at(({idx_e}) as usize, {val_e}) {{ return Err(DomainError::overflow()); }}"
            );
            None
        }
        OpCode::ConstSym => is_used.then(|| {
            if let Some(s) = (node.b == 0)
                .then(|| ctx.module.resolve_str_lit(node.a))
                .flatten()
            {
                (
                    String::from("&'static str"),
                    format!("{s:?}"),
                    false,
                    true,
                )
            } else {
                (String::from("&'static str"), String::from("\"\""), false, true)
            }
        }),
        OpCode::StackSlot => None,
        OpCode::Store => {
            let _ = writeln!(out, "{indent}__slot_{} = {};", node.a, ctx.val_expr(node.b));
            None
        }
        OpCode::Load => is_used.then(|| {
            (
                ctx.node_ty(idx, node),
                format!("__slot_{}", node.a),
                false,
                true,
            )
        }),
        OpCode::Assert => {
            let cond = ctx.val_expr(node.a);
            if cond != "true" {
                let _ = writeln!(
                    out,
                    "{indent}if !({cond}) {{ return Err(DomainError::contract_violation()); }}"
                );
            }
            None
        }
        OpCode::Call => match emit_call_expr(ctx, node) {
            Some((call, ret_ty)) => Some((String::from(ret_ty), format!("{call}?"), true, true)),
            None if is_used => Some((String::from("i64"), String::from("0i64"), false, false)),
            None => None,
        },
        OpCode::CtDeclassify | OpCode::ZoneBridge | OpCode::Dup => is_used.then(|| {
            let ty = ctx.node_ty(idx, node);
            if node.a != NodeId::NONE.raw() {
                (
                    ty,
                    ctx.val_expr(node.a),
                    false,
                    expr_has_clear_ty(ctx, node.a),
                )
            } else {
                (ty.clone(), default_value_for_rust_ty(&ty), false, false)
            }
        }),
        // Leaf atoms and control-flow terminators are emitted elsewhere.
        OpCode::Nop
        | OpCode::Param
        | OpCode::ConstInt
        | OpCode::ConstFloat
        | OpCode::ConstBool
        | OpCode::ConstUnit
        | OpCode::ZeroInit
        | OpCode::Jump
        | OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::TailCall
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::EffAbort => None,
        // Runtime/memory/effect/vector ops lowered as typed zero-init when referenced.
        OpCode::CallIndirect
        | OpCode::FieldAddr
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::EndLoan
        | OpCode::Alloc
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::ReuseConstruct
        | OpCode::CowCheck
        | OpCode::MemCopy
        | OpCode::Fence
        | OpCode::EffPerform
        | OpCode::EffHandle
        | OpCode::EffResume
        | OpCode::EvidenceGet
        | OpCode::EvidencePush
        | OpCode::EvidencePop
        | OpCode::ClosureNew
        | OpCode::ClosureEnv
        | OpCode::EpochBarrier
        | OpCode::Assume
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CostTick
        | OpCode::PotentialShift
        | OpCode::VecSplat
        | OpCode::VecLoad
        | OpCode::VecStore
        | OpCode::VecBinOp
        | OpCode::VecReduce
        | OpCode::VecShuffle => is_used.then(|| {
            let ty = ctx.node_ty(idx, node);
            (ty.clone(), default_value_for_rust_ty(&ty), false, false)
        }),
    };
    if let Some((ty, expr, keep_unused, clear_ty)) = emitted {
        if is_used {
            emit_binding_stmt(out, ctx, indent, node_id, &ty, &expr, is_hoisted, clear_ty);
        } else if keep_unused {
            let _ = writeln!(out, "{indent}let _ = {expr};");
        }
    }
}

fn emit_straight_line_body(out: &mut String, ctx: &FnEmitCtx<'_>) {
    for (idx, &node) in ctx.arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else { continue };
        if try_emit_common_term(out, ctx, node, op, "    ", true) {
            return;
        }
        emit_non_term_stmt(out, ctx, idx, node, "    ", None);
    }
    emit_return_stmt(out, ctx, None, "    ", true);
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum BlockTerm {
    Branch {
        cond: u32,
        then_bb: u32,
        else_bb: u32,
    },
    Jump {
        target: u32,
    },
    Return {
        val: u32,
    },
    TailCall {
        node_id: u32,
    },
    Trap,
    Fallthrough,
}

impl BlockTerm {
    const fn succs(self) -> [Option<u32>; 2] {
        match self {
            Self::Branch {
                then_bb, else_bb, ..
            } => [Some(then_bb), Some(else_bb)],
            Self::Jump { target } => [Some(target), None],
            _ => [None, None],
        }
    }
}

struct CfgInfo {
    spans: Vec<(usize, usize)>,
    terms: Vec<BlockTerm>,
    preds: Vec<BTreeSet<u32>>,
    node_to_block: Vec<u32>,
    direct_use_blocks: Vec<BTreeSet<u32>>,
    phi_use_edges: Vec<Vec<(u32, u32)>>,
}

struct StructuredNode {
    bb: u32,
    skip_nodes: BTreeSet<u32>,
    end: StructuredEnd,
}

enum StructuredEnd {
    Return {
        val_id: Option<u32>,
    },
    TailCall {
        node_id: u32,
    },
    Trap,
    Continue {
        next: Box<StructuredNode>,
    },
    EarlyReturnIf {
        cond_expr: String,
        then_body: Box<StructuredNode>,
        else_body: Box<StructuredNode>,
    },
    DiamondIf {
        cond_expr: String,
        phis: Vec<(u32, String, bool)>,
        then_bb: Option<u32>,
        then_vals: Vec<String>,
        else_bb: Option<u32>,
        else_vals: Vec<String>,
        merge: Box<StructuredNode>,
    },
}

fn try_emit_structured_cfg_body(out: &mut String, ctx: &FnEmitCtx<'_>) -> bool {
    let Some(cfg) = build_cfg_info(ctx) else {
        return false;
    };
    let Some(root) = plan_structured_node(&cfg, ctx, 0, false) else {
        return false;
    };
    emit_structured_node(out, ctx, &cfg, &root, 1, true);
    true
}

pub(super) fn build_node_to_block(arena: &UpqFunctionArena) -> (Vec<(usize, usize)>, Vec<u32>) {
    let (mut spans, mut node_to_block) = (
        Vec::with_capacity(arena.block_spans.len()),
        vec![u32::MAX; arena.nodes.len()],
    );
    for (bb_idx, span) in arena.block_spans.iter().enumerate() {
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(arena.nodes.len());
        node_to_block[start..end].fill(idx_u32(bb_idx));
        spans.push((start, end));
    }
    (spans, node_to_block)
}

fn build_cfg_info(ctx: &FnEmitCtx<'_>) -> Option<CfgInfo> {
    let n_blocks = ctx.arena.block_spans.len();
    if n_blocks == 0 {
        return None;
    }
    let (spans, node_to_block) = build_node_to_block(ctx.arena);
    let mut terms = Vec::with_capacity(n_blocks);
    for &(start, end) in &spans {
        let mut term = BlockTerm::Fallthrough;
        for (off, &node) in ctx.arena.nodes[start..end].iter().enumerate() {
            term = match node.opcode() {
                Some(OpCode::Switch) => return None,
                Some(OpCode::Branch)
                    if (node.b as usize) < n_blocks && (node.c as usize) < n_blocks =>
                {
                    BlockTerm::Branch {
                        cond: node.a,
                        then_bb: node.b,
                        else_bb: node.c,
                    }
                }
                Some(OpCode::Branch | OpCode::Jump)
                    if (node.a as usize) >= n_blocks || node.opcode() == Some(OpCode::Branch) =>
                {
                    return None;
                }
                Some(OpCode::Jump) => BlockTerm::Jump { target: node.a },
                Some(OpCode::Return) => BlockTerm::Return { val: node.a },
                Some(OpCode::TailCall) => BlockTerm::TailCall {
                    node_id: u32::try_from(start + off).ok()?,
                },
                Some(OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort) => BlockTerm::Trap,
                _ => continue,
            };
            break;
        }
        terms.push(term);
    }

    let (mut color, mut preds) = (vec![0u8; n_blocks], vec![BTreeSet::new(); n_blocks]);
    if !dfs_check_acyclic(0, &terms, &mut color, &mut preds) {
        return None;
    }

    let (mut direct_use_blocks, mut phi_use_edges, mut scratch) = (
        vec![BTreeSet::new(); ctx.arena.nodes.len()],
        vec![Vec::new(); ctx.arena.nodes.len()],
        Vec::new(),
    );
    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        if color[bb_idx] != 2 {
            continue;
        }
        let bb_id = u32::try_from(bb_idx).ok()?;
        for idx in start..end {
            let (node, node_id) = (ctx.arena.nodes[idx], u32::try_from(idx).ok()?);
            let Some(op) = node.opcode() else { continue };
            if op == OpCode::Phi {
                if ctx.used_nodes.contains(&node_id) {
                    for (pred_bb, val_id) in phi_incoming_pairs(ctx.arena, node) {
                        if let Some(edges) = phi_use_edges.get_mut(val_id as usize) {
                            edges.push((bb_id, pred_bb));
                        }
                    }
                }
                continue;
            }
            if !ctx.is_live(node_id, op) {
                continue;
            }
            ctx.push_operands(node, &mut scratch);
            for &op_id in &scratch {
                if let Some(set) = direct_use_blocks.get_mut(op_id as usize) {
                    set.insert(bb_id);
                }
            }
        }
    }
    Some(CfgInfo {
        spans,
        terms,
        preds,
        node_to_block,
        direct_use_blocks,
        phi_use_edges,
    })
}

fn dfs_check_acyclic(
    bb: u32,
    terms: &[BlockTerm],
    color: &mut [u8],
    preds: &mut [BTreeSet<u32>],
) -> bool {
    let idx = bb as usize;
    if color[idx] != 0 {
        return color[idx] == 2;
    }
    color[idx] = 1;
    for succ in terms[idx].succs().into_iter().flatten() {
        preds[succ as usize].insert(bb);
        if !dfs_check_acyclic(succ, terms, color, preds) {
            return false;
        }
    }
    color[idx] = 2;
    true
}

fn collect_reachable_blocks(cfg: &CfgInfo, start: u32) -> BTreeSet<u32> {
    let (mut visited, mut stack) = (BTreeSet::new(), vec![start]);
    while let Some(bb) = stack.pop() {
        if visited.insert(bb) {
            stack.extend(cfg.terms[bb as usize].succs().into_iter().flatten());
        }
    }
    visited
}

fn region_values_escape(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    region: &BTreeSet<u32>,
    allowed_merge: Option<u32>,
) -> bool {
    region.iter().any(|&bb| {
        let (start, end) = cfg.spans[bb as usize];
        (start..end).any(|idx| {
            let id = idx_u32(idx);
            ctx.used_nodes.contains(&id)
                && inline_atom_expr(ctx, id).is_none()
                && (cfg.direct_use_blocks[idx]
                    .iter()
                    .any(|b| !region.contains(b))
                    || cfg.phi_use_edges[idx].iter().any(|&(pbb, pred)| {
                        !(region.contains(&pbb)
                            || (allowed_merge == Some(pbb) && region.contains(&pred)))
                    }))
        })
    })
}

fn leading_live_phis(
    arena: &UpqFunctionArena,
    used: &BTreeSet<u32>,
    start: usize,
    end: usize,
) -> (Vec<(u32, UpqNode)>, usize) {
    let (mut phi_end, mut live) = (start, Vec::new());
    while phi_end < end && arena.nodes[phi_end].opcode() == Some(OpCode::Phi) {
        let id = idx_u32(phi_end);
        if used.contains(&id) {
            live.push((id, arena.nodes[phi_end]));
        }
        phi_end += 1;
    }
    (live, phi_end)
}

fn collect_leading_live_phis(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
) -> Option<(Vec<(u32, UpqNode)>, usize)> {
    let (start, end) = cfg.spans[bb as usize];
    let (live, phi_end) = leading_live_phis(ctx.arena, ctx.used_nodes, start, end);
    let has_trailing = (phi_end..end).any(|i| {
        ctx.arena.nodes[i].opcode() == Some(OpCode::Phi) && ctx.used_nodes.contains(&idx_u32(i))
    });
    (!has_trailing).then_some((live, phi_end))
}

fn count_emitted_stmts(cfg: &CfgInfo, ctx: &FnEmitCtx<'_>, bb: u32) -> usize {
    let (start, end) = cfg.spans[bb as usize];
    let mut count = 0usize;
    for idx in start..end {
        let Some(op) = ctx.arena.nodes[idx].opcode() else {
            continue;
        };
        if is_terminator_op(op) {
            break;
        }
        let id = idx_u32(idx);
        if !is_leaf_atom_op(op)
            && op != OpCode::Phi
            && !ctx.inlined_exprs.contains_key(&id)
            && ctx.is_live(id, op)
        {
            count += 1;
        }
    }
    count
}

fn build_cond_expr(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond_id: u32,
    invert: bool,
    skip: &mut BTreeSet<u32>,
) -> String {
    if cfg.node_to_block.get(cond_id as usize) == Some(&bb)
        && let Some(&cond_node) = ctx.arena.nodes.get(cond_id as usize)
        && cond_node.opcode() == Some(OpCode::ICmp)
        && ctx.use_counts.get(&cond_id).copied().unwrap_or(0) == 1
    {
        skip.insert(cond_id);
        return emit_cmp_expr(ctx, cond_node, invert);
    }
    let base = ctx.val_expr(cond_id);
    match (invert, base.as_str()) {
        (false, _) => base,
        (true, "true") => String::from("false"),
        (true, "false") => String::from("true"),
        (true, _) => format!("!{base}"),
    }
}

fn plan_structured_node(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    skip_leading_phis: bool,
) -> Option<StructuredNode> {
    let mut skip_nodes = BTreeSet::new();
    let (live_phis, _) = collect_leading_live_phis(cfg, ctx, bb)?;
    if skip_leading_phis {
        skip_nodes.extend(live_phis.into_iter().map(|(id, _)| id));
    } else if !live_phis.is_empty() {
        return None;
    }
    let end = match cfg.terms[bb as usize] {
        BlockTerm::Return { val } => StructuredEnd::Return {
            val_id: (ctx.sig.ret_ty != "()" && val != NodeId::NONE.raw()).then_some(val),
        },
        BlockTerm::TailCall { node_id } => StructuredEnd::TailCall { node_id },
        BlockTerm::Trap => StructuredEnd::Trap,
        BlockTerm::Fallthrough => StructuredEnd::Return { val_id: None },
        BlockTerm::Jump { target }
            if cfg.preds[target as usize].len() == 1
                && cfg.preds[target as usize].contains(&bb) =>
        {
            StructuredEnd::Continue {
                next: Box::new(plan_structured_node(cfg, ctx, target, false)?),
            }
        }
        BlockTerm::Branch {
            cond,
            then_bb,
            else_bb,
        } if then_bb != else_bb => {
            return plan_diamond_branch(cfg, ctx, bb, cond, then_bb, else_bb)
                .or_else(|| plan_diverging_branch(cfg, ctx, bb, cond, then_bb, else_bb));
        }
        _ => return None,
    };
    Some(StructuredNode {
        bb,
        skip_nodes,
        end,
    })
}

fn plan_diamond_branch(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond: u32,
    then_bb: u32,
    else_bb: u32,
) -> Option<StructuredNode> {
    let two_preds = |m: u32, p1: u32, p2: u32| {
        cfg.preds[m as usize].len() == 2
            && cfg.preds[m as usize].contains(&p1)
            && cfg.preds[m as usize].contains(&p2)
    };
    let (arm_t, pred_t, arm_e, pred_e, merge_bb, base_inv) =
        match (cfg.terms[then_bb as usize], cfg.terms[else_bb as usize]) {
            (BlockTerm::Jump { target: m1 }, BlockTerm::Jump { target: m2 })
                if m1 == m2
                    && cfg.preds[then_bb as usize].len() == 1
                    && cfg.preds[else_bb as usize].len() == 1
                    && two_preds(m1, then_bb, else_bb) =>
            {
                (Some(then_bb), then_bb, Some(else_bb), else_bb, m1, false)
            }
            (BlockTerm::Jump { target: m }, _)
                if m == else_bb
                    && cfg.preds[then_bb as usize].len() == 1
                    && two_preds(m, bb, then_bb) =>
            {
                (Some(then_bb), then_bb, None, bb, m, false)
            }
            (_, BlockTerm::Jump { target: m })
                if m == then_bb
                    && cfg.preds[else_bb as usize].len() == 1
                    && two_preds(m, bb, else_bb) =>
            {
                (Some(else_bb), else_bb, None, bb, m, true)
            }
            _ => return None,
        };
    for arm in [arm_t, arm_e].into_iter().flatten() {
        let (s, e) = cfg.spans[arm as usize];
        let any_phi = (s..e).any(|i| {
            ctx.arena.nodes[i].opcode() == Some(OpCode::Phi) && ctx.used_nodes.contains(&idx_u32(i))
        });
        if any_phi || region_values_escape(cfg, ctx, &BTreeSet::from([arm]), Some(merge_bb)) {
            return None;
        }
    }

    let (live_phis, phi_end) = collect_leading_live_phis(cfg, ctx, merge_bb)?;
    let (mut phis, mut then_vals, mut else_vals, mut phi_raw) =
        (Vec::new(), Vec::new(), Vec::new(), BTreeMap::new());
    for &(phi_id, phi_node) in &live_phis {
        let pairs = phi_incoming_pairs(ctx.arena, phi_node);
        let (t_id, e_id) = (
            pairs.iter().find(|&&(p, _)| p == pred_t)?.1,
            pairs.iter().find(|&&(p, _)| p == pred_e)?.1,
        );
        phi_raw.insert(phi_id, (t_id, e_id));
        phis.push((
            phi_id,
            ctx.node_ty(phi_id as usize, phi_node),
            expr_has_clear_ty(ctx, t_id) || expr_has_clear_ty(ctx, e_id),
        ));
        then_vals.push(ctx.val_expr(t_id));
        else_vals.push(ctx.val_expr(e_id));
    }

    let mut skip_nodes = BTreeSet::new();
    let (_, merge_end) = cfg.spans[merge_bb as usize];
    let merge_only_ret = matches!(cfg.terms[merge_bb as usize], BlockTerm::Return { .. })
        && (phi_end..merge_end).all(|i| {
            matches!(
                ctx.arena.nodes[i].opcode(),
                Some(OpCode::Nop | OpCode::Return)
            )
        });

    if merge_only_ret
        && let BlockTerm::Return { val } = cfg.terms[merge_bb as usize]
        && let (Some(tb), Some(eb)) = (arm_t, arm_e)
    {
        let pair = if ctx.sig.ret_ty == "()" || val == NodeId::NONE.raw() {
            Some((None, None))
        } else if let Some(&(t, e)) = phi_raw.get(&val) {
            Some((Some(t), Some(e)))
        } else if inline_atom_expr(ctx, val).is_some()
            || cfg.node_to_block.get(val as usize) == Some(&bb)
        {
            Some((Some(val), Some(val)))
        } else {
            None
        };
        if let Some((t_ret, e_ret)) = pair {
            let swap = count_emitted_stmts(cfg, ctx, eb) < count_emitted_stmts(cfg, ctx, tb);
            let (b1, r1, b2, r2, inv) = if swap {
                (eb, e_ret, tb, t_ret, !base_inv)
            } else {
                (tb, t_ret, eb, e_ret, base_inv)
            };
            let cond_expr = build_cond_expr(cfg, ctx, bb, cond, inv, &mut skip_nodes);
            let leaf = |b_id, val_id| {
                Box::new(StructuredNode {
                    bb: b_id,
                    skip_nodes: BTreeSet::new(),
                    end: StructuredEnd::Return { val_id },
                })
            };
            return Some(StructuredNode {
                bb,
                skip_nodes,
                end: StructuredEnd::EarlyReturnIf {
                    cond_expr,
                    then_body: leaf(b1, r1),
                    else_body: leaf(b2, r2),
                },
            });
        }
    }

    let merge = Box::new(plan_structured_node(cfg, ctx, merge_bb, true)?);
    let cond_expr = build_cond_expr(cfg, ctx, bb, cond, base_inv, &mut skip_nodes);
    Some(StructuredNode {
        bb,
        skip_nodes,
        end: StructuredEnd::DiamondIf {
            cond_expr,
            phis,
            then_bb: arm_t,
            then_vals,
            else_bb: arm_e,
            else_vals,
            merge,
        },
    })
}

fn plan_diverging_branch(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond: u32,
    then_bb: u32,
    else_bb: u32,
) -> Option<StructuredNode> {
    if cfg.preds[then_bb as usize].len() != 1 || cfg.preds[else_bb as usize].len() != 1 {
        return None;
    }
    let (then_r, else_r) = (
        collect_reachable_blocks(cfg, then_bb),
        collect_reachable_blocks(cfg, else_bb),
    );
    if !then_r.is_disjoint(&else_r)
        || region_values_escape(cfg, ctx, &then_r, None)
        || region_values_escape(cfg, ctx, &else_r, None)
    {
        return None;
    }
    let (then_n, else_n) = (
        plan_structured_node(cfg, ctx, then_bb, false)?,
        plan_structured_node(cfg, ctx, else_bb, false)?,
    );
    let swap = else_r.len() < then_r.len()
        || (else_r.len() == 1
            && then_r.len() == 1
            && count_emitted_stmts(cfg, ctx, else_bb) < count_emitted_stmts(cfg, ctx, then_bb));
    let mut skip_nodes = BTreeSet::new();
    let cond_expr = build_cond_expr(cfg, ctx, bb, cond, swap, &mut skip_nodes);
    let (first, second) = if swap {
        (else_n, then_n)
    } else {
        (then_n, else_n)
    };
    Some(StructuredNode {
        bb,
        skip_nodes,
        end: StructuredEnd::EarlyReturnIf {
            cond_expr,
            then_body: Box::new(first),
            else_body: Box::new(second),
        },
    })
}

fn emit_structured_block_stmts(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    cfg: &CfgInfo,
    bb: u32,
    skip: &BTreeSet<u32>,
    level: usize,
) {
    let indent = "    ".repeat(level);
    let (start, end) = cfg.spans[bb as usize];
    for idx in start..end {
        if skip.contains(&idx_u32(idx)) {
            continue;
        }
        let node = ctx.arena.nodes[idx];
        let Some(op) = node.opcode() else { continue };
        if is_terminator_op(op) {
            break;
        }
        if op != OpCode::Phi {
            emit_non_term_stmt(out, ctx, idx, node, &indent, None);
        }
    }
}

fn emit_structured_node(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    cfg: &CfgInfo,
    node: &StructuredNode,
    level: usize,
    in_tail: bool,
) {
    emit_structured_block_stmts(out, ctx, cfg, node.bb, &node.skip_nodes, level);
    let indent = "    ".repeat(level);
    match &node.end {
        StructuredEnd::Return { val_id } => emit_return_stmt(out, ctx, *val_id, &indent, in_tail),
        StructuredEnd::TailCall { node_id } => emit_tail_call_stmt(
            out,
            ctx,
            ctx.arena.nodes[*node_id as usize],
            &indent,
            in_tail,
        ),
        StructuredEnd::Trap => emit_tail_or_ret(
            out,
            &indent,
            "Err(DomainError::contract_violation())",
            in_tail,
        ),
        StructuredEnd::Continue { next } => {
            emit_structured_node(out, ctx, cfg, next, level, in_tail)
        }
        StructuredEnd::EarlyReturnIf {
            cond_expr,
            then_body,
            else_body,
        } => {
            let _ = writeln!(out, "{indent}if {cond_expr} {{");
            emit_structured_node(out, ctx, cfg, then_body, level + 1, false);
            let _ = writeln!(out, "{indent}}}");
            emit_structured_node(out, ctx, cfg, else_body, level, in_tail);
        }
        StructuredEnd::DiamondIf {
            cond_expr,
            phis,
            then_bb,
            then_vals,
            else_bb,
            else_vals,
            merge,
        } => {
            let arm_buf = |bb_opt: Option<u32>| {
                let mut buf = String::new();
                if let Some(arm) = bb_opt {
                    emit_structured_block_stmts(
                        &mut buf,
                        ctx,
                        cfg,
                        arm,
                        &BTreeSet::new(),
                        level + 1,
                    );
                }
                buf
            };
            let (then_buf, else_buf, inner) = (
                arm_buf(*then_bb),
                arm_buf(*else_bb),
                "    ".repeat(level + 1),
            );
            if phis.is_empty() {
                let _ = write!(out, "{indent}if {cond_expr} {{\n{then_buf}");
                if !else_buf.is_empty() {
                    let _ = write!(out, "{indent}}} else {{\n{else_buf}");
                }
                let _ = writeln!(out, "{indent}}}");
            } else {
                let (lhs, tv, ev) = if let [(id, ty, clear)] = phis.as_slice() {
                    let vn = ctx.node_var(*id);
                    (
                        if *clear { vn } else { format!("{vn}: {ty}") },
                        then_vals[0].clone(),
                        else_vals[0].clone(),
                    )
                } else {
                    let ns = phis
                        .iter()
                        .map(|(id, _, _)| ctx.node_var(*id))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let lhs = if phis.iter().all(|(_, _, c)| *c) {
                        format!("({ns})")
                    } else {
                        format!(
                            "({ns}): ({})",
                            phis.iter()
                                .map(|(_, ty, _)| ty.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    };
                    (
                        lhs,
                        format!("({})", then_vals.join(", ")),
                        format!("({})", else_vals.join(", ")),
                    )
                };
                let _ = writeln!(
                    out,
                    "{indent}let {lhs} = if {cond_expr} {{\n{then_buf}{inner}{tv}\n{indent}}} else {{\n{else_buf}{inner}{ev}\n{indent}}};"
                );
            }
            emit_structured_node(out, ctx, cfg, merge, level, in_tail);
        }
    }
}

fn emit_multiblock_cfg_body(out: &mut String, ctx: &mut FnEmitCtx<'_>) {
    let hoisted = collect_hoisted_nodes(ctx);
    ctx.inlined_exprs = collect_inlined_exprs(ctx, &hoisted, false);
    let (spans, _) = build_node_to_block(ctx.arena);
    let has_xfer = ctx.arena.nodes.iter().any(|n| {
        matches!(
            n.opcode(),
            Some(OpCode::Branch | OpCode::Jump | OpCode::Switch)
        )
    });
    let has_phi = ctx.arena.nodes.iter().enumerate().any(|(i, &n)| {
        n.opcode() == Some(OpCode::Phi)
            && ctx.used_nodes.contains(&idx_u32(i))
            && !phi_incoming_pairs(ctx.arena, n).is_empty()
    });
    let _ = writeln!(
        out,
        "    let {}__pc = 0u32;",
        if has_xfer { "mut " } else { "" }
    );
    if has_phi {
        out.push_str("    let mut __prev_bb = 0u32;\n");
    }
    for &id in &hoisted {
        if let Some(&node) = ctx.arena.nodes.get(id as usize) {
            let ty = ctx.node_ty(id as usize, node);
            let _ = writeln!(
                out,
                "    let mut {}: {ty} = {};",
                ctx.node_var(id),
                default_value_for_rust_ty(&ty)
            );
        }
    }
    out.push_str("    loop {\n        match __pc {\n");
    let indent = "                ";

    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        let bb_id = idx_u32(bb_idx);
        let _ = writeln!(out, "            {bb_id}u32 => {{");
        let mut terminated = false;
        let (live_phis, phi_end) = leading_live_phis(ctx.arena, ctx.used_nodes, start, end);
        if let &[(id, n)] = live_phis.as_slice() {
            emit_binding_stmt(
                out,
                ctx,
                indent,
                id,
                &ctx.node_ty(id as usize, n),
                &format_phi_expr(ctx, id as usize, n),
                hoisted.contains(&id),
                phi_has_clear_ty(ctx, n),
            );
        } else if live_phis.len() > 1 {
            for &(id, n) in &live_phis {
                let _ = writeln!(
                    out,
                    "{indent}let __phi_{id}: {} = {};",
                    ctx.node_ty(id as usize, n),
                    format_phi_expr(ctx, id as usize, n)
                );
            }
            for &(id, n) in &live_phis {
                emit_binding_stmt(
                    out,
                    ctx,
                    indent,
                    id,
                    &ctx.node_ty(id as usize, n),
                    &format!("__phi_{id}"),
                    hoisted.contains(&id),
                    true,
                );
            }
        }
        for idx in phi_end..end {
            let node = ctx.arena.nodes[idx];
            let Some(op) = node.opcode() else { continue };
            if try_emit_common_term(out, ctx, node, op, indent, false) {
                terminated = true;
                break;
            }
            if matches!(op, OpCode::Branch | OpCode::Jump) {
                if has_phi {
                    let _ = writeln!(out, "{indent}__prev_bb = {bb_id}u32;");
                }
                let _ = if op == OpCode::Branch {
                    writeln!(
                        out,
                        "{indent}__pc = if {} {{ {}u32 }} else {{ {}u32 }};",
                        ctx.val_expr(node.a),
                        node.b,
                        node.c
                    )
                } else {
                    writeln!(out, "{indent}__pc = {}u32;", node.a)
                };
                terminated = true;
                break;
            }
            emit_non_term_stmt(out, ctx, idx, node, indent, Some(&hoisted));
        }
        if !terminated {
            emit_return_stmt(out, ctx, None, indent, false);
        }
        out.push_str("            }\n");
    }
    out.push_str("            _ => return Err(DomainError::overflow()),\n        }\n    }\n");
}

fn format_phi_expr(ctx: &FnEmitCtx<'_>, idx: usize, node: UpqNode) -> String {
    let (default_val, pairs) = (
        default_value_for_rust_ty(&ctx.node_ty(idx, node)),
        phi_incoming_pairs(ctx.arena, node),
    );
    if pairs.is_empty() {
        return default_val;
    }
    let mut expr = String::from("match __prev_bb { ");
    for (pred, val) in pairs {
        let _ = write!(expr, "{pred}u32 => {}, ", ctx.val_expr(val));
    }
    let _ = write!(expr, "_ => {default_val} }}");
    expr
}

pub(super) fn emit_main_entry(out: &mut String, entry_sig: Option<&BorrowElidedSig>, design: &str) {
    let body = match entry_sig.filter(|s| s.params.is_empty()) {
        Some(sig) if sig.ret_ty == "i64" => format!("    {}()", sig.rust_name),
        Some(sig) if sig.ret_ty == "()" => format!("    {}()?;\n    Ok(0)", sig.rust_name),
        _ => format!("    let mut state = {design}::new();\n    state.step_in_place(0)"),
    };
    let _ = writeln!(
        out,
        "/// Canonical Zone A entrypoint invoked by Zone B workflows and Zone C host runtime.\n#[inline]\n{MUST_USE_ATTR}\npub fn main_entry() -> Result<i64, DomainError> {{\n{body}\n}}"
    );
}
