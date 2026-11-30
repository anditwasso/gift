#![allow(clippy::needless_lifetimes, clippy::collapsible_match)]
//! CST-to-GPQ-SSA (`UpqModule`) lowering pass for Gift Core v1.0 (`gift-syntax`).
//!
//! Lowers parsed 21-word Gift CSTs (`CstNode` rooted at `SyntaxKind::SourceFile`)
//! into module-level [`UpqModule`] IR containing valid [`UpqFunctionArena`]s,
//! interned [`IrTypeInfo`] descriptors, [`IrFnSig`] signatures, effect tables,
//! and [`ContractDef`] clauses.
//!
//! Pure safe Rust (`#![forbid(unsafe_code)]`), zero external crates, resilient on
//! partial or recovered syntax trees.

use std::collections::{BTreeMap, HashMap, HashSet};

use gift_ir::diag::{DiagCode, Diagnostic};
use gift_ir::module::{
    BuiltinIntrinsic, CfgBuilder, CmpPred, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64,
    TY_I64, TY_STR, TY_U64, TY_UNIT, UpqModule,
};
use gift_ir::repr_synth::{ReprSynthError, WireFieldSpec, synthesize_wire_tags};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

use crate::cst::{CstElement, CstNode, CstToken, SyntaxKind, TextRange};

/// Complete output of CST-to-UPQ lowering produced by [`lower_source_file`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LowerResult {
    /// Lowered GPQ-SSA module containing types, effects, function signatures,
    /// function arenas, and contract clauses.
    pub module: UpqModule,
    /// Diagnostics emitted during lowering (e.g., unresolved identifiers or calls).
    pub diagnostics: Vec<Diagnostic>,
}

impl LowerResult {
    /// Returns `true` if lowering emitted any error diagnostics.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty()
    }

    /// Returns `true` if lowering completed with zero diagnostics.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

/// Lowers a parsed Gift `SourceFile` CST into an [`UpqModule`] with valid
/// [`UpqFunctionArena`]s.
///
/// Resilient on partial or error-recovered CSTs: malformed items or missing
/// subexpressions emit diagnostics and substitute safe fallback IR nodes rather
/// than panicking.
#[must_use]
pub fn lower_source_file(module_name: &str, root: &CstNode, src: &str) -> LowerResult {
    let mut lowerer = ModuleLowerer::new(module_name, src);
    lowerer.lower_root(root);
    LowerResult {
        module: lowerer.module,
        diagnostics: lowerer.diagnostics,
    }
}

const fn to_debug_span(range: TextRange) -> DebugSpan {
    DebugSpan {
        start: range.start,
        end: range.end,
    }
}

fn slice_node<'a>(node: &CstNode, src: &'a str) -> &'a str {
    let r = node.text_range();
    src.get(r.start as usize..r.end as usize)
        .unwrap_or("")
        .trim()
}

const fn is_lower_ident_token(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::LowerIdent | SyntaxKind::KwIn | SyntaxKind::KwBy
    )
}

fn direct_tokens(node: &CstNode) -> impl Iterator<Item = &CstToken> {
    node.children()
        .iter()
        .filter_map(CstElement::as_token)
        .filter(|t| !t.kind().is_trivia() && t.kind() != SyntaxKind::VirtualSemi)
}

fn first_direct_token<'a>(node: &'a CstNode, kind: SyntaxKind) -> Option<&'a CstToken> {
    direct_tokens(node).find(|t| t.kind() == kind)
}

fn first_lower_ident_token(node: &CstNode) -> Option<&CstToken> {
    direct_tokens(node).find(|t| is_lower_ident_token(t.kind()))
}

fn collect_assigned_vars(node: &CstNode, out: &mut HashSet<String>) {
    if node.kind() == SyntaxKind::AssignExpr
        && let Some(lhs) = node
            .child_nodes()
            .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        && lhs.kind() == SyntaxKind::PathExpr
        && let Some(tok) = direct_tokens(lhs).next()
    {
        out.insert(tok.text().to_string());
    }
    for child in node.child_nodes() {
        collect_assigned_vars(child, out);
    }
}

fn extract_type_name(node: &CstNode, src: &str) -> String {
    match node.kind() {
        SyntaxKind::TypePath => {
            if let Some(upper) = first_direct_token(node, SyntaxKind::UpperIdent) {
                upper.text().to_string()
            } else {
                slice_node(node, src).to_string()
            }
        }
        SyntaxKind::TypeExpr => {
            if let Some(tp) = node
                .child_nodes()
                .find(|c| c.kind() == SyntaxKind::TypePath)
            {
                extract_type_name(tp, src)
            } else {
                slice_node(node, src).to_string()
            }
        }
        SyntaxKind::TupleType => {
            let has_inner = node.child_nodes().any(|c| c.kind().is_type());
            if has_inner {
                slice_node(node, src).to_string()
            } else {
                String::from("Unit")
            }
        }
        _ => slice_node(node, src).to_string(),
    }
}

fn parse_int_literal(raw: &str) -> Option<i64> {
    let cleaned: String = raw.chars().filter(|&c| c != '_').collect();
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok().map(|v| v as i64)
    } else if let Some(bin) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        u64::from_str_radix(bin, 2).ok().map(|v| v as i64)
    } else if let Some(oct) = cleaned
        .strip_prefix("0o")
        .or_else(|| cleaned.strip_prefix("0O"))
    {
        u64::from_str_radix(oct, 8).ok().map(|v| v as i64)
    } else {
        cleaned
            .parse::<i64>()
            .ok()
            .or_else(|| cleaned.parse::<u64>().ok().map(|v| v as i64))
    }
}

fn parse_unit_literal_int(raw: &str) -> Option<i64> {
    let digits: String = raw
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .filter(|&c| c != '_')
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<i64>().ok()
    }
}

fn extract_wire_tag(node: &CstNode) -> Option<u32> {
    let tag_node = node
        .child_nodes()
        .find(|c| c.kind() == SyntaxKind::WireTag)?;
    let lit = first_direct_token(tag_node, SyntaxKind::IntLit)?;
    let val = parse_int_literal(lit.text())?;
    u32::try_from(val).ok()
}

fn synthesize_record_wire_tags(
    record_body: &CstNode,
) -> Result<(usize, BTreeMap<String, u32>), ReprSynthError> {
    let mut field_specs = Vec::new();
    let mut tombstones: BTreeMap<String, u32> = BTreeMap::new();

    for (idx, child) in record_body.child_nodes().enumerate() {
        match child.kind() {
            SyntaxKind::FieldDecl => {
                let field_name = first_lower_ident_token(child)
                    .map_or_else(|| format!("_f{idx}"), |t| t.text().to_string());
                let explicit_tag = extract_wire_tag(child);
                field_specs.push(WireFieldSpec::new(field_name, explicit_tag));
            }
            SyntaxKind::FieldTombstone => {
                if let Some(tag) = extract_wire_tag(child) {
                    tombstones.insert(format!("__tombstone_{idx}"), tag);
                }
            }
            _ => {}
        }
    }

    let field_count = field_specs.len();
    let prior_lock = (!tombstones.is_empty()).then_some(&tombstones);
    let tags = synthesize_wire_tags(&field_specs, prior_lock)?;
    Ok((field_count, tags))
}

/// Collected metadata for a function declaration prior to body lowering.
struct PendingFn<'a> {
    fn_def_id: u64,
    name: String,
    params: Vec<(String, TypeId)>,
    ret_type: TypeId,
    zone: ZoneTag,
    node: &'a CstNode,
}

/// Module-level lowering state managing types, effects, function signatures, and diagnostics.
struct ModuleLowerer<'a> {
    src: &'a str,
    module: UpqModule,
    diagnostics: Vec<Diagnostic>,
    type_by_name: HashMap<String, TypeId>,
    effect_by_name: HashMap<String, u32>,
    fn_by_name: HashMap<String, (u64, TypeId)>,
    next_type_id: u32,
    next_fn_def_id: u64,
}

impl<'a> ModuleLowerer<'a> {
    fn new(module_name: &str, src: &'a str) -> Self {
        let mut module = UpqModule::new(module_name);
        module.intern_default_types();

        let mut type_by_name = HashMap::new();
        type_by_name.insert(String::from("Unit"), TY_UNIT);
        type_by_name.insert(String::from("Bool"), TY_BOOL);
        type_by_name.insert(String::from("Int"), TY_I64);
        type_by_name.insert(String::from("I64"), TY_I64);
        type_by_name.insert(String::from("I32"), TY_I64);
        type_by_name.insert(String::from("I16"), TY_I64);
        type_by_name.insert(String::from("I8"), TY_I64);
        type_by_name.insert(String::from("ISize"), TY_I64);
        type_by_name.insert(String::from("U64"), TY_U64);
        type_by_name.insert(String::from("U32"), TY_U64);
        type_by_name.insert(String::from("U16"), TY_U64);
        type_by_name.insert(String::from("U8"), TY_U64);
        type_by_name.insert(String::from("USize"), TY_U64);
        type_by_name.insert(String::from("Float"), TY_F64);
        type_by_name.insert(String::from("F64"), TY_F64);
        type_by_name.insert(String::from("F32"), TY_F64);
        type_by_name.insert(String::from("Decimal"), TY_F64);
        type_by_name.insert(String::from("Str"), TY_STR);
        type_by_name.insert(String::from("String"), TY_STR);

        Self {
            src,
            module,
            diagnostics: Vec::new(),
            type_by_name,
            effect_by_name: HashMap::new(),
            fn_by_name: HashMap::new(),
            next_type_id: 6,
            next_fn_def_id: 1,
        }
    }

    fn alloc_type_id(&mut self) -> TypeId {
        let id = TypeId(self.next_type_id);
        self.next_type_id = self.next_type_id.saturating_add(1);
        id
    }

    fn alloc_fn_def_id(&mut self) -> u64 {
        let id = self.next_fn_def_id;
        self.next_fn_def_id = self.next_fn_def_id.saturating_add(1);
        id
    }

    fn intern_effect(&mut self, name: &str) -> u32 {
        if let Some(&idx) = self.effect_by_name.get(name) {
            return idx;
        }
        let idx = u32::try_from(self.module.effect_names.len()).unwrap_or(u32::MAX);
        self.module.effect_names.push(name.to_string());
        self.effect_by_name.insert(name.to_string(), idx);
        idx
    }

    #[allow(clippy::too_many_arguments)]
    fn intern_named_type(
        &mut self,
        name: &str,
        is_copy: bool,
        is_linear: bool,
        is_secret: bool,
        field_count: u32,
        size_bytes: u32,
        align_bytes: u32,
    ) -> TypeId {
        if let Some(&existing) = self.type_by_name.get(name) {
            return existing;
        }
        let id = self.alloc_type_id();
        self.module.types.push(IrTypeInfo {
            id,
            name: name.to_string(),
            is_copy,
            is_linear,
            is_secret,
            field_count,
            size_bytes,
            align_bytes,
        });
        self.type_by_name.insert(name.to_string(), id);
        id
    }

    fn resolve_type_node(&mut self, node: &CstNode) -> TypeId {
        let name = extract_type_name(node, self.src);
        if name.is_empty() {
            return TY_UNIT;
        }
        if let Some(&id) = self.type_by_name.get(&name) {
            return id;
        }
        let is_secret = name == "Secret";
        self.intern_named_type(&name, false, false, is_secret, 0, 8, 8)
    }

    fn resolve_or_register_intrinsic(&mut self, name: &str) -> Option<(u64, TypeId)> {
        let intr = BuiltinIntrinsic::from_name(name)?;
        let sym = intr.symbol_name();
        if let Some(&existing) = self.fn_by_name.get(sym) {
            return Some(existing);
        }
        let fn_def_id = self.alloc_fn_def_id();
        let (param_types, ret_type, zone, unwind_tier) = match intr {
            BuiltinIntrinsic::PrintI64 => {
                (vec![TY_I64], TY_UNIT, ZoneTag::ZoneB, UnwindTier::NoUnwind)
            }
            BuiltinIntrinsic::WriteStdout => {
                (vec![TY_STR], TY_UNIT, ZoneTag::ZoneB, UnwindTier::NoUnwind)
            }
            BuiltinIntrinsic::Trap => {
                (Vec::new(), TY_UNIT, ZoneTag::ZoneA, UnwindTier::BoundedAbort)
            }
        };
        let param_count = u32::try_from(param_types.len()).unwrap_or(u32::MAX);
        self.module.fn_sigs.push(IrFnSig {
            fn_def_id,
            name: sym.to_string(),
            param_count,
            param_types,
            ret_type,
            zone,
            forbid_cow_clone: false,
            declared_effects: Vec::new(),
            unwind_tier,
        });
        self.fn_by_name
            .insert(sym.to_string(), (fn_def_id, ret_type));
        Some((fn_def_id, ret_type))
    }

    fn lower_root(&mut self, root: &'a CstNode) {
        let mut pending_fns = Vec::new();

        // Pass 1: register types, units, ports, top-level contracts, and function signatures.
        for item in root.child_nodes() {
            match item.kind() {
                SyntaxKind::TypeDecl => self.register_type_decl(item),
                SyntaxKind::UnitDecl => self.register_unit_decl(item),
                SyntaxKind::PortDecl => self.register_port_decl(item),
                SyntaxKind::AlwaysDecl | SyntaxKind::KeepDecl | SyntaxKind::NeverDecl => {
                    self.record_contract(item, None);
                }
                SyntaxKind::FnDecl => {
                    if let Some(pending) = self.register_fn_decl(item) {
                        pending_fns.push(pending);
                    }
                }
                _ => {}
            }
        }

        // Pass 2: lower every function body into a validated UpqFunctionArena.
        for pending in pending_fns {
            let arena = self.lower_fn_body(&pending);
            self.module.functions.push(arena);
        }
    }

    fn register_type_decl(&mut self, node: &CstNode) {
        let Some(name_tok) = first_direct_token(node, SyntaxKind::UpperIdent) else {
            return;
        };
        let name = name_tok.text();

        if let Some(record_body) = node
            .child_nodes()
            .find(|c| c.kind() == SyntaxKind::RecordBody)
        {
            let count = match synthesize_record_wire_tags(record_body) {
                Ok((count, _tags)) => count,
                Err(err) => {
                    self.diagnostics.push(Diagnostic::new(
                        DiagCode::ETypAmbiguous,
                        to_debug_span(record_body.text_range()),
                        format!("record `{name}` wire-tag synthesis failed: {err}"),
                    ));
                    record_body
                        .child_nodes()
                        .filter(|c| c.kind() == SyntaxKind::FieldDecl)
                        .count()
                }
            };
            let field_count = u32::try_from(count).unwrap_or(u32::MAX);
            let size_bytes = field_count.saturating_mul(8);
            self.intern_named_type(name, false, false, false, field_count, size_bytes, 8);
        } else if let Some(sum_body) = node
            .child_nodes()
            .find(|c| c.kind() == SyntaxKind::SumBody)
        {
            let variants: Vec<&CstNode> = sum_body
                .child_nodes()
                .filter(|c| c.kind() == SyntaxKind::VariantDecl)
                .collect();
            let variant_count = u32::try_from(variants.len()).unwrap_or(u32::MAX);
            let has_payload = variants.iter().any(|v| {
                v.child_nodes()
                    .any(|c| c.kind().is_type() || c.kind() == SyntaxKind::RecordBody)
            });
            let (size_bytes, align_bytes) = if has_payload { (16, 8) } else { (4, 4) };
            self.intern_named_type(
                name,
                !has_payload,
                false,
                false,
                variant_count,
                size_bytes,
                align_bytes,
            );
        } else if let Some(alias_ty) = node.child_nodes().find(|c| c.kind().is_type()) {
            let target_id = self.resolve_type_node(alias_ty);
            self.type_by_name.insert(name.to_string(), target_id);
        } else {
            self.intern_named_type(name, false, false, false, 0, 8, 8);
        }
    }

    fn register_unit_decl(&mut self, node: &CstNode) {
        let Some(name_tok) = first_direct_token(node, SyntaxKind::UpperIdent) else {
            return;
        };
        self.intern_named_type(name_tok.text(), true, false, false, 1, 8, 8);
    }

    fn register_port_decl(&mut self, node: &CstNode) {
        let Some(name_tok) = first_direct_token(node, SyntaxKind::UpperIdent) else {
            return;
        };
        let name = name_tok.text();
        let _ = self.intern_effect(name);
        let method_count = u32::try_from(
            node.child_nodes()
                .filter(|c| c.kind() == SyntaxKind::PortMember)
                .count(),
        )
        .unwrap_or(u32::MAX);
        self.intern_named_type(name, false, false, false, method_count, 8, 8);
    }

    fn record_contract(&mut self, node: &CstNode, enclosing_fn: Option<&str>) {
        let kind = match node.kind() {
            SyntaxKind::AlwaysDecl => "always",
            SyntaxKind::KeepDecl => "keep",
            SyntaxKind::NeverDecl => "never",
            _ => return,
        };
        let explicit_name = first_lower_ident_token(node).map(|t| t.text().to_string());
        let name = explicit_name.or_else(|| enclosing_fn.map(str::to_string));
        let expr_src = node
            .child_nodes()
            .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
            .map_or_else(String::new, |e| slice_node(e, self.src).to_string());

        self.module.contracts.push(ContractDef {
            kind: kind.to_string(),
            name,
            expr_src,
        });
    }

    fn register_fn_decl(&mut self, node: &'a CstNode) -> Option<PendingFn<'a>> {
        let name = first_lower_ident_token(node)?.text().to_string();
        let fn_def_id = self.alloc_fn_def_id();

        let mut params = Vec::new();
        let mut param_types = Vec::new();
        if let Some(param_list) = node
            .child_nodes()
            .find(|c| c.kind() == SyntaxKind::ParamList)
        {
            for param in param_list
                .child_nodes()
                .filter(|c| c.kind() == SyntaxKind::Param)
            {
                let pname = first_lower_ident_token(param)
                    .map_or_else(|| format!("_p{}", params.len()), |t| t.text().to_string());
                let pty = param
                    .child_nodes()
                    .find(|c| c.kind().is_type())
                    .map_or(TY_I64, |t| self.resolve_type_node(t));
                params.push((pname, pty));
                param_types.push(pty);
            }
        }

        let ret_type = node
            .child_nodes()
            .find(|c| c.kind().is_type())
            .map_or(TY_UNIT, |t| self.resolve_type_node(t));

        let mut declared_effects = Vec::new();
        if let Some(eff_clause) = node
            .child_nodes()
            .find(|c| c.kind() == SyntaxKind::EffectClause)
        {
            for tp in eff_clause
                .child_nodes()
                .filter(|c| c.kind() == SyntaxKind::TypePath)
            {
                let eff_name = extract_type_name(tp, self.src);
                if !eff_name.is_empty() {
                    let eff_idx = self.intern_effect(&eff_name);
                    declared_effects.push(eff_idx);
                }
            }
        }

        let zone = if declared_effects.is_empty() {
            ZoneTag::ZoneA
        } else {
            ZoneTag::ZoneB
        };

        let param_count = u32::try_from(param_types.len()).unwrap_or(u32::MAX);
        let param_names: Vec<String> = params.iter().map(|(pname, _)| pname.clone()).collect();
        self.module.fn_param_names.insert(fn_def_id, param_names);
        self.module.fn_sigs.push(IrFnSig {
            fn_def_id,
            name: name.clone(),
            param_count,
            param_types,
            ret_type,
            zone,
            forbid_cow_clone: zone == ZoneTag::ZoneA,
            declared_effects,
            unwind_tier: UnwindTier::NoUnwind,
        });
        self.fn_by_name
            .insert(name.clone(), (fn_def_id, ret_type));
        if name == "main" && self.module.entry_fn_id.is_none() {
            self.module.entry_fn_id = Some(fn_def_id);
        }

        Some(PendingFn {
            fn_def_id,
            name,
            params,
            ret_type,
            zone,
            node,
        })
    }

    fn lower_fn_body(&mut self, pending: &PendingFn<'_>) -> UpqFunctionArena {
        let mut assigned_vars = HashSet::new();
        collect_assigned_vars(pending.node, &mut assigned_vars);

        let mut fn_lower =
            FnLowerer::new(self, pending.name.as_str(), pending.zone, assigned_vars);
        let entry = fn_lower.cfg.new_block();
        fn_lower.cfg.switch_to_block(entry);

        let fn_span = to_debug_span(pending.node.text_range());
        for (idx, (pname, pty)) in pending.params.iter().enumerate() {
            let p_idx = u32::try_from(idx).unwrap_or(u32::MAX);
            let node_id = fn_lower.emit_inline(
                OpCode::Param,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                p_idx,
                0,
                0,
                *pty,
                fn_span,
            );
            fn_lower.bind_local(pname.clone(), node_id, *pty, fn_span);
        }

        let body_node = pending
            .node
            .child_nodes()
            .find(|c| c.kind() == SyntaxKind::Block || c.kind().is_expr());

        let (ret_val, _ret_ty) = if let Some(body) = body_node {
            if body.kind() == SyntaxKind::Block {
                fn_lower.lower_block(body)
            } else {
                fn_lower.lower_expr(body)
            }
        } else {
            let u = fn_lower.emit_const_unit(fn_span);
            (u, TY_UNIT)
        };

        if let Some(cur) = fn_lower.cfg.current_block()
            && !fn_lower.cfg.is_block_terminated(cur)
        {
            let ret_operand = if pending.ret_type == TY_UNIT && ret_val.is_none() {
                fn_lower.emit_const_unit(fn_span)
            } else {
                ret_val
            };
            fn_lower.emit_return(ret_operand, fn_span);
        }

        let (mut arena, node_map) = fn_lower.cfg.finish_with_node_map(pending.fn_def_id, 1);
        remap_arena_node_ids(&mut arena, &node_map);
        arena
    }
}

/// Variable storage inside a lowered function scope.
#[derive(Debug, Clone, Copy)]
enum VarBinding {
    /// Direct immutable SSA value `(NodeId, TypeId)`.
    Value(NodeId, TypeId),
    /// Mutable stack slot `(slot_node_id, elem_type)` for reassigned locals.
    Slot(NodeId, TypeId),
}

/// Active `for` loop jump targets for `break` and `continue`.
#[derive(Debug, Clone, Copy)]
struct LoopContext {
    continue_block: BlockId,
    break_block: BlockId,
}

/// Per-function CST-to-CFG lowering state.
struct FnLowerer<'m, 's> {
    module_lowerer: &'m mut ModuleLowerer<'s>,
    fn_name: String,
    zone: ZoneTag,
    cfg: CfgBuilder,
    scopes: Vec<HashMap<String, VarBinding>>,
    assigned_vars: HashSet<String>,
    loops: Vec<LoopContext>,
    next_slot_idx: u32,
}

impl<'m, 's> FnLowerer<'m, 's> {
    fn new(
        module_lowerer: &'m mut ModuleLowerer<'s>,
        fn_name: &str,
        zone: ZoneTag,
        assigned_vars: HashSet<String>,
    ) -> Self {
        Self {
            module_lowerer,
            fn_name: fn_name.to_string(),
            zone,
            cfg: CfgBuilder::new(),
            scopes: vec![HashMap::new()],
            assigned_vars,
            loops: Vec::new(),
            next_slot_idx: 0,
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn define_var(&mut self, name: String, binding: VarBinding) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, binding);
        }
    }

    fn bind_local(&mut self, name: String, init_val: NodeId, ty: TypeId, span: DebugSpan) {
        if self.assigned_vars.contains(&name) {
            let slot = self.alloc_stack_slot(ty, span);
            self.emit_inline(
                OpCode::Store,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
                slot.raw(),
                init_val.raw(),
                0,
                TY_UNIT,
                span,
            );
            self.define_var(name, VarBinding::Slot(slot, ty));
        } else {
            self.define_var(name, VarBinding::Value(init_val, ty));
        }
    }

    fn alloc_stack_slot(&mut self, ty: TypeId, span: DebugSpan) -> NodeId {
        let slot_idx = self.next_slot_idx;
        self.next_slot_idx = self.next_slot_idx.saturating_add(1);
        self.emit_inline(
            OpCode::StackSlot,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            slot_idx,
            8,
            8,
            ty,
            span,
        )
    }

    fn lookup_var(&self, name: &str) -> Option<VarBinding> {
        for scope in self.scopes.iter().rev() {
            if let Some(&binding) = scope.get(name) {
                return Some(binding);
            }
        }
        None
    }

    fn update_var(&mut self, name: &str, new_val: NodeId, ty: TypeId, span: DebugSpan) -> bool {
        let mut target_slot: Option<NodeId> = None;
        let mut found = false;
        for scope in self.scopes.iter_mut().rev() {
            if let Some(binding) = scope.get_mut(name) {
                found = true;
                match *binding {
                    VarBinding::Value(_, _) => {
                        *binding = VarBinding::Value(new_val, ty);
                    }
                    VarBinding::Slot(slot, _) => {
                        target_slot = Some(slot);
                    }
                }
                break;
            }
        }
        if let Some(slot) = target_slot {
            self.emit_inline(
                OpCode::Store,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
                slot.raw(),
                new_val.raw(),
                0,
                TY_UNIT,
                span,
            );
        }
        found
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_inline(
        &mut self,
        op: OpCode,
        unwind: UnwindTier,
        mult: MultGrade,
        flags: NodeFlags,
        a: u32,
        b: u32,
        c: u32,
        ty: TypeId,
        span: DebugSpan,
    ) -> NodeId {
        let meta = NodeMeta::pack(self.zone, unwind, mult, OperandEnc::Inline3);
        self.cfg
            .emit(UpqNode::new(op, meta, flags, a, b, c), ty, span)
    }

    fn emit_const_int(&mut self, value: i64, span: DebugSpan) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            value as u64,
            0,
        );
        self.cfg.emit(node, TY_I64, span)
    }

    fn emit_const_float(&mut self, value: f64, span: DebugSpan) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstFloat,
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            value.to_bits(),
            0,
        );
        self.cfg.emit(node, TY_F64, span)
    }

    fn emit_const_bool(&mut self, value: bool, span: DebugSpan) -> NodeId {
        self.emit_inline(
            OpCode::ConstBool,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            u32::from(value),
            0,
            0,
            TY_BOOL,
            span,
        )
    }

    fn emit_const_unit(&mut self, span: DebugSpan) -> NodeId {
        self.emit_inline(
            OpCode::ConstUnit,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            0,
            0,
            0,
            TY_UNIT,
            span,
        )
    }

    fn emit_jump(&mut self, target: BlockId, span: DebugSpan) {
        let Some(cur) = self.cfg.current_block() else {
            return;
        };
        if self.cfg.is_block_terminated(cur) {
            return;
        }
        self.emit_inline(
            OpCode::Jump,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            target.raw(),
            0,
            0,
            TY_UNIT,
            span,
        );
        self.cfg.add_edge(cur, target);
    }

    fn emit_branch(&mut self, cond: NodeId, then_blk: BlockId, else_blk: BlockId, span: DebugSpan) {
        let Some(cur) = self.cfg.current_block() else {
            return;
        };
        if self.cfg.is_block_terminated(cur) {
            return;
        }
        self.emit_inline(
            OpCode::Branch,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            then_blk.raw(),
            else_blk.raw(),
            TY_UNIT,
            span,
        );
        self.cfg.add_edge(cur, then_blk);
        self.cfg.add_edge(cur, else_blk);
    }

    fn emit_return(&mut self, val: NodeId, span: DebugSpan) {
        let Some(cur) = self.cfg.current_block() else {
            return;
        };
        if self.cfg.is_block_terminated(cur) {
            return;
        }
        self.emit_inline(
            OpCode::Return,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
            TY_UNIT,
            span,
        );
    }

    fn emit_phi(&mut self, incoming: &[(BlockId, NodeId)], ty: TypeId, span: DebugSpan) -> NodeId {
        let mut raw = Vec::with_capacity(incoming.len().saturating_mul(2));
        for &(blk, val) in incoming {
            raw.push(blk.raw());
            raw.push(val.raw());
        }
        let (off, len) = self.cfg.push_ext_operands(&raw);
        let meta = NodeMeta::pack(
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        self.cfg.emit(
            UpqNode::new(
                OpCode::Phi,
                meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                off,
                len,
                0,
            ),
            ty,
            span,
        )
    }

    fn emit_bool_not(&mut self, operand: NodeId, span: DebugSpan) -> NodeId {
        let f_const = self.emit_const_bool(false, span);
        self.emit_inline(
            OpCode::ICmp,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            operand.raw(),
            f_const.raw(),
            CmpPred::Eq.as_u32(),
            TY_BOOL,
            span,
        )
    }

    fn lower_block(&mut self, block: &CstNode) -> (NodeId, TypeId) {
        self.push_scope();
        let span = to_debug_span(block.text_range());
        let mut last_val: Option<(NodeId, TypeId)> = None;

        for item in block.child_nodes() {
            if let Some(cur) = self.cfg.current_block()
                && self.cfg.is_block_terminated(cur)
            {
                break;
            }
            match item.kind() {
                SyntaxKind::LocalBindStmt => {
                    self.lower_local_bind(item);
                    last_val = None;
                }
                SyntaxKind::ExprStmt => {
                    if let Some(expr) = item
                        .child_nodes()
                        .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
                    {
                        last_val = Some(self.lower_expr(expr));
                    } else {
                        last_val = None;
                    }
                }
                SyntaxKind::AlwaysDecl | SyntaxKind::KeepDecl | SyntaxKind::NeverDecl => {
                    let enclosing = self.fn_name.clone();
                    self.module_lowerer
                        .record_contract(item, Some(enclosing.as_str()));
                    if let Some(expr) = item
                        .child_nodes()
                        .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
                    {
                        let (mut cond, _) = self.lower_expr(expr);
                        let cspan = to_debug_span(item.text_range());
                        if item.kind() == SyntaxKind::NeverDecl {
                            cond = self.emit_bool_not(cond, cspan);
                        }
                        self.emit_inline(
                            OpCode::Assert,
                            UnwindTier::BoundedAbort,
                            MultGrade::Zero,
                            NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
                            cond.raw(),
                            0,
                            0,
                            TY_UNIT,
                            cspan,
                        );
                    }
                    last_val = None;
                }
                SyntaxKind::CheckDecl => {
                    if let Some(inner) = item
                        .child_nodes()
                        .find(|c| c.kind() == SyntaxKind::Block || c.kind().is_expr())
                    {
                        let _ = if inner.kind() == SyntaxKind::Block {
                            self.lower_block(inner)
                        } else {
                            self.lower_expr(inner)
                        };
                    }
                    last_val = None;
                }
                _ => {}
            }
        }

        self.pop_scope();
        match last_val {
            Some(v) => v,
            None => {
                if let Some(cur) = self.cfg.current_block()
                    && self.cfg.is_block_terminated(cur)
                {
                    (NodeId::NONE, TY_UNIT)
                } else {
                    (self.emit_const_unit(span), TY_UNIT)
                }
            }
        }
    }

    fn lower_local_bind(&mut self, stmt: &CstNode) {
        let span = to_debug_span(stmt.text_range());
        let annot_ty = stmt
            .child_nodes()
            .find(|c| c.kind().is_type())
            .map(|t| self.module_lowerer.resolve_type_node(t));

        let Some(rhs_node) = stmt
            .child_nodes()
            .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        else {
            return;
        };

        let (val_id, inferred_ty) = self.lower_expr(rhs_node);
        let final_ty = annot_ty.unwrap_or(inferred_ty);

        if let Some(pat) = stmt.child_nodes().find(|c| c.kind().is_pattern())
            && pat.kind() == SyntaxKind::IdentPat
            && let Some(ident) = first_lower_ident_token(pat)
        {
            self.bind_local(ident.text().to_string(), val_id, final_ty, span);
        }
    }

    fn lower_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        match node.kind() {
            SyntaxKind::Block => self.lower_block(node),
            SyntaxKind::LiteralExpr => self.lower_literal(node),
            SyntaxKind::PathExpr => self.lower_path(node),
            SyntaxKind::ParenExpr => {
                if let Some(inner) = node
                    .child_nodes()
                    .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
                {
                    self.lower_expr(inner)
                } else {
                    (self.emit_const_unit(span), TY_UNIT)
                }
            }
            SyntaxKind::TupleExpr => self.lower_tuple(node),
            SyntaxKind::ArrayExpr => self.lower_array(node),
            SyntaxKind::StructExpr => self.lower_struct_expr(node),
            SyntaxKind::UnaryExpr => self.lower_unary(node),
            SyntaxKind::BinaryExpr => self.lower_binary(node),
            SyntaxKind::AssignExpr => self.lower_assign(node),
            SyntaxKind::PipeExpr => self.lower_pipe(node),
            SyntaxKind::CallExpr => self.lower_call(node, None),
            SyntaxKind::WhenExpr => self.lower_when(node),
            SyntaxKind::ForExpr => self.lower_for(node),
            SyntaxKind::BreakExpr => self.lower_break(node),
            SyntaxKind::ContinueExpr => self.lower_continue(node),
            SyntaxKind::WithinExpr => {
                if let Some(blk) = node.child_nodes().find(|c| c.kind() == SyntaxKind::Block) {
                    self.lower_block(blk)
                } else {
                    (self.emit_const_unit(span), TY_UNIT)
                }
            }
            SyntaxKind::FieldExpr => self.lower_field_expr(node),
            SyntaxKind::IndexExpr => self.lower_index_expr(node),
            SyntaxKind::MatchExpr => self.lower_match_expr(node),
            SyntaxKind::DecideExpr => {
                let id = self.emit_inline(
                    OpCode::Trap,
                    UnwindTier::BoundedAbort,
                    MultGrade::Zero,
                    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                    0,
                    0,
                    0,
                    TY_UNIT,
                    span,
                );
                (id, TY_UNIT)
            }
            _ => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    fn lower_literal(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let Some(tok) = direct_tokens(node).next() else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        match tok.kind() {
            SyntaxKind::IntLit => {
                let val = parse_int_literal(tok.text()).unwrap_or(0);
                (self.emit_const_int(val, span), TY_I64)
            }
            SyntaxKind::KwTrue => (self.emit_const_bool(true, span), TY_BOOL),
            SyntaxKind::KwFalse => (self.emit_const_bool(false, span), TY_BOOL),
            SyntaxKind::DecLit => {
                let cleaned: String = tok.text().chars().filter(|&c| c != '_').collect();
                let val = cleaned.parse::<f64>().unwrap_or(0.0);
                (self.emit_const_float(val, span), TY_F64)
            }
            SyntaxKind::UnitLit => {
                let val = parse_unit_literal_int(tok.text()).unwrap_or(0);
                (self.emit_const_int(val, span), TY_I64)
            }
            SyntaxKind::StringLit => {
                let r = tok.text_range();
                let id = self.emit_inline(
                    OpCode::ConstSym,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    r.start,
                    r.len(),
                    0,
                    TY_STR,
                    span,
                );
                (id, TY_STR)
            }
            _ => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    fn lower_path(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let Some(tok) = direct_tokens(node).next() else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let name = tok.text();
        if let Some(binding) = self.lookup_var(name) {
            return match binding {
                VarBinding::Value(id, ty) => (id, ty),
                VarBinding::Slot(slot, ty) => {
                    let loaded = self.emit_inline(
                        OpCode::Load,
                        UnwindTier::NoUnwind,
                        MultGrade::Unrestricted,
                        NodeFlags::EMPTY,
                        slot.raw(),
                        0,
                        0,
                        ty,
                        span,
                    );
                    (loaded, ty)
                }
            };
        }

        // Uppercase type/unit constructors used as bare expressions evaluate to tag 0.
        if tok.kind() == SyntaxKind::UpperIdent {
            let ty = self
                .module_lowerer
                .type_by_name
                .get(name)
                .copied()
                .unwrap_or(TY_I64);
            let id = self.emit_const_int(0, span);
            return (id, ty);
        }

        self.module_lowerer.diagnostics.push(Diagnostic::new(
            DiagCode::ETypAmbiguous,
            span,
            format!("unresolved identifier `{name}` in `{}`", self.fn_name),
        ));
        (self.emit_const_int(0, span), TY_I64)
    }

    fn lower_tuple(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut elems = Vec::new();
        for child in node
            .child_nodes()
            .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        {
            let (id, _) = self.lower_expr(child);
            elems.push(id.raw());
        }
        if elems.is_empty() {
            return (self.emit_const_unit(span), TY_UNIT);
        }
        let (off, len) = self.cfg.push_ext_operands(&elems);
        let meta = NodeMeta::pack(
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let id = self.cfg.emit(
            UpqNode::new(
                OpCode::TupleNew,
                meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                off,
                len,
                0,
            ),
            TY_UNIT,
            span,
        );
        (id, TY_UNIT)
    }

    fn lower_array(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut elems = Vec::new();
        for child in node
            .child_nodes()
            .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        {
            let (id, _) = self.lower_expr(child);
            elems.push(id.raw());
        }
        let (off, len) = self.cfg.push_ext_operands(&elems);
        let meta = NodeMeta::pack(
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let id = self.cfg.emit(
            UpqNode::new(
                OpCode::ArrayNew,
                meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                off,
                len,
                0,
            ),
            TY_I64,
            span,
        );
        (id, TY_I64)
    }

    fn lower_struct_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut field_vals = Vec::new();
        for field in node
            .child_nodes()
            .filter(|c| c.kind() == SyntaxKind::StructFieldInit)
        {
            if let Some(expr) = field
                .child_nodes()
                .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
            {
                let (id, _) = self.lower_expr(expr);
                field_vals.push(id.raw());
            }
        }
        let (off, len) = self.cfg.push_ext_operands(&field_vals);
        let meta = NodeMeta::pack(
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let id = self.cfg.emit(
            UpqNode::new(
                OpCode::StructNew,
                meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                off,
                len,
                0,
            ),
            TY_UNIT,
            span,
        );
        (id, TY_UNIT)
    }

    fn lower_unary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let op_kind = direct_tokens(node).next().map(CstToken::kind);
        let Some(operand_node) = node
            .child_nodes()
            .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let (operand, ty) = self.lower_expr(operand_node);

        match op_kind {
            Some(SyntaxKind::Minus) => {
                let op = if ty == TY_F64 {
                    OpCode::FNeg
                } else {
                    OpCode::INeg
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    operand.raw(),
                    0,
                    0,
                    ty,
                    span,
                );
                (id, ty)
            }
            Some(SyntaxKind::Bang) => (self.emit_bool_not(operand, span), TY_BOOL),
            Some(SyntaxKind::Tilde) => {
                let id = self.emit_inline(
                    OpCode::BitNot,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    operand.raw(),
                    0,
                    0,
                    ty,
                    span,
                );
                (id, ty)
            }
            _ => (operand, ty),
        }
    }

    fn lower_binary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut exprs = node
            .child_nodes()
            .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block);
        let Some(lhs_node) = exprs.next() else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let Some(rhs_node) = exprs.next() else {
            return self.lower_expr(lhs_node);
        };
        let op_kind = direct_tokens(node).next().map(CstToken::kind);

        // Short-circuiting logical `&&` and `||`.
        if matches!(op_kind, Some(SyntaxKind::AmpAmp | SyntaxKind::PipePipe)) {
            let is_and = op_kind == Some(SyntaxKind::AmpAmp);
            return self.lower_short_circuit_logic(lhs_node, rhs_node, is_and, span);
        }

        let (lhs, lhs_ty) = self.lower_expr(lhs_node);
        let (rhs, _rhs_ty) = self.lower_expr(rhs_node);

        match op_kind {
            Some(SyntaxKind::Plus) => {
                let (op, ty) = if lhs_ty == TY_F64 {
                    (OpCode::FAdd, TY_F64)
                } else {
                    (OpCode::IAdd, lhs_ty)
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY
                        .with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE | NodeFlags::IS_ASSOCIATIVE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    ty,
                    span,
                );
                (id, ty)
            }
            Some(SyntaxKind::Minus) => {
                let (op, ty) = if lhs_ty == TY_F64 {
                    (OpCode::FSub, TY_F64)
                } else {
                    (OpCode::ISub, lhs_ty)
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    ty,
                    span,
                );
                (id, ty)
            }
            Some(SyntaxKind::Star) => {
                let (op, ty) = if lhs_ty == TY_F64 {
                    (OpCode::FMul, TY_F64)
                } else {
                    (OpCode::IMul, lhs_ty)
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY
                        .with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE | NodeFlags::IS_ASSOCIATIVE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    ty,
                    span,
                );
                (id, ty)
            }
            Some(SyntaxKind::Slash) => {
                let (op, ty) = if lhs_ty == TY_F64 {
                    (OpCode::FDiv, TY_F64)
                } else if lhs_ty == TY_U64 {
                    (OpCode::IDivU, TY_U64)
                } else {
                    (OpCode::IDivS, lhs_ty)
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::BoundedAbort,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY,
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    ty,
                    span,
                );
                (id, ty)
            }
            Some(SyntaxKind::Percent) => {
                let (op, ty) = if lhs_ty == TY_F64 {
                    (OpCode::FRem, TY_F64)
                } else if lhs_ty == TY_U64 {
                    (OpCode::IRemU, TY_U64)
                } else {
                    (OpCode::IRemS, lhs_ty)
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::BoundedAbort,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY,
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    ty,
                    span,
                );
                (id, ty)
            }
            Some(
                cmp_tok @ (SyntaxKind::EqEq
                | SyntaxKind::BangEq
                | SyntaxKind::Lt
                | SyntaxKind::LtEq
                | SyntaxKind::Gt
                | SyntaxKind::GtEq),
            ) => {
                let unsigned = lhs_ty == TY_U64;
                let pred = match cmp_tok {
                    SyntaxKind::EqEq => CmpPred::Eq,
                    SyntaxKind::BangEq => CmpPred::Ne,
                    SyntaxKind::Lt => {
                        if unsigned {
                            CmpPred::LtU
                        } else {
                            CmpPred::LtS
                        }
                    }
                    SyntaxKind::LtEq => {
                        if unsigned {
                            CmpPred::LeU
                        } else {
                            CmpPred::LeS
                        }
                    }
                    SyntaxKind::Gt => {
                        if unsigned {
                            CmpPred::GtU
                        } else {
                            CmpPred::GtS
                        }
                    }
                    _ => {
                        if unsigned {
                            CmpPred::GeU
                        } else {
                            CmpPred::GeS
                        }
                    }
                };
                let op = if lhs_ty == TY_F64 {
                    OpCode::FCmp
                } else {
                    OpCode::ICmp
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    lhs.raw(),
                    rhs.raw(),
                    pred.as_u32(),
                    TY_BOOL,
                    span,
                );
                (id, TY_BOOL)
            }
            Some(SyntaxKind::Amp) => {
                let id = self.emit_inline(
                    OpCode::BitAnd,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    lhs_ty,
                    span,
                );
                (id, lhs_ty)
            }
            Some(SyntaxKind::Pipe) => {
                let id = self.emit_inline(
                    OpCode::BitOr,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    lhs_ty,
                    span,
                );
                (id, lhs_ty)
            }
            Some(SyntaxKind::Caret) => {
                let id = self.emit_inline(
                    OpCode::BitXor,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    lhs_ty,
                    span,
                );
                (id, lhs_ty)
            }
            Some(SyntaxKind::Shl) => {
                let id = self.emit_inline(
                    OpCode::Shl,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    lhs_ty,
                    span,
                );
                (id, lhs_ty)
            }
            Some(SyntaxKind::Shr) => {
                let op = if lhs_ty == TY_U64 {
                    OpCode::ShrU
                } else {
                    OpCode::ShrS
                };
                let id = self.emit_inline(
                    op,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    lhs.raw(),
                    rhs.raw(),
                    0,
                    lhs_ty,
                    span,
                );
                (id, lhs_ty)
            }
            Some(SyntaxKind::FatImplies) => {
                let not_lhs = self.emit_bool_not(lhs, span);
                let id = self.emit_inline(
                    OpCode::BitOr,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    not_lhs.raw(),
                    rhs.raw(),
                    0,
                    TY_BOOL,
                    span,
                );
                (id, TY_BOOL)
            }
            Some(SyntaxKind::FatIff) => {
                let id = self.emit_inline(
                    OpCode::ICmp,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    lhs.raw(),
                    rhs.raw(),
                    CmpPred::Eq.as_u32(),
                    TY_BOOL,
                    span,
                );
                (id, TY_BOOL)
            }
            _ => (lhs, lhs_ty),
        }
    }

    fn lower_short_circuit_logic(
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

        let rhs_blk = self.cfg.new_block();
        let merge_blk = self.cfg.new_block();
        if is_and {
            self.emit_branch(lhs_val, rhs_blk, merge_blk, span);
        } else {
            self.emit_branch(lhs_val, merge_blk, rhs_blk, span);
        }

        self.cfg.switch_to_block(rhs_blk);
        let (rhs_val, _) = self.lower_expr(rhs_node);
        let rhs_end = self.cfg.current_block().unwrap_or(rhs_blk);
        let rhs_reaches = !self.cfg.is_block_terminated(rhs_end);
        if rhs_reaches {
            self.emit_jump(merge_blk, span);
        }

        self.cfg.switch_to_block(merge_blk);
        let phi = if rhs_reaches {
            self.emit_phi(&[(lhs_end, short_const), (rhs_end, rhs_val)], TY_BOOL, span)
        } else {
            short_const
        };
        (phi, TY_BOOL)
    }

    fn lower_assign(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut exprs = node
            .child_nodes()
            .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block);
        let Some(lhs_node) = exprs.next() else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let Some(rhs_node) = exprs.next() else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let op_kind = direct_tokens(node).next().map(CstToken::kind);
        let (rhs_val, rhs_ty) = self.lower_expr(rhs_node);

        let new_val = match op_kind {
            Some(SyntaxKind::PlusEq) => {
                let (cur, _) = self.lower_expr(lhs_node);
                self.emit_inline(
                    OpCode::IAdd,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    cur.raw(),
                    rhs_val.raw(),
                    0,
                    rhs_ty,
                    span,
                )
            }
            Some(SyntaxKind::MinusEq) => {
                let (cur, _) = self.lower_expr(lhs_node);
                self.emit_inline(
                    OpCode::ISub,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    cur.raw(),
                    rhs_val.raw(),
                    0,
                    rhs_ty,
                    span,
                )
            }
            Some(SyntaxKind::StarEq) => {
                let (cur, _) = self.lower_expr(lhs_node);
                self.emit_inline(
                    OpCode::IMul,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    cur.raw(),
                    rhs_val.raw(),
                    0,
                    rhs_ty,
                    span,
                )
            }
            _ => rhs_val,
        };

        if lhs_node.kind() == SyntaxKind::PathExpr
            && let Some(tok) = direct_tokens(lhs_node).next()
        {
            let _ = self.update_var(tok.text(), new_val, rhs_ty, span);
        }
        (self.emit_const_unit(span), TY_UNIT)
    }

    fn lower_pipe(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut exprs = node
            .child_nodes()
            .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block);
        let Some(lhs_node) = exprs.next() else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let Some(rhs_node) = exprs.next() else {
            return self.lower_expr(lhs_node);
        };
        let (lhs_val, _) = self.lower_expr(lhs_node);

        if rhs_node.kind() == SyntaxKind::CallExpr {
            return self.lower_call(rhs_node, Some(lhs_val));
        }
        if rhs_node.kind() == SyntaxKind::PathExpr
            && let Some(tok) = direct_tokens(rhs_node).next()
        {
            return self.emit_named_call(tok.text(), &[lhs_val], span);
        }
        self.lower_expr(rhs_node)
    }

    fn lower_call(&mut self, node: &CstNode, piped_first_arg: Option<NodeId>) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let callee_node = node
            .child_nodes()
            .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block);
        let arg_list = node
            .child_nodes()
            .find(|c| c.kind() == SyntaxKind::ArgList);

        let mut args = Vec::new();
        if let Some(first) = piped_first_arg {
            args.push(first);
        }
        if let Some(list) = arg_list {
            for arg in list.child_nodes().filter(|c| c.kind() == SyntaxKind::Arg) {
                if let Some(expr) = arg
                    .child_nodes()
                    .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
                {
                    let (id, _) = self.lower_expr(expr);
                    args.push(id);
                }
            }
        }

        let src = self.module_lowerer.src;
        let callee_name = callee_node.map(|c| slice_node(c, src)).unwrap_or("");
        self.emit_named_call(callee_name, &args, span)
    }

    fn emit_named_call(
        &mut self,
        callee_name: &str,
        args: &[NodeId],
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        let resolved = self
            .module_lowerer
            .fn_by_name
            .get(callee_name)
            .copied()
            .or_else(|| {
                self.module_lowerer
                    .resolve_or_register_intrinsic(callee_name)
            });

        let (callee_id, ret_ty) = if let Some(pair) = resolved {
            pair
        } else {
            self.module_lowerer.diagnostics.push(Diagnostic::new(
                DiagCode::ETypAmbiguous,
                span,
                format!("unresolved call target `{callee_name}` in `{}`", self.fn_name),
            ));
            let fn_def_id = self.module_lowerer.alloc_fn_def_id();
            let param_types = vec![TY_I64; args.len()];
            let param_count = u32::try_from(param_types.len()).unwrap_or(u32::MAX);
            self.module_lowerer.module.fn_sigs.push(IrFnSig {
                fn_def_id,
                name: callee_name.to_string(),
                param_count,
                param_types,
                ret_type: TY_UNIT,
                zone: ZoneTag::ZoneB,
                forbid_cow_clone: false,
                declared_effects: Vec::new(),
                unwind_tier: UnwindTier::NoUnwind,
            });
            self.module_lowerer
                .fn_by_name
                .insert(callee_name.to_string(), (fn_def_id, TY_UNIT));
            (fn_def_id, TY_UNIT)
        };

        let raw_args: Vec<u32> = args.iter().map(|id| id.raw()).collect();
        let (ext_off, ext_len) = if raw_args.is_empty() {
            (0, 0)
        } else {
            self.cfg.push_ext_operands(&raw_args)
        };
        let meta = NodeMeta::pack(
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let id = self.cfg.emit(
            UpqNode::new(
                OpCode::Call,
                meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
                u32::try_from(callee_id).unwrap_or(u32::MAX),
                ext_off,
                ext_len,
            ),
            ret_ty,
            span,
        );
        (id, ret_ty)
    }

    fn lower_when(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut children = node.child_nodes();
        let Some(cond_node) = children.next() else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let Some(then_node) = children.next() else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let else_clause = children.find(|c| c.kind() == SyntaxKind::ElseClause);

        let (cond_val, _) = self.lower_expr(cond_node);

        let then_blk = self.cfg.new_block();
        let else_blk = self.cfg.new_block();
        let merge_blk = self.cfg.new_block();
        self.emit_branch(cond_val, then_blk, else_blk, span);

        let mut incoming: Vec<(BlockId, NodeId, TypeId)> = Vec::new();

        self.cfg.switch_to_block(then_blk);
        let (then_val, then_ty) = self.lower_expr(then_node);
        let then_end = self.cfg.current_block().unwrap_or(then_blk);
        if !self.cfg.is_block_terminated(then_end) {
            self.emit_jump(merge_blk, span);
            incoming.push((then_end, then_val, then_ty));
        }

        self.cfg.switch_to_block(else_blk);
        let (else_val, else_ty) = if let Some(ec) = else_clause {
            if let Some(inner) = ec
                .child_nodes()
                .find(|c| c.kind() == SyntaxKind::Block || c.kind() == SyntaxKind::WhenExpr)
            {
                self.lower_expr(inner)
            } else {
                (self.emit_const_unit(span), TY_UNIT)
            }
        } else {
            (self.emit_const_unit(span), TY_UNIT)
        };
        let else_end = self.cfg.current_block().unwrap_or(else_blk);
        if !self.cfg.is_block_terminated(else_end) {
            self.emit_jump(merge_blk, span);
            incoming.push((else_end, else_val, else_ty));
        }

        self.cfg.switch_to_block(merge_blk);
        match incoming.as_slice() {
            [] => {
                let id = self.emit_inline(
                    OpCode::Unreachable,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                    0,
                    0,
                    0,
                    TY_UNIT,
                    span,
                );
                (id, TY_UNIT)
            }
            [(_, val, ty)] => (*val, *ty),
            [(b1, v1, t1), (b2, v2, t2)] => {
                let res_ty = if *t1 != TY_UNIT { *t1 } else { *t2 };
                let phi = self.emit_phi(&[(*b1, *v1), (*b2, *v2)], res_ty, span);
                (phi, res_ty)
            }
            _ => {
                let res_ty = incoming[0].2;
                let pairs: Vec<(BlockId, NodeId)> =
                    incoming.iter().map(|&(b, v, _)| (b, v)).collect();
                let phi = self.emit_phi(&pairs, res_ty, span);
                (phi, res_ty)
            }
        }
    }

    fn lower_for(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let pat_node = node.child_nodes().find(|c| c.kind().is_pattern());
        let iter_node = node.child_nodes().find(|c| c.kind().is_expr());
        let body_node = node.child_nodes().find(|c| c.kind() == SyntaxKind::Block);

        let (start_val, end_val, inclusive, slice_base) = if let Some(iter) = iter_node {
            if iter.kind() == SyntaxKind::RangeExpr {
                let mut bounds = iter
                    .child_nodes()
                    .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block);
                let s = match bounds.next() {
                    Some(expr) => self.lower_expr(expr).0,
                    None => self.emit_const_int(0, span),
                };
                let e = match bounds.next() {
                    Some(expr) => self.lower_expr(expr).0,
                    None => self.emit_const_int(0, span),
                };
                let is_incl = first_direct_token(iter, SyntaxKind::DotDotEq).is_some();
                (s, e, is_incl, None)
            } else {
                let (base_id, _) = self.lower_expr(iter);
                let s = self.emit_const_int(0, span);
                let len = self.emit_inline(
                    OpCode::SliceLen,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    base_id.raw(),
                    0,
                    0,
                    TY_I64,
                    span,
                );
                (s, len, false, Some(base_id))
            }
        } else {
            (
                self.emit_const_int(0, span),
                self.emit_const_int(0, span),
                false,
                None,
            )
        };

        // Allocate induction-variable stack slot in preheader and initialize to `start_val`.
        let slot = self.alloc_stack_slot(TY_I64, span);
        self.emit_inline(
            OpCode::Store,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
            slot.raw(),
            start_val.raw(),
            0,
            TY_UNIT,
            span,
        );

        let header_blk = self.cfg.new_block();
        let body_blk = self.cfg.new_block();
        let latch_blk = self.cfg.new_block();
        let exit_blk = self.cfg.new_block();

        self.emit_jump(header_blk, span);

        // Header: load induction variable and test bound.
        self.cfg.switch_to_block(header_blk);
        let idx_val = self.emit_inline(
            OpCode::Load,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            slot.raw(),
            0,
            0,
            TY_I64,
            span,
        );
        let pred = if inclusive {
            CmpPred::LeS
        } else {
            CmpPred::LtS
        };
        let cond = self.emit_inline(
            OpCode::ICmp,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx_val.raw(),
            end_val.raw(),
            pred.as_u32(),
            TY_BOOL,
            span,
        );
        self.emit_branch(cond, body_blk, exit_blk, span);

        // Body: bind loop variable and lower body block.
        self.cfg.switch_to_block(body_blk);
        self.push_scope();
        if let Some(pat) = pat_node
            && pat.kind() == SyntaxKind::IdentPat
            && let Some(ident) = first_lower_ident_token(pat)
        {
            let elem_val = if let Some(base) = slice_base {
                self.emit_inline(
                    OpCode::SliceGet,
                    UnwindTier::BoundedAbort,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY,
                    base.raw(),
                    idx_val.raw(),
                    0,
                    TY_I64,
                    span,
                )
            } else {
                idx_val
            };
            self.define_var(
                ident.text().to_string(),
                VarBinding::Value(elem_val, TY_I64),
            );
        }

        self.loops.push(LoopContext {
            continue_block: latch_blk,
            break_block: exit_blk,
        });
        if let Some(body) = body_node {
            let _ = self.lower_block(body);
        }
        self.loops.pop();
        self.pop_scope();

        if let Some(cur) = self.cfg.current_block()
            && !self.cfg.is_block_terminated(cur)
        {
            self.emit_jump(latch_blk, span);
        }

        // Latch: increment induction variable and jump back to header.
        self.cfg.switch_to_block(latch_blk);
        let cur_idx = self.emit_inline(
            OpCode::Load,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            slot.raw(),
            0,
            0,
            TY_I64,
            span,
        );
        let one = self.emit_const_int(1, span);
        let next_idx = self.emit_inline(
            OpCode::IAdd,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            cur_idx.raw(),
            one.raw(),
            0,
            TY_I64,
            span,
        );
        self.emit_inline(
            OpCode::Store,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
            slot.raw(),
            next_idx.raw(),
            0,
            TY_UNIT,
            span,
        );
        self.emit_jump(header_blk, span);

        // Exit block.
        self.cfg.switch_to_block(exit_blk);
        (self.emit_const_unit(span), TY_UNIT)
    }

    fn lower_break(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        if let Some(expr) = node
            .child_nodes()
            .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        {
            let _ = self.lower_expr(expr);
        }
        if let Some(ctx) = self.loops.last().copied() {
            self.emit_jump(ctx.break_block, span);
        }
        (NodeId::NONE, TY_UNIT)
    }

    fn lower_continue(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        if let Some(ctx) = self.loops.last().copied() {
            self.emit_jump(ctx.continue_block, span);
        }
        (NodeId::NONE, TY_UNIT)
    }

    fn lower_field_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let Some(base_node) = node
            .child_nodes()
            .find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let (base, _) = self.lower_expr(base_node);
        let field_idx = direct_tokens(node)
            .filter(|t| {
                t.kind() == SyntaxKind::IntLit
                    || is_lower_ident_token(t.kind())
                    || t.kind() == SyntaxKind::UpperIdent
            })
            .last()
            .and_then(|t| t.text().parse::<u32>().ok())
            .unwrap_or(0);
        let id = self.emit_inline(
            OpCode::StructProj,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            base.raw(),
            field_idx,
            0,
            TY_I64,
            span,
        );
        (id, TY_I64)
    }

    fn lower_index_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut exprs = node
            .child_nodes()
            .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block);
        let Some(base_node) = exprs.next() else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let Some(idx_node) = exprs.next() else {
            return self.lower_expr(base_node);
        };
        let (base, _) = self.lower_expr(base_node);
        let (idx, _) = self.lower_expr(idx_node);
        let id = self.emit_inline(
            OpCode::SliceGet,
            UnwindTier::BoundedAbort,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            base.raw(),
            idx.raw(),
            0,
            TY_I64,
            span,
        );
        (id, TY_I64)
    }

    fn lower_match_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut children = node.child_nodes();
        if let Some(scrutinee) =
            children.find(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
        {
            let _ = self.lower_expr(scrutinee);
        }
        for arm in node
            .child_nodes()
            .filter(|c| c.kind() == SyntaxKind::MatchArm)
        {
            if let Some(body) = arm
                .child_nodes()
                .filter(|c| c.kind().is_expr() || c.kind() == SyntaxKind::Block)
                .last()
            {
                return self.lower_expr(body);
            }
        }
        (self.emit_const_unit(span), TY_UNIT)
    }
}

fn remap_node_raw(raw: u32, node_map: &[NodeId]) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    node_map
        .get(raw as usize)
        .copied()
        .filter(|id| id.is_some())
        .map_or(raw, NodeId::raw)
}

/// Remaps provisional [`NodeId`] operands inside `arena.nodes` and `arena.ext_operands`
/// to their finalized contiguous arena [`NodeId`]s after [`CfgBuilder::finish_with_node_map`].
fn remap_arena_node_ids(arena: &mut UpqFunctionArena, node_map: &[NodeId]) {
    let is_identity = node_map
        .iter()
        .enumerate()
        .all(|(i, id)| id.raw() as usize == i);
    if is_identity {
        return;
    }

    let mut ext_calls_or_agg: Vec<(u32, u32)> = Vec::new();
    let mut ext_phis: Vec<(u32, u32)> = Vec::new();

    for node in &mut arena.nodes {
        let Some(op) = node.opcode() else {
            continue;
        };
        match op {
            OpCode::Branch
            | OpCode::Return
            | OpCode::INeg
            | OpCode::FNeg
            | OpCode::BitNot
            | OpCode::Assert
            | OpCode::Assume
            | OpCode::Load
            | OpCode::SliceLen
            | OpCode::StructProj => {
                node.a = remap_node_raw(node.a, node_map);
            }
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
            | OpCode::Store
            | OpCode::SliceGet => {
                node.a = remap_node_raw(node.a, node_map);
                node.b = remap_node_raw(node.b, node_map);
            }
            OpCode::Select => {
                node.a = remap_node_raw(node.a, node_map);
                node.b = remap_node_raw(node.b, node_map);
                node.c = remap_node_raw(node.c, node_map);
            }
            OpCode::Call => {
                if node.c > 0 {
                    ext_calls_or_agg.push((node.b, node.c));
                }
            }
            OpCode::TupleNew | OpCode::ArrayNew | OpCode::StructNew => {
                if node.b > 0 {
                    ext_calls_or_agg.push((node.a, node.b));
                }
            }
            OpCode::Phi => {
                if node.b > 0 {
                    ext_phis.push((node.a, node.b));
                }
            }
            _ => {}
        }
    }

    for (off, len) in ext_calls_or_agg {
        let start = off as usize;
        let end = start.saturating_add(len as usize);
        if let Some(slice) = arena.ext_operands.get_mut(start..end) {
            for slot in slice {
                *slot = remap_node_raw(*slot, node_map);
            }
        }
    }

    for (off, len) in ext_phis {
        let start = off as usize;
        let end = start.saturating_add(len as usize);
        if let Some(slice) = arena.ext_operands.get_mut(start..end) {
            let mut idx = 1usize;
            while idx < slice.len() {
                slice[idx] = remap_node_raw(slice[idx], node_map);
                idx = idx.saturating_add(2);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    #[test]
    fn lowers_multi_function_arithmetic_when_else_and_contracts() {
        let src = r#"type Point {
  x: Int
  y: Int
}

type Status = {
  | #1 Ok
  | #2 Err(Int)
}

port Console {
  fn write(v: Int)
}

always global_ok: 1 < 2

fn clamp_pos(x: Int) -> Int {
  keep non_neg: x >= -1000
  never overflow_guard: x > 1000000
  when x < 0 {
    -x
  } else when x == 0 {
    1
  } else {
    x * 2 + 1
  }
}

fn add(a: Int, b: Int) -> Int = a + b

fn main() -> Int {
  bind v = add(clamp_pos(-5), 10)
  bind flag = v > 10 && !false || false
  bind res = when flag {
    v - 3
  } else {
    0
  }
  print_i64(res)
  res
}
"#;
        let parsed = parse(src);
        assert!(
            parsed.is_ok(),
            "parse errors: {:?} {:?}",
            parsed.diagnostics,
            parsed.lex_errors
        );

        let lowered = lower_source_file("demo", &parsed.cst, src);
        assert!(
            lowered.is_ok(),
            "lowering diagnostics: {:?}",
            lowered.diagnostics
        );

        let m = &lowered.module;
        assert_eq!(m.name, "demo");
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Point" && t.field_count == 2)
        );
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Status" && t.field_count == 2)
        );
        assert!(m.effect_names.iter().any(|e| e == "Console"));

        // 3 contracts: top-level `always`, function-local `keep` and `never`.
        assert_eq!(m.contracts.len(), 3);
        assert_eq!(m.contracts[0].kind, "always");
        assert_eq!(m.contracts[0].name.as_deref(), Some("global_ok"));
        assert_eq!(m.contracts[1].kind, "keep");
        assert_eq!(m.contracts[2].kind, "never");

        // 3 user functions + 1 registered builtin intrinsic (`__gift_print_i64`).
        assert_eq!(m.functions.len(), 3);
        assert!(m.find_sig_by_name("__gift_print_i64").is_some());
        assert!(m.entry_fn_id.is_some());

        for arena in &m.functions {
            assert!(
                arena.validate(),
                "arena for fn_def_id={} failed validation",
                arena.fn_def_id
            );
        }

        let clamp_arena = m.find_fn_by_name("clamp_pos").expect("clamp_pos present");
        assert!(clamp_arena.block_count() >= 5);
        assert!(
            clamp_arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::Branch))
        );
        assert!(
            clamp_arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::Phi))
        );
        assert!(
            clamp_arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::Assert))
        );
        assert!(
            clamp_arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::Return))
        );

        let add_arena = m.find_fn_by_name("add").expect("add present");
        assert!(
            add_arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::IAdd))
        );
        assert!(
            add_arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::Return))
        );

        let main_arena = m.find_fn_by_name("main").expect("main present");
        let call_count = main_arena
            .nodes
            .iter()
            .filter(|n| n.opcode() == Some(OpCode::Call))
            .count();
        assert_eq!(call_count, 3, "expected calls to clamp_pos, add, print_i64");
    }

    #[test]
    fn lowers_for_loop_and_is_resilient_on_partial_syntax() {
        let src = r#"fn sum_to(n: Int) -> Int {
  bind acc = 0
  for i in 0..n {
    acc += i
  }
  acc
}
"#;
        let parsed = parse(src);
        assert!(parsed.is_ok(), "parse errors: {:?}", parsed.diagnostics);

        let lowered = lower_source_file("loops", &parsed.cst, src);
        assert!(lowered.is_ok(), "lowering errors: {:?}", lowered.diagnostics);
        let arena = lowered.module.find_fn_by_name("sum_to").expect("sum_to");
        assert!(arena.validate());
        assert!(arena.block_count() >= 5);
        assert!(
            arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::StackSlot))
        );
        assert!(
            arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::Branch))
        );
        assert!(
            arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::Jump))
        );

        // Resilient lowering on malformed / incomplete syntax must never panic.
        let broken = "fn broken(a: Int) -> Int {\n  bind x =\n  when a < {\n}\n";
        let parsed_broken = parse(broken);
        let lowered_broken = lower_source_file("broken", &parsed_broken.cst, broken);
        for f in &lowered_broken.module.functions {
            assert!(f.validate());
        }
    }

    #[test]
    fn preserves_fn_param_names_for_fib_and_transfer() {
        let src = r#"type Ledger { from_bal: I64, to_bal: I64 }

fn fib(n: I64) -> I64 {
  when n <= 1 {
    n
  } else {
    fib(n - 1) + fib(n - 2)
  }
}

fn transfer(ledger: Ledger, amount: I64) -> I64 {
  amount
}
"#;
        let parsed = parse(src);
        assert!(
            parsed.is_ok(),
            "parse errors: {:?} {:?}",
            parsed.diagnostics,
            parsed.lex_errors
        );

        let lowered = lower_source_file("param_names", &parsed.cst, src);
        assert!(
            lowered.is_ok(),
            "lowering diagnostics: {:?}",
            lowered.diagnostics
        );

        let m = &lowered.module;
        let fib_id = m.find_sig_by_name("fib").expect("fib present").fn_def_id;
        assert_eq!(
            m.fn_param_names.get(&fib_id),
            Some(&vec![String::from("n")])
        );
        assert_eq!(m.param_name(fib_id, 0), Some("n"));
        assert_eq!(m.param_name(fib_id, 1), None);

        let transfer_id = m
            .find_sig_by_name("transfer")
            .expect("transfer present")
            .fn_def_id;
        assert_eq!(
            m.fn_param_names.get(&transfer_id),
            Some(&vec![String::from("ledger"), String::from("amount")])
        );
        assert_eq!(m.param_name(transfer_id, 0), Some("ledger"));
        assert_eq!(m.param_name(transfer_id, 1), Some("amount"));
        assert_eq!(m.param_name(transfer_id, 2), None);
    }

    #[test]
    fn lowers_untagged_record_fields_with_deterministic_wire_tags() {
        let src = r#"type Point { x: I64, y: I64 }

type Ledger { from_bal: I64, to_bal: I64 }

type Mixed { #2 second: I64, first: I64, third: I64 }
"#;
        let parsed = parse(src);
        assert!(
            parsed.is_ok(),
            "parse errors: {:?} {:?}",
            parsed.diagnostics,
            parsed.lex_errors
        );

        let lowered = lower_source_file("records", &parsed.cst, src);
        assert!(
            lowered.is_ok(),
            "lowering diagnostics: {:?}",
            lowered.diagnostics
        );

        let m = &lowered.module;
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Point" && t.field_count == 2)
        );
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Ledger" && t.field_count == 2)
        );
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Mixed" && t.field_count == 3)
        );

        let mut bodies = parsed
            .cst
            .child_nodes()
            .filter(|n| n.kind() == SyntaxKind::TypeDecl)
            .filter_map(|td| {
                td.child_nodes()
                    .find(|c| c.kind() == SyntaxKind::RecordBody)
            });

        let point_body = bodies.next().expect("Point RecordBody");
        let (point_count, point_tags) =
            synthesize_record_wire_tags(point_body).expect("Point wire tags");
        assert_eq!(point_count, 2);
        assert_eq!(point_tags.get("x"), Some(&1));
        assert_eq!(point_tags.get("y"), Some(&2));

        let ledger_body = bodies.next().expect("Ledger RecordBody");
        let (ledger_count, ledger_tags) =
            synthesize_record_wire_tags(ledger_body).expect("Ledger wire tags");
        assert_eq!(ledger_count, 2);
        assert_eq!(ledger_tags.get("from_bal"), Some(&1));
        assert_eq!(ledger_tags.get("to_bal"), Some(&2));

        let mixed_body = bodies.next().expect("Mixed RecordBody");
        let (mixed_count, mixed_tags) =
            synthesize_record_wire_tags(mixed_body).expect("Mixed wire tags");
        assert_eq!(mixed_count, 3);
        assert_eq!(mixed_tags.get("second"), Some(&2));
        assert_eq!(mixed_tags.get("first"), Some(&1));
        assert_eq!(mixed_tags.get("third"), Some(&3));
    }
}
