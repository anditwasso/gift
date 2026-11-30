//! Module-level GPQ-SSA IR container, type/signature metadata, comparison
//! predicates, builtin intrinsics, and per-block CFG builder (`CfgBuilder`).
//!
//! Builds directly on [`crate::upq`] (`UpqFunctionArena`, `UpqNode`, `OpCode`,
//! `BlockSpan`, `NodeId`, `BlockId`, `TypeId`, `ZoneTag`, `UnwindTier`) with
//! zero external dependencies and `#![forbid(unsafe_code)]`.

use std::collections::BTreeMap;

use crate::span::DebugSpan;
use crate::upq::{
    BlockId, BlockSpan, NodeId, OpCode, TypeId, UnwindTier, UpqFunctionArena, UpqNode, ZoneTag,
};

/// Canonical default [`TypeId`] for `Unit` (`0`).
pub const TY_UNIT: TypeId = TypeId(0);
/// Canonical default [`TypeId`] for `Bool` (`1`).
pub const TY_BOOL: TypeId = TypeId(1);
/// Canonical default [`TypeId`] for `I64` (`2`).
pub const TY_I64: TypeId = TypeId(2);
/// Canonical default [`TypeId`] for `U64` (`3`).
pub const TY_U64: TypeId = TypeId(3);
/// Canonical default [`TypeId`] for `F64` (`4`).
pub const TY_F64: TypeId = TypeId(4);
/// Canonical default [`TypeId`] for `Str` (`5`).
pub const TY_STR: TypeId = TypeId(5);

/// Integer and floating-point comparison predicate stored in `UpqNode::c`
/// for [`OpCode::ICmp`] and [`OpCode::FCmp`].
#[repr(u32)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum CmpPred {
    /// Equal (`==`).
    Eq = 0,
    /// Not equal (`!=`).
    Ne = 1,
    /// Signed less-than (`<`).
    LtS = 2,
    /// Signed less-than-or-equal (`<=`).
    LeS = 3,
    /// Signed greater-than (`>`).
    GtS = 4,
    /// Signed greater-than-or-equal (`>=`).
    GeS = 5,
    /// Unsigned less-than (`<`).
    LtU = 6,
    /// Unsigned less-than-or-equal (`<=`).
    LeU = 7,
    /// Unsigned greater-than (`>`).
    GtU = 8,
    /// Unsigned greater-than-or-equal (`>=`).
    GeU = 9,
}

impl CmpPred {
    /// Decodes a raw `u32` predicate discriminant, returning `None` for out-of-range values.
    #[must_use]
    pub const fn from_u32(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::Eq),
            1 => Some(Self::Ne),
            2 => Some(Self::LtS),
            3 => Some(Self::LeS),
            4 => Some(Self::GtS),
            5 => Some(Self::GeS),
            6 => Some(Self::LtU),
            7 => Some(Self::LeU),
            8 => Some(Self::GtU),
            9 => Some(Self::GeU),
            _ => None,
        }
    }

    /// Returns the raw `u32` predicate discriminant (`0..=9`).
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// Canonical compiler-recognized runtime intrinsics lowered by codegen.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum BuiltinIntrinsic {
    /// Print a signed 64-bit integer to stdout.
    PrintI64,
    /// Write a UTF-8 byte slice / string to stdout.
    WriteStdout,
    /// Immediately abort execution via deterministic trap.
    Trap,
}

impl BuiltinIntrinsic {
    /// Returns the canonical intrinsic symbol name.
    #[must_use]
    pub const fn symbol_name(self) -> &'static str {
        match self {
            Self::PrintI64 => "__gift_print_i64",
            Self::WriteStdout => "__gift_write_stdout",
            Self::Trap => "__gift_trap",
        }
    }

    /// Resolves a canonical intrinsic symbol name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "__gift_print_i64" | "print_i64" => Some(Self::PrintI64),
            "__gift_write_stdout" | "write_stdout" => Some(Self::WriteStdout),
            "__gift_trap" | "trap" => Some(Self::Trap),
            _ => None,
        }
    }
}

/// Module-level type descriptor indexed by [`TypeId`].
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct IrTypeInfo {
    /// Interned type identifier.
    pub id: TypeId,
    /// Canonical type name.
    pub name: String,
    /// Whether values of this type may be implicitly bitwise-copied.
    pub is_copy: bool,
    /// Whether values of this type require linear (use-exactly-once) discipline.
    pub is_linear: bool,
    /// Whether values of this type carry constant-time secret taint.
    pub is_secret: bool,
    /// Number of fields (`0` for primitives / scalars).
    pub field_count: u32,
    /// In-memory size in bytes.
    pub size_bytes: u32,
    /// In-memory alignment in bytes (power of two).
    pub align_bytes: u32,
}

/// Module-level function signature and zone/effect metadata.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct IrFnSig {
    /// Canonical function definition identifier (matches `UpqFunctionArena::fn_def_id`).
    pub fn_def_id: u64,
    /// Canonical function name.
    pub name: String,
    /// Number of formal parameters.
    pub param_count: u32,
    /// Ordered parameter types.
    pub param_types: Vec<TypeId>,
    /// Return type.
    pub ret_type: TypeId,
    /// Execution zone (`ZoneA`, `ZoneB`, `ZoneC`, or `PolyZone`).
    pub zone: ZoneTag,
    /// Whether copy-on-write cloning is statically forbidden for this function.
    pub forbid_cow_clone: bool,
    /// Declared effect table indices (indices into `UpqModule::effect_names`).
    pub declared_effects: Vec<u32>,
    /// Unwind / error-propagation tier.
    pub unwind_tier: UnwindTier,
}

/// Module-level contract or specification clause attached to a compilation unit.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct ContractDef {
    /// Contract kind (e.g., `"requires"`, `"ensures"`, `"invariant"`).
    pub kind: String,
    /// Optional contract or target symbol name.
    pub name: Option<String>,
    /// Verbatim source expression text of the contract predicate.
    pub expr_src: String,
}

/// Complete lowered GPQ-SSA module bundling type table, effect names,
/// function signatures, function arenas, contracts, and optional entry point.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct UpqModule {
    /// Module name.
    pub name: String,
    /// Interned type descriptors.
    pub types: Vec<IrTypeInfo>,
    /// Interned effect names indexed by `IrFnSig::declared_effects`.
    pub effect_names: Vec<String>,
    /// Function signatures in declaration order.
    pub fn_sigs: Vec<IrFnSig>,
    /// Function IR arenas (`UpqFunctionArena`), linked to `fn_sigs` by `fn_def_id`.
    pub functions: Vec<UpqFunctionArena>,
    /// Module-level contract definitions.
    pub contracts: Vec<ContractDef>,
    /// Optional entry-point `fn_def_id` (e.g., `main`).
    pub entry_fn_id: Option<u64>,
    /// Human-readable formal parameter names keyed by `fn_def_id`.
    pub fn_param_names: BTreeMap<u64, Vec<String>>,
}

impl UpqModule {
    /// Creates an empty [`UpqModule`] with the given name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            types: Vec::new(),
            effect_names: Vec::new(),
            fn_sigs: Vec::new(),
            functions: Vec::new(),
            contracts: Vec::new(),
            entry_fn_id: None,
            fn_param_names: BTreeMap::new(),
        }
    }

    /// Interns the 6 canonical primitive types idempotently:
    /// `Unit=0`, `Bool=1`, `I64=2`, `U64=3`, `F64=4`, `Str=5`.
    pub fn intern_default_types(&mut self) {
        let defaults = [
            IrTypeInfo {
                id: TY_UNIT,
                name: String::from("Unit"),
                is_copy: true,
                is_linear: false,
                is_secret: false,
                field_count: 0,
                size_bytes: 0,
                align_bytes: 1,
            },
            IrTypeInfo {
                id: TY_BOOL,
                name: String::from("Bool"),
                is_copy: true,
                is_linear: false,
                is_secret: false,
                field_count: 0,
                size_bytes: 1,
                align_bytes: 1,
            },
            IrTypeInfo {
                id: TY_I64,
                name: String::from("I64"),
                is_copy: true,
                is_linear: false,
                is_secret: false,
                field_count: 0,
                size_bytes: 8,
                align_bytes: 8,
            },
            IrTypeInfo {
                id: TY_U64,
                name: String::from("U64"),
                is_copy: true,
                is_linear: false,
                is_secret: false,
                field_count: 0,
                size_bytes: 8,
                align_bytes: 8,
            },
            IrTypeInfo {
                id: TY_F64,
                name: String::from("F64"),
                is_copy: true,
                is_linear: false,
                is_secret: false,
                field_count: 0,
                size_bytes: 8,
                align_bytes: 8,
            },
            IrTypeInfo {
                id: TY_STR,
                name: String::from("Str"),
                is_copy: false,
                is_linear: false,
                is_secret: false,
                field_count: 2,
                size_bytes: 16,
                align_bytes: 8,
            },
        ];

        for info in defaults {
            if !self.types.iter().any(|existing| existing.id == info.id) {
                self.types.push(info);
            }
        }
    }

    /// Looks up a function arena by its canonical symbol `name`.
    #[must_use]
    pub fn find_fn_by_name(&self, name: &str) -> Option<&UpqFunctionArena> {
        let sig = self.fn_sigs.iter().find(|s| s.name == name)?;
        self.find_fn_by_id(sig.fn_def_id)
    }

    /// Looks up a function arena by its canonical `fn_def_id`.
    #[must_use]
    pub fn find_fn_by_id(&self, fn_def_id: u64) -> Option<&UpqFunctionArena> {
        self.functions.iter().find(|f| f.fn_def_id == fn_def_id)
    }

    /// Looks up a function signature by its canonical symbol `name`.
    #[must_use]
    pub fn find_sig_by_name(&self, name: &str) -> Option<&IrFnSig> {
        self.fn_sigs.iter().find(|s| s.name == name)
    }

    /// Looks up a function signature by its canonical `fn_def_id`.
    #[must_use]
    pub fn find_sig_by_id(&self, fn_def_id: u64) -> Option<&IrFnSig> {
        self.fn_sigs.iter().find(|s| s.fn_def_id == fn_def_id)
    }

    /// Looks up a type descriptor by its [`TypeId`].
    #[must_use]
    pub fn type_by_id(&self, id: TypeId) -> Option<&IrTypeInfo> {
        self.types.iter().find(|t| t.id == id)
    }

    /// Looks up the human-readable parameter name for `fn_def_id` at 0-based `idx`.
    #[must_use]
    pub fn param_name(&self, fn_def_id: u64, idx: usize) -> Option<&str> {
        self.fn_param_names
            .get(&fn_def_id)
            .and_then(|names| names.get(idx))
            .map(String::as_str)
    }
}

/// Internal per-block staging buffer owned by [`CfgBuilder`].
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

/// Per-block CFG staging builder that buffers [`UpqNode`]s per [`BlockId`] and
/// flattens them into a valid, contiguous [`UpqFunctionArena`] on [`CfgBuilder::finish`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct CfgBuilder {
    blocks: Vec<BlockBuffer>,
    current: Option<BlockId>,
    ext_operands: Vec<u32>,
    next_provisional_node: u32,
}

impl CfgBuilder {
    /// Creates an empty [`CfgBuilder`] with no blocks.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a new empty basic block and returns its [`BlockId`].
    pub fn new_block(&mut self) -> BlockId {
        let idx = u32::try_from(self.blocks.len()).expect("CfgBuilder block count overflow");
        self.blocks.push(BlockBuffer::new());
        BlockId(idx)
    }

    /// Selects `block` as the active insertion block for subsequent [`Self::emit`] calls.
    ///
    /// # Panics
    ///
    /// Panics if `block` is [`BlockId::NONE`] or out of bounds.
    pub fn switch_to_block(&mut self, block: BlockId) {
        assert!(
            block.is_some() && block.index() < self.blocks.len(),
            "CfgBuilder::switch_to_block: invalid BlockId({})",
            block.raw()
        );
        self.current = Some(block);
    }

    /// Returns the currently selected insertion [`BlockId`], if any.
    #[must_use]
    pub const fn current_block(&self) -> Option<BlockId> {
        self.current
    }

    /// Returns the number of allocated basic blocks.
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Returns `true` if `block` ends with a terminator [`OpCode`].
    #[must_use]
    pub fn is_block_terminated(&self, block: BlockId) -> bool {
        if block.is_none() {
            return false;
        }
        let Some(buf) = self.blocks.get(block.index()) else {
            return false;
        };
        buf.nodes
            .last()
            .and_then(|(_, node, _, _)| node.opcode())
            .is_some_and(OpCode::is_terminator)
    }

    /// Appends a node to the currently selected block and returns its provisional [`NodeId`].
    ///
    /// When blocks are populated in ascending [`BlockId`] order without interleaving
    /// emissions across blocks, provisional [`NodeId`]s equal final arena [`NodeId`]s.
    ///
    /// # Panics
    ///
    /// Panics if no current block has been selected via [`Self::switch_to_block`].
    pub fn emit(&mut self, node: UpqNode, ty: TypeId, span: DebugSpan) -> NodeId {
        let block = self
            .current
            .expect("CfgBuilder::emit called before switch_to_block");
        self.emit_in(block, node, ty, span)
    }

    /// Appends a node to an explicit `block` and returns its provisional [`NodeId`].
    ///
    /// # Panics
    ///
    /// Panics if `block` is [`BlockId::NONE`] or out of bounds, or if node count overflows `u32`.
    pub fn emit_in(
        &mut self,
        block: BlockId,
        node: UpqNode,
        ty: TypeId,
        span: DebugSpan,
    ) -> NodeId {
        assert!(
            block.is_some() && block.index() < self.blocks.len(),
            "CfgBuilder::emit_in: invalid BlockId({})",
            block.raw()
        );
        let id = NodeId(self.next_provisional_node);
        self.next_provisional_node = self
            .next_provisional_node
            .checked_add(1)
            .expect("CfgBuilder node count overflow");
        self.blocks[block.index()]
            .nodes
            .push((id, node, ty, span));
        id
    }

    /// Records a directed CFG edge `from -> to`, updating both successor and predecessor
    /// lists without introducing duplicate edges.
    ///
    /// # Panics
    ///
    /// Panics if either `from` or `to` is [`BlockId::NONE`] or out of bounds.
    pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
        assert!(
            from.is_some() && from.index() < self.blocks.len(),
            "CfgBuilder::add_edge: invalid source BlockId({})",
            from.raw()
        );
        assert!(
            to.is_some() && to.index() < self.blocks.len(),
            "CfgBuilder::add_edge: invalid target BlockId({})",
            to.raw()
        );
        if !self.blocks[from.index()].succs.contains(&to) {
            self.blocks[from.index()].succs.push(to);
        }
        if !self.blocks[to.index()].preds.contains(&from) {
            self.blocks[to.index()].preds.push(from);
        }
    }

    /// Appends out-of-line `u32` operands and returns `(offset, len)` valid in the
    /// finalized [`UpqFunctionArena::ext_operands`].
    pub fn push_ext_operands(&mut self, operands: &[u32]) -> (u32, u32) {
        let offset = u32::try_from(self.ext_operands.len())
            .expect("CfgBuilder ext_operands offset overflow");
        let len = u32::try_from(operands.len()).expect("CfgBuilder ext_operands len overflow");
        self.ext_operands.extend_from_slice(operands);
        (offset, len)
    }

    /// Sets the immediate dominator metadata for `block`.
    ///
    /// # Panics
    ///
    /// Panics if `block` is [`BlockId::NONE`] or out of bounds.
    pub fn set_idom(&mut self, block: BlockId, idom: BlockId) {
        assert!(
            block.is_some() && block.index() < self.blocks.len(),
            "CfgBuilder::set_idom: invalid BlockId({})",
            block.raw()
        );
        self.blocks[block.index()].idom = idom;
    }

    /// Sets the packed `loop_depth_and_flags` word for `block`.
    ///
    /// # Panics
    ///
    /// Panics if `block` is [`BlockId::NONE`] or out of bounds.
    pub fn set_loop_depth_and_flags(&mut self, block: BlockId, loop_depth_and_flags: u32) {
        assert!(
            block.is_some() && block.index() < self.blocks.len(),
            "CfgBuilder::set_loop_depth_and_flags: invalid BlockId({})",
            block.raw()
        );
        self.blocks[block.index()].loop_depth_and_flags = loop_depth_and_flags;
    }

    /// Finalizes all buffered blocks into a contiguous [`UpqFunctionArena`] with valid
    /// [`BlockSpan`] slices, edge lists in `ext_operands`, and 1:1 `nodes`/`types`/`debug_spans`.
    #[must_use]
    pub fn finish(self, fn_def_id: u64, epoch: u64) -> UpqFunctionArena {
        self.finish_with_node_map(fn_def_id, epoch).0
    }

    /// Finalizes all buffered blocks into a contiguous [`UpqFunctionArena`], also returning
    /// a map from each provisional [`NodeId`] returned by [`Self::emit`] to its final
    /// [`NodeId`] in the resulting arena.
    #[must_use]
    pub fn finish_with_node_map(self, fn_def_id: u64, epoch: u64) -> (UpqFunctionArena, Vec<NodeId>) {
        let mut arena = UpqFunctionArena::new(fn_def_id, epoch);
        arena.ext_operands = self.ext_operands;

        let total_nodes = self.next_provisional_node as usize;
        let mut node_map = vec![NodeId::NONE; total_nodes];

        for buf in self.blocks {
            let node_start =
                u32::try_from(arena.nodes.len()).expect("UpqFunctionArena node_start overflow");
            let node_len =
                u32::try_from(buf.nodes.len()).expect("UpqFunctionArena block node_len overflow");

            for (provisional_id, node, ty, span) in buf.nodes {
                let final_id = arena.push_node(node, ty, span);
                node_map[provisional_id.index()] = final_id;
            }

            let (pred_start, pred_len) = if buf.preds.is_empty() {
                (0, 0)
            } else {
                let pred_raw: Vec<u32> = buf.preds.iter().map(|b| b.raw()).collect();
                arena.push_ext_operands(&pred_raw)
            };

            let (succ_start, succ_len) = if buf.succs.is_empty() {
                (0, 0)
            } else {
                let succ_raw: Vec<u32> = buf.succs.iter().map(|b| b.raw()).collect();
                arena.push_ext_operands(&succ_raw)
            };

            let span = BlockSpan {
                node_start,
                node_len,
                pred_start,
                pred_len,
                succ_start,
                succ_len,
                idom: buf.idom,
                loop_depth_and_flags: buf.loop_depth_and_flags,
            };
            arena.push_block(span);
        }

        (arena, node_map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upq::{MultGrade, NodeFlags, NodeMeta, OperandEnc};

    #[test]
    fn cmp_pred_roundtrip_and_invalid_rejected() {
        let expected = [
            (0u32, CmpPred::Eq),
            (1, CmpPred::Ne),
            (2, CmpPred::LtS),
            (3, CmpPred::LeS),
            (4, CmpPred::GtS),
            (5, CmpPred::GeS),
            (6, CmpPred::LtU),
            (7, CmpPred::LeU),
            (8, CmpPred::GtU),
            (9, CmpPred::GeU),
        ];

        for (raw, pred) in expected {
            assert_eq!(CmpPred::from_u32(raw), Some(pred));
            assert_eq!(pred.as_u32(), raw);
        }

        assert_eq!(CmpPred::from_u32(10), None);
        assert_eq!(CmpPred::from_u32(u32::MAX), None);
    }

    #[test]
    fn builtin_intrinsic_symbols_roundtrip() {
        for intr in [
            BuiltinIntrinsic::PrintI64,
            BuiltinIntrinsic::WriteStdout,
            BuiltinIntrinsic::Trap,
        ] {
            let sym = intr.symbol_name();
            assert_eq!(BuiltinIntrinsic::from_name(sym), Some(intr));
        }
        assert_eq!(BuiltinIntrinsic::from_name("unknown_fn"), None);
    }

    #[test]
    fn upq_module_default_types_and_function_lookup() {
        let mut module = UpqModule::new("demo");
        assert_eq!(module.name, "demo");
        assert!(module.types.is_empty());

        module.intern_default_types();
        // Idempotent second call must not duplicate entries.
        module.intern_default_types();
        assert_eq!(module.types.len(), 6);

        assert_eq!(module.type_by_id(TY_UNIT).map(|t| t.name.as_str()), Some("Unit"));
        assert_eq!(module.type_by_id(TY_BOOL).map(|t| t.name.as_str()), Some("Bool"));
        assert_eq!(module.type_by_id(TY_I64).map(|t| t.name.as_str()), Some("I64"));
        assert_eq!(module.type_by_id(TY_U64).map(|t| t.name.as_str()), Some("U64"));
        assert_eq!(module.type_by_id(TY_F64).map(|t| t.name.as_str()), Some("F64"));
        assert_eq!(module.type_by_id(TY_STR).map(|t| t.name.as_str()), Some("Str"));

        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);
        let c0 = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                42,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                c0.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let arena = builder.finish(7, 1);
        assert!(arena.validate());

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 7,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module.entry_fn_id = Some(7);
        module.contracts.push(ContractDef {
            kind: String::from("ensures"),
            name: Some(String::from("main")),
            expr_src: String::from("result == 42"),
        });

        assert_eq!(module.find_fn_by_id(7).map(UpqFunctionArena::node_count), Some(2));
        assert_eq!(
            module.find_fn_by_name("main").map(|f| f.fn_def_id),
            Some(7)
        );
        assert!(module.find_fn_by_name("missing").is_none());
        assert!(module.find_fn_by_id(999).is_none());
        assert_eq!(module.find_sig_by_name("main").map(|s| s.ret_type), Some(TY_I64));
        assert_eq!(module.find_sig_by_id(7).map(|s| s.name.as_str()), Some("main"));

        assert!(module.fn_param_names.is_empty());
        assert_eq!(module.param_name(7, 0), None);
        module
            .fn_param_names
            .insert(7, vec![String::from("lhs"), String::from("rhs")]);
        assert_eq!(module.param_name(7, 0), Some("lhs"));
        assert_eq!(module.param_name(7, 1), Some("rhs"));
        assert_eq!(module.param_name(7, 2), None);
    }

    #[test]
    fn cfg_builder_produces_contiguous_blocks_edges_and_node_map() {
        let mut builder = CfgBuilder::new();
        let b0 = builder.new_block();
        let b1 = builder.new_block();
        let b2 = builder.new_block();

        let (ext_off, ext_len) = builder.push_ext_operands(&[10, 20]);

        // Emit into b0, then b1, then back into b0 to exercise non-sequential buffering.
        builder.switch_to_block(b0);
        let cond = builder.emit(
            UpqNode::new(
                OpCode::ConstBool,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                1,
                0,
                0,
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );

        builder.switch_to_block(b1);
        let v1 = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let ret1 = builder.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                v1.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        assert!(builder.is_block_terminated(b1));
        assert!(!builder.is_block_terminated(b0));

        // Return to b0 and emit its branch terminator.
        builder.switch_to_block(b0);
        let br0 = builder.emit(
            UpqNode::new(
                OpCode::Branch,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                cond.raw(),
                b1.raw(),
                b2.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        assert!(builder.is_block_terminated(b0));

        builder.switch_to_block(b2);
        let trap2 = builder.emit(
            UpqNode::new(
                OpCode::Trap,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::BoundedAbort,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        builder.add_edge(b0, b1);
        builder.add_edge(b0, b2);
        // Duplicate edge must be ignored.
        builder.add_edge(b0, b1);
        builder.set_idom(b1, b0);
        builder.set_idom(b2, b0);

        let (arena, node_map) = builder.finish_with_node_map(42, 3);
        assert!(arena.validate());
        assert_eq!(arena.fn_def_id, 42);
        assert_eq!(arena.spine_epoch, 3);
        assert_eq!(arena.block_count(), 3);
        assert_eq!(arena.node_count(), 5);

        // User ext_operands must remain intact at original offset.
        assert_eq!(arena.ext_slice(ext_off, ext_len), Some(&[10, 20][..]));

        // Contiguous block spans: b0=[0..2), b1=[2..4), b2=[4..5).
        let s0 = arena.block(b0).expect("b0 present");
        let s1 = arena.block(b1).expect("b1 present");
        let s2 = arena.block(b2).expect("b2 present");
        assert_eq!((s0.node_start, s0.node_len), (0, 2));
        assert_eq!((s1.node_start, s1.node_len), (2, 2));
        assert_eq!((s2.node_start, s2.node_len), (4, 1));
        assert_eq!(s1.idom, b0);
        assert_eq!(s2.idom, b0);

        // Verify CFG edges stored in ext_operands.
        assert_eq!(
            arena.ext_slice(s0.succ_start, s0.succ_len),
            Some(&[b1.raw(), b2.raw()][..])
        );
        assert_eq!(arena.ext_slice(s1.pred_start, s1.pred_len), Some(&[b0.raw()][..]));
        assert_eq!(arena.ext_slice(s2.pred_start, s2.pred_len), Some(&[b0.raw()][..]));

        // Verify provisional -> final NodeId remapping.
        assert_eq!(node_map[cond.index()], NodeId(0));
        assert_eq!(node_map[br0.index()], NodeId(1));
        assert_eq!(node_map[v1.index()], NodeId(2));
        assert_eq!(node_map[ret1.index()], NodeId(3));
        assert_eq!(node_map[trap2.index()], NodeId(4));
    }
}
