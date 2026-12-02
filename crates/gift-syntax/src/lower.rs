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
use gift_ir::repr_synth::{StructFieldSpec, synthesize_struct_repr};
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
    OpCode::SliceLen,
    OpCode::StructProj,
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

#[allow(dead_code)]
fn synthesize_record_wire_tags(
    record_body: &CstNode,
) -> Result<(usize, BTreeMap<String, u32>), gift_ir::repr_synth::ReprSynthError> {
    let mut field_specs = Vec::new();
    let mut tombstones: BTreeMap<String, u32> = BTreeMap::new();
    for (idx, child) in record_body.child_nodes().enumerate() {
        match child.kind() {
            SyntaxKind::FieldDecl => {
                let name = first_lower_ident_token(child)
                    .map_or_else(|| format!("_f{idx}"), |t| t.text().to_string());
                field_specs.push(gift_ir::repr_synth::WireFieldSpec::new(
                    name,
                    extract_wire_tag(child),
                ));
            }
            SyntaxKind::FieldTombstone => {
                if let Some(tag) = extract_wire_tag(child) {
                    tombstones.insert(format!("__tombstone_{idx}"), tag);
                }
            }
            _ => {}
        }
    }
    let tags = gift_ir::repr_synth::synthesize_wire_tags(
        &field_specs,
        (!tombstones.is_empty()).then_some(&tombstones),
    )?;
    Ok((field_specs.len(), tags))
}

fn extract_wire_tag(node: &CstNode) -> Option<u32> {
    let lit = first_direct_token(
        child_of_kind(node, SyntaxKind::WireTag)?,
        SyntaxKind::IntLit,
    )?;
    u32::try_from(parse_int_literal(lit.text())?).ok()
}

fn has_linear_type_marker(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("linear")
        || lower.contains("affine")
        || lower.contains("secret")
        || lower.contains("lease")
        || lower.contains("resource")
}

fn type_decl_capability_flags(node: &CstNode, name: &str) -> (bool, bool) {
    let mut is_secret = name == "Secret" || name.eq_ignore_ascii_case("secret");
    let mut is_linear = is_secret || has_linear_type_marker(name);
    let mut after_by = false;
    for elem in node.children() {
        match elem {
            crate::cst::CstElement::Token(tok) if tok.kind() == SyntaxKind::KwBy => {
                after_by = true;
            }
            crate::cst::CstElement::Token(tok)
                if after_by && tok.kind() == SyntaxKind::UpperIdent =>
            {
                let cap = tok.text();
                if cap == "Secret" {
                    is_secret = true;
                    is_linear = true;
                } else if matches!(cap, "Linear" | "Affine" | "Lease" | "Resource") {
                    is_linear = true;
                }
            }
            crate::cst::CstElement::Node(child) if after_by => {
                for tok in direct_tokens(child) {
                    if tok.kind() == SyntaxKind::UpperIdent {
                        let cap = tok.text();
                        if cap == "Secret" {
                            is_secret = true;
                            is_linear = true;
                        } else if matches!(cap, "Linear" | "Affine" | "Lease" | "Resource") {
                            is_linear = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    (is_linear, is_secret)
}

// ---------------------------------------------------------------------------
// Module-Level Lowerer
// ---------------------------------------------------------------------------

struct PendingFn<'a> {
    fn_def_id: u64,
    name: String,
    params: Vec<(String, TypeId)>,
    ret_type: TypeId,
    has_explicit_ret: bool,
    zone: ZoneTag,
    node: &'a CstNode,
}

struct ModuleLowerer<'a> {
    src: &'a str,
    module: UpqModule,
    diagnostics: Vec<Diagnostic>,
    type_by_name: BTreeMap<String, TypeId>,
    variant_tags: BTreeMap<String, (u32, TypeId)>,
    qualified_variant_tags: BTreeMap<(TypeId, String), u32>,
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
        is_linear: bool,
        is_secret: bool,
        field_count: u32,
        size_bytes: u32,
        align_bytes: u32,
    ) -> TypeId {
        if let Some(&existing) = self.type_by_name.get(name) {
            return existing;
        }
        let effective_linear = is_linear || is_secret;
        let effective_copy = is_copy && !effective_linear;
        let effective_size = if effective_linear && size_bytes == 0 {
            8
        } else {
            size_bytes
        };
        let id = TypeId(self.next_type_id);
        self.next_type_id = self.next_type_id.saturating_add(1);
        self.module.types.push(IrTypeInfo {
            id,
            name: name.to_string(),
            is_copy: effective_copy,
            is_linear: effective_linear,
            is_secret,
            field_count,
            size_bytes: effective_size,
            align_bytes,
        });
        self.type_by_name.insert(name.to_string(), id);
        id
    }

    fn resolve_type_name(&mut self, name: &str) -> TypeId {
        if name.is_empty() {
            return TY_UNIT;
        }
        if let Some(&id) = self.type_by_name.get(name) {
            return id;
        }
        if let Some(&(canon, lower, size, align)) = SCALAR_EXT_SPECS
            .iter()
            .find(|&&(c, l, _, _)| name == c || name == l)
        {
            let id = self.intern_named_type(canon, true, false, false, 0, size, align);
            self.type_by_name.insert(lower.to_string(), id);
            return id;
        }
        let is_secret = name == "Secret";
        let is_linear = is_secret || has_linear_type_marker(name);
        self.intern_named_type(name, false, is_linear, is_secret, 0, 8, 8)
    }

    fn resolve_type_node(&mut self, node: &CstNode) -> TypeId {
        let name = extract_type_name(node, self.src);
        self.resolve_type_name(&name)
    }

    fn is_float_type(&self, ty: TypeId) -> bool {
        ty == TY_F64
            || self
                .module
                .types
                .iter()
                .any(|t| t.id == ty && t.name == "F32")
    }

    fn is_unsigned_int_type(&self, ty: TypeId) -> bool {
        ty == TY_U64
            || self
                .module
                .types
                .iter()
                .any(|t| t.id == ty && matches!(t.name.as_str(), "U8" | "U16" | "U32" | "U128"))
    }

    fn is_copy_scalar_type(&self, ty: TypeId) -> bool {
        matches!(ty, TY_I64 | TY_U64 | TY_F64 | TY_BOOL | TY_UNIT)
            || self
                .module
                .types
                .iter()
                .any(|t| t.id == ty && t.is_copy && t.field_count == 0)
    }

    fn resolve_type_opt(&mut self, node: &CstNode, default: TypeId) -> TypeId {
        first_type_child(node).map_or(default, |t| self.resolve_type_node(t))
    }

    fn is_linear_type(&self, ty: TypeId) -> bool {
        if self.module.port_type_ids.contains(&ty.raw()) {
            return true;
        }
        self.module
            .types
            .iter()
            .any(|t| t.id == ty && (t.is_linear || t.is_secret || has_linear_keyword(&t.name)))
    }

    fn infer_binding_mult(&self, name: &str, ty: TypeId, is_mutable_slot: bool) -> MultGrade {
        let is_copy_scalar = self.is_copy_scalar_type(ty);
        if self.is_linear_type(ty) || (!is_copy_scalar && has_linear_keyword(name)) {
            MultGrade::Linear
        } else if is_mutable_slot && !is_copy_scalar {
            MultGrade::Affine
        } else {
            MultGrade::Unrestricted
        }
    }

    fn collect_params(
        &mut self,
        node: &CstNode,
        list_kind: SyntaxKind,
        item_kind: SyntaxKind,
        prefix: &str,
    ) -> (Vec<(String, TypeId)>, Vec<TypeId>) {
        let (mut params, mut param_types) = (Vec::new(), Vec::new());
        if let Some(list) = child_of_kind(node, list_kind) {
            for param in children_of_kind(list, item_kind) {
                let pname = first_lower_ident_token(param).map_or_else(
                    || format!("{prefix}{}", params.len()),
                    |t| t.text().to_string(),
                );
                let pty = self.resolve_type_opt(param, TY_I64);
                params.push((pname, pty));
                param_types.push(pty);
            }
        }
        (params, param_types)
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

    fn lower_root(&mut self, root: &'a CstNode) {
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
    }

    fn register_type_decl(&mut self, node: &CstNode) {
        let Some(name) = first_direct_token(node, SyntaxKind::UpperIdent).map(CstToken::text)
        else {
            return;
        };
        let (is_linear, is_secret) = type_decl_capability_flags(node, name);
        if let Some(record_body) = child_of_kind(node, SyntaxKind::RecordBody) {
            let mut fields: Vec<(String, TypeId)> = Vec::new();
            let mut field_specs: Vec<StructFieldSpec> = Vec::new();
            let mut tombstones: BTreeMap<String, u32> = BTreeMap::new();
            for (idx, child) in record_body.child_nodes().enumerate() {
                match child.kind() {
                    SyntaxKind::FieldDecl => {
                        let fname = first_lower_ident_token(child)
                            .map_or_else(|| format!("field_{idx}"), |t| t.text().to_string());
                        let fty = self.resolve_type_opt(child, TY_I64);
                        let (fsz, fal, ftype_name) =
                            self.module.types.iter().find(|t| t.id == fty).map_or(
                                (8usize, 8usize, String::from("i64")),
                                |info| {
                                    let al = usize::try_from(info.align_bytes).unwrap_or(8);
                                    let valid_al = if al > 0 && al.is_power_of_two() {
                                        al
                                    } else {
                                        8
                                    };
                                    (
                                        usize::try_from(info.size_bytes).unwrap_or(8),
                                        valid_al,
                                        info.name.clone(),
                                    )
                                },
                            );
                        field_specs.push(StructFieldSpec::fixed(
                            fname.clone(),
                            fsz,
                            fal,
                            ftype_name,
                            extract_wire_tag(child),
                        ));
                        fields.push((fname, fty));
                    }
                    SyntaxKind::FieldTombstone => {
                        if let Some(tag) = extract_wire_tag(child) {
                            tombstones.insert(format!("__tombstone_{idx}"), tag);
                        }
                    }
                    _ => {}
                }
            }
            let fc = u32::try_from(fields.len()).unwrap_or(u32::MAX);
            let (size_bytes, align_bytes) = if field_specs.is_empty() {
                (0, 1)
            } else {
                match synthesize_struct_repr(
                    &field_specs,
                    (!tombstones.is_empty()).then_some(&tombstones),
                ) {
                    Ok(repr) => (
                        u32::try_from(repr.total_size).unwrap_or(u32::MAX),
                        u32::try_from(repr.total_align).unwrap_or(8),
                    ),
                    Err(err) => {
                        self.push_diag(
                            to_debug_span(record_body.text_range()),
                            format!("record `{name}` wire-tag synthesis failed: {err}"),
                        );
                        (fc.saturating_mul(8), 8)
                    }
                }
            };
            let ty_id = self.intern_named_type(
                name,
                !is_linear,
                is_linear,
                is_secret,
                fc,
                size_bytes,
                align_bytes,
            );
            if !fields.is_empty() {
                self.module.type_fields.insert(ty_id.raw(), fields);
            }
        } else if let Some(sum_body) = child_of_kind(node, SyntaxKind::SumBody) {
            let variants: Vec<&CstNode> =
                children_of_kind(sum_body, SyntaxKind::VariantDecl).collect();
            let vc = u32::try_from(variants.len()).unwrap_or(u32::MAX);
            let has_payload = variants.iter().any(|v| {
                v.child_nodes()
                    .any(|c| c.kind().is_type() || c.kind() == SyntaxKind::RecordBody)
            });
            let (sz, al) = if has_payload { (16, 8) } else { (4, 4) };
            let sum_ty = self.intern_named_type(
                name,
                !has_payload && !is_linear,
                is_linear,
                is_secret,
                vc,
                sz,
                al,
            );
            for (idx, vdecl) in variants.iter().enumerate() {
                if let Some(vtok) = first_direct_token(vdecl, SyntaxKind::UpperIdent) {
                    let tag = u32::try_from(idx).unwrap_or(u32::MAX);
                    let vname = vtok.text().to_string();
                    self.qualified_variant_tags
                        .insert((sum_ty, vname.clone()), tag);
                    self.variant_tags.insert(vname, (tag, sum_ty));
                }
            }
        } else if let Some(alias_ty) = first_type_child(node) {
            let target_id = self.resolve_type_node(alias_ty);
            self.type_by_name.insert(name.to_string(), target_id);
        } else {
            self.intern_named_type(name, false, is_linear, is_secret, 0, 8, 8);
        }
    }

    fn register_top_bind_decl(&mut self, node: &'a CstNode) {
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

    fn lower_lambda_expr(&mut self, node: &CstNode, zone: ZoneTag) -> u64 {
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
        };
        let arena = self.lower_fn_body(&pending);
        self.module.functions.push(arena);
        fn_def_id
    }

    fn record_contract(&mut self, node: &CstNode, enclosing_fn: Option<&str>) {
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

    fn register_fn_decl(&mut self, node: &'a CstNode) -> Option<PendingFn<'a>> {
        let name = first_lower_ident_token(node)?.text().to_string();
        let (params, param_types) =
            self.collect_params(node, SyntaxKind::ParamList, SyntaxKind::Param, "_p");
        let has_explicit_ret = first_type_child(node).is_some();
        let ret_type = self.resolve_type_opt(node, TY_UNIT);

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
        })
    }

    fn lower_fn_body(&mut self, pending: &PendingFn<'_>) -> UpqFunctionArena {
        let mut assigned_vars = BTreeSet::new();
        collect_assigned_vars(pending.node, &mut assigned_vars);

        let mut fn_lower = FnLowerer::new(self, pending.name.as_str(), pending.zone, assigned_vars);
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
    ) -> Self {
        Self {
            module_lowerer,
            fn_name: fn_name.to_string(),
            zone,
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
        self.emit_inline(
            OpCode::StackSlot,
            UnwindTier::NoUnwind,
            mult,
            NodeFlags::EMPTY,
            [slot_idx, 8, 8],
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
                let r = tok.text_range();
                (
                    self.emit_pure(OpCode::ConstSym, [r.start, r.len(), 0], TY_STR, span),
                    TY_STR,
                )
            }
            _ if fallback_int => (self.emit_const_int(0, span), TY_I64),
            _ => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    fn lower_expr_or_unit(&mut self, node: Option<&CstNode>, span: DebugSpan) -> (NodeId, TypeId) {
        match node {
            Some(e) => self.lower_expr(e),
            None => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    fn lower_expr_or_zero(&mut self, node: Option<&CstNode>, span: DebugSpan) -> NodeId {
        match node {
            Some(e) => self.lower_expr(e).0,
            None => self.emit_const_int(0, span),
        }
    }

    fn lower_range_bounds(&mut self, node: &CstNode, span: DebugSpan) -> (NodeId, NodeId, bool) {
        let (s, e) = expr_pair(node);
        (
            self.lower_expr_or_zero(s, span),
            self.lower_expr_or_zero(e, span),
            first_direct_token(node, SyntaxKind::DotDotEq).is_some(),
        )
    }

    fn finish_merge_block(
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

    fn finish_short_circuit(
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

    fn lower_block(&mut self, block: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_local_bind(&mut self, stmt: &CstNode) {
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

    fn lower_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_literal(&mut self, node: &CstNode) -> (NodeId, TypeId) {
        let span = to_debug_span(node.text_range());
        match direct_tokens(node).next() {
            Some(tok) => self.emit_literal_token(tok, false, span, false),
            None => (self.emit_const_unit(span), TY_UNIT),
        }
    }

    fn resolve_local_or_const(&mut self, name: &str, span: DebugSpan) -> Option<(NodeId, TypeId)> {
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

    fn emit_unresolved_ident(&mut self, name: &str, span: DebugSpan) -> (NodeId, TypeId) {
        let msg = format!("unresolved identifier `{name}` in `{}`", self.fn_name);
        self.module_lowerer.push_diag(span, msg);
        (self.emit_const_int(0, span), TY_I64)
    }

    fn lookup_var_or_diag(&mut self, name: &str, span: DebugSpan) -> (NodeId, TypeId) {
        self.resolve_local_or_const(name, span)
            .unwrap_or_else(|| self.emit_unresolved_ident(name, span))
    }

    fn lower_path(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_tuple_or_array(&mut self, node: &CstNode, is_tuple: bool) -> (NodeId, TypeId) {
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

    fn lower_struct_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_unary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_binary(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_assign(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_pipe(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_call(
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

    fn emit_named_call(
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

    fn lower_branch_arm(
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

    fn lower_when(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_for(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_loop_jump(&mut self, node: &CstNode, is_break: bool) -> (NodeId, TypeId) {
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

    fn lower_field_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_index_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_range_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_coalesce_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_try_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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

    fn lower_pattern_literal(&mut self, pat: &CstNode, span: DebugSpan) -> (NodeId, TypeId) {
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

    fn lower_sub_patterns(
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

    fn lower_pattern_test(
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

    fn lower_match_expr(&mut self, node: &CstNode) -> (NodeId, TypeId) {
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
