#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
#![allow(clippy::needless_lifetimes, clippy::collapsible_match)]
//! Expression, statement, block, control-flow, record-spread, call, match, and
//! pattern lowering for [`FnLowerer`].

use super::*;

impl<'m, 's> FnLowerer<'m, 's> {
    pub(super) fn lower_expr_or_unit(
        &mut self,
        node: Option<&CstNode>,
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        match node {
            Some(e) => self.lower_expr(e),
            None => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    pub(super) fn lower_expr_or_zero(&mut self, node: Option<&CstNode>, span: DebugSpan) -> NodeId {
        match node {
            Some(e) => self.lower_expr(e).0,
            None => self.emit_const_int(0, span),
        }
    }

    pub(super) fn lower_range_bounds(
        &mut self,
        node: &CstNode,
        span: DebugSpan,
    ) -> (NodeId, NodeId, bool) {
        let (s, e) = expr_pair(node);
        (
            self.lower_expr_or_zero(s, span),
            self.lower_expr_or_zero(e, span),
            first_direct_token(node, SyntaxKind::DotDotEq).is_some(),
        )
    }

    pub(super) fn finish_merge_block(
        &mut self,
        merge_blk: BlockId,
        incoming: &[(BlockId, NodeId, TypeId)],
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        self.cfg.switch_to_block(merge_blk);
        match incoming {
            [] => self.emit_unreachable(span),
            [(_, val, ty)] => (*val, *ty),
            _ => {
                let res_ty = incoming
                    .iter()
                    .find_map(|&(_, _, t)| (t != TY_UNIT).then_some(t))
                    .unwrap_or(TY_UNIT);
                let pairs: Vec<(BlockId, NodeId)> =
                    incoming.iter().map(|&(b, v, _)| (b, v)).collect();
                (self.emit_phi(&pairs, res_ty, span), res_ty)
            }
        }
    }

    pub(super) fn finish_short_circuit(
        &mut self,
        lhs_end: BlockId,
        short_val: NodeId,
        blocks: (BlockId, BlockId),
        rhs_node: &CstNode,
        short_ty: Option<TypeId>,
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        let (rhs_blk, merge_blk) = blocks;
        self.cfg.switch_to_block(rhs_blk);
        let (rhs_val, rhs_ty) = self.lower_expr(rhs_node);
        let rhs_end = self.cfg.current_block().unwrap_or(rhs_blk);
        let rhs_reaches = !self.cfg.is_block_terminated(rhs_end);
        if rhs_reaches {
            self.emit_jump(merge_blk, span);
        }
        self.cfg.switch_to_block(merge_blk);
        let res_ty = short_ty.unwrap_or(rhs_ty);
        let val = if rhs_reaches {
            self.emit_phi(&[(lhs_end, short_val), (rhs_end, rhs_val)], res_ty, span)
        } else {
            short_val
        };
        (val, res_ty)
    }

    // --- Statements & Blocks ---

    pub(super) fn lower_block(&mut self, block: &CstNode) -> (NodeId, TypeId) {
        self.scopes.push(BTreeMap::new());
        let span = to_debug_span(block.text_range());
        let mut last_val: Option<(NodeId, TypeId)> = None;

        for item in block.child_nodes() {
            if self.is_current_terminated() {
                break;
            }
            match item.kind() {
                SyntaxKind::LocalBindStmt => {
                    self.lower_local_bind(item);
                    last_val = None;
                }
                SyntaxKind::ExprStmt => {
                    last_val = first_expr_child(item).map(|expr| self.lower_expr(expr));
                }
                SyntaxKind::AlwaysDecl | SyntaxKind::KeepDecl | SyntaxKind::NeverDecl => {
                    let enclosing = self.fn_name.clone();
                    self.module_lowerer
                        .record_contract(item, Some(enclosing.as_str()));
                    if let Some(expr) = first_expr_child(item) {
                        let (mut cond, _) = self.lower_expr(expr);
                        let cspan = to_debug_span(item.text_range());
                        if item.kind() == SyntaxKind::NeverDecl {
                            cond = self.emit_bool_not(cond, cspan);
                        }
                        self.emit_inline(
                            OpCode::Assert,
                            UnwindTier::BoundedAbort,
                            MultGrade::Zero,
                            FLAGS_PINNED,
                            [cond.raw(), 0, 0],
                            TY_UNIT,
                            cspan,
                        );
                    }
                    last_val = None;
                }
                SyntaxKind::CheckDecl => {
                    if let Some(inner) = first_expr_child(item) {
                        let _ = self.lower_expr(inner);
                    }
                    last_val = None;
                }
                _ => {}
            }
        }

        self.pop_scope();
        match last_val {
            Some(v) => v,
            None if self.is_current_terminated() => (NodeId::NONE, TY_UNIT),
            None => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    pub(super) fn lower_local_bind(&mut self, stmt: &CstNode) {
        let span = to_debug_span(stmt.text_range());
        let annot_ty = first_type_child(stmt).map(|t| self.module_lowerer.resolve_type_node(t));
        let Some(rhs_node) = first_expr_child(stmt) else {
            return;
        };
        let (val_id, inferred_ty) = self.lower_expr(rhs_node);
        if let Some(ident) = ident_pat_name(stmt) {
            self.bind_local(
                ident.to_string(),
                val_id,
                annot_ty.unwrap_or(inferred_ty),
                span,
            );
        }
    }

    // --- Expressions ---

    pub(super) fn lower_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        match node.kind() {
            SyntaxKind::Block => self.lower_block(node),
            SyntaxKind::LiteralExpr => self.lower_literal(node),
            SyntaxKind::PathExpr => self.lower_path(node),
            SyntaxKind::ParenExpr | SyntaxKind::TypeAppExpr => {
                self.lower_expr_or_unit(first_expr_child(node), span)
            }
            SyntaxKind::WithinExpr => {
                self.lower_expr_or_unit(child_of_kind(node, SyntaxKind::Block), span)
            }
            SyntaxKind::TupleExpr => self.lower_tuple_or_array(node, true),
            SyntaxKind::ArrayExpr => self.lower_tuple_or_array(node, false),
            SyntaxKind::StructExpr => self.lower_struct_expr(node),
            SyntaxKind::UnaryExpr => self.lower_unary(node),
            SyntaxKind::BinaryExpr => self.lower_binary(node),
            SyntaxKind::AssignExpr => self.lower_assign(node),
            SyntaxKind::PipeExpr => self.lower_pipe(node),
            SyntaxKind::CallExpr => self.lower_call(node, None),
            SyntaxKind::WhenExpr => self.lower_when(node),
            SyntaxKind::ForExpr => self.lower_for(node),
            SyntaxKind::BreakExpr => self.lower_loop_jump(node, true),
            SyntaxKind::ContinueExpr => self.lower_loop_jump(node, false),
            SyntaxKind::FieldExpr => self.lower_field_expr(node),
            SyntaxKind::IndexExpr => self.lower_index_expr(node),
            SyntaxKind::MatchExpr => self.lower_match_expr(node),
            SyntaxKind::RangeExpr => self.lower_range_expr(node),
            SyntaxKind::CoalesceExpr => self.lower_coalesce_expr(node),
            SyntaxKind::TryExpr => self.lower_try_expr(node),
            SyntaxKind::LambdaExpr => {
                let fn_def_id = self.module_lowerer.lower_lambda_expr(node, self.zone);
                (self.emit_const_int(fn_def_id as i64, span), TY_I64)
            }
            SyntaxKind::DecideExpr => {
                let reason = first_direct_token(node, SyntaxKind::StringLit)
                    .map(|tok| unquote_decide_reason(tok.text()))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| String::from("unspecified"));
                let trap_id = self.emit_inline(
                    OpCode::Trap,
                    UnwindTier::BoundedAbort,
                    MultGrade::Zero,
                    FLAGS_TERM,
                    [0, 0, 0],
                    TY_UNIT,
                    span,
                );
                self.decide_holes.push((trap_id, span, reason));
                (trap_id, TY_UNIT)
            }
            _ => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    pub(super) fn lower_literal(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        match direct_tokens(node).next() {
            Some(tok) => self.emit_literal_token(tok, false, span, false),
            None => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    pub(super) fn resolve_local_or_const(
        &mut self,
        name: &str,
        span: DebugSpan,
    ) -> Option<(NodeId, TypeId)> {
        if let Some(binding) = self.scopes.iter().rev().find_map(|s| s.get(name).copied()) {
            return Some(match binding {
                VarBinding::Value(id, ty) => (id, ty),
                VarBinding::Slot(slot, ty, mult) => (self.emit_load(slot, ty, mult, span), ty),
            });
        }
        if let Some(&(annot_ty, const_expr)) = self.module_lowerer.module_consts.get(name) {
            let (val, inferred_ty) = self.lower_expr(const_expr);
            return Some((val, annot_ty.unwrap_or(inferred_ty)));
        }
        None
    }

    pub(super) fn emit_unresolved_ident(
        &mut self,
        name: &str,
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        let msg = format!("unresolved identifier `{name}` in `{}`", self.fn_name);
        self.module_lowerer.push_diag(span, msg);
        (self.emit_const_int(0, span), TY_I64)
    }

    pub(super) fn lookup_var_or_diag(&mut self, name: &str, span: DebugSpan) -> (NodeId, TypeId) {
        self.resolve_local_or_const(name, span)
            .unwrap_or_else(|| self.emit_unresolved_ident(name, span))
    }

    pub(super) fn lower_path(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut toks = direct_tokens(node);
        let Some(first) = toks.next() else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let (is_leading_dot, tok) = if first.kind() == SyntaxKind::Dot {
            match toks.next() {
                Some(next) => (true, next),
                None => return (self.emit_const_int(0, span), TY_I64),
            }
        } else {
            (false, first)
        };
        let name = tok.text();
        if !is_leading_dot && let Some(res) = self.resolve_local_or_const(name, span) {
            return res;
        }
        if is_leading_dot || tok.kind() == SyntaxKind::UpperIdent {
            if let Some(&(tag, sum_ty)) = self.module_lowerer.variant_tags.get(name) {
                return (
                    self.emit_imm64(OpCode::ConstInt, i64::from(tag) as u64, sum_ty, span),
                    sum_ty,
                );
            }
            let ty = self
                .module_lowerer
                .type_by_name
                .get(name)
                .copied()
                .unwrap_or(TY_I64);
            return (self.emit_const_int(0, span), ty);
        }
        self.emit_unresolved_ident(name, span)
    }

    pub(super) fn lower_tuple_or_array(
        &mut self,
        node: &CstNode,
        is_tuple: bool,
    ) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let elems: Vec<u32> = expr_children(node)
            .map(|c| self.lower_expr(c).0.raw())
            .collect();
        if is_tuple && elems.is_empty() {
            return (self.emit_const_unit(span), TY_UNIT);
        }
        let (op, ty) = if is_tuple {
            (OpCode::TupleNew, TY_UNIT)
        } else {
            (OpCode::ArrayNew, TY_I64)
        };
        self.emit_ext_agg(op, &elems, ty, span)
    }

    pub(super) fn lower_struct_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let struct_name = node
            .children()
            .iter()
            .take_while(
                |elem| !matches!(elem, CstElement::Token(t) if t.kind() == SyntaxKind::LBrace),
            )
            .find_map(|elem| match elem {
                CstElement::Token(t) if t.kind() == SyntaxKind::UpperIdent => Some(t.text()),
                CstElement::Node(c) => {
                    first_direct_token(c, SyntaxKind::UpperIdent).map(CstToken::text)
                }
                _ => None,
            });
        let mut struct_ty = struct_name
            .and_then(|n| self.module_lowerer.type_by_name.get(n).copied())
            .unwrap_or(TY_UNIT);

        // Detect `{ ..base, field: val }` spread syntax: a `DotDot` token followed by a base expr.
        let mut spread_base_node: Option<&CstNode> = None;
        let mut seen_dotdot = false;
        for elem in node.children() {
            match elem {
                CstElement::Token(tok) if tok.kind() == SyntaxKind::DotDot => {
                    seen_dotdot = true;
                }
                CstElement::Node(child) if seen_dotdot && is_expr_or_block(child) => {
                    spread_base_node = Some(child);
                    break;
                }
                _ => {}
            }
        }
        let spread_base = spread_base_node.map(|base_expr| self.lower_expr(base_expr));
        if struct_ty == TY_UNIT
            && let Some((_, base_ty)) = spread_base
        {
            struct_ty = base_ty;
        }

        let mut named_vals: Vec<(Option<String>, u32)> = Vec::new();
        for finit in children_of_kind(node, SyntaxKind::StructFieldInit) {
            let fname_tok = first_lower_ident_token(finit);
            let fname = fname_tok.map(|t| t.text().to_string());
            let val = if let Some(expr) = first_expr_child(finit) {
                Some(self.lower_expr(expr).0.raw())
            } else {
                fname_tok.map(|tok| {
                    self.lookup_var_or_diag(tok.text(), to_debug_span(finit.text_range()))
                        .0
                        .raw()
                })
            };
            if let Some(v) = val {
                named_vals.push((fname, v));
            }
        }
        let decl_fields: Option<Vec<(String, TypeId)>> = self
            .module_lowerer
            .module
            .fields_of(struct_ty)
            .map(<[(String, TypeId)]>::to_vec);
        let field_vals: Vec<u32> = if let Some(decl_fields) = decl_fields {
            decl_fields
                .iter()
                .enumerate()
                .map(|(idx, (dname, fty))| {
                    if let Some(&(_, v)) = named_vals
                        .iter()
                        .find(|(n, _)| n.as_deref() == Some(dname.as_str()))
                    {
                        v
                    } else if let Some((base_id, _)) = spread_base {
                        self.emit_pure(
                            OpCode::StructProj,
                            [base_id.raw(), u32::try_from(idx).unwrap_or(0), 0],
                            *fty,
                            span,
                        )
                        .raw()
                    } else {
                        named_vals.get(idx).map_or(NodeId::NONE.raw(), |&(_, v)| v)
                    }
                })
                .collect()
        } else {
            named_vals.into_iter().map(|(_, v)| v).collect()
        };
        self.emit_ext_agg(OpCode::StructNew, &field_vals, struct_ty, span)
    }

    pub(super) fn lower_unary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let op_kind = direct_tokens(node).next().map(CstToken::kind);
        let Some(operand_node) = first_expr_child(node) else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let (operand, ty) = self.lower_expr(operand_node);
        match op_kind {
            Some(SyntaxKind::Minus) => {
                let op = if self.module_lowerer.is_float_type(ty) {
                    OpCode::FNeg
                } else {
                    OpCode::INeg
                };
                (self.emit_pure(op, [operand.raw(), 0, 0], ty, span), ty)
            }
            Some(SyntaxKind::Bang) => (self.emit_bool_not(operand, span), TY_BOOL),
            Some(SyntaxKind::Tilde) => (
                self.emit_pure(OpCode::BitNot, [operand.raw(), 0, 0], ty, span),
                ty,
            ),
            _ => (operand, ty),
        }
    }

    pub(super) fn lower_binary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let (Some(lhs_node), rhs_opt) = expr_pair(node) else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let Some(rhs_node) = rhs_opt else {
            return self.lower_expr(lhs_node);
        };
        let op_kind = direct_tokens(node).next().map(CstToken::kind);

        if matches!(op_kind, Some(SyntaxKind::AmpAmp | SyntaxKind::PipePipe)) {
            return self.lower_short_circuit_logic(
                lhs_node,
                rhs_node,
                op_kind == Some(SyntaxKind::AmpAmp),
                span,
            );
        }

        let (lhs, lhs_ty) = self.lower_expr(lhs_node);
        let (rhs, _) = self.lower_expr(rhs_node);
        let Some(kind) = op_kind else {
            return (lhs, lhs_ty);
        };

        if let Some(row) = BINOP_TABLE.iter().find(|r| r.0 == kind) {
            return self.emit_binop_row(row, lhs, lhs_ty, rhs, span);
        }
        if let Some(&(_, s_pred, u_pred)) = CMP_TABLE.iter().find(|&&(k, _, _)| k == kind) {
            let pred = if self.module_lowerer.is_unsigned_int_type(lhs_ty) {
                u_pred
            } else {
                s_pred
            };
            let op = if self.module_lowerer.is_float_type(lhs_ty) {
                OpCode::FCmp
            } else {
                OpCode::ICmp
            };
            return (self.emit_cmp(op, lhs, rhs, pred, span), TY_BOOL);
        }
        match kind {
            SyntaxKind::FatImplies => {
                let not_lhs = self.emit_bool_not(lhs, span);
                (
                    self.emit_pure(OpCode::BitOr, [not_lhs.raw(), rhs.raw(), 0], TY_BOOL, span),
                    TY_BOOL,
                )
            }
            SyntaxKind::FatIff => (
                self.emit_cmp(OpCode::ICmp, lhs, rhs, CmpPred::Eq, span),
                TY_BOOL,
            ),
            _ => (lhs, lhs_ty),
        }
    }

    pub(super) fn lower_short_circuit_logic(
        &mut self,
        lhs_node: &CstNode,
        rhs_node: &CstNode,
        is_and: bool,
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        let (lhs_val, _) = self.lower_expr(lhs_node);
        let short_const = self.emit_const_bool(!is_and, span);
        let Some(lhs_end) = self.cfg.current_block() else {
            return (short_const, TY_BOOL);
        };
        let (rhs_blk, merge_blk) = (self.cfg.new_block(), self.cfg.new_block());
        let (then_blk, else_blk) = if is_and {
            (rhs_blk, merge_blk)
        } else {
            (merge_blk, rhs_blk)
        };
        self.emit_branch(lhs_val, then_blk, else_blk, span);
        self.finish_short_circuit(
            lhs_end,
            short_const,
            (rhs_blk, merge_blk),
            rhs_node,
            Some(TY_BOOL),
            span,
        )
    }

    pub(super) fn lower_assign(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let (Some(lhs_node), Some(rhs_node)) = expr_pair(node) else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let op_kind = direct_tokens(node).next().map(CstToken::kind);
        let (rhs_val, rhs_ty) = self.lower_expr(rhs_node);

        let (new_val, new_ty) = match op_kind.and_then(|k| BINOP_TABLE.iter().find(|r| r.1 == k)) {
            Some(row) => {
                let (cur, lhs_ty) = self.lower_expr(lhs_node);
                self.emit_binop_row(row, cur, lhs_ty, rhs_val, span)
            }
            None => (rhs_val, rhs_ty),
        };
        if lhs_node.kind() == SyntaxKind::PathExpr
            && let Some(tok) = direct_tokens(lhs_node).next()
            && !self.update_var(tok.text(), new_val, new_ty, span)
        {
            let msg = format!(
                "assignment to undeclared variable `{}` in `{}`",
                tok.text(),
                self.fn_name
            );
            self.module_lowerer.push_diag(span, msg);
        }
        (self.emit_const_unit(span), TY_UNIT)
    }

    pub(super) fn lower_pipe(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let (Some(lhs_node), rhs_opt) = expr_pair(node) else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let Some(rhs_node) = rhs_opt else {
            return self.lower_expr(lhs_node);
        };
        let (lhs_val, lhs_ty) = self.lower_expr(lhs_node);
        if rhs_node.kind() == SyntaxKind::CallExpr {
            return self.lower_call(rhs_node, Some((lhs_val, lhs_ty)));
        }
        if rhs_node.kind() == SyntaxKind::PathExpr
            && let Some(tok) = direct_tokens(rhs_node).next()
        {
            return self.emit_named_call(tok.text(), &[lhs_val], &[lhs_ty], span);
        }
        self.lower_expr(rhs_node)
    }

    pub(super) fn lower_call(
        &mut self,
        node: &CstNode,
        piped_first_arg: Option<(NodeId, TypeId)>,
    ) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let callee_node = first_expr_child(node);
        let mut args: Vec<NodeId> = Vec::new();
        let mut arg_tys: Vec<TypeId> = Vec::new();
        if let Some((id, ty)) = piped_first_arg {
            args.push(id);
            arg_tys.push(ty);
        }
        if let Some(list) = child_of_kind(node, SyntaxKind::ArgList) {
            for expr in children_of_kind(list, SyntaxKind::Arg).filter_map(first_expr_child) {
                let (id, ty) = self.lower_expr(expr);
                args.push(id);
                arg_tys.push(ty);
            }
        }
        let src = self.module_lowerer.src;
        let base_callee = callee_node.map(|c| {
            if c.kind() == SyntaxKind::TypeAppExpr {
                first_expr_child(c).unwrap_or(c)
            } else {
                c
            }
        });
        self.emit_named_call(
            base_callee.map_or("", |c| slice_node(c, src)),
            &args,
            &arg_tys,
            span,
        )
    }

    pub(super) fn emit_named_call(
        &mut self,
        callee_name: &str,
        args: &[NodeId],
        arg_tys: &[TypeId],
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        // Polymorphic `print(x)` dispatches `TY_STR` to `WriteStdout` and
        // numeric/scalar values to `PrintI64` unless shadowed by a user `fn print`.
        let effective_name =
            if callee_name == "print" && !self.module_lowerer.fn_by_name.contains_key("print") {
                if arg_tys.first().copied() == Some(TY_STR) {
                    "write_stdout"
                } else {
                    "print_i64"
                }
            } else {
                callee_name
            };
        if matches!(effective_name, "print_i64" | "write_stdout") {
            self.zone = ZoneTag::ZoneB;
        }
        let resolved = self
            .module_lowerer
            .fn_by_name
            .get(effective_name)
            .copied()
            .or_else(|| {
                self.module_lowerer
                    .resolve_or_register_intrinsic(effective_name)
            });

        let (callee_id, ret_ty) = resolved.unwrap_or_else(|| {
            let msg = format!(
                "unresolved call target `{callee_name}` in `{}`",
                self.fn_name
            );
            self.module_lowerer.push_diag(span, msg);
            let fn_def_id = self.module_lowerer.register_fn_sig(
                callee_name.to_string(),
                vec![TY_I64; args.len()],
                TY_UNIT,
                ZoneTag::ZoneB,
                Vec::new(),
                UnwindTier::NoUnwind,
            );
            (fn_def_id, TY_UNIT)
        });

        let raw_args: Vec<u32> = args.iter().map(|id| id.raw()).collect();
        let (ext_off, ext_len) = if raw_args.is_empty() {
            (0, 0)
        } else {
            self.cfg.push_ext_operands(&raw_args)
        };
        let id = self.emit_ext(
            OpCode::Call,
            FLAGS_PINNED,
            [
                u32::try_from(callee_id).unwrap_or(u32::MAX),
                ext_off,
                ext_len,
            ],
            ret_ty,
            span,
        );
        (id, ret_ty)
    }

    pub(super) fn lower_branch_arm(
        &mut self,
        blk: BlockId,
        merge_blk: BlockId,
        arm: Option<&CstNode>,
        span: DebugSpan,
        incoming: &mut Vec<(BlockId, NodeId, TypeId)>,
    ) {
        self.cfg.switch_to_block(blk);
        let (val, ty) = self.lower_expr_or_unit(arm, span);
        let end = self.cfg.current_block().unwrap_or(blk);
        if !self.cfg.is_block_terminated(end) {
            self.emit_jump(merge_blk, span);
            incoming.push((end, val, ty));
        }
    }

    pub(super) fn lower_when(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut children = node.child_nodes();
        let (Some(cond_node), Some(then_node)) = (children.next(), children.next()) else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let else_arm = children
            .find(|c| c.kind() == SyntaxKind::ElseClause)
            .and_then(|ec| {
                ec.child_nodes()
                    .find(|c| matches!(c.kind(), SyntaxKind::Block | SyntaxKind::WhenExpr))
            });

        let (cond_val, _) = self.lower_expr(cond_node);
        let (then_blk, else_blk, merge_blk) = (
            self.cfg.new_block(),
            self.cfg.new_block(),
            self.cfg.new_block(),
        );
        self.emit_branch(cond_val, then_blk, else_blk, span);

        let mut incoming = Vec::new();
        self.lower_branch_arm(then_blk, merge_blk, Some(then_node), span, &mut incoming);
        self.lower_branch_arm(else_blk, merge_blk, else_arm, span, &mut incoming);
        self.finish_merge_block(merge_blk, &incoming, span)
    }

    pub(super) fn lower_for(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let iter_node = node.child_nodes().find(|c| c.kind().is_expr());
        let body_node = child_of_kind(node, SyntaxKind::Block);

        let (start_val, end_val, inclusive, slice_base) = match iter_node {
            Some(iter) if iter.kind() == SyntaxKind::RangeExpr => {
                let (s, e, inc) = self.lower_range_bounds(iter, span);
                (s, e, inc, None)
            }
            Some(iter) => {
                let (base_id, _) = self.lower_expr(iter);
                let s = self.emit_const_int(0, span);
                let len = self.emit_pure(OpCode::SliceLen, [base_id.raw(), 0, 0], TY_I64, span);
                (s, len, false, Some(base_id))
            }
            None => (
                self.emit_const_int(0, span),
                self.emit_const_int(0, span),
                false,
                None,
            ),
        };

        let slot = self.alloc_stack_slot(TY_I64, MultGrade::Unrestricted, span);
        self.emit_store(slot, start_val, span);

        let (header_blk, body_blk, latch_blk, exit_blk) = (
            self.cfg.new_block(),
            self.cfg.new_block(),
            self.cfg.new_block(),
            self.cfg.new_block(),
        );
        self.emit_jump(header_blk, span);

        self.cfg.switch_to_block(header_blk);
        let idx_val = self.emit_load(slot, TY_I64, MultGrade::Unrestricted, span);
        let pred = if inclusive {
            CmpPred::LeS
        } else {
            CmpPred::LtS
        };
        let cond = self.emit_cmp(OpCode::ICmp, idx_val, end_val, pred, span);
        let normal_exit_val = body_node
            .is_some_and(has_break_with_value)
            .then(|| self.emit_const_int(0, span));
        self.emit_branch(cond, body_blk, exit_blk, span);

        self.cfg.switch_to_block(body_blk);
        self.scopes.push(BTreeMap::new());
        if let Some(ident) = ident_pat_name(node) {
            let elem_val =
                slice_base.map_or(idx_val, |base| self.emit_slice_get(base, idx_val, span));
            self.bind_local(ident.to_string(), elem_val, TY_I64, span);
        }

        self.loops.push(LoopContext {
            continue_block: latch_blk,
            break_block: exit_blk,
            break_values: Vec::new(),
        });
        if let Some(body) = body_node {
            let _ = self.lower_block(body);
        }
        let break_values = self
            .loops
            .pop()
            .map_or_else(Vec::new, |ctx| ctx.break_values);
        self.pop_scope();
        if !self.is_current_terminated() {
            self.emit_jump(latch_blk, span);
        }

        self.cfg.switch_to_block(latch_blk);
        let cur_idx = self.emit_load(slot, TY_I64, MultGrade::Unrestricted, span);
        let one = self.emit_const_int(1, span);
        let next_idx = self.emit_pure(OpCode::IAdd, [cur_idx.raw(), one.raw(), 0], TY_I64, span);
        self.emit_store(slot, next_idx, span);
        self.emit_jump(header_blk, span);

        self.cfg.switch_to_block(exit_blk);
        if break_values.is_empty() {
            (self.emit_const_unit(span), TY_UNIT)
        } else {
            let res_ty = break_values
                .iter()
                .find_map(|&(_, _, t)| (t != TY_UNIT).then_some(t))
                .unwrap_or(TY_I64);
            let mut incoming: Vec<(BlockId, NodeId)> = Vec::with_capacity(break_values.len() + 1);
            if let Some(fallback) = normal_exit_val {
                incoming.push((header_blk, fallback));
            }
            incoming.extend(break_values.into_iter().map(|(b, v, _)| (b, v)));
            (self.emit_phi(&incoming, res_ty, span), res_ty)
        }
    }

    pub(super) fn lower_loop_jump(&mut self, node: &CstNode, is_break: bool) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let break_val = is_break
            .then(|| first_expr_child(node).map(|e| self.lower_expr(e)))
            .flatten();
        let cur_blk = self.cfg.current_block();
        if let Some(target) = self.loops.last().map(|c| {
            if is_break {
                c.break_block
            } else {
                c.continue_block
            }
        }) {
            if is_break
                && let (Some(blk), Some((val, ty))) = (cur_blk, break_val)
                && let Some(ctx) = self.loops.last_mut()
            {
                ctx.break_values.push((blk, val, ty));
            }
            self.emit_jump(target, span);
        }
        (NodeId::NONE, TY_UNIT)
    }

    pub(super) fn lower_field_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let Some(base_node) = first_expr_child(node) else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let field_tok = direct_tokens(node)
            .filter(|t| {
                matches!(t.kind(), SyntaxKind::IntLit | SyntaxKind::UpperIdent)
                    || is_lower_ident_token(t.kind())
            })
            .last()
            .map(CstToken::text);
        if base_node.kind() == SyntaxKind::PathExpr
            && let Some(enum_tok) = first_direct_token(base_node, SyntaxKind::UpperIdent)
            && let Some(vname) = field_tok
        {
            let qualified = self
                .module_lowerer
                .type_by_name
                .get(enum_tok.text())
                .copied()
                .and_then(|enum_ty| {
                    self.module_lowerer
                        .qualified_variant_tags
                        .get(&(enum_ty, vname.to_string()))
                        .map(|&tag| (tag, enum_ty))
                });
            if let Some((tag, sum_ty)) =
                qualified.or_else(|| self.module_lowerer.variant_tags.get(vname).copied())
            {
                return (
                    self.emit_imm64(OpCode::ConstInt, i64::from(tag) as u64, sum_ty, span),
                    sum_ty,
                );
            }
        }
        let (base, base_ty) = self.lower_expr(base_node);
        let fields = self.module_lowerer.module.fields_of(base_ty);
        let (field_idx, field_ty) = match field_tok {
            Some(tok) => match tok.parse::<u32>() {
                Ok(idx) => (
                    idx,
                    fields
                        .and_then(|fs| fs.get(idx as usize))
                        .map_or(TY_I64, |&(_, t)| t),
                ),
                Err(_) => fields
                    .and_then(|fs| fs.iter().enumerate().find(|(_, (n, _))| n == tok))
                    .map_or((0, TY_I64), |(pos, &(_, ty))| {
                        (u32::try_from(pos).unwrap_or(0), ty)
                    }),
            },
            None => (0, TY_I64),
        };
        (
            self.emit_pure(
                OpCode::StructProj,
                [base.raw(), field_idx, 0],
                field_ty,
                span,
            ),
            field_ty,
        )
    }

    pub(super) fn lower_index_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let (Some(base_node), idx_opt) = expr_pair(node) else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let Some(idx_node) = idx_opt else {
            return self.lower_expr(base_node);
        };
        let (base, _) = self.lower_expr(base_node);
        let (idx, _) = self.lower_expr(idx_node);
        (self.emit_slice_get(base, idx, span), TY_I64)
    }

    pub(super) fn lower_range_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let (start, end, inc) = self.lower_range_bounds(node, span);
        let inclusive = self.emit_const_bool(inc, span);
        self.emit_ext_agg(
            OpCode::TupleNew,
            &[start.raw(), end.raw(), inclusive.raw()],
            TY_UNIT,
            span,
        )
    }

    pub(super) fn lower_coalesce_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let (Some(lhs_node), rhs_opt) = expr_pair(node) else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let Some(rhs_node) = rhs_opt else {
            return self.lower_expr(lhs_node);
        };
        let (lhs_val, lhs_ty) = self.lower_expr(lhs_node);
        let Some(lhs_end) = self.cfg.current_block() else {
            return (lhs_val, lhs_ty);
        };
        let zero = self.emit_const_int(0, span);
        let has_val = self.emit_cmp(OpCode::ICmp, lhs_val, zero, CmpPred::Ne, span);
        let (rhs_blk, merge_blk) = (self.cfg.new_block(), self.cfg.new_block());
        self.emit_branch(has_val, merge_blk, rhs_blk, span);
        self.finish_short_circuit(
            lhs_end,
            lhs_val,
            (rhs_blk, merge_blk),
            rhs_node,
            (lhs_ty != TY_UNIT).then_some(lhs_ty),
            span,
        )
    }

    pub(super) fn lower_try_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let Some(inner) = first_expr_child(node) else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let (val, ty) = self.lower_expr(inner);
        let zero = self.emit_const_int(0, span);
        let is_ok = self.emit_cmp(OpCode::ICmp, val, zero, CmpPred::Ne, span);
        let (ok_blk, err_blk) = (self.cfg.new_block(), self.cfg.new_block());
        self.emit_branch(is_ok, ok_blk, err_blk, span);
        self.cfg.switch_to_block(err_blk);
        self.emit_return(val, span);
        self.cfg.switch_to_block(ok_blk);
        (val, ty)
    }

    pub(super) fn lower_pattern_literal(
        &mut self,
        pat: &CstNode,
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        let mut toks = direct_tokens(pat);
        let Some(first) = toks.next() else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let (neg, tok) = if first.kind() == SyntaxKind::Minus {
            match toks.next() {
                Some(lit) => (true, lit),
                None => return (self.emit_const_int(0, span), TY_I64),
            }
        } else {
            (false, first)
        };
        self.emit_literal_token(tok, neg, span, true)
    }

    pub(super) fn lower_sub_patterns(
        &mut self,
        pat: &CstNode,
        scrut_val: NodeId,
        mut acc: Option<NodeId>,
        span: DebugSpan,
    ) -> Option<NodeId> {
        for (idx, sub_pat) in pat
            .child_nodes()
            .filter(|c| c.kind().is_pattern())
            .enumerate()
        {
            let sub_val = self.emit_pure(
                OpCode::StructProj,
                [scrut_val.raw(), u32::try_from(idx).unwrap_or(0), 0],
                TY_I64,
                span,
            );
            if let Some(sub_cond) = self.lower_pattern_test(sub_pat, sub_val, TY_I64, span) {
                acc = Some(match acc {
                    Some(prev) => self.emit_pure(
                        OpCode::BitAnd,
                        [prev.raw(), sub_cond.raw(), 0],
                        TY_BOOL,
                        span,
                    ),
                    None => sub_cond,
                });
            }
        }
        acc
    }

    pub(super) fn lower_pattern_test(
        &mut self,
        pat: &CstNode,
        scrut_val: NodeId,
        scrut_ty: TypeId,
        span: DebugSpan,
    ) -> Option<NodeId> {
        match pat.kind() {
            SyntaxKind::WildcardPat => None,
            SyntaxKind::IdentPat => {
                if let Some(tok) = first_lower_ident_token(pat) {
                    self.bind_local(tok.text().to_string(), scrut_val, scrut_ty, span);
                }
                None
            }
            SyntaxKind::LiteralPat => {
                let (lit_val, lit_ty) = self.lower_pattern_literal(pat, span);
                let op = if self.module_lowerer.is_float_type(scrut_ty)
                    || self.module_lowerer.is_float_type(lit_ty)
                {
                    OpCode::FCmp
                } else {
                    OpCode::ICmp
                };
                Some(self.emit_cmp(op, scrut_val, lit_val, CmpPred::Eq, span))
            }
            SyntaxKind::CtorPat => {
                let upper_toks: Vec<&CstToken> = direct_tokens(pat)
                    .filter(|t| t.kind() == SyntaxKind::UpperIdent)
                    .collect();
                let tag = upper_toks
                    .last()
                    .and_then(|vtok| {
                        let vname = vtok.text();
                        let explicit_ty = if upper_toks.len() >= 2 {
                            self.module_lowerer
                                .type_by_name
                                .get(upper_toks[upper_toks.len() - 2].text())
                                .copied()
                        } else {
                            None
                        };
                        let target_ty = explicit_ty.or((scrut_ty != TY_UNIT).then_some(scrut_ty));
                        target_ty
                            .and_then(|ety| {
                                self.module_lowerer
                                    .qualified_variant_tags
                                    .get(&(ety, vname.to_string()))
                                    .copied()
                            })
                            .or_else(|| {
                                self.module_lowerer.variant_tags.get(vname).map(|&(t, _)| t)
                            })
                    })
                    .unwrap_or(0);
                let tag_const = self.emit_const_int(i64::from(tag), span);
                let cond = self.emit_cmp(OpCode::ICmp, scrut_val, tag_const, CmpPred::Eq, span);
                self.lower_sub_patterns(pat, scrut_val, Some(cond), span)
            }
            SyntaxKind::TuplePat => self.lower_sub_patterns(pat, scrut_val, None, span),
            SyntaxKind::FieldPat => {
                if let Some(sub_pat) = pat.child_nodes().find(|c| c.kind().is_pattern()) {
                    self.lower_pattern_test(sub_pat, scrut_val, scrut_ty, span)
                } else {
                    if let Some(tok) = first_lower_ident_token(pat) {
                        self.bind_local(tok.text().to_string(), scrut_val, scrut_ty, span);
                    }
                    None
                }
            }
            _ => None,
        }
    }

    pub(super) fn lower_match_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let (scrut_val, scrut_ty) = self.lower_expr_or_unit(first_expr_child(node), span);
        let arms: Vec<&CstNode> = children_of_kind(node, SyntaxKind::MatchArm).collect();
        if arms.is_empty() {
            return (self.emit_const_unit(span), TY_UNIT);
        }

        let merge_blk = self.cfg.new_block();
        let mut incoming: Vec<(BlockId, NodeId, TypeId)> = Vec::new();
        let mut fell_through_blk: Option<BlockId> = None;

        for arm in arms {
            let arm_span = to_debug_span(arm.text_range());
            let has_guard = first_direct_token(arm, SyntaxKind::KwWhen).is_some();
            let arm_exprs: Vec<&CstNode> = expr_children(arm).collect();
            let (guard_node, body_node) = if has_guard && arm_exprs.len() >= 2 {
                (Some(arm_exprs[0]), Some(arm_exprs[1]))
            } else {
                (None, arm_exprs.last().copied())
            };

            self.scopes.push(BTreeMap::new());
            let mut pat_cond: Option<NodeId> = None;
            for pat in arm.child_nodes().filter(|c| c.kind().is_pattern()) {
                match self.lower_pattern_test(pat, scrut_val, scrut_ty, arm_span) {
                    None => {
                        pat_cond = None;
                        break;
                    }
                    Some(cond) => {
                        pat_cond = Some(match pat_cond {
                            Some(prev) => self.emit_pure(
                                OpCode::BitOr,
                                [prev.raw(), cond.raw(), 0],
                                TY_BOOL,
                                arm_span,
                            ),
                            None => cond,
                        });
                    }
                }
            }
            let arm_body_blk = self.cfg.new_block();

            let next_test_blk = if pat_cond.is_none() && guard_node.is_none() {
                self.emit_jump(arm_body_blk, arm_span);
                None
            } else {
                let next_blk = self.cfg.new_block();
                if let Some(pcond) = pat_cond {
                    let pass_blk = if guard_node.is_some() {
                        self.cfg.new_block()
                    } else {
                        arm_body_blk
                    };
                    self.emit_branch(pcond, pass_blk, next_blk, arm_span);
                    if guard_node.is_some() {
                        self.cfg.switch_to_block(pass_blk);
                    }
                }
                if let Some(gnode) = guard_node {
                    let (gval, _) = self.lower_expr(gnode);
                    self.emit_branch(gval, arm_body_blk, next_blk, arm_span);
                }
                Some(next_blk)
            };

            self.lower_branch_arm(arm_body_blk, merge_blk, body_node, arm_span, &mut incoming);
            self.pop_scope();

            match next_test_blk {
                Some(nb) => {
                    self.cfg.switch_to_block(nb);
                    fell_through_blk = Some(nb);
                }
                None => {
                    fell_through_blk = None;
                    break;
                }
            }
        }

        if let Some(ft) = fell_through_blk
            && !self.cfg.is_block_terminated(ft)
        {
            self.cfg.switch_to_block(ft);
            let _ = self.emit_unreachable(span);
        }

        self.finish_merge_block(merge_blk, &incoming, span)
    }
}
