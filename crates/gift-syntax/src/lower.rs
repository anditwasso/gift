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

// ---------------------------------------------------------------------------
// Static Opcode, Type, Contract, and Remap Tables
// ---------------------------------------------------------------------------

const FLAGS_PURE: NodeFlags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
const FLAGS_PURE_COMM: NodeFlags =
    NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE);
const FLAGS_PURE_COMM_ASSOC: NodeFlags = NodeFlags::EMPTY
    .with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE | NodeFlags::IS_ASSOCIATIVE);
const FLAGS_PINNED: NodeFlags = NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED);
const FLAGS_TERM: NodeFlags =
    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

const BUILTIN_TYPES: &[(&str, TypeId)] = &[
    ("Unit", TY_UNIT), ("Bool", TY_BOOL), ("Int", TY_I64), ("I64", TY_I64),
    ("I32", TY_I64), ("I16", TY_I64), ("I8", TY_I64), ("ISize", TY_I64),
    ("U64", TY_U64), ("U32", TY_U64), ("U16", TY_U64), ("U8", TY_U64),
    ("USize", TY_U64), ("Float", TY_F64), ("F64", TY_F64), ("F32", TY_F64),
    ("Decimal", TY_F64), ("Str", TY_STR), ("String", TY_STR),
];

const INT_RADIX_PREFIXES: &[(&str, u32)] = &[
    ("0x", 16), ("0X", 16), ("0b", 2), ("0B", 2), ("0o", 8), ("0O", 8),
];

const CONTRACT_KINDS: &[(SyntaxKind, &str)] = &[
    (SyntaxKind::AlwaysDecl, "always"),
    (SyntaxKind::KeepDecl, "keep"),
    (SyntaxKind::NeverDecl, "never"),
];

/// Binary operator table: `(token, signed_op, unsigned_op, float_op, unwind, flags)`.
type BinOpRow = (SyntaxKind, OpCode, OpCode, Option<OpCode>, UnwindTier, NodeFlags);

const BINOP_TABLE: &[BinOpRow] = &[
    (SyntaxKind::Plus, OpCode::IAdd, OpCode::IAdd, Some(OpCode::FAdd), UnwindTier::NoUnwind, FLAGS_PURE_COMM_ASSOC),
    (SyntaxKind::Minus, OpCode::ISub, OpCode::ISub, Some(OpCode::FSub), UnwindTier::NoUnwind, FLAGS_PURE),
    (SyntaxKind::Star, OpCode::IMul, OpCode::IMul, Some(OpCode::FMul), UnwindTier::NoUnwind, FLAGS_PURE_COMM_ASSOC),
    (SyntaxKind::Slash, OpCode::IDivS, OpCode::IDivU, Some(OpCode::FDiv), UnwindTier::BoundedAbort, NodeFlags::EMPTY),
    (SyntaxKind::Percent, OpCode::IRemS, OpCode::IRemU, Some(OpCode::FRem), UnwindTier::BoundedAbort, NodeFlags::EMPTY),
    (SyntaxKind::Amp, OpCode::BitAnd, OpCode::BitAnd, None, UnwindTier::NoUnwind, FLAGS_PURE_COMM),
    (SyntaxKind::Pipe, OpCode::BitOr, OpCode::BitOr, None, UnwindTier::NoUnwind, FLAGS_PURE_COMM),
    (SyntaxKind::Caret, OpCode::BitXor, OpCode::BitXor, None, UnwindTier::NoUnwind, FLAGS_PURE_COMM),
    (SyntaxKind::Shl, OpCode::Shl, OpCode::Shl, None, UnwindTier::NoUnwind, FLAGS_PURE),
    (SyntaxKind::Shr, OpCode::ShrS, OpCode::ShrU, None, UnwindTier::NoUnwind, FLAGS_PURE),
];

const CMP_TABLE: &[(SyntaxKind, CmpPred, CmpPred)] = &[
    (SyntaxKind::EqEq, CmpPred::Eq, CmpPred::Eq),
    (SyntaxKind::BangEq, CmpPred::Ne, CmpPred::Ne),
    (SyntaxKind::Lt, CmpPred::LtS, CmpPred::LtU),
    (SyntaxKind::LtEq, CmpPred::LeS, CmpPred::LeU),
    (SyntaxKind::Gt, CmpPred::GtS, CmpPred::GtU),
    (SyntaxKind::GtEq, CmpPred::GeS, CmpPred::GeU),
];

const COMPOUND_ASSIGN_TABLE: &[(SyntaxKind, OpCode)] = &[
    (SyntaxKind::PlusEq, OpCode::IAdd),
    (SyntaxKind::MinusEq, OpCode::ISub),
    (SyntaxKind::StarEq, OpCode::IMul),
];

const REMAP_INLINE1_OPS: &[OpCode] = &[
    OpCode::Branch, OpCode::Return, OpCode::INeg, OpCode::FNeg, OpCode::BitNot,
    OpCode::Assert, OpCode::Assume, OpCode::Load, OpCode::SliceLen, OpCode::StructProj,
];

const REMAP_INLINE2_OPS: &[OpCode] = &[
    OpCode::IAdd, OpCode::ISub, OpCode::IMul, OpCode::IDivS, OpCode::IDivU, OpCode::IRemS,
    OpCode::IRemU, OpCode::FAdd, OpCode::FSub, OpCode::FMul, OpCode::FDiv, OpCode::FRem,
    OpCode::BitAnd, OpCode::BitOr, OpCode::BitXor, OpCode::Shl, OpCode::ShrS, OpCode::ShrU,
    OpCode::ICmp, OpCode::FCmp, OpCode::Store, OpCode::SliceGet,
];

const REMAP_EXT_AGG_OPS: &[OpCode] = &[OpCode::TupleNew, OpCode::ArrayNew, OpCode::StructNew];

// ---------------------------------------------------------------------------
// CST Navigation, Literal Parsing, and Wire-Tag Synthesis Helpers
// ---------------------------------------------------------------------------

const fn to_debug_span(r: TextRange) -> DebugSpan { DebugSpan { start: r.start, end: r.end } }
const fn is_lower_ident_token(k: SyntaxKind) -> bool { matches!(k, SyntaxKind::LowerIdent | SyntaxKind::KwIn | SyntaxKind::KwBy) }
const fn is_expr_or_block(n: &CstNode) -> bool { n.kind().is_expr() || matches!(n.kind(), SyntaxKind::Block) }
fn slice_node<'a>(node: &CstNode, src: &'a str) -> &'a str {
    let r = node.text_range();
    src.get(r.start as usize..r.end as usize).unwrap_or("").trim()
}
fn direct_tokens(node: &CstNode) -> impl Iterator<Item = &CstToken> {
    node.children().iter().filter_map(CstElement::as_token)
        .filter(|t| !t.kind().is_trivia() && t.kind() != SyntaxKind::VirtualSemi)
}
fn first_direct_token<'a>(node: &'a CstNode, kind: SyntaxKind) -> Option<&'a CstToken> {
    direct_tokens(node).find(|t| t.kind() == kind)
}
fn first_lower_ident_token(node: &CstNode) -> Option<&CstToken> {
    direct_tokens(node).find(|t| is_lower_ident_token(t.kind()))
}
fn child_of_kind(node: &CstNode, kind: SyntaxKind) -> Option<&CstNode> {
    node.child_nodes().find(|c| c.kind() == kind)
}
fn children_of_kind(node: &CstNode, kind: SyntaxKind) -> impl Iterator<Item = &CstNode> {
    node.child_nodes().filter(move |c| c.kind() == kind)
}
fn first_expr_child(node: &CstNode) -> Option<&CstNode> {
    node.child_nodes().find(|c| is_expr_or_block(c))
}
fn expr_children(node: &CstNode) -> impl Iterator<Item = &CstNode> {
    node.child_nodes().filter(|c| is_expr_or_block(c))
}
fn ident_pat_name(node: &CstNode) -> Option<&str> {
    let pat = node.child_nodes().find(|c| c.kind().is_pattern())?;
    (pat.kind() == SyntaxKind::IdentPat).then(|| first_lower_ident_token(pat).map(CstToken::text)).flatten()
}

fn collect_assigned_vars(node: &CstNode, out: &mut HashSet<String>) {
    if node.kind() == SyntaxKind::AssignExpr
        && let Some(lhs) = first_expr_child(node)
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
        SyntaxKind::TypePath => first_direct_token(node, SyntaxKind::UpperIdent)
            .map_or_else(|| slice_node(node, src).to_string(), |u| u.text().to_string()),
        SyntaxKind::TypeExpr => child_of_kind(node, SyntaxKind::TypePath)
            .map_or_else(|| slice_node(node, src).to_string(), |tp| extract_type_name(tp, src)),
        SyntaxKind::TupleType if !node.child_nodes().any(|c| c.kind().is_type()) => {
            String::from("Unit")
        }
        _ => slice_node(node, src).to_string(),
    }
}

fn parse_int_literal(raw: &str) -> Option<i64> {
    let cleaned: String = raw.chars().filter(|&c| c != '_').collect();
    for &(prefix, radix) in INT_RADIX_PREFIXES {
        if let Some(rest) = cleaned.strip_prefix(prefix) {
            return u64::from_str_radix(rest, radix).ok().map(|v| v as i64);
        }
    }
    cleaned.parse::<i64>().ok().or_else(|| cleaned.parse::<u64>().ok().map(|v| v as i64))
}

fn parse_unit_literal_int(raw: &str) -> Option<i64> {
    let digits: String = raw.chars().take_while(|c| c.is_ascii_digit() || *c == '_')
        .filter(|&c| c != '_').collect();
    (!digits.is_empty()).then(|| digits.parse::<i64>().ok()).flatten()
}

fn extract_wire_tag(node: &CstNode) -> Option<u32> {
    let lit = first_direct_token(child_of_kind(node, SyntaxKind::WireTag)?, SyntaxKind::IntLit)?;
    u32::try_from(parse_int_literal(lit.text())?).ok()
}

fn synthesize_record_wire_tags(
    record_body: &CstNode,
) -> Result<(usize, BTreeMap<String, u32>), ReprSynthError> {
    let mut field_specs = Vec::new();
    let mut tombstones: BTreeMap<String, u32> = BTreeMap::new();
    for (idx, child) in record_body.child_nodes().enumerate() {
        match child.kind() {
            SyntaxKind::FieldDecl => {
                let name = first_lower_ident_token(child)
                    .map_or_else(|| format!("_f{idx}"), |t| t.text().to_string());
                field_specs.push(WireFieldSpec::new(name, extract_wire_tag(child)));
            }
            SyntaxKind::FieldTombstone => {
                if let Some(tag) = extract_wire_tag(child) {
                    tombstones.insert(format!("__tombstone_{idx}"), tag);
                }
            }
            _ => {}
        }
    }
    let prior_lock = (!tombstones.is_empty()).then_some(&tombstones);
    let tags = synthesize_wire_tags(&field_specs, prior_lock)?;
    Ok((field_specs.len(), tags))
}

// ---------------------------------------------------------------------------
// Module-Level Lowerer
// ---------------------------------------------------------------------------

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
        Self {
            src,
            module,
            diagnostics: Vec::new(),
            type_by_name: BUILTIN_TYPES.iter().map(|&(n, t)| (String::from(n), t)).collect(),
            effect_by_name: HashMap::new(),
            fn_by_name: HashMap::new(),
            next_type_id: 6,
            next_fn_def_id: 1,
        }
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

    fn intern_named_type(
        &mut self,
        name: &str,
        is_copy: bool,
        is_secret: bool,
        field_count: u32,
        size_bytes: u32,
        align_bytes: u32,
    ) -> TypeId {
        if let Some(&existing) = self.type_by_name.get(name) {
            return existing;
        }
        let id = TypeId(self.next_type_id);
        self.next_type_id = self.next_type_id.saturating_add(1);
        self.module.types.push(IrTypeInfo {
            id,
            name: name.to_string(),
            is_copy,
            is_linear: false,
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
        self.intern_named_type(&name, false, name == "Secret", 0, 8, 8)
    }

    fn register_fn_sig(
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

    fn resolve_or_register_intrinsic(&mut self, name: &str) -> Option<(u64, TypeId)> {
        let intr = BuiltinIntrinsic::from_name(name)?;
        let sym = intr.symbol_name();
        if let Some(&existing) = self.fn_by_name.get(sym) {
            return Some(existing);
        }
        let (param_types, ret_type, zone, unwind_tier) = match intr {
            BuiltinIntrinsic::PrintI64 => (vec![TY_I64], TY_UNIT, ZoneTag::ZoneB, UnwindTier::NoUnwind),
            BuiltinIntrinsic::WriteStdout => (vec![TY_STR], TY_UNIT, ZoneTag::ZoneB, UnwindTier::NoUnwind),
            BuiltinIntrinsic::Trap => (Vec::new(), TY_UNIT, ZoneTag::ZoneA, UnwindTier::BoundedAbort),
        };
        let id = self.register_fn_sig(sym.to_string(), param_types, ret_type, zone, Vec::new(), unwind_tier);
        Some((id, ret_type))
    }

    fn lower_root(&mut self, root: &'a CstNode) {
        let mut pending_fns = Vec::new();
        for item in root.child_nodes() {
            match item.kind() {
                SyntaxKind::TypeDecl => self.register_type_decl(item),
                SyntaxKind::UnitDecl => {
                    if let Some(tok) = first_direct_token(item, SyntaxKind::UpperIdent) {
                        self.intern_named_type(tok.text(), true, false, 1, 8, 8);
                    }
                }
                SyntaxKind::PortDecl => {
                    if let Some(tok) = first_direct_token(item, SyntaxKind::UpperIdent) {
                        let name = tok.text();
                        let _ = self.intern_effect(name);
                        let methods = u32::try_from(children_of_kind(item, SyntaxKind::PortMember).count()).unwrap_or(u32::MAX);
                        let ty_id = self.intern_named_type(name, false, false, methods, 8, 8);
                        self.module.port_type_ids.insert(ty_id.raw());
                    }
                }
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
        for pending in pending_fns {
            let arena = self.lower_fn_body(&pending);
            self.module.functions.push(arena);
        }
    }

    fn register_type_decl(&mut self, node: &CstNode) {
        let Some(name) = first_direct_token(node, SyntaxKind::UpperIdent).map(CstToken::text) else {
            return;
        };
        if let Some(record_body) = child_of_kind(node, SyntaxKind::RecordBody) {
            let count = match synthesize_record_wire_tags(record_body) {
                Ok((count, _tags)) => count,
                Err(err) => {
                    self.diagnostics.push(Diagnostic::new(
                        DiagCode::ETypAmbiguous,
                        to_debug_span(record_body.text_range()),
                        format!("record `{name}` wire-tag synthesis failed: {err}"),
                    ));
                    children_of_kind(record_body, SyntaxKind::FieldDecl).count()
                }
            };
            let mut fields = Vec::new();
            for field in children_of_kind(record_body, SyntaxKind::FieldDecl) {
                let fname = first_lower_ident_token(field)
                    .map_or_else(|| format!("field_{}", fields.len()), |t| t.text().to_string());
                let fty = field.child_nodes().find(|c| c.kind().is_type())
                    .map_or(TY_I64, |t| self.resolve_type_node(t));
                fields.push((fname, fty));
            }
            let fc = u32::try_from(count).unwrap_or(u32::MAX);
            let ty_id = self.intern_named_type(name, true, false, fc, fc.saturating_mul(8), 8);
            if !fields.is_empty() {
                self.module.type_fields.insert(ty_id.raw(), fields);
            }
        } else if let Some(sum_body) = child_of_kind(node, SyntaxKind::SumBody) {
            let variants: Vec<&CstNode> = children_of_kind(sum_body, SyntaxKind::VariantDecl).collect();
            let vc = u32::try_from(variants.len()).unwrap_or(u32::MAX);
            let has_payload = variants.iter().any(|v| {
                v.child_nodes().any(|c| c.kind().is_type() || c.kind() == SyntaxKind::RecordBody)
            });
            let (sz, al) = if has_payload { (16, 8) } else { (4, 4) };
            self.intern_named_type(name, !has_payload, false, vc, sz, al);
        } else if let Some(alias_ty) = node.child_nodes().find(|c| c.kind().is_type()) {
            let target_id = self.resolve_type_node(alias_ty);
            self.type_by_name.insert(name.to_string(), target_id);
        } else {
            self.intern_named_type(name, false, false, 0, 8, 8);
        }
    }

    fn record_contract(&mut self, node: &CstNode, enclosing_fn: Option<&str>) {
        let Some(&(_, kind)) = CONTRACT_KINDS.iter().find(|&&(k, _)| k == node.kind()) else {
            return;
        };
        let name = first_lower_ident_token(node)
            .map(|t| t.text().to_string())
            .or_else(|| enclosing_fn.map(str::to_string));
        let expr_src =
            first_expr_child(node).map_or_else(String::new, |e| slice_node(e, self.src).to_string());
        self.module.contracts.push(ContractDef { kind: kind.to_string(), name, expr_src });
    }

    fn register_fn_decl(&mut self, node: &'a CstNode) -> Option<PendingFn<'a>> {
        let name = first_lower_ident_token(node)?.text().to_string();
        let mut params = Vec::new();
        let mut param_types = Vec::new();
        if let Some(param_list) = child_of_kind(node, SyntaxKind::ParamList) {
            for param in children_of_kind(param_list, SyntaxKind::Param) {
                let pname = first_lower_ident_token(param)
                    .map_or_else(|| format!("_p{}", params.len()), |t| t.text().to_string());
                let pty = param.child_nodes().find(|c| c.kind().is_type())
                    .map_or(TY_I64, |t| self.resolve_type_node(t));
                params.push((pname, pty));
                param_types.push(pty);
            }
        }

        let ret_type = node.child_nodes().find(|c| c.kind().is_type())
            .map_or(TY_UNIT, |t| self.resolve_type_node(t));

        let mut declared_effects = Vec::new();
        if let Some(eff_clause) = child_of_kind(node, SyntaxKind::EffectClause) {
            for tp in children_of_kind(eff_clause, SyntaxKind::TypePath) {
                let eff_name = extract_type_name(tp, self.src);
                if !eff_name.is_empty() {
                    declared_effects.push(self.intern_effect(&eff_name));
                }
            }
        }

        let zone = if declared_effects.is_empty() { ZoneTag::ZoneA } else { ZoneTag::ZoneB };
        let param_names: Vec<String> = params.iter().map(|(pname, _)| pname.clone()).collect();
        let fn_def_id = self.register_fn_sig(
            name.clone(), param_types, ret_type, zone, declared_effects, UnwindTier::NoUnwind,
        );
        self.module.fn_param_names.insert(fn_def_id, param_names);
        if name == "main" && self.module.entry_fn_id.is_none() {
            self.module.entry_fn_id = Some(fn_def_id);
        }
        Some(PendingFn { fn_def_id, name, params, ret_type, zone, node })
    }

    fn lower_fn_body(&mut self, pending: &PendingFn<'_>) -> UpqFunctionArena {
        let mut assigned_vars = HashSet::new();
        collect_assigned_vars(pending.node, &mut assigned_vars);

        let mut fn_lower = FnLowerer::new(self, pending.name.as_str(), pending.zone, assigned_vars);
        let entry = fn_lower.cfg.new_block();
        fn_lower.cfg.switch_to_block(entry);

        let fn_span = to_debug_span(pending.node.text_range());
        for (idx, (pname, pty)) in pending.params.iter().enumerate() {
            let p_idx = u32::try_from(idx).unwrap_or(u32::MAX);
            let node_id = fn_lower.emit_pure(OpCode::Param, [p_idx, 0, 0], *pty, fn_span);
            fn_lower.bind_local(pname.clone(), node_id, *pty, fn_span);
        }

        let (ret_val, _) = match first_expr_child(pending.node) {
            Some(body) => fn_lower.lower_expr(body),
            None => (fn_lower.emit_const_unit(fn_span), TY_UNIT),
        };
        if !fn_lower.is_current_terminated() {
            let ret_operand = if pending.ret_type == TY_UNIT && ret_val.is_none() {
                fn_lower.emit_const_unit(fn_span)
            } else {
                ret_val
            };
            fn_lower.emit_return(ret_operand, fn_span);
        }

        let raw_local_names = fn_lower.local_names;
        let (mut arena, node_map) = fn_lower.cfg.finish_with_node_map(pending.fn_def_id, 1);
        remap_arena_node_ids(&mut arena, &node_map);
        if !raw_local_names.is_empty() {
            let mut remapped = BTreeMap::new();
            for (raw_id, name) in raw_local_names {
                let final_id = remap_node_raw(raw_id, &node_map);
                remapped.entry(final_id).or_insert(name);
            }
            self.module.fn_local_names.insert(pending.fn_def_id, remapped);
        }
        arena
    }
}

// ---------------------------------------------------------------------------
// Per-Function CST-to-CFG Lowerer
// ---------------------------------------------------------------------------

/// Variable storage inside a lowered function scope.
#[derive(Debug, Clone, Copy)]
enum VarBinding {
    Value(NodeId, TypeId),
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
    local_names: BTreeMap<u32, String>,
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
            local_names: BTreeMap::new(),
        }
    }

    fn is_current_terminated(&self) -> bool {
        self.cfg.current_block().is_some_and(|b| self.cfg.is_block_terminated(b))
    }

    fn define_var(&mut self, name: String, binding: VarBinding) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, binding);
        }
    }

    fn bind_local(&mut self, name: String, init_val: NodeId, ty: TypeId, span: DebugSpan) {
        if init_val.is_some() {
            self.local_names.entry(init_val.raw()).or_insert_with(|| name.clone());
        }
        if self.assigned_vars.contains(&name) {
            let slot = self.alloc_stack_slot(ty, span);
            self.emit_store(slot, init_val, span);
            self.define_var(name, VarBinding::Slot(slot, ty));
        } else {
            self.define_var(name, VarBinding::Value(init_val, ty));
        }
    }

    fn alloc_stack_slot(&mut self, ty: TypeId, span: DebugSpan) -> NodeId {
        let slot_idx = self.next_slot_idx;
        self.next_slot_idx = self.next_slot_idx.saturating_add(1);
        self.emit_inline(OpCode::StackSlot, UnwindTier::NoUnwind, MultGrade::Unrestricted, NodeFlags::EMPTY, [slot_idx, 8, 8], ty, span)
    }

    fn update_var(&mut self, name: &str, new_val: NodeId, ty: TypeId, span: DebugSpan) -> bool {
        let mut target_slot = None;
        let mut found = false;
        for scope in self.scopes.iter_mut().rev() {
            if let Some(binding) = scope.get_mut(name) {
                found = true;
                match *binding {
                    VarBinding::Value(_, _) => *binding = VarBinding::Value(new_val, ty),
                    VarBinding::Slot(slot, _) => target_slot = Some(slot),
                }
                break;
            }
        }
        if let Some(slot) = target_slot {
            self.emit_store(slot, new_val, span);
        }
        found
    }

    // --- Compact IR Emitters ---

    #[allow(clippy::too_many_arguments)]
    fn emit_inline(
        &mut self,
        op: OpCode,
        unwind: UnwindTier,
        mult: MultGrade,
        flags: NodeFlags,
        args: [u32; 3],
        ty: TypeId,
        span: DebugSpan,
    ) -> NodeId {
        let meta = NodeMeta::pack(self.zone, unwind, mult, OperandEnc::Inline3);
        self.cfg.emit(UpqNode::new(op, meta, flags, args[0], args[1], args[2]), ty, span)
    }

    fn emit_pure(&mut self, op: OpCode, args: [u32; 3], ty: TypeId, span: DebugSpan) -> NodeId {
        self.emit_inline(op, UnwindTier::NoUnwind, MultGrade::Unrestricted, FLAGS_PURE, args, ty, span)
    }

    fn emit_ext(&mut self, op: OpCode, flags: NodeFlags, args: [u32; 3], ty: TypeId, span: DebugSpan) -> NodeId {
        let meta = NodeMeta::pack(self.zone, UnwindTier::NoUnwind, MultGrade::Unrestricted, OperandEnc::ExtSlice);
        self.cfg.emit(UpqNode::new(op, meta, flags, args[0], args[1], args[2]), ty, span)
    }

    fn emit_ext_agg(&mut self, op: OpCode, elems: &[u32], ty: TypeId, span: DebugSpan) -> (NodeId, TypeId) {
        let (off, len) = self.cfg.push_ext_operands(elems);
        (self.emit_ext(op, FLAGS_PURE, [off, len, 0], ty, span), ty)
    }

    fn emit_load(&mut self, slot: NodeId, ty: TypeId, span: DebugSpan) -> NodeId {
        self.emit_inline(OpCode::Load, UnwindTier::NoUnwind, MultGrade::Unrestricted, NodeFlags::EMPTY, [slot.raw(), 0, 0], ty, span)
    }
    fn emit_store(&mut self, slot: NodeId, val: NodeId, span: DebugSpan) {
        self.emit_inline(OpCode::Store, UnwindTier::NoUnwind, MultGrade::Zero, FLAGS_PINNED, [slot.raw(), val.raw(), 0], TY_UNIT, span);
    }
    fn emit_slice_get(&mut self, base: NodeId, idx: NodeId, span: DebugSpan) -> NodeId {
        self.emit_inline(OpCode::SliceGet, UnwindTier::BoundedAbort, MultGrade::Unrestricted, NodeFlags::EMPTY, [base.raw(), idx.raw(), 0], TY_I64, span)
    }
    fn emit_imm64(&mut self, op: OpCode, bits: u64, ty: TypeId, span: DebugSpan) -> NodeId {
        let node = UpqNode::with_imm64(op, self.zone, UnwindTier::NoUnwind, MultGrade::Unrestricted, FLAGS_PURE, bits, 0);
        self.cfg.emit(node, ty, span)
    }
    fn emit_const_int(&mut self, value: i64, span: DebugSpan) -> NodeId { self.emit_imm64(OpCode::ConstInt, value as u64, TY_I64, span) }
    fn emit_const_float(&mut self, value: f64, span: DebugSpan) -> NodeId { self.emit_imm64(OpCode::ConstFloat, value.to_bits(), TY_F64, span) }
    fn emit_const_bool(&mut self, value: bool, span: DebugSpan) -> NodeId { self.emit_pure(OpCode::ConstBool, [u32::from(value), 0, 0], TY_BOOL, span) }
    fn emit_const_unit(&mut self, span: DebugSpan) -> NodeId { self.emit_pure(OpCode::ConstUnit, [0, 0, 0], TY_UNIT, span) }

    fn emit_term(&mut self, op: OpCode, args: [u32; 3], span: DebugSpan) -> Option<BlockId> {
        let cur = self.cfg.current_block()?;
        if self.cfg.is_block_terminated(cur) {
            return None;
        }
        self.emit_inline(op, UnwindTier::NoUnwind, MultGrade::Zero, FLAGS_TERM, args, TY_UNIT, span);
        Some(cur)
    }
    fn emit_jump(&mut self, target: BlockId, span: DebugSpan) {
        if let Some(cur) = self.emit_term(OpCode::Jump, [target.raw(), 0, 0], span) {
            self.cfg.add_edge(cur, target);
        }
    }
    fn emit_branch(&mut self, cond: NodeId, then_blk: BlockId, else_blk: BlockId, span: DebugSpan) {
        if let Some(cur) = self.emit_term(OpCode::Branch, [cond.raw(), then_blk.raw(), else_blk.raw()], span) {
            self.cfg.add_edge(cur, then_blk);
            self.cfg.add_edge(cur, else_blk);
        }
    }
    fn emit_return(&mut self, val: NodeId, span: DebugSpan) {
        let _ = self.emit_term(OpCode::Return, [val.raw(), 0, 0], span);
    }

    fn emit_phi(&mut self, incoming: &[(BlockId, NodeId)], ty: TypeId, span: DebugSpan) -> NodeId {
        let mut raw = Vec::with_capacity(incoming.len().saturating_mul(2));
        for &(blk, val) in incoming {
            raw.push(blk.raw());
            raw.push(val.raw());
        }
        let (off, len) = self.cfg.push_ext_operands(&raw);
        self.emit_ext(OpCode::Phi, FLAGS_PURE, [off, len, 0], ty, span)
    }

    fn emit_bool_not(&mut self, operand: NodeId, span: DebugSpan) -> NodeId {
        let f_const = self.emit_const_bool(false, span);
        self.emit_pure(OpCode::ICmp, [operand.raw(), f_const.raw(), CmpPred::Eq.as_u32()], TY_BOOL, span)
    }

    // --- Statements & Blocks ---

    fn lower_block(&mut self, block: &CstNode) -> (NodeId, TypeId) {
        self.scopes.push(HashMap::new());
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
                    self.module_lowerer.record_contract(item, Some(enclosing.as_str()));
                    if let Some(expr) = first_expr_child(item) {
                        let (mut cond, _) = self.lower_expr(expr);
                        let cspan = to_debug_span(item.text_range());
                        if item.kind() == SyntaxKind::NeverDecl {
                            cond = self.emit_bool_not(cond, cspan);
                        }
                        self.emit_inline(OpCode::Assert, UnwindTier::BoundedAbort, MultGrade::Zero, FLAGS_PINNED, [cond.raw(), 0, 0], TY_UNIT, cspan);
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

        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
        match last_val {
            Some(v) => v,
            None if self.is_current_terminated() => (NodeId::NONE, TY_UNIT),
            None => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    fn lower_local_bind(&mut self, stmt: &CstNode) {
        let span = to_debug_span(stmt.text_range());
        let annot_ty = stmt.child_nodes().find(|c| c.kind().is_type())
            .map(|t| self.module_lowerer.resolve_type_node(t));
        let Some(rhs_node) = first_expr_child(stmt) else {
            return;
        };
        let (val_id, inferred_ty) = self.lower_expr(rhs_node);
        if let Some(ident) = ident_pat_name(stmt) {
            self.bind_local(ident.to_string(), val_id, annot_ty.unwrap_or(inferred_ty), span);
        }
    }

    // --- Expressions ---

    fn lower_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        match node.kind() {
            SyntaxKind::Block => self.lower_block(node),
            SyntaxKind::LiteralExpr => self.lower_literal(node),
            SyntaxKind::PathExpr => self.lower_path(node),
            SyntaxKind::ParenExpr => if let Some(e) = first_expr_child(node) { self.lower_expr(e) } else { (self.emit_const_unit(span), TY_UNIT) },
            SyntaxKind::WithinExpr => if let Some(b) = child_of_kind(node, SyntaxKind::Block) { self.lower_block(b) } else { (self.emit_const_unit(span), TY_UNIT) },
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
            SyntaxKind::DecideExpr => (
                self.emit_inline(OpCode::Trap, UnwindTier::BoundedAbort, MultGrade::Zero, FLAGS_TERM, [0, 0, 0], TY_UNIT, span),
                TY_UNIT,
            ),
            _ => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    fn lower_literal(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let Some(tok) = direct_tokens(node).next() else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        match tok.kind() {
            SyntaxKind::IntLit => (self.emit_const_int(parse_int_literal(tok.text()).unwrap_or(0), span), TY_I64),
            SyntaxKind::KwTrue => (self.emit_const_bool(true, span), TY_BOOL),
            SyntaxKind::KwFalse => (self.emit_const_bool(false, span), TY_BOOL),
            SyntaxKind::DecLit => {
                let cleaned: String = tok.text().chars().filter(|&c| c != '_').collect();
                (self.emit_const_float(cleaned.parse::<f64>().unwrap_or(0.0), span), TY_F64)
            }
            SyntaxKind::UnitLit => (self.emit_const_int(parse_unit_literal_int(tok.text()).unwrap_or(0), span), TY_I64),
            SyntaxKind::StringLit => {
                let r = tok.text_range();
                (self.emit_pure(OpCode::ConstSym, [r.start, r.len(), 0], TY_STR, span), TY_STR)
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
        if let Some(binding) = self.scopes.iter().rev().find_map(|s| s.get(name).copied()) {
            return match binding {
                VarBinding::Value(id, ty) => (id, ty),
                VarBinding::Slot(slot, ty) => (self.emit_load(slot, ty, span), ty),
            };
        }
        // Uppercase type/unit constructors used as bare expressions evaluate to tag 0.
        if tok.kind() == SyntaxKind::UpperIdent {
            let ty = self.module_lowerer.type_by_name.get(name).copied().unwrap_or(TY_I64);
            return (self.emit_const_int(0, span), ty);
        }
        self.module_lowerer.diagnostics.push(Diagnostic::new(
            DiagCode::ETypAmbiguous,
            span,
            format!("unresolved identifier `{name}` in `{}`", self.fn_name),
        ));
        (self.emit_const_int(0, span), TY_I64)
    }

    fn lower_tuple_or_array(&mut self, node: &CstNode, is_tuple: bool) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let elems: Vec<u32> = expr_children(node).map(|c| self.lower_expr(c).0.raw()).collect();
        if is_tuple && elems.is_empty() {
            return (self.emit_const_unit(span), TY_UNIT);
        }
        let (op, ty) = if is_tuple { (OpCode::TupleNew, TY_UNIT) } else { (OpCode::ArrayNew, TY_I64) };
        self.emit_ext_agg(op, &elems, ty, span)
    }

    fn lower_struct_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let struct_name = first_direct_token(node, SyntaxKind::UpperIdent)
            .map(|t| t.text().to_string())
            .or_else(|| node.child_nodes().find_map(|c| first_direct_token(c, SyntaxKind::UpperIdent).map(|t| t.text().to_string())));
        let struct_ty = struct_name
            .as_deref()
            .and_then(|n| self.module_lowerer.type_by_name.get(n).copied())
            .unwrap_or(TY_UNIT);
        let mut named_vals: Vec<(Option<String>, u32)> = Vec::new();
        for finit in children_of_kind(node, SyntaxKind::StructFieldInit) {
            if let Some(expr) = first_expr_child(finit) {
                let fname = first_lower_ident_token(finit).map(|t| t.text().to_string());
                let val = self.lower_expr(expr).0.raw();
                named_vals.push((fname, val));
            }
        }
        let field_vals: Vec<u32> = if let Some(decl_fields) = self.module_lowerer.module.fields_of(struct_ty) {
            let decl_names: Vec<String> = decl_fields.iter().map(|(n, _)| n.clone()).collect();
            decl_names.iter().enumerate().map(|(idx, dname)| {
                named_vals.iter()
                    .find(|(n, _)| n.as_deref() == Some(dname.as_str()))
                    .or_else(|| named_vals.get(idx))
                    .map_or(NodeId::NONE.raw(), |&(_, v)| v)
            }).collect()
        } else {
            named_vals.into_iter().map(|(_, v)| v).collect()
        };
        self.emit_ext_agg(OpCode::StructNew, &field_vals, struct_ty, span)
    }

    fn lower_unary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let op_kind = direct_tokens(node).next().map(CstToken::kind);
        let Some(operand_node) = first_expr_child(node) else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let (operand, ty) = self.lower_expr(operand_node);
        match op_kind {
            Some(SyntaxKind::Minus) => {
                let op = if ty == TY_F64 { OpCode::FNeg } else { OpCode::INeg };
                (self.emit_pure(op, [operand.raw(), 0, 0], ty, span), ty)
            }
            Some(SyntaxKind::Bang) => (self.emit_bool_not(operand, span), TY_BOOL),
            Some(SyntaxKind::Tilde) => (self.emit_pure(OpCode::BitNot, [operand.raw(), 0, 0], ty, span), ty),
            _ => (operand, ty),
        }
    }

    fn lower_binary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut exprs = expr_children(node);
        let Some(lhs_node) = exprs.next() else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let Some(rhs_node) = exprs.next() else {
            return self.lower_expr(lhs_node);
        };
        let op_kind = direct_tokens(node).next().map(CstToken::kind);

        // Short-circuiting logical `&&` and `||`.
        if matches!(op_kind, Some(SyntaxKind::AmpAmp | SyntaxKind::PipePipe)) {
            return self.lower_short_circuit_logic(lhs_node, rhs_node, op_kind == Some(SyntaxKind::AmpAmp), span);
        }

        let (lhs, lhs_ty) = self.lower_expr(lhs_node);
        let (rhs, _) = self.lower_expr(rhs_node);
        let Some(kind) = op_kind else {
            return (lhs, lhs_ty);
        };

        if let Some(&(_, s_op, u_op, f_op, unwind, flags)) = BINOP_TABLE.iter().find(|&&(k, ..)| k == kind) {
            let (op, ty) = if lhs_ty == TY_F64 {
                f_op.map_or((s_op, lhs_ty), |f| (f, TY_F64))
            } else if lhs_ty == TY_U64 {
                (u_op, TY_U64)
            } else {
                (s_op, lhs_ty)
            };
            let id = self.emit_inline(op, unwind, MultGrade::Unrestricted, flags, [lhs.raw(), rhs.raw(), 0], ty, span);
            return (id, ty);
        }

        if let Some(&(_, s_pred, u_pred)) = CMP_TABLE.iter().find(|&&(k, _, _)| k == kind) {
            let pred = if lhs_ty == TY_U64 { u_pred } else { s_pred };
            let op = if lhs_ty == TY_F64 { OpCode::FCmp } else { OpCode::ICmp };
            return (self.emit_pure(op, [lhs.raw(), rhs.raw(), pred.as_u32()], TY_BOOL, span), TY_BOOL);
        }

        match kind {
            SyntaxKind::FatImplies => {
                let not_lhs = self.emit_bool_not(lhs, span);
                (self.emit_pure(OpCode::BitOr, [not_lhs.raw(), rhs.raw(), 0], TY_BOOL, span), TY_BOOL)
            }
            SyntaxKind::FatIff => (
                self.emit_pure(OpCode::ICmp, [lhs.raw(), rhs.raw(), CmpPred::Eq.as_u32()], TY_BOOL, span),
                TY_BOOL,
            ),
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

        let (rhs_blk, merge_blk) = (self.cfg.new_block(), self.cfg.new_block());
        let (then_blk, else_blk) = if is_and { (rhs_blk, merge_blk) } else { (merge_blk, rhs_blk) };
        self.emit_branch(lhs_val, then_blk, else_blk, span);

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
        let mut exprs = expr_children(node);
        let (Some(lhs_node), Some(rhs_node)) = (exprs.next(), exprs.next()) else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let op_kind = direct_tokens(node).next().map(CstToken::kind);
        let (rhs_val, rhs_ty) = self.lower_expr(rhs_node);

        let new_val = match op_kind.and_then(|k| COMPOUND_ASSIGN_TABLE.iter().find(|&&(tk, _)| tk == k)) {
            Some(&(_, op)) => {
                let (cur, _) = self.lower_expr(lhs_node);
                self.emit_pure(op, [cur.raw(), rhs_val.raw(), 0], rhs_ty, span)
            }
            None => rhs_val,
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
        let mut exprs = expr_children(node);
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
        let callee_node = first_expr_child(node);
        let mut args: Vec<NodeId> = piped_first_arg.into_iter().collect();
        if let Some(list) = child_of_kind(node, SyntaxKind::ArgList) {
            for expr in children_of_kind(list, SyntaxKind::Arg).filter_map(first_expr_child) {
                args.push(self.lower_expr(expr).0);
            }
        }
        let src = self.module_lowerer.src;
        self.emit_named_call(callee_node.map_or("", |c| slice_node(c, src)), &args, span)
    }

    fn emit_named_call(&mut self, callee_name: &str, args: &[NodeId], span: DebugSpan) -> (NodeId, TypeId) {
        let resolved = self
            .module_lowerer
            .fn_by_name
            .get(callee_name)
            .copied()
            .or_else(|| self.module_lowerer.resolve_or_register_intrinsic(callee_name));

        let (callee_id, ret_ty) = resolved.unwrap_or_else(|| {
            self.module_lowerer.diagnostics.push(Diagnostic::new(
                DiagCode::ETypAmbiguous,
                span,
                format!("unresolved call target `{callee_name}` in `{}`", self.fn_name),
            ));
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
        let (ext_off, ext_len) = if raw_args.is_empty() { (0, 0) } else { self.cfg.push_ext_operands(&raw_args) };
        let id = self.emit_ext(
            OpCode::Call,
            FLAGS_PINNED,
            [u32::try_from(callee_id).unwrap_or(u32::MAX), ext_off, ext_len],
            ret_ty,
            span,
        );
        (id, ret_ty)
    }

    fn lower_branch_arm(
        &mut self,
        blk: BlockId,
        merge_blk: BlockId,
        arm: Option<&CstNode>,
        span: DebugSpan,
        incoming: &mut Vec<(BlockId, NodeId, TypeId)>,
    ) {
        self.cfg.switch_to_block(blk);
        let (val, ty) = if let Some(n) = arm { self.lower_expr(n) } else { (self.emit_const_unit(span), TY_UNIT) };
        let end = self.cfg.current_block().unwrap_or(blk);
        if !self.cfg.is_block_terminated(end) {
            self.emit_jump(merge_blk, span);
            incoming.push((end, val, ty));
        }
    }

    fn lower_when(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut children = node.child_nodes();
        let (Some(cond_node), Some(then_node)) = (children.next(), children.next()) else {
            return (self.emit_const_unit(span), TY_UNIT);
        };
        let else_arm = children.find(|c| c.kind() == SyntaxKind::ElseClause).and_then(|ec| {
            ec.child_nodes().find(|c| matches!(c.kind(), SyntaxKind::Block | SyntaxKind::WhenExpr))
        });

        let (cond_val, _) = self.lower_expr(cond_node);
        let (then_blk, else_blk, merge_blk) =
            (self.cfg.new_block(), self.cfg.new_block(), self.cfg.new_block());
        self.emit_branch(cond_val, then_blk, else_blk, span);

        let mut incoming = Vec::new();
        self.lower_branch_arm(then_blk, merge_blk, Some(then_node), span, &mut incoming);
        self.lower_branch_arm(else_blk, merge_blk, else_arm, span, &mut incoming);

        self.cfg.switch_to_block(merge_blk);
        match incoming.as_slice() {
            [] => (
                self.emit_inline(OpCode::Unreachable, UnwindTier::NoUnwind, MultGrade::Zero, FLAGS_TERM, [0, 0, 0], TY_UNIT, span),
                TY_UNIT,
            ),
            [(_, val, ty)] => (*val, *ty),
            _ => {
                let res_ty = incoming.iter().find_map(|&(_, _, t)| (t != TY_UNIT).then_some(t)).unwrap_or(TY_UNIT);
                let pairs: Vec<(BlockId, NodeId)> = incoming.iter().map(|&(b, v, _)| (b, v)).collect();
                (self.emit_phi(&pairs, res_ty, span), res_ty)
            }
        }
    }

    fn lower_for(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let iter_node = node.child_nodes().find(|c| c.kind().is_expr());
        let body_node = child_of_kind(node, SyntaxKind::Block);

        let (start_val, end_val, inclusive, slice_base) = match iter_node {
            Some(iter) if iter.kind() == SyntaxKind::RangeExpr => {
                let mut bounds = expr_children(iter);
                let s = if let Some(e) = bounds.next() { self.lower_expr(e).0 } else { self.emit_const_int(0, span) };
                let e = if let Some(e) = bounds.next() { self.lower_expr(e).0 } else { self.emit_const_int(0, span) };
                (s, e, first_direct_token(iter, SyntaxKind::DotDotEq).is_some(), None)
            }
            Some(iter) => {
                let (base_id, _) = self.lower_expr(iter);
                let s = self.emit_const_int(0, span);
                let len = self.emit_pure(OpCode::SliceLen, [base_id.raw(), 0, 0], TY_I64, span);
                (s, len, false, Some(base_id))
            }
            None => (self.emit_const_int(0, span), self.emit_const_int(0, span), false, None),
        };

        // Preheader: allocate and initialize induction-variable stack slot.
        let slot = self.alloc_stack_slot(TY_I64, span);
        self.emit_store(slot, start_val, span);

        let (header_blk, body_blk, latch_blk, exit_blk) =
            (self.cfg.new_block(), self.cfg.new_block(), self.cfg.new_block(), self.cfg.new_block());
        self.emit_jump(header_blk, span);

        // Header: load induction variable and test bound.
        self.cfg.switch_to_block(header_blk);
        let idx_val = self.emit_load(slot, TY_I64, span);
        let pred = if inclusive { CmpPred::LeS } else { CmpPred::LtS };
        let cond = self.emit_pure(OpCode::ICmp, [idx_val.raw(), end_val.raw(), pred.as_u32()], TY_BOOL, span);
        self.emit_branch(cond, body_blk, exit_blk, span);

        // Body: bind loop variable and lower body block.
        self.cfg.switch_to_block(body_blk);
        self.scopes.push(HashMap::new());
        if let Some(ident) = ident_pat_name(node) {
            let elem_val = slice_base.map_or(idx_val, |base| self.emit_slice_get(base, idx_val, span));
            self.define_var(ident.to_string(), VarBinding::Value(elem_val, TY_I64));
        }

        self.loops.push(LoopContext { continue_block: latch_blk, break_block: exit_blk });
        if let Some(body) = body_node {
            let _ = self.lower_block(body);
        }
        self.loops.pop();
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
        if !self.is_current_terminated() {
            self.emit_jump(latch_blk, span);
        }

        // Latch: increment induction variable and jump back to header.
        self.cfg.switch_to_block(latch_blk);
        let cur_idx = self.emit_load(slot, TY_I64, span);
        let one = self.emit_const_int(1, span);
        let next_idx = self.emit_pure(OpCode::IAdd, [cur_idx.raw(), one.raw(), 0], TY_I64, span);
        self.emit_store(slot, next_idx, span);
        self.emit_jump(header_blk, span);

        self.cfg.switch_to_block(exit_blk);
        (self.emit_const_unit(span), TY_UNIT)
    }

    fn lower_loop_jump(&mut self, node: &CstNode, is_break: bool) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        if is_break && let Some(expr) = first_expr_child(node) {
            let _ = self.lower_expr(expr);
        }
        if let Some(ctx) = self.loops.last().copied() {
            self.emit_jump(if is_break { ctx.break_block } else { ctx.continue_block }, span);
        }
        (NodeId::NONE, TY_UNIT)
    }

    fn lower_field_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let Some(base_node) = first_expr_child(node) else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let (base, base_ty) = self.lower_expr(base_node);
        let field_tok = direct_tokens(node)
            .filter(|t| matches!(t.kind(), SyntaxKind::IntLit | SyntaxKind::UpperIdent) || is_lower_ident_token(t.kind()))
            .last()
            .map(CstToken::text);
        let (field_idx, field_ty) = if let Some(tok_str) = field_tok {
            if let Ok(idx) = tok_str.parse::<u32>() {
                let ty = self.module_lowerer.module.fields_of(base_ty)
                    .and_then(|fs| fs.get(idx as usize))
                    .map_or(TY_I64, |&(_, t)| t);
                (idx, ty)
            } else if let Some(fs) = self.module_lowerer.module.fields_of(base_ty)
                && let Some((pos, &(_, ty))) = fs.iter().enumerate().find(|(_, (n, _))| n == tok_str)
            {
                (u32::try_from(pos).unwrap_or(0), ty)
            } else {
                (0, TY_I64)
            }
        } else {
            (0, TY_I64)
        };
        (self.emit_pure(OpCode::StructProj, [base.raw(), field_idx, 0], field_ty, span), field_ty)
    }

    fn lower_index_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        let mut exprs = expr_children(node);
        let Some(base_node) = exprs.next() else {
            return (self.emit_const_int(0, span), TY_I64);
        };
        let Some(idx_node) = exprs.next() else {
            return self.lower_expr(base_node);
        };
        let (base, _) = self.lower_expr(base_node);
        let (idx, _) = self.lower_expr(idx_node);
        (self.emit_slice_get(base, idx, span), TY_I64)
    }

    fn lower_match_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        if let Some(scrutinee) = first_expr_child(node) {
            let _ = self.lower_expr(scrutinee);
        }
        for arm in children_of_kind(node, SyntaxKind::MatchArm) {
            if let Some(body) = expr_children(arm).last() {
                return self.lower_expr(body);
            }
        }
        (self.emit_const_unit(span), TY_UNIT)
    }
}

// ---------------------------------------------------------------------------
// Arena Operand Remapping
// ---------------------------------------------------------------------------

fn remap_node_raw(raw: u32, node_map: &[NodeId]) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    node_map.get(raw as usize).copied().filter(|id| id.is_some()).map_or(raw, NodeId::raw)
}

/// Remaps provisional [`NodeId`] operands inside `arena.nodes` and `arena.ext_operands`
/// to their finalized contiguous arena [`NodeId`]s after [`CfgBuilder::finish_with_node_map`].
fn remap_arena_node_ids(arena: &mut UpqFunctionArena, node_map: &[NodeId]) {
    if node_map.iter().enumerate().all(|(i, id)| id.raw() as usize == i) {
        return;
    }

    let mut ext_ranges: Vec<(u32, u32, bool)> = Vec::new();
    for node in &mut arena.nodes {
        let Some(op) = node.opcode() else {
            continue;
        };
        if REMAP_INLINE1_OPS.contains(&op) {
            node.a = remap_node_raw(node.a, node_map);
        } else if REMAP_INLINE2_OPS.contains(&op) {
            node.a = remap_node_raw(node.a, node_map);
            node.b = remap_node_raw(node.b, node_map);
        } else if op == OpCode::Select {
            node.a = remap_node_raw(node.a, node_map);
            node.b = remap_node_raw(node.b, node_map);
            node.c = remap_node_raw(node.c, node_map);
        } else if op == OpCode::Call && node.c > 0 {
            ext_ranges.push((node.b, node.c, false));
        } else if REMAP_EXT_AGG_OPS.contains(&op) && node.b > 0 {
            ext_ranges.push((node.a, node.b, false));
        } else if op == OpCode::Phi && node.b > 0 {
            ext_ranges.push((node.a, node.b, true));
        }
    }

    for (off, len, is_phi) in ext_ranges {
        let s = off as usize;
        if let Some(slice) = arena.ext_operands.get_mut(s..s.saturating_add(len as usize)) {
            if is_phi {
                for pair in slice.as_chunks_mut::<2>().0 {
                    pair[1] = remap_node_raw(pair[1], node_map);
                }
            } else {
                for slot in slice {
                    *slot = remap_node_raw(*slot, node_map);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseResult, parse};

    fn parse_lower_ok(name: &str, src: &str) -> (ParseResult, LowerResult) {
        let parsed = parse(src);
        assert!(parsed.is_ok(), "parse errors: {:?} {:?}", parsed.diagnostics, parsed.lex_errors);
        let lowered = lower_source_file(name, &parsed.cst, src);
        assert!(lowered.is_ok(), "lowering diagnostics: {:?}", lowered.diagnostics);
        (parsed, lowered)
    }

    fn has_op(arena: &UpqFunctionArena, op: OpCode) -> bool {
        arena.nodes.iter().any(|n| n.opcode() == Some(op))
    }

    #[test]
    fn lowers_multi_function_arithmetic_when_else_and_contracts() {
        let src = concat!(
            "type Point { x: Int, y: Int }\n",
            "type Status = {\n  | #1 Ok\n  | #2 Err(Int)\n}\n",
            "port Console {\n  fn write(v: Int)\n}\n",
            "always global_ok: 1 < 2\n",
            "fn clamp_pos(x: Int) -> Int {\n",
            "  keep non_neg: x >= -1000\n",
            "  never overflow_guard: x > 1000000\n",
            "  when x < 0 { -x } else when x == 0 { 1 } else { x * 2 + 1 }\n",
            "}\n",
            "fn add(a: Int, b: Int) -> Int = a + b\n",
            "fn main() -> Int {\n",
            "  bind v = add(clamp_pos(-5), 10)\n",
            "  bind flag = v > 10 && !false || false\n",
            "  bind res = when flag { v - 3 } else { 0 }\n",
            "  print_i64(res)\n  res\n}\n",
        );
        let (_, lowered) = parse_lower_ok("demo", src);
        let m = &lowered.module;
        assert_eq!(m.name, "demo");
        for (name, fc) in [("Point", 2), ("Status", 2)] {
            assert!(m.types.iter().any(|t| t.name == name && t.field_count == fc));
        }
        assert!(m.effect_names.iter().any(|e| e == "Console"));

        assert_eq!(m.contracts.len(), 3);
        assert_eq!(m.contracts[0].kind, "always");
        assert_eq!(m.contracts[0].name.as_deref(), Some("global_ok"));
        assert_eq!(m.contracts[1].kind, "keep");
        assert_eq!(m.contracts[2].kind, "never");

        assert_eq!(m.functions.len(), 3);
        assert!(m.find_sig_by_name("__gift_print_i64").is_some());
        assert!(m.entry_fn_id.is_some());
        for arena in &m.functions {
            assert!(arena.validate(), "fn_def_id={} failed validation", arena.fn_def_id);
        }

        let clamp_arena = m.find_fn_by_name("clamp_pos").expect("clamp_pos present");
        assert!(clamp_arena.block_count() >= 5);
        for op in [OpCode::Branch, OpCode::Phi, OpCode::Assert, OpCode::Return] {
            assert!(has_op(clamp_arena, op));
        }

        let add_arena = m.find_fn_by_name("add").expect("add present");
        assert!(has_op(add_arena, OpCode::IAdd) && has_op(add_arena, OpCode::Return));

        let main_arena = m.find_fn_by_name("main").expect("main present");
        let call_count = main_arena.nodes.iter().filter(|n| n.opcode() == Some(OpCode::Call)).count();
        assert_eq!(call_count, 3, "expected calls to clamp_pos, add, print_i64");
    }

    #[test]
    fn lowers_for_loop_and_is_resilient_on_partial_syntax() {
        let src = "fn sum_to(n: Int) -> Int {\n  bind acc = 0\n  for i in 0..n { acc += i }\n  acc\n}\n";
        let (_, lowered) = parse_lower_ok("loops", src);
        let arena = lowered.module.find_fn_by_name("sum_to").expect("sum_to");
        assert!(arena.validate() && arena.block_count() >= 5);
        for op in [OpCode::StackSlot, OpCode::Branch, OpCode::Jump] {
            assert!(has_op(arena, op));
        }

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
        let src = concat!(
            "type Ledger { from_bal: I64, to_bal: I64 }\n",
            "fn fib(n: I64) -> I64 { when n <= 1 { n } else { fib(n - 1) + fib(n - 2) } }\n",
            "fn transfer(ledger: Ledger, amount: I64) -> I64 { amount }\n",
        );
        let (_, lowered) = parse_lower_ok("param_names", src);
        let m = &lowered.module;

        let fib_id = m.find_sig_by_name("fib").expect("fib present").fn_def_id;
        assert_eq!(m.fn_param_names.get(&fib_id), Some(&vec![String::from("n")]));
        assert_eq!(m.param_name(fib_id, 0), Some("n"));
        assert_eq!(m.param_name(fib_id, 1), None);

        let transfer_id = m.find_sig_by_name("transfer").expect("transfer present").fn_def_id;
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
        let src = concat!(
            "type Point { x: I64, y: I64 }\n",
            "type Ledger { from_bal: I64, to_bal: I64 }\n",
            "type Mixed { #2 second: I64, first: I64, third: I64 }\n",
        );
        let (parsed, lowered) = parse_lower_ok("records", src);
        let m = &lowered.module;
        for (name, fields) in [("Point", 2), ("Ledger", 2), ("Mixed", 3)] {
            assert!(m.types.iter().any(|t| t.name == name && t.field_count == fields));
        }

        let bodies: Vec<&CstNode> = children_of_kind(&parsed.cst, SyntaxKind::TypeDecl)
            .filter_map(|td| child_of_kind(td, SyntaxKind::RecordBody))
            .collect();
        let expected: &[(&[(&str, u32)], usize)] = &[
            (&[("x", 1), ("y", 2)], 2),
            (&[("from_bal", 1), ("to_bal", 2)], 2),
            (&[("second", 2), ("first", 1), ("third", 3)], 3),
        ];
        for (body, &(pairs, exp_count)) in bodies.into_iter().zip(expected) {
            let (count, tags) = synthesize_record_wire_tags(body).expect("wire tags");
            assert_eq!(count, exp_count);
            for &(field, tag) in pairs {
                assert_eq!(tags.get(field), Some(&tag));
            }
        }
    }
}
