// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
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

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::diag::{DiagCode, Diagnostic};
use gift_ir::module::{
    BuiltinIntrinsic, CfgBuilder, CmpPred, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64,
    TY_I64, TY_STR, TY_U64, TY_UNIT, UpqModule,
};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, ProofObl, TypeId,
    UnwindTier, UpqFunctionArena, UpqNode, ZoneTag,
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
    ("Unit", TY_UNIT),
    ("Bool", TY_BOOL),
    ("bool", TY_BOOL),
    ("Int", TY_I64),
    ("I64", TY_I64),
    ("i64", TY_I64),
    ("ISize", TY_I64),
    ("U64", TY_U64),
    ("u64", TY_U64),
    ("USize", TY_U64),
    ("Float", TY_F64),
    ("F64", TY_F64),
    ("f64", TY_F64),
    ("Decimal", TY_F64),
    ("Str", TY_STR),
    ("str", TY_STR),
    ("String", TY_STR),
];

/// Extended fixed-width scalar descriptors `(canonical_name, lower_alias, size_bytes, align_bytes)`
/// interned on demand so multi-width scalars preserve distinct [`TypeId`]s and layouts rather than
/// collapsing to `I64` / `U64` / `F64`.
const SCALAR_EXT_SPECS: &[(&str, &str, u32, u32)] = &[
    ("I8", "i8", 1, 1),
    ("I16", "i16", 2, 2),
    ("I32", "i32", 4, 4),
    ("I128", "i128", 16, 16),
    ("U8", "u8", 1, 1),
    ("U16", "u16", 2, 2),
    ("U32", "u32", 4, 4),
    ("U128", "u128", 16, 16),
    ("F32", "f32", 4, 4),
];

const INT_RADIX_PREFIXES: &[(&str, u32)] = &[
    ("0x", 16),
    ("0X", 16),
    ("0b", 2),
    ("0B", 2),
    ("0o", 8),
    ("0O", 8),
];

const CONTRACT_KINDS: &[(SyntaxKind, &str)] = &[
    (SyntaxKind::AlwaysDecl, "always"),
    (SyntaxKind::KeepDecl, "keep"),
    (SyntaxKind::NeverDecl, "never"),
];

/// Unified binary & compound-assignment operator row:
/// `(bin_tok, assign_tok, signed_op, unsigned_op, float_op, unwind, flags)`.
type BinOpRow = (
    SyntaxKind,
    SyntaxKind,
    OpCode,
    OpCode,
    Option<OpCode>,
    UnwindTier,
    NodeFlags,
);

const BINOP_TABLE: &[BinOpRow] = &[
    (
        SyntaxKind::Plus,
        SyntaxKind::PlusEq,
        OpCode::IAdd,
        OpCode::IAdd,
        Some(OpCode::FAdd),
        UnwindTier::NoUnwind,
        FLAGS_PURE_COMM_ASSOC,
    ),
    (
        SyntaxKind::Minus,
        SyntaxKind::MinusEq,
        OpCode::ISub,
        OpCode::ISub,
        Some(OpCode::FSub),
        UnwindTier::NoUnwind,
        FLAGS_PURE,
    ),
    (
        SyntaxKind::Star,
        SyntaxKind::StarEq,
        OpCode::IMul,
        OpCode::IMul,
        Some(OpCode::FMul),
        UnwindTier::NoUnwind,
        FLAGS_PURE_COMM_ASSOC,
    ),
    (
        SyntaxKind::Slash,
        SyntaxKind::SlashEq,
        OpCode::IDivS,
        OpCode::IDivU,
        Some(OpCode::FDiv),
        UnwindTier::BoundedAbort,
        NodeFlags::EMPTY,
    ),
    (
        SyntaxKind::Percent,
        SyntaxKind::PercentEq,
        OpCode::IRemS,
        OpCode::IRemU,
        Some(OpCode::FRem),
        UnwindTier::BoundedAbort,
        NodeFlags::EMPTY,
    ),
    (
        SyntaxKind::Amp,
        SyntaxKind::AmpEq,
        OpCode::BitAnd,
        OpCode::BitAnd,
        None,
        UnwindTier::NoUnwind,
        FLAGS_PURE_COMM,
    ),
    (
        SyntaxKind::Pipe,
        SyntaxKind::PipeEq,
        OpCode::BitOr,
        OpCode::BitOr,
        None,
        UnwindTier::NoUnwind,
        FLAGS_PURE_COMM,
    ),
    (
        SyntaxKind::Caret,
        SyntaxKind::CaretEq,
        OpCode::BitXor,
        OpCode::BitXor,
        None,
        UnwindTier::NoUnwind,
        FLAGS_PURE_COMM,
    ),
    (
        SyntaxKind::Shl,
        SyntaxKind::ShlEq,
        OpCode::Shl,
        OpCode::Shl,
        None,
        UnwindTier::NoUnwind,
        FLAGS_PURE,
    ),
    (
        SyntaxKind::Shr,
        SyntaxKind::ShrEq,
        OpCode::ShrS,
        OpCode::ShrU,
        None,
        UnwindTier::NoUnwind,
        FLAGS_PURE,
    ),
];

const CMP_TABLE: &[(SyntaxKind, CmpPred, CmpPred)] = &[
    (SyntaxKind::EqEq, CmpPred::Eq, CmpPred::Eq),
    (SyntaxKind::BangEq, CmpPred::Ne, CmpPred::Ne),
    (SyntaxKind::Lt, CmpPred::LtS, CmpPred::LtU),
    (SyntaxKind::LtEq, CmpPred::LeS, CmpPred::LeU),
    (SyntaxKind::Gt, CmpPred::GtS, CmpPred::GtU),
    (SyntaxKind::GtEq, CmpPred::GeS, CmpPred::GeU),
];

const REMAP_INLINE1_OPS: &[OpCode] = &[
    OpCode::Branch,
    OpCode::Return,
    OpCode::INeg,
    OpCode::FNeg,
    OpCode::BitNot,
    OpCode::Assert,
    OpCode::Assume,
    OpCode::Load,
    OpCode::FieldAddr,
    OpCode::EnumTag,
    OpCode::EnumPayload,
    OpCode::SliceLen,
    OpCode::StructProj,
    OpCode::TupleProj,
];

const REMAP_INLINE2_OPS: &[OpCode] = &[
    OpCode::IAdd,
    OpCode::ISub,
    OpCode::IMul,
    OpCode::IDivS,
    OpCode::IDivU,
    OpCode::IRemS,
    OpCode::IRemU,
    OpCode::FAdd,
    OpCode::FSub,
    OpCode::FMul,
    OpCode::FDiv,
    OpCode::FRem,
    OpCode::BitAnd,
    OpCode::BitOr,
    OpCode::BitXor,
    OpCode::Shl,
    OpCode::ShrS,
    OpCode::ShrU,
    OpCode::ICmp,
    OpCode::FCmp,
    OpCode::Store,
    OpCode::IndexAddr,
    OpCode::SliceNew,
    OpCode::SliceGet,
];

const REMAP_EXT_AGG_OPS: &[OpCode] = &[OpCode::TupleNew, OpCode::ArrayNew, OpCode::StructNew];

// ---------------------------------------------------------------------------
// CST Navigation, Literal Parsing, and Wire-Tag Synthesis Helpers
// ---------------------------------------------------------------------------

const fn to_debug_span(r: TextRange) -> DebugSpan {
    DebugSpan {
        start: r.start,
        end: r.end,
    }
}
const fn is_lower_ident_token(k: SyntaxKind) -> bool {
    matches!(
        k,
        SyntaxKind::LowerIdent | SyntaxKind::KwIn | SyntaxKind::KwBy
    )
}
const fn is_expr_or_block(n: &CstNode) -> bool {
    n.kind().is_expr() || matches!(n.kind(), SyntaxKind::Block)
}
fn slice_node<'a>(node: &CstNode, src: &'a str) -> &'a str {
    let r = node.text_range();
    src.get(r.start as usize..r.end as usize)
        .unwrap_or("")
        .trim()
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
fn expr_pair(node: &CstNode) -> (Option<&CstNode>, Option<&CstNode>) {
    let mut it = expr_children(node);
    (it.next(), it.next())
}
fn first_type_child(node: &CstNode) -> Option<&CstNode> {
    node.child_nodes().find(|c| c.kind().is_type())
}
fn ident_pat_name(node: &CstNode) -> Option<&str> {
    let pat = node.child_nodes().find(|c| c.kind().is_pattern())?;
    (pat.kind() == SyntaxKind::IdentPat)
        .then(|| first_lower_ident_token(pat).map(CstToken::text))
        .flatten()
}

fn collect_assigned_vars(node: &CstNode, out: &mut BTreeSet<String>) {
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

fn calls_host_io_builtin_src(src: &str) -> bool {
    const HOST_IO_NAMES: &[&str] = &["print", "print_i64", "write_stdout"];
    let bytes = src.as_bytes();
    HOST_IO_NAMES.iter().any(|&ident| {
        let mut start = 0;
        while let Some(rel) = src[start..].find(ident) {
            let pos = start + rel;
            let before_ok =
                pos == 0 || !(bytes[pos - 1].is_ascii_alphanumeric() || bytes[pos - 1] == b'_');
            let after_pos = pos + ident.len();
            let after_ok = bytes
                .get(after_pos)
                .is_none_or(|&b| !(b.is_ascii_alphanumeric() || b == b'_'));
            if before_ok && after_ok {
                let rest = src[after_pos..].trim_start();
                if rest.starts_with('(') || ident != "print" {
                    return true;
                }
            }
            start = pos + ident.len();
        }
        false
    })
}

fn has_break_with_value(node: &CstNode) -> bool {
    match node.kind() {
        SyntaxKind::ForExpr => false,
        SyntaxKind::BreakExpr => first_expr_child(node).is_some(),
        _ => node.child_nodes().any(has_break_with_value),
    }
}

fn extract_type_name(node: &CstNode, src: &str) -> String {
    match node.kind() {
        SyntaxKind::TypePath => first_direct_token(node, SyntaxKind::UpperIdent).map_or_else(
            || slice_node(node, src).to_string(),
            |u| u.text().to_string(),
        ),
        SyntaxKind::TypeExpr => child_of_kind(node, SyntaxKind::TypePath).map_or_else(
            || slice_node(node, src).to_string(),
            |tp| extract_type_name(tp, src),
        ),
        SyntaxKind::TupleType if first_type_child(node).is_none() => String::from("Unit"),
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
    cleaned
        .parse::<i64>()
        .ok()
        .or_else(|| cleaned.parse::<u64>().ok().map(|v| v as i64))
}

fn parse_unit_literal_int(raw: &str) -> Option<i64> {
    let digits: String = raw
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .filter(|&c| c != '_')
        .collect();
    (!digits.is_empty())
        .then(|| digits.parse::<i64>().ok())
        .flatten()
}

mod expr;
mod items;
mod types;

#[allow(unused_imports)]
use types::{has_linear_type_marker, synthesize_record_wire_tags};

struct PendingFn<'a> {
    fn_def_id: u64,
    name: String,
    params: Vec<(String, TypeId)>,
    ret_type: TypeId,
    has_explicit_ret: bool,
    zone: ZoneTag,
    node: &'a CstNode,
    type_subst: BTreeMap<String, TypeId>,
    mono_depth: usize,
}

const MAX_MONO_DEPTH: usize = 16;

struct ModuleLowerer<'a> {
    src: &'a str,
    module: UpqModule,
    diagnostics: Vec<Diagnostic>,
    type_by_name: BTreeMap<String, TypeId>,
    variant_tags: BTreeMap<String, (u32, TypeId)>,
    qualified_variant_tags: BTreeMap<(TypeId, String), u32>,
    payload_enum_types: BTreeSet<TypeId>,
    variant_payloads: BTreeMap<(TypeId, String), (u32, Vec<(Option<String>, TypeId)>)>,
    generic_type_decls: BTreeMap<String, (&'a CstNode, Vec<String>)>,
    generic_variant_owners: BTreeMap<String, Vec<String>>,
    mono_type_cache: BTreeMap<String, TypeId>,
    generic_fn_decls: BTreeMap<String, (&'a CstNode, Vec<String>)>,
    mono_fn_cache: BTreeMap<String, (u64, TypeId)>,
    mono_fn_queue: Vec<PendingFn<'a>>,
    mono_depth: usize,
    module_consts: BTreeMap<String, (Option<TypeId>, &'a CstNode)>,
    module_imports: Vec<String>,
    effect_by_name: BTreeMap<String, u32>,
    fn_by_name: BTreeMap<String, (u64, TypeId)>,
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
            type_by_name: BUILTIN_TYPES
                .iter()
                .map(|&(n, t)| (String::from(n), t))
                .collect(),
            variant_tags: BTreeMap::new(),
            qualified_variant_tags: BTreeMap::new(),
            payload_enum_types: BTreeSet::new(),
            variant_payloads: BTreeMap::new(),
            generic_type_decls: BTreeMap::new(),
            generic_variant_owners: BTreeMap::new(),
            mono_type_cache: BTreeMap::new(),
            generic_fn_decls: BTreeMap::new(),
            mono_fn_cache: BTreeMap::new(),
            mono_fn_queue: Vec::new(),
            mono_depth: 0,
            module_consts: BTreeMap::new(),
            module_imports: Vec::new(),
            effect_by_name: BTreeMap::new(),
            fn_by_name: BTreeMap::new(),
            next_type_id: 6,
            next_fn_def_id: 1,
        }
    }

    fn push_diag(&mut self, span: DebugSpan, msg: String) {
        self.diagnostics
            .push(Diagnostic::new(DiagCode::ETypAmbiguous, span, msg));
    }

    fn push_code_diag(&mut self, code: DiagCode, span: DebugSpan, msg: String) {
        self.diagnostics.push(Diagnostic::new(code, span, msg));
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
}

// ---------------------------------------------------------------------------
// Per-Function CST-to-CFG Lowerer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum VarBinding {
    Value(NodeId, TypeId),
    Slot(NodeId, TypeId, MultGrade),
}

#[derive(Debug, Clone)]
struct LoopContext {
    continue_block: BlockId,
    break_block: BlockId,
    break_values: Vec<(BlockId, NodeId, TypeId)>,
}

struct FnLowerer<'m, 's> {
    module_lowerer: &'m mut ModuleLowerer<'s>,
    fn_name: String,
    zone: ZoneTag,
    type_subst: BTreeMap<String, TypeId>,
    cfg: CfgBuilder,
    scopes: Vec<BTreeMap<String, VarBinding>>,
    assigned_vars: BTreeSet<String>,
    loops: Vec<LoopContext>,
    next_slot_idx: u32,
    local_names: BTreeMap<u32, String>,
    pending_mult_upgrades: Vec<(NodeId, MultGrade)>,
    decide_holes: Vec<(NodeId, DebugSpan, String)>,
}

impl<'m, 's> FnLowerer<'m, 's> {
    fn new(
        module_lowerer: &'m mut ModuleLowerer<'s>,
        fn_name: &str,
        zone: ZoneTag,
        assigned_vars: BTreeSet<String>,
        type_subst: BTreeMap<String, TypeId>,
    ) -> Self {
        Self {
            module_lowerer,
            fn_name: fn_name.to_string(),
            zone,
            type_subst,
            cfg: CfgBuilder::new(),
            scopes: vec![BTreeMap::new()],
            assigned_vars,
            loops: Vec::new(),
            next_slot_idx: 0,
            local_names: BTreeMap::new(),
            pending_mult_upgrades: Vec::new(),
            decide_holes: Vec::new(),
        }
    }

    fn is_current_terminated(&self) -> bool {
        self.cfg
            .current_block()
            .is_some_and(|b| self.cfg.is_block_terminated(b))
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
        if init_val.is_some() {
            self.local_names
                .entry(init_val.raw())
                .or_insert_with(|| name.clone());
        }
        let is_assigned = self.assigned_vars.contains(&name);
        let mult = self
            .module_lowerer
            .infer_binding_mult(&name, ty, is_assigned);
        if is_assigned {
            let slot = self.alloc_stack_slot(ty, mult, span);
            self.emit_store(slot, init_val, span);
            self.define_var(name, VarBinding::Slot(slot, ty, mult));
        } else {
            if mult != MultGrade::Unrestricted && init_val.is_some() {
                self.pending_mult_upgrades.push((init_val, mult));
            }
            self.define_var(name, VarBinding::Value(init_val, ty));
        }
    }

    fn alloc_stack_slot(&mut self, ty: TypeId, mult: MultGrade, span: DebugSpan) -> NodeId {
        let slot_idx = self.next_slot_idx;
        self.next_slot_idx = self.next_slot_idx.saturating_add(1);
        let (raw_size, raw_align) = self.module_lowerer.type_size_and_align(ty);
        let slot_size = raw_size.max(1);
        let slot_align = raw_align.max(1);
        self.emit_inline(
            OpCode::StackSlot,
            UnwindTier::NoUnwind,
            mult,
            NodeFlags::EMPTY,
            [slot_idx, slot_size, slot_align],
            ty,
            span,
        )
    }

    fn update_var(&mut self, name: &str, new_val: NodeId, ty: TypeId, span: DebugSpan) -> bool {
        let mut target_slot = None;
        let mut found = false;
        for scope in self.scopes.iter_mut().rev() {
            if let Some(binding) = scope.get_mut(name) {
                found = true;
                match *binding {
                    VarBinding::Value(_, _) => *binding = VarBinding::Value(new_val, ty),
                    VarBinding::Slot(slot, _, _) => target_slot = Some(slot),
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
        self.cfg.emit(
            UpqNode::new(op, meta, flags, args[0], args[1], args[2]),
            ty,
            span,
        )
    }

    fn emit_pure(&mut self, op: OpCode, args: [u32; 3], ty: TypeId, span: DebugSpan) -> NodeId {
        self.emit_inline(
            op,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            FLAGS_PURE,
            args,
            ty,
            span,
        )
    }

    fn emit_ext(
        &mut self,
        op: OpCode,
        flags: NodeFlags,
        args: [u32; 3],
        ty: TypeId,
        span: DebugSpan,
    ) -> NodeId {
        let meta = NodeMeta::pack(
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        self.cfg.emit(
            UpqNode::new(op, meta, flags, args[0], args[1], args[2]),
            ty,
            span,
        )
    }

    fn emit_ext_agg(
        &mut self,
        op: OpCode,
        elems: &[u32],
        ty: TypeId,
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        let (off, len) = self.cfg.push_ext_operands(elems);
        (self.emit_ext(op, FLAGS_PURE, [off, len, 0], ty, span), ty)
    }

    fn emit_load(&mut self, slot: NodeId, ty: TypeId, mult: MultGrade, span: DebugSpan) -> NodeId {
        self.emit_inline(
            OpCode::Load,
            UnwindTier::NoUnwind,
            mult,
            NodeFlags::EMPTY,
            [slot.raw(), 0, 0],
            ty,
            span,
        )
    }
    fn emit_store(&mut self, slot: NodeId, val: NodeId, span: DebugSpan) {
        self.emit_inline(
            OpCode::Store,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            FLAGS_PINNED,
            [slot.raw(), val.raw(), 0],
            TY_UNIT,
            span,
        );
    }
    fn emit_slice_get(&mut self, base: NodeId, idx: NodeId, span: DebugSpan) -> NodeId {
        self.emit_inline(
            OpCode::SliceGet,
            UnwindTier::BoundedAbort,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            [base.raw(), idx.raw(), 0],
            TY_I64,
            span,
        )
    }
    fn emit_imm64(&mut self, op: OpCode, bits: u64, ty: TypeId, span: DebugSpan) -> NodeId {
        let node = UpqNode::with_imm64(
            op,
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            FLAGS_PURE,
            bits,
            0,
        );
        self.cfg.emit(node, ty, span)
    }
    fn emit_const_int(&mut self, value: i64, span: DebugSpan) -> NodeId {
        self.emit_imm64(OpCode::ConstInt, value as u64, TY_I64, span)
    }
    fn emit_const_float(&mut self, value: f64, span: DebugSpan) -> NodeId {
        self.emit_imm64(OpCode::ConstFloat, value.to_bits(), TY_F64, span)
    }
    fn emit_const_bool(&mut self, value: bool, span: DebugSpan) -> NodeId {
        self.emit_pure(OpCode::ConstBool, [u32::from(value), 0, 0], TY_BOOL, span)
    }
    fn emit_const_unit(&mut self, span: DebugSpan) -> NodeId {
        self.emit_pure(OpCode::ConstUnit, [0, 0, 0], TY_UNIT, span)
    }
    fn emit_cmp(
        &mut self,
        op: OpCode,
        a: NodeId,
        b: NodeId,
        pred: CmpPred,
        span: DebugSpan,
    ) -> NodeId {
        self.emit_pure(op, [a.raw(), b.raw(), pred.as_u32()], TY_BOOL, span)
    }
    fn emit_bool_not(&mut self, operand: NodeId, span: DebugSpan) -> NodeId {
        let f_const = self.emit_const_bool(false, span);
        self.emit_cmp(OpCode::ICmp, operand, f_const, CmpPred::Eq, span)
    }
    fn emit_unreachable(&mut self, span: DebugSpan) -> (NodeId, TypeId) {
        (
            self.emit_inline(
                OpCode::Unreachable,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                FLAGS_TERM,
                [0, 0, 0],
                TY_UNIT,
                span,
            ),
            TY_UNIT,
        )
    }

    fn emit_term(&mut self, op: OpCode, args: [u32; 3], span: DebugSpan) -> Option<BlockId> {
        let cur = self.cfg.current_block()?;
        if self.cfg.is_block_terminated(cur) {
            return None;
        }
        self.emit_inline(
            op,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            FLAGS_TERM,
            args,
            TY_UNIT,
            span,
        );
        Some(cur)
    }
    fn emit_jump(&mut self, target: BlockId, span: DebugSpan) {
        if let Some(cur) = self.emit_term(OpCode::Jump, [target.raw(), 0, 0], span) {
            self.cfg.add_edge(cur, target);
        }
    }
    fn emit_branch(&mut self, cond: NodeId, then_blk: BlockId, else_blk: BlockId, span: DebugSpan) {
        if let Some(cur) = self.emit_term(
            OpCode::Branch,
            [cond.raw(), then_blk.raw(), else_blk.raw()],
            span,
        ) {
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

    fn emit_binop_row(
        &mut self,
        row: &BinOpRow,
        lhs: NodeId,
        lhs_ty: TypeId,
        rhs: NodeId,
        span: DebugSpan,
    ) -> (NodeId, TypeId) {
        let &(_, _, s_op, u_op, f_op, unwind, flags) = row;
        let (op, ty) = if self.module_lowerer.is_float_type(lhs_ty) {
            f_op.map_or((s_op, lhs_ty), |f| (f, lhs_ty))
        } else if self.module_lowerer.is_unsigned_int_type(lhs_ty) {
            (u_op, lhs_ty)
        } else {
            (s_op, lhs_ty)
        };
        (
            self.emit_inline(
                op,
                unwind,
                MultGrade::Unrestricted,
                flags,
                [lhs.raw(), rhs.raw(), 0],
                ty,
                span,
            ),
            ty,
        )
    }

    fn emit_literal_token(
        &mut self,
        tok: &CstToken,
        neg: bool,
        span: DebugSpan,
        fallback_int: bool,
    ) -> (NodeId, TypeId) {
        match tok.kind() {
            SyntaxKind::IntLit | SyntaxKind::UnitLit => {
                let raw = if tok.kind() == SyntaxKind::IntLit {
                    parse_int_literal(tok.text())
                } else {
                    parse_unit_literal_int(tok.text())
                }
                .unwrap_or(0);
                (
                    self.emit_const_int(if neg { raw.wrapping_neg() } else { raw }, span),
                    TY_I64,
                )
            }
            SyntaxKind::DecLit => {
                let cleaned: String = tok.text().chars().filter(|&c| c != '_').collect();
                let raw = cleaned.parse::<f64>().unwrap_or(0.0);
                (
                    self.emit_const_float(if neg { -raw } else { raw }, span),
                    TY_F64,
                )
            }
            SyntaxKind::KwTrue => (self.emit_const_bool(true, span), TY_BOOL),
            SyntaxKind::KwFalse => (self.emit_const_bool(false, span), TY_BOOL),
            SyntaxKind::StringLit => {
                let s = unescape_gift_string(tok.text());
                let sym_id = self.module_lowerer.module.intern_str_lit(&s);
                (
                    self.emit_pure(OpCode::ConstSym, [sym_id, 0, 0], TY_STR, span),
                    TY_STR,
                )
            }
            _ if fallback_int => (self.emit_const_int(0, span), TY_I64),
            _ => (self.emit_const_unit(span), TY_UNIT),
        }
    }
}

// ---------------------------------------------------------------------------
// Arena Operand Remapping
// ---------------------------------------------------------------------------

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
    if node_map
        .iter()
        .enumerate()
        .all(|(i, id)| id.raw() as usize == i)
    {
        return;
    }

    let mut ext_ranges: Vec<(u32, u32, bool)> = Vec::new();
    for node in &mut arena.nodes {
        let Some(op) = node.opcode() else { continue };
        if REMAP_INLINE1_OPS.contains(&op) {
            node.a = remap_node_raw(node.a, node_map);
        } else if REMAP_INLINE2_OPS.contains(&op) {
            node.a = remap_node_raw(node.a, node_map);
            node.b = remap_node_raw(node.b, node_map);
        } else if matches!(op, OpCode::Select | OpCode::CtSelect | OpCode::SliceSet) {
            node.a = remap_node_raw(node.a, node_map);
            node.b = remap_node_raw(node.b, node_map);
            node.c = remap_node_raw(node.c, node_map);
        } else if op == OpCode::EnumNew {
            if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice && node.c > 0 {
                ext_ranges.push((node.b, node.c, false));
            } else {
                node.b = remap_node_raw(node.b, node_map);
                node.c = remap_node_raw(node.c, node_map);
            }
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
        if let Some(slice) = arena
            .ext_operands
            .get_mut(s..s.saturating_add(len as usize))
        {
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

fn unescape_gift_string(raw: &str) -> String {
    let trimmed = raw.trim();
    let inner = if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('0') => out.push('\0'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn has_linear_keyword(ident: &str) -> bool {
    let lower = ident.to_ascii_lowercase();
    lower.contains("linear")
        || lower.contains("lease")
        || lower.contains("cap")
        || lower.contains("handle")
        || lower.contains("oneshot")
        || lower.contains("one_shot")
        || lower.contains("secret")
}

fn unquote_decide_reason(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn hash_decide_hole(fn_name: &str, span: DebugSpan, reason: &str) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for b in fn_name
        .as_bytes()
        .iter()
        .chain(&span.start.to_le_bytes())
        .chain(&span.end.to_le_bytes())
        .chain(reason.as_bytes())
    {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

#[cfg(test)]
#[path = "lower_p1_tests.rs"]
mod lower_p1_tests;
#[cfg(test)]
#[path = "lower_p2_tests.rs"]
mod lower_p2_tests;
#[cfg(test)]
#[path = "lower_p3_tests.rs"]
mod lower_p3_tests;
