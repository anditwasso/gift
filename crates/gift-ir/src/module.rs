// SPDX-License-Identifier: MPL-2.0
//! Module-level GPQ-SSA IR container, type/signature metadata, comparison
//! predicates, builtin intrinsics, canonical layout helpers, and per-block CFG
//! builder (`CfgBuilder`).

use std::collections::{BTreeMap, BTreeSet};

use crate::span::DebugSpan;
use crate::upq::{
    BlockId, BlockSpan, NodeId, OpCode, TypeId, UnwindTier, UpqFunctionArena, UpqNode, ZoneTag,
};

pub const TY_UNIT: TypeId = TypeId(0);
pub const TY_BOOL: TypeId = TypeId(1);
pub const TY_I64: TypeId = TypeId(2);
pub const TY_U64: TypeId = TypeId(3);
pub const TY_F64: TypeId = TypeId(4);
pub const TY_STR: TypeId = TypeId(5);

/// Canonical scalar and compound IR layout categories for `GFABI1` size/alignment calculation.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum IrLayoutKind {
    Unit,
    Bool,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    I128,
    U128,
    F32,
    F64,
    Str,
    Slice,
    Vec,
    Array {
        elem_size: u32,
        elem_align: u32,
        len: u32,
    },
    Enum {
        tag_bytes: u32,
        payload_size: u32,
        payload_align: u32,
    },
}

impl IrLayoutKind {
    /// Returns the total size in bytes for this layout kind, or `None` on overflow/invalid alignment.
    #[must_use]
    pub const fn size_bytes(self) -> Option<u32> {
        match self {
            Self::Unit => Some(0),
            Self::Bool | Self::I8 | Self::U8 => Some(1),
            Self::I16 | Self::U16 => Some(2),
            Self::I32 | Self::U32 | Self::F32 => Some(4),
            Self::I64 | Self::U64 | Self::F64 => Some(8),
            Self::I128 | Self::U128 | Self::Str | Self::Slice => Some(16),
            Self::Vec => Some(24),
            Self::Array {
                elem_size,
                elem_align,
                len,
            } => match array_layout_bytes(elem_size, elem_align, len) {
                Some((size, _)) => Some(size),
                None => None,
            },
            Self::Enum {
                tag_bytes,
                payload_size,
                payload_align,
            } => match enum_layout_bytes(tag_bytes, payload_size, payload_align) {
                Some((size, _)) => Some(size),
                None => None,
            },
        }
    }

    /// Returns the required alignment in bytes for this layout kind.
    #[must_use]
    pub const fn align_bytes(self) -> u32 {
        match self {
            Self::Unit | Self::Bool | Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::I64 | Self::U64 | Self::F64 | Self::Str | Self::Slice | Self::Vec => 8,
            Self::I128 | Self::U128 => 16,
            Self::Array { elem_align, .. } => {
                if elem_align == 0 {
                    1
                } else {
                    elem_align
                }
            }
            Self::Enum {
                tag_bytes,
                payload_align,
                ..
            } => {
                let ta = if tag_bytes == 0 { 1 } else { tag_bytes };
                let pa = if payload_align == 0 { 1 } else { payload_align };
                if ta >= pa { ta } else { pa }
            }
        }
    }
}

/// Rounds `offset` upward to the next multiple of non-zero `align`, returning `None` on invalid input or overflow.
#[must_use]
pub const fn align_up_u32(offset: u32, align: u32) -> Option<u32> {
    if align == 0 {
        return None;
    }
    let rem = offset % align;
    if rem == 0 {
        Some(offset)
    } else {
        offset.checked_add(align - rem)
    }
}

/// Returns the canonical byte size for a named scalar or built-in compound type (`U8..U128`, `I8..I128`, `F32`, `F64`, `Bool`, `Str`, `Slice`, `Vec`, `Outcome4`).
#[must_use]
pub fn scalar_size_bytes(type_name: &str) -> Option<u32> {
    match type_name {
        "Unit" => Some(0),
        "Bool" | "I8" | "U8" => Some(1),
        "I16" | "U16" => Some(2),
        "I32" | "U32" | "F32" => Some(4),
        "I64" | "U64" | "F64" => Some(8),
        "I128" | "U128" | "Str" | "Slice" => Some(16),
        "Vec" | "Outcome4" => Some(24),
        _ => None,
    }
}

/// Returns the canonical byte alignment for a named scalar or built-in compound type (`U8..U128`, `I8..I128`, `F32`, `F64`, `Bool`, `Str`, `Slice`, `Vec`, `Outcome4`).
#[must_use]
pub fn scalar_align_bytes(type_name: &str) -> Option<u32> {
    match type_name {
        "Unit" | "Bool" | "I8" | "U8" => Some(1),
        "I16" | "U16" => Some(2),
        "I32" | "U32" | "F32" => Some(4),
        "I64" | "U64" | "F64" | "Str" | "Slice" | "Vec" | "Outcome4" => Some(8),
        "I128" | "U128" => Some(16),
        _ => None,
    }
}

/// Computes `(size_bytes, align_bytes)` for a fixed-length inline array `[T; len]`.
#[must_use]
pub const fn array_layout_bytes(elem_size: u32, elem_align: u32, len: u32) -> Option<(u32, u32)> {
    let Some(stride) = align_up_u32(elem_size, elem_align) else {
        return None;
    };
    let Some(total) = stride.checked_mul(len) else {
        return None;
    };
    Some((total, elem_align))
}

/// Computes `(size_bytes, align_bytes)` for a tagged enum under `GFABI1` stable layout.
#[must_use]
pub const fn enum_layout_bytes(
    tag_bytes: u32,
    payload_size: u32,
    payload_align: u32,
) -> Option<(u32, u32)> {
    if tag_bytes == 0 || payload_align == 0 {
        return None;
    }
    let overall_align = if tag_bytes >= payload_align {
        tag_bytes
    } else {
        payload_align
    };
    let Some(payload_offset) = align_up_u32(tag_bytes, payload_align) else {
        return None;
    };
    let Some(raw_end) = payload_offset.checked_add(payload_size) else {
        return None;
    };
    let Some(total) = align_up_u32(raw_end, overall_align) else {
        return None;
    };
    Some((total, overall_align))
}

/// Integer/float comparison predicate stored in `UpqNode::c` for `ICmp`/`FCmp`.
#[repr(u32)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum CmpPred {
    Eq = 0,
    Ne = 1,
    LtS = 2,
    LeS = 3,
    GtS = 4,
    GeS = 5,
    LtU = 6,
    LeU = 7,
    GtU = 8,
    GeU = 9,
}

impl CmpPred {
    const ALL: [Self; 10] = [
        Self::Eq,
        Self::Ne,
        Self::LtS,
        Self::LeS,
        Self::GtS,
        Self::GeS,
        Self::LtU,
        Self::LeU,
        Self::GtU,
        Self::GeU,
    ];

    /// Converts a raw `u32` opcode operand into a [`CmpPred`], returning `None` if out of range.
    #[must_use]
    pub const fn from_u32(raw: u32) -> Option<Self> {
        if (raw as usize) < Self::ALL.len() {
            Some(Self::ALL[raw as usize])
        } else {
            None
        }
    }

    /// Returns the canonical `u32` encoding for this comparison predicate.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// Canonical compiler-recognized runtime intrinsics lowered by codegen.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum BuiltinIntrinsic {
    PrintI64,
    WriteStdout,
    Trap,
}

impl BuiltinIntrinsic {
    /// Returns the runtime linker symbol name associated with this intrinsic.
    #[must_use]
    pub const fn symbol_name(self) -> &'static str {
        match self {
            Self::PrintI64 => "__gift_print_i64",
            Self::WriteStdout => "__gift_write_stdout",
            Self::Trap => "__gift_trap",
        }
    }

    /// Resolves a source-level or linker symbol name to its [`BuiltinIntrinsic`], if recognized.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "__gift_print_i64" | "print_i64" | "print" => Some(Self::PrintI64),
            "__gift_write_stdout" | "write_stdout" => Some(Self::WriteStdout),
            "__gift_trap" | "trap" => Some(Self::Trap),
            _ => None,
        }
    }

    /// Resolves the print intrinsic for raw type handle `ty` (`TY_STR.raw()` -> `WriteStdout`, otherwise `PrintI64`).
    #[must_use]
    pub const fn resolve_print_for_ty(ty: u32) -> Self {
        if ty == TY_STR.raw() {
            Self::WriteStdout
        } else {
            Self::PrintI64
        }
    }
}

/// Module-level type descriptor indexed by [`TypeId`].
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct IrTypeInfo {
    pub id: TypeId,
    pub name: String,
    pub is_copy: bool,
    pub is_linear: bool,
    pub is_secret: bool,
    pub field_count: u32,
    pub size_bytes: u32,
    pub align_bytes: u32,
}

/// Module-level function signature and zone/effect metadata.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct IrFnSig {
    pub fn_def_id: u64,
    pub name: String,
    pub param_count: u32,
    pub param_types: Vec<TypeId>,
    pub ret_type: TypeId,
    pub zone: ZoneTag,
    pub forbid_cow_clone: bool,
    pub declared_effects: Vec<u32>,
    pub unwind_tier: UnwindTier,
}

/// Module-level contract or specification clause attached to a compilation unit.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct ContractDef {
    pub kind: String,
    pub name: Option<String>,
    pub expr_src: String,
}

/// Complete lowered GPQ-SSA module bundling types, effects, signatures, arenas, and contracts.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct UpqModule {
    pub name: String,
    pub types: Vec<IrTypeInfo>,
    pub effect_names: Vec<String>,
    pub fn_sigs: Vec<IrFnSig>,
    pub functions: Vec<UpqFunctionArena>,
    pub contracts: Vec<ContractDef>,
    pub entry_fn_id: Option<u64>,
    pub fn_param_names: BTreeMap<u64, Vec<String>>,
    /// Source-level `bind` local variable names keyed by `fn_def_id -> (node_id -> name)`.
    pub fn_local_names: BTreeMap<u64, BTreeMap<u32, String>>,
    /// Source-level record field declarations keyed by `type_id.raw() -> Vec<(field_name, field_type)>`.
    pub type_fields: BTreeMap<u32, Vec<(String, TypeId)>>,
    /// Type IDs declared via `port` (capability interfaces rather than value structs).
    pub port_type_ids: BTreeSet<u32>,
    /// Ordered variant names for nominal sum/enum types keyed by `TypeId::raw()`.
    pub enum_variants: BTreeMap<u32, Vec<String>>,
}

impl UpqModule {
    /// Reserved key in `fn_local_names` backing the module-wide UTF-8 string literal pool
    /// without altering `UpqModule`'s public struct fields.
    const STR_LIT_POOL_KEY: u64 = u64::MAX;

    /// Reserved key in `fn_local_names` storing encoded [`crate::types::IrCompoundLayout`]
    /// metadata keyed by `TypeId::raw()`.
    const COMPOUND_LAYOUT_POOL_KEY: u64 = u64::MAX - 1;

    /// Creates an empty [`UpqModule`] with the given module `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Interns the 6 canonical primitive types idempotently (`Unit`..`Str`).
    pub fn intern_default_types(&mut self) {
        const DEFAULTS: [(TypeId, &str, bool, u32, u32, u32); 6] = [
            (TY_UNIT, "Unit", true, 0, 0, 1),
            (TY_BOOL, "Bool", true, 0, 1, 1),
            (TY_I64, "I64", true, 0, 8, 8),
            (TY_U64, "U64", true, 0, 8, 8),
            (TY_F64, "F64", true, 0, 8, 8),
            (TY_STR, "Str", false, 2, 16, 8),
        ];
        for (id, name, is_copy, field_count, size_bytes, align_bytes) in DEFAULTS {
            if !self.types.iter().any(|t| t.id == id) {
                self.types.push(IrTypeInfo {
                    id,
                    name: String::from(name),
                    is_copy,
                    is_linear: false,
                    is_secret: false,
                    field_count,
                    size_bytes,
                    align_bytes,
                });
            }
        }
    }

    /// Returns the lowered function arena matching `name`, if present.
    #[must_use]
    pub fn find_fn_by_name(&self, name: &str) -> Option<&UpqFunctionArena> {
        self.find_fn_by_id(self.find_sig_by_name(name)?.fn_def_id)
    }

    /// Returns the lowered function arena matching `fn_def_id`, if present.
    #[must_use]
    pub fn find_fn_by_id(&self, fn_def_id: u64) -> Option<&UpqFunctionArena> {
        self.functions.iter().find(|f| f.fn_def_id == fn_def_id)
    }

    /// Returns the function signature matching `name`, if present.
    #[must_use]
    pub fn find_sig_by_name(&self, name: &str) -> Option<&IrFnSig> {
        self.fn_sigs.iter().find(|s| s.name == name)
    }

    /// Returns the function signature matching `fn_def_id`, if present.
    #[must_use]
    pub fn find_sig_by_id(&self, fn_def_id: u64) -> Option<&IrFnSig> {
        self.fn_sigs.iter().find(|s| s.fn_def_id == fn_def_id)
    }

    /// Returns the type metadata entry for `id`, if interned.
    #[must_use]
    pub fn type_by_id(&self, id: TypeId) -> Option<&IrTypeInfo> {
        self.types.iter().find(|t| t.id == id)
    }

    /// Returns the source-level parameter name at `idx` for `fn_def_id`, if recorded.
    #[must_use]
    pub fn param_name(&self, fn_def_id: u64, idx: usize) -> Option<&str> {
        self.fn_param_names
            .get(&fn_def_id)?
            .get(idx)
            .map(String::as_str)
    }

    /// Returns the source-level local binding name for `(fn_def_id, node_id)`, if recorded.
    #[must_use]
    pub fn local_name(&self, fn_def_id: u64, node_id: u32) -> Option<&str> {
        if fn_def_id == Self::STR_LIT_POOL_KEY || fn_def_id == Self::COMPOUND_LAYOUT_POOL_KEY {
            return None;
        }
        self.fn_local_names
            .get(&fn_def_id)?
            .get(&node_id)
            .map(String::as_str)
    }

    /// Interns a UTF-8 string literal into the module string pool and returns its stable `u32` symbol ID.
    ///
    /// Identical string contents deduplicate deterministically to the same `sym_id`.
    pub fn intern_str_lit(&mut self, text: &str) -> u32 {
        let pool = self
            .fn_local_names
            .entry(Self::STR_LIT_POOL_KEY)
            .or_default();
        if let Some((&sym_id, _)) = pool.iter().find(|(_, existing)| existing.as_str() == text) {
            return sym_id;
        }
        let next_id = pool.keys().next_back().map_or(0, |last| {
            last.checked_add(1)
                .expect("UpqModule string literal pool overflow")
        });
        pool.insert(next_id, String::from(text));
        next_id
    }

    /// Resolves an interned UTF-8 string literal by its `sym_id`, returning `None` if absent.
    #[must_use]
    pub fn resolve_str_lit(&self, sym_id: u32) -> Option<&str> {
        self.fn_local_names
            .get(&Self::STR_LIT_POOL_KEY)?
            .get(&sym_id)
            .map(String::as_str)
    }

    /// Returns the ordered `(field_name, field_type)` slice for record type `id`, if recorded.
    #[must_use]
    pub fn fields_of(&self, id: TypeId) -> Option<&[(String, TypeId)]> {
        self.type_fields.get(&id.raw()).map(Vec::as_slice)
    }

    /// Returns `true` if `id` was declared as a `port` capability interface.
    #[must_use]
    pub fn is_port_type(&self, id: TypeId) -> bool {
        self.port_type_ids.contains(&id.raw())
    }

    /// Registers the ordered variant names for a nominal enum [`TypeId`].
    pub fn register_enum_variants(&mut self, ty: TypeId, variants: Vec<String>) {
        self.enum_variants.insert(ty.raw(), variants);
    }

    /// Returns the ordered variant names for a nominal enum [`TypeId`], if registered.
    #[must_use]
    pub fn enum_variants_of(&self, ty: TypeId) -> Option<&[String]> {
        self.enum_variants.get(&ty.raw()).map(Vec::as_slice)
    }

    /// Registers serialized non-scalar compound layout metadata for [`TypeId`].
    pub fn register_compound_layout(
        &mut self,
        ty: TypeId,
        layout: &crate::types::IrCompoundLayout,
    ) {
        self.fn_local_names
            .entry(Self::COMPOUND_LAYOUT_POOL_KEY)
            .or_default()
            .insert(ty.raw(), layout.encode());
    }

    /// Resolves non-scalar compound layout metadata for [`TypeId`], if registered.
    #[must_use]
    pub fn compound_layout_of(&self, ty: TypeId) -> Option<crate::types::IrCompoundLayout> {
        let raw = self
            .fn_local_names
            .get(&Self::COMPOUND_LAYOUT_POOL_KEY)?
            .get(&ty.raw())?;
        crate::types::IrCompoundLayout::decode(raw)
    }

    /// Returns field count for struct [`TypeId`], falling back to `fields_of`.
    #[must_use]
    pub fn struct_field_count(&self, ty: TypeId) -> Option<usize> {
        if let Some(crate::types::IrCompoundLayout::Struct { fields, .. }) =
            self.compound_layout_of(ty)
        {
            return Some(fields.len());
        }
        self.fields_of(ty).map(<[(String, TypeId)]>::len)
    }

    /// Returns payload field types for `(ty, tag)` when `ty` is a registered payload enum.
    #[must_use]
    pub fn enum_variant_payloads_of(&self, ty: TypeId, tag: u32) -> Option<Vec<TypeId>> {
        let crate::types::IrCompoundLayout::Enum { variants, .. } = self.compound_layout_of(ty)?
        else {
            return None;
        };
        variants
            .into_iter()
            .find(|v| v.tag == tag)
            .map(|v| v.payload_fields.into_iter().map(|f| f.ty).collect())
    }

    /// Returns element [`TypeId`] when `ty` is a registered slice or fixed-length array.
    #[must_use]
    pub fn slice_or_array_elem_of(&self, ty: TypeId) -> Option<TypeId> {
        match self.compound_layout_of(ty)? {
            crate::types::IrCompoundLayout::Array { elem, .. }
            | crate::types::IrCompoundLayout::Slice { elem, .. } => Some(elem),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct BlockBuffer {
    nodes: Vec<(NodeId, UpqNode, TypeId, DebugSpan)>,
    preds: Vec<BlockId>,
    succs: Vec<BlockId>,
    idom: BlockId,
    loop_depth_and_flags: u32,
}

impl BlockBuffer {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            preds: Vec::new(),
            succs: Vec::new(),
            idom: BlockId::NONE,
            loop_depth_and_flags: 0,
        }
    }
}

/// Per-block CFG staging builder that flattens buffered blocks into a contiguous [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct CfgBuilder {
    blocks: Vec<BlockBuffer>,
    current: Option<BlockId>,
    ext_operands: Vec<u32>,
    next_provisional_node: u32,
}

impl CfgBuilder {
    /// Creates an empty [`CfgBuilder`] with no blocks and no active insertion point.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn assert_block(&self, block: BlockId, ctx: &str) {
        assert!(
            block.is_some() && block.index() < self.blocks.len(),
            "CfgBuilder::{ctx}: invalid BlockId({})",
            block.raw()
        );
    }

    /// Allocates and appends a new empty basic block, returning its [`BlockId`].
    pub fn new_block(&mut self) -> BlockId {
        let idx = u32::try_from(self.blocks.len()).expect("CfgBuilder block count overflow");
        self.blocks.push(BlockBuffer::new());
        BlockId(idx)
    }

    /// Sets the active insertion block used by subsequent [`Self::emit`] calls.
    pub fn switch_to_block(&mut self, block: BlockId) {
        self.assert_block(block, "switch_to_block");
        self.current = Some(block);
    }

    /// Returns the currently selected insertion block, if any.
    #[must_use]
    pub const fn current_block(&self) -> Option<BlockId> {
        self.current
    }

    /// Returns the total number of basic blocks allocated in this builder.
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Returns `true` if `block` exists and its last emitted node is a CFG terminator.
    #[must_use]
    pub fn is_block_terminated(&self, block: BlockId) -> bool {
        block.is_some()
            && self
                .blocks
                .get(block.index())
                .and_then(|b| b.nodes.last())
                .and_then(|(_, node, _, _)| node.opcode())
                .is_some_and(OpCode::is_terminator)
    }

    /// Emits `node` with type `ty` and source `span` into the current insertion block.
    pub fn emit(&mut self, node: UpqNode, ty: TypeId, span: DebugSpan) -> NodeId {
        let block = self
            .current
            .expect("CfgBuilder::emit called before switch_to_block");
        self.emit_in(block, node, ty, span)
    }

    /// Emits `node` with type `ty` and source `span` directly into `block`.
    pub fn emit_in(
        &mut self,
        block: BlockId,
        node: UpqNode,
        ty: TypeId,
        span: DebugSpan,
    ) -> NodeId {
        self.assert_block(block, "emit_in");
        let id = NodeId(self.next_provisional_node);
        self.next_provisional_node = self
            .next_provisional_node
            .checked_add(1)
            .expect("CfgBuilder node count overflow");
        self.blocks[block.index()].nodes.push((id, node, ty, span));
        id
    }

    /// Records a directed CFG edge from `from` to `to`, deduplicating predecessors and successors.
    pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
        self.assert_block(from, "add_edge: invalid source");
        self.assert_block(to, "add_edge: invalid target");
        if !self.blocks[from.index()].succs.contains(&to) {
            self.blocks[from.index()].succs.push(to);
        }
        if !self.blocks[to.index()].preds.contains(&from) {
            self.blocks[to.index()].preds.push(from);
        }
    }

    /// Appends variable-length extended operands and returns their `(offset, len)` slice coordinates.
    pub fn push_ext_operands(&mut self, operands: &[u32]) -> (u32, u32) {
        let offset = u32::try_from(self.ext_operands.len())
            .expect("CfgBuilder ext_operands offset overflow");
        let len = u32::try_from(operands.len()).expect("CfgBuilder ext_operands len overflow");
        self.ext_operands.extend_from_slice(operands);
        (offset, len)
    }

    /// Records the immediate dominator `idom` for `block`.
    pub fn set_idom(&mut self, block: BlockId, idom: BlockId) {
        self.assert_block(block, "set_idom");
        self.blocks[block.index()].idom = idom;
    }

    /// Records the packed loop depth and block flags word for `block`.
    pub fn set_loop_depth_and_flags(&mut self, block: BlockId, loop_depth_and_flags: u32) {
        self.assert_block(block, "set_loop_depth_and_flags");
        self.blocks[block.index()].loop_depth_and_flags = loop_depth_and_flags;
    }

    /// Finalizes all staged blocks into a contiguous [`UpqFunctionArena`].
    #[must_use]
    pub fn finish(self, fn_def_id: u64, epoch: u64) -> UpqFunctionArena {
        self.finish_with_node_map(fn_def_id, epoch).0
    }

    /// Finalizes all staged blocks into an [`UpqFunctionArena`] along with the provisional-to-final [`NodeId`] map.
    #[must_use]
    pub fn finish_with_node_map(
        self,
        fn_def_id: u64,
        epoch: u64,
    ) -> (UpqFunctionArena, Vec<NodeId>) {
        let mut arena = UpqFunctionArena::new(fn_def_id, epoch);
        arena.ext_operands = self.ext_operands;
        let mut node_map = vec![NodeId::NONE; self.next_provisional_node as usize];
        let push_edges = |arena: &mut UpqFunctionArena, edges: &[BlockId]| -> (u32, u32) {
            if edges.is_empty() {
                (0, 0)
            } else {
                let raw: Vec<u32> = edges.iter().map(|b| b.raw()).collect();
                arena.push_ext_operands(&raw)
            }
        };
        for buf in self.blocks {
            let node_start =
                u32::try_from(arena.nodes.len()).expect("UpqFunctionArena node_start overflow");
            let node_len =
                u32::try_from(buf.nodes.len()).expect("UpqFunctionArena block node_len overflow");
            for (provisional_id, node, ty, span) in buf.nodes {
                node_map[provisional_id.index()] = arena.push_node(node, ty, span);
            }
            let (pred_start, pred_len) = push_edges(&mut arena, &buf.preds);
            let (succ_start, succ_len) = push_edges(&mut arena, &buf.succs);
            arena.push_block(BlockSpan {
                node_start,
                node_len,
                pred_start,
                pred_len,
                succ_start,
                succ_len,
                idom: buf.idom,
                loop_depth_and_flags: buf.loop_depth_and_flags,
            });
        }
        (arena, node_map)
    }
}

#[cfg(test)]
#[path = "module_tests.rs"]
mod tests;
