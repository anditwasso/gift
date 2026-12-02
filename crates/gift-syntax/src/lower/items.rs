// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![allow(clippy::needless_lifetimes, clippy::collapsible_match)]
//! Top-level item, function, contract, port, unit, and lambda lowering for CST-to-UPQ.

use super::*;

impl<'a> ModuleLowerer<'a> {
    pub(super) fn collect_params_with_subst(
        &mut self,
        node: &CstNode,
        list_kind: SyntaxKind,
        item_kind: SyntaxKind,
        prefix: &str,
        subst: &BTreeMap<String, TypeId>,
    ) -> (Vec<(String, TypeId)>, Vec<TypeId>) {
        let (mut params, mut param_types) = (Vec::new(), Vec::new());
        if let Some(list) = child_of_kind(node, list_kind) {
            for param in children_of_kind(list, item_kind) {
                let pname = first_lower_ident_token(param).map_or_else(
                    || format!("{prefix}{}", params.len()),
                    |t| t.text().to_string(),
                );
                let pty = self.resolve_type_opt_with_subst(param, TY_I64, subst);
                params.push((pname, pty));
                param_types.push(pty);
            }
        }
        (params, param_types)
    }

    pub(super) fn collect_params(
        &mut self,
        node: &CstNode,
        list_kind: SyntaxKind,
        item_kind: SyntaxKind,
        prefix: &str,
    ) -> (Vec<(String, TypeId)>, Vec<TypeId>) {
        self.collect_params_with_subst(node, list_kind, item_kind, prefix, &BTreeMap::new())
    }

    pub(super) fn register_fn_sig(
        &mut self,
        name: String,
        param_types: Vec<TypeId>,
        ret_type: TypeId,
        zone: ZoneTag,
        declared_effects: Vec<u32>,
        unwind_tier: UnwindTier,
    ) -> u64 {
        let fn_def_id = self.next_fn_def_id;
        self.next_fn_def_id = self.next_fn_def_id.saturating_add(1);
        let param_count = u32::try_from(param_types.len()).unwrap_or(u32::MAX);
        self.module.fn_sigs.push(IrFnSig {
            fn_def_id,
            name: name.clone(),
            param_count,
            param_types,
            ret_type,
            zone,
            forbid_cow_clone: zone == ZoneTag::ZoneA && unwind_tier == UnwindTier::NoUnwind,
            declared_effects,
            unwind_tier,
        });
        self.fn_by_name.insert(name, (fn_def_id, ret_type));
        fn_def_id
    }

    pub(super) fn resolve_or_register_intrinsic(&mut self, name: &str) -> Option<(u64, TypeId)> {
        let intr = BuiltinIntrinsic::from_name(name)?;
        let sym = intr.symbol_name();
        if let Some(&existing) = self.fn_by_name.get(sym) {
            return Some(existing);
        }
        let (param_types, ret_type, zone, unwind_tier) = match intr {
            BuiltinIntrinsic::PrintI64 => {
                (vec![TY_I64], TY_UNIT, ZoneTag::ZoneB, UnwindTier::NoUnwind)
            }
            BuiltinIntrinsic::WriteStdout => {
                (vec![TY_STR], TY_UNIT, ZoneTag::ZoneB, UnwindTier::NoUnwind)
            }
            BuiltinIntrinsic::Trap => (
                Vec::new(),
                TY_UNIT,
                ZoneTag::ZoneA,
                UnwindTier::BoundedAbort,
            ),
        };
        let id = self.register_fn_sig(
            sym.to_string(),
            param_types,
            ret_type,
            zone,
            Vec::new(),
            unwind_tier,
        );
        Some((id, ret_type))
    }

    pub(super) fn lower_root(&mut self, root: &'a CstNode) {
        let mut pending_fns = Vec::new();
        for item in root.child_nodes() {
            match item.kind() {
                SyntaxKind::TypeDecl => self.register_type_decl(item),
                SyntaxKind::UnitDecl => {
                    if let Some(tok) = first_direct_token(item, SyntaxKind::UpperIdent) {
                        self.intern_named_type(tok.text(), true, false, false, 1, 8, 8);
                    }
                }
                SyntaxKind::PortDecl => {
                    if let Some(tok) = first_direct_token(item, SyntaxKind::UpperIdent) {
                        let name = tok.text();
                        let _ = self.intern_effect(name);
                        let methods =
                            u32::try_from(children_of_kind(item, SyntaxKind::PortMember).count())
                                .unwrap_or(u32::MAX);
                        let is_linear = has_linear_type_marker(name);
                        let ty_id =
                            self.intern_named_type(name, false, is_linear, false, methods, 8, 8);
                        self.module.port_type_ids.insert(ty_id.raw());
                    }
                }
                SyntaxKind::AlwaysDecl | SyntaxKind::KeepDecl | SyntaxKind::NeverDecl => {
                    self.record_contract(item, None);
                }
                SyntaxKind::TopBindDecl => self.register_top_bind_decl(item),
                SyntaxKind::FnDecl => {
                    if let Some(pending) = self.register_fn_decl(item) {
                        pending_fns.push(pending);
                    }
                }
                _ => {}
            }
        }
        for pending in pending_fns {
            let arena = self.lower_fn_body(&pending);
            self.module.functions.push(arena);
        }
        while !self.mono_fn_queue.is_empty() {
            let batch = core::mem::take(&mut self.mono_fn_queue);
            for pending in batch {
                let prev_depth = self.mono_depth;
                self.mono_depth = pending.mono_depth;
                let arena = self.lower_fn_body(&pending);
                self.mono_depth = prev_depth;
                self.module.functions.push(arena);
            }
        }
    }

    pub(super) fn register_top_bind_decl(&mut self, node: &'a CstNode) {
        if first_direct_token(node, SyntaxKind::Eq).is_some() {
            let name = first_lower_ident_token(node)
                .or_else(|| first_direct_token(node, SyntaxKind::UpperIdent))
                .map(|t| t.text().to_string());
            let annot_ty = first_type_child(node).map(|t| self.resolve_type_node(t));
            if let (Some(bind_name), Some(expr_node)) = (name, first_expr_child(node)) {
                self.module_consts.insert(bind_name, (annot_ty, expr_node));
            }
        } else {
            let import_text = slice_node(node, self.src);
            if !import_text.is_empty() {
                self.module_imports.push(import_text.to_string());
            }
        }
    }

    pub(super) fn lower_lambda_expr(&mut self, node: &CstNode, zone: ZoneTag) -> u64 {
        let (params, param_types) = self.collect_params(
            node,
            SyntaxKind::LambdaParamList,
            SyntaxKind::LambdaParam,
            "_lp",
        );
        let name = format!("__lambda_{}", self.next_fn_def_id);
        let fn_def_id = self.register_fn_sig(
            name.clone(),
            param_types,
            TY_I64,
            zone,
            Vec::new(),
            UnwindTier::NoUnwind,
        );
        self.module
            .fn_param_names
            .insert(fn_def_id, params.iter().map(|(n, _)| n.clone()).collect());
        let pending = PendingFn {
            fn_def_id,
            name,
            params,
            ret_type: TY_I64,
            has_explicit_ret: false,
            zone,
            node,
            type_subst: BTreeMap::new(),
            mono_depth: self.mono_depth,
        };
        let arena = self.lower_fn_body(&pending);
        self.module.functions.push(arena);
        fn_def_id
    }

    pub(super) fn record_contract(&mut self, node: &CstNode, enclosing_fn: Option<&str>) {
        let Some(&(_, kind)) = CONTRACT_KINDS.iter().find(|&&(k, _)| k == node.kind()) else {
            return;
        };
        let name = first_lower_ident_token(node)
            .map(|t| t.text().to_string())
            .or_else(|| enclosing_fn.map(str::to_string));
        let expr_src = first_expr_child(node)
            .map_or_else(String::new, |e| slice_node(e, self.src).to_string());
        self.module.contracts.push(ContractDef {
            kind: kind.to_string(),
            name,
            expr_src,
        });
    }

    pub(super) fn register_fn_decl(&mut self, node: &'a CstNode) -> Option<PendingFn<'a>> {
        let name = first_lower_ident_token(node)?.text().to_string();
        let type_params = types::extract_type_param_names(node);
        if !type_params.is_empty() {
            self.generic_fn_decls.insert(name, (node, type_params));
            return None;
        }
        self.prepare_concrete_fn_decl(name, node, BTreeMap::new(), 0)
    }

    pub(super) fn prepare_concrete_fn_decl(
        &mut self,
        name: String,
        node: &'a CstNode,
        type_subst: BTreeMap<String, TypeId>,
        mono_depth: usize,
    ) -> Option<PendingFn<'a>> {
        let (params, param_types) = self.collect_params_with_subst(
            node,
            SyntaxKind::ParamList,
            SyntaxKind::Param,
            "_p",
            &type_subst,
        );
        let has_explicit_ret = first_type_child(node).is_some();
        let ret_type = self.resolve_type_opt_with_subst(node, TY_UNIT, &type_subst);

        let mut declared_effects = Vec::new();
        if let Some(eff_clause) = child_of_kind(node, SyntaxKind::EffectClause) {
            for tp in children_of_kind(eff_clause, SyntaxKind::TypePath) {
                let eff_name = extract_type_name(tp, self.src);
                if !eff_name.is_empty() {
                    declared_effects.push(self.intern_effect(&eff_name));
                }
            }
        }

        let tr = node.text_range();
        let body_src = self
            .src
            .get(usize::try_from(tr.start).unwrap_or(0)..usize::try_from(tr.end).unwrap_or(0))
            .unwrap_or("");
        let calls_host_io_builtin = calls_host_io_builtin_src(body_src);
        let zone = if declared_effects.is_empty() && !calls_host_io_builtin {
            ZoneTag::ZoneA
        } else {
            ZoneTag::ZoneB
        };
        let param_names: Vec<String> = params.iter().map(|(n, _)| n.clone()).collect();
        let fn_def_id = self.register_fn_sig(
            name.clone(),
            param_types,
            ret_type,
            zone,
            declared_effects,
            UnwindTier::NoUnwind,
        );
        self.module.fn_param_names.insert(fn_def_id, param_names);
        if name == "main" && self.module.entry_fn_id.is_none() {
            self.module.entry_fn_id = Some(fn_def_id);
        }
        Some(PendingFn {
            fn_def_id,
            name,
            params,
            ret_type,
            has_explicit_ret,
            zone,
            node,
            type_subst,
            mono_depth,
        })
    }

    pub(super) fn instantiate_generic_fn(
        &mut self,
        base_name: &str,
        explicit_args: &[types::MonoTypeArg],
        arg_tys: &[TypeId],
        span: DebugSpan,
    ) -> Option<(u64, TypeId)> {
        let &(decl_node, ref param_names) = self.generic_fn_decls.get(base_name)?;
        let pnames = param_names.clone();
        let mut subst: BTreeMap<String, TypeId> = BTreeMap::new();
        for (pname, earg) in pnames.iter().zip(explicit_args.iter()) {
            if let types::MonoTypeArg::Ty(t) = earg {
                subst.insert(pname.clone(), *t);
            }
        }
        if let Some(plist) = child_of_kind(decl_node, SyntaxKind::ParamList) {
            for (idx, param) in children_of_kind(plist, SyntaxKind::Param).enumerate() {
                if let (Some(pt_node), Some(&actual_ty)) =
                    (first_type_child(param), arg_tys.get(idx))
                {
                    self.unify_formal_type_with_actual(pt_node, actual_ty, &pnames, &mut subst);
                }
            }
        }
        let mut concrete_args = Vec::with_capacity(pnames.len());
        for (idx, pname) in pnames.iter().enumerate() {
            let ty = *subst
                .entry(pname.clone())
                .or_insert_with(|| arg_tys.get(idx).copied().unwrap_or(TY_I64));
            concrete_args.push(types::MonoTypeArg::Ty(ty));
        }
        let mangled = self.mangle_generic_name(base_name, &concrete_args);
        if let Some(&cached) = self.mono_fn_cache.get(&mangled) {
            return Some(cached);
        }
        let next_depth = self.mono_depth.saturating_add(1);
        if self.mono_depth >= MAX_MONO_DEPTH || next_depth > MAX_MONO_DEPTH {
            self.push_code_diag(
                DiagCode::ETypPolyRecursion,
                span,
                format!(
                    "HB-04: generic function monomorphization recursion limit ({MAX_MONO_DEPTH}) exceeded for `{mangled}`"
                ),
            );
            return None;
        }
        let pending =
            self.prepare_concrete_fn_decl(mangled.clone(), decl_node, subst, next_depth)?;
        let res = (pending.fn_def_id, pending.ret_type);
        self.mono_fn_cache.insert(mangled, res);
        self.mono_fn_queue.push(pending);
        Some(res)
    }

    pub(super) fn unify_formal_type_with_actual(
        &self,
        formal_node: &CstNode,
        actual_ty: TypeId,
        pnames: &[String],
        subst: &mut BTreeMap<String, TypeId>,
    ) {
        match formal_node.kind() {
            SyntaxKind::SliceType => {
                if let Some(inner) = first_type_child(formal_node)
                    && let Some(elem_ty) = self.module.slice_or_array_elem_of(actual_ty)
                {
                    self.unify_formal_type_with_actual(inner, elem_ty, pnames, subst);
                }
            }
            SyntaxKind::OptionalType => {
                if let Some(inner) = first_type_child(formal_node)
                    && let Some(actual_name) =
                        self.module.type_by_id(actual_ty).map(|t| t.name.as_str())
                    && let Some(inner_str) = actual_name
                        .strip_prefix("Option<")
                        .and_then(|s| s.strip_suffix('>'))
                    && let Some(&inner_ty) = self.type_by_name.get(inner_str.trim())
                {
                    self.unify_formal_type_with_actual(inner, inner_ty, pnames, subst);
                }
            }
            SyntaxKind::TupleType => {
                if let Some(fields) = self.module.fields_of(actual_ty) {
                    for (fnode, &(_, aty)) in formal_node
                        .child_nodes()
                        .filter(|c| c.kind().is_type())
                        .zip(fields.iter())
                    {
                        self.unify_formal_type_with_actual(fnode, aty, pnames, subst);
                    }
                }
            }
            SyntaxKind::TypeExpr => {
                let formal_base = child_of_kind(formal_node, SyntaxKind::TypePath).map_or_else(
                    || extract_type_name(formal_node, self.src),
                    |tp| extract_type_name(tp, self.src),
                );
                if let Some(arg_list) = child_of_kind(formal_node, SyntaxKind::TypeArgList) {
                    if let Some(actual_name) =
                        self.module.type_by_id(actual_ty).map(|t| t.name.as_str())
                        && let Some(actual_inner) = actual_name
                            .strip_prefix(&formal_base)
                            .and_then(|s| s.strip_prefix('<'))
                            .and_then(|s| s.strip_suffix('>'))
                    {
                        let actual_args = split_top_level_generic_args(actual_inner);
                        let formal_nodes: Vec<&CstNode> = arg_list
                            .child_nodes()
                            .filter(|c| c.kind().is_type())
                            .collect();
                        for (fnode, astr) in formal_nodes.into_iter().zip(actual_args) {
                            if let Some(&aty) = self.type_by_name.get(astr.trim()) {
                                self.unify_formal_type_with_actual(fnode, aty, pnames, subst);
                            }
                        }
                    }
                } else if pnames.contains(&formal_base) {
                    subst.entry(formal_base).or_insert(actual_ty);
                }
            }
            _ => {
                let fname = extract_type_name(formal_node, self.src);
                if pnames.contains(&fname) {
                    subst.entry(fname).or_insert(actual_ty);
                }
            }
        }
    }

    pub(super) fn lower_fn_body(&mut self, pending: &PendingFn<'_>) -> UpqFunctionArena {
        let mut assigned_vars = BTreeSet::new();
        collect_assigned_vars(pending.node, &mut assigned_vars);

        let mut fn_lower = FnLowerer::new(
            self,
            pending.name.as_str(),
            pending.zone,
            assigned_vars,
            pending.type_subst.clone(),
        );
        let entry = fn_lower.cfg.new_block();
        fn_lower.cfg.switch_to_block(entry);

        let fn_span = to_debug_span(pending.node.text_range());
        for (idx, (pname, pty)) in pending.params.iter().enumerate() {
            let param_mult = fn_lower
                .module_lowerer
                .infer_binding_mult(pname, *pty, false);
            let node_id = fn_lower.emit_inline(
                OpCode::Param,
                UnwindTier::NoUnwind,
                param_mult,
                FLAGS_PURE,
                [u32::try_from(idx).unwrap_or(u32::MAX), 0, 0],
                *pty,
                fn_span,
            );
            fn_lower.bind_local(pname.clone(), node_id, *pty, fn_span);
        }

        let (ret_val, body_ty) =
            fn_lower.lower_expr_or_unit(first_expr_child(pending.node), fn_span);
        let effective_ret_type = if !pending.has_explicit_ret && body_ty != TY_UNIT {
            body_ty
        } else {
            pending.ret_type
        };
        if !fn_lower.is_current_terminated() {
            let ret_operand = if effective_ret_type == TY_UNIT && ret_val.is_none() {
                fn_lower.emit_const_unit(fn_span)
            } else {
                ret_val
            };
            fn_lower.emit_return(ret_operand, fn_span);
        }

        let final_zone = fn_lower.zone;
        let raw_local_names = fn_lower.local_names;
        let pending_mult_upgrades = fn_lower.pending_mult_upgrades;
        let decide_holes = fn_lower.decide_holes;
        let (mut arena, node_map) = fn_lower.cfg.finish_with_node_map(pending.fn_def_id, 1);
        if (!pending.has_explicit_ret && effective_ret_type != pending.ret_type)
            || final_zone != pending.zone
        {
            if let Some(sig) = self
                .module
                .fn_sigs
                .iter_mut()
                .find(|s| s.fn_def_id == pending.fn_def_id)
            {
                sig.ret_type = effective_ret_type;
                if final_zone != pending.zone {
                    sig.zone = final_zone;
                    sig.forbid_cow_clone =
                        final_zone == ZoneTag::ZoneA && sig.unwind_tier == UnwindTier::NoUnwind;
                }
            }
            self.fn_by_name.insert(
                pending.name.clone(),
                (pending.fn_def_id, effective_ret_type),
            );
        }
        remap_arena_node_ids(&mut arena, &node_map);
        for (raw_id, mult) in pending_mult_upgrades {
            let nid = NodeId(remap_node_raw(raw_id.raw(), &node_map));
            if let Some(node) = arena.node_mut(nid) {
                let meta = NodeMeta(node.meta);
                if meta.mult_grade() == MultGrade::Unrestricted {
                    node.meta =
                        NodeMeta::pack(meta.zone(), meta.unwind_tier(), mult, meta.operand_enc()).0;
                }
            }
        }
        for (raw_id, hole_span, reason) in decide_holes {
            let nid = NodeId(remap_node_raw(raw_id.raw(), &node_map));
            let formula_hash = hash_decide_hole(&pending.name, hole_span, &reason);
            let _ = arena.attach_proof_obl(ProofObl {
                node: nid,
                obl_kind: 0xDEC1,
                zone: pending.zone as u16,
                formula_hash,
                rlimit_budget: 0,
            });
            self.module.contracts.push(ContractDef {
                kind: String::from("decide_hole"),
                name: Some(format!(
                    "{}@{}..{}",
                    pending.name, hole_span.start, hole_span.end
                )),
                expr_src: reason,
            });
        }
        if !raw_local_names.is_empty() {
            let mut remapped = BTreeMap::new();
            for (raw_id, name) in raw_local_names {
                remapped
                    .entry(remap_node_raw(raw_id, &node_map))
                    .or_insert(name);
            }
            self.module
                .fn_local_names
                .insert(pending.fn_def_id, remapped);
        }
        arena
    }
}

fn split_top_level_generic_args(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&inner[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < inner.len() {
        parts.push(&inner[start..]);
    }
    parts
}
