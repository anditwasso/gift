//! Module-level GPQ-SSA IR container, type/signature metadata, comparison
//! predicates, builtin intrinsics, and per-block CFG builder (`CfgBuilder`).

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

    #[must_use]
    pub const fn from_u32(raw: u32) -> Option<Self> {
        if (raw as usize) < Self::ALL.len() {
            Some(Self::ALL[raw as usize])
        } else {
            None
        }
    }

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
    #[must_use]
    pub const fn symbol_name(self) -> &'static str {
        match self {
            Self::PrintI64 => "__gift_print_i64",
            Self::WriteStdout => "__gift_write_stdout",
            Self::Trap => "__gift_trap",
        }
    }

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
}

impl UpqModule {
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

    #[must_use]
    pub fn find_fn_by_name(&self, name: &str) -> Option<&UpqFunctionArena> {
        self.find_fn_by_id(self.find_sig_by_name(name)?.fn_def_id)
    }

    #[must_use]
    pub fn find_fn_by_id(&self, fn_def_id: u64) -> Option<&UpqFunctionArena> {
        self.functions.iter().find(|f| f.fn_def_id == fn_def_id)
    }

    #[must_use]
    pub fn find_sig_by_name(&self, name: &str) -> Option<&IrFnSig> {
        self.fn_sigs.iter().find(|s| s.name == name)
    }

    #[must_use]
    pub fn find_sig_by_id(&self, fn_def_id: u64) -> Option<&IrFnSig> {
        self.fn_sigs.iter().find(|s| s.fn_def_id == fn_def_id)
    }

    #[must_use]
    pub fn type_by_id(&self, id: TypeId) -> Option<&IrTypeInfo> {
        self.types.iter().find(|t| t.id == id)
    }

    #[must_use]
    pub fn param_name(&self, fn_def_id: u64, idx: usize) -> Option<&str> {
        self.fn_param_names
            .get(&fn_def_id)?
            .get(idx)
            .map(String::as_str)
    }

    #[must_use]
    pub fn local_name(&self, fn_def_id: u64, node_id: u32) -> Option<&str> {
        self.fn_local_names
            .get(&fn_def_id)?
            .get(&node_id)
            .map(String::as_str)
    }

    #[must_use]
    pub fn fields_of(&self, id: TypeId) -> Option<&[(String, TypeId)]> {
        self.type_fields.get(&id.raw()).map(Vec::as_slice)
    }

    #[must_use]
    pub fn is_port_type(&self, id: TypeId) -> bool {
        self.port_type_ids.contains(&id.raw())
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

    pub fn new_block(&mut self) -> BlockId {
        let idx = u32::try_from(self.blocks.len()).expect("CfgBuilder block count overflow");
        self.blocks.push(BlockBuffer::new());
        BlockId(idx)
    }

    pub fn switch_to_block(&mut self, block: BlockId) {
        self.assert_block(block, "switch_to_block");
        self.current = Some(block);
    }

    #[must_use]
    pub const fn current_block(&self) -> Option<BlockId> {
        self.current
    }

    #[must_use]
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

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

    pub fn emit(&mut self, node: UpqNode, ty: TypeId, span: DebugSpan) -> NodeId {
        let block = self
            .current
            .expect("CfgBuilder::emit called before switch_to_block");
        self.emit_in(block, node, ty, span)
    }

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

    pub fn push_ext_operands(&mut self, operands: &[u32]) -> (u32, u32) {
        let offset = u32::try_from(self.ext_operands.len())
            .expect("CfgBuilder ext_operands offset overflow");
        let len = u32::try_from(operands.len()).expect("CfgBuilder ext_operands len overflow");
        self.ext_operands.extend_from_slice(operands);
        (offset, len)
    }

    pub fn set_idom(&mut self, block: BlockId, idom: BlockId) {
        self.assert_block(block, "set_idom");
        self.blocks[block.index()].idom = idom;
    }

    pub fn set_loop_depth_and_flags(&mut self, block: BlockId, loop_depth_and_flags: u32) {
        self.assert_block(block, "set_loop_depth_and_flags");
        self.blocks[block.index()].loop_depth_and_flags = loop_depth_and_flags;
    }

    #[must_use]
    pub fn finish(self, fn_def_id: u64, epoch: u64) -> UpqFunctionArena {
        self.finish_with_node_map(fn_def_id, epoch).0
    }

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
mod tests {
    use super::*;
    use crate::upq::{MultGrade, NodeFlags, NodeMeta, OperandEnc};

    fn const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
    }

    fn term_node(op: OpCode, unwind: UnwindTier, a: u32, b: u32, c: u32) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(ZoneTag::ZoneA, unwind, MultGrade::Zero, OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            a,
            b,
            c,
        )
    }

    #[test]
    fn cmp_pred_roundtrip_and_invalid_rejected() {
        for (raw, pred) in CmpPred::ALL.iter().copied().enumerate() {
            let raw = raw as u32;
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
            assert_eq!(BuiltinIntrinsic::from_name(intr.symbol_name()), Some(intr));
        }
        assert_eq!(BuiltinIntrinsic::from_name("unknown_fn"), None);
    }

    #[test]
    fn upq_module_default_types_and_function_lookup() {
        let mut module = UpqModule::new("demo");
        assert_eq!(module.name, "demo");
        assert!(module.types.is_empty());
        module.intern_default_types();
        module.intern_default_types();
        assert_eq!(module.types.len(), 6);
        for (id, name) in [
            (TY_UNIT, "Unit"),
            (TY_BOOL, "Bool"),
            (TY_I64, "I64"),
            (TY_U64, "U64"),
            (TY_F64, "F64"),
            (TY_STR, "Str"),
        ] {
            assert_eq!(module.type_by_id(id).map(|t| t.name.as_str()), Some(name));
        }

        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);
        let c0 = builder.emit(const_i64(42), TY_I64, DebugSpan::DUMMY);
        builder.emit(
            term_node(OpCode::Return, UnwindTier::NoUnwind, c0.raw(), 0, 0),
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

        assert_eq!(
            module.find_fn_by_id(7).map(UpqFunctionArena::node_count),
            Some(2)
        );
        assert_eq!(module.find_fn_by_name("main").map(|f| f.fn_def_id), Some(7));
        assert!(module.find_fn_by_name("missing").is_none());
        assert!(module.find_fn_by_id(999).is_none());
        assert_eq!(
            module.find_sig_by_name("main").map(|s| s.ret_type),
            Some(TY_I64)
        );
        assert_eq!(
            module.find_sig_by_id(7).map(|s| s.name.as_str()),
            Some("main")
        );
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
        let (b0, b1, b2) = (
            builder.new_block(),
            builder.new_block(),
            builder.new_block(),
        );
        let (ext_off, ext_len) = builder.push_ext_operands(&[10, 20]);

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
        let v1 = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let ret1 = builder.emit(
            term_node(OpCode::Return, UnwindTier::NoUnwind, v1.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        assert!(builder.is_block_terminated(b1));
        assert!(!builder.is_block_terminated(b0));

        builder.switch_to_block(b0);
        let br0 = builder.emit(
            term_node(
                OpCode::Branch,
                UnwindTier::NoUnwind,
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
            term_node(OpCode::Trap, UnwindTier::BoundedAbort, 0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        for (from, to) in [(b0, b1), (b0, b2), (b0, b1)] {
            builder.add_edge(from, to);
        }
        builder.set_idom(b1, b0);
        builder.set_idom(b2, b0);

        let (arena, node_map) = builder.finish_with_node_map(42, 3);
        assert!(arena.validate());
        assert_eq!(
            (
                arena.fn_def_id,
                arena.spine_epoch,
                arena.block_count(),
                arena.node_count()
            ),
            (42, 3, 3, 5)
        );
        assert_eq!(arena.ext_slice(ext_off, ext_len), Some(&[10, 20][..]));

        let (s0, s1, s2) = (
            arena.block(b0).expect("b0"),
            arena.block(b1).expect("b1"),
            arena.block(b2).expect("b2"),
        );
        assert_eq!((s0.node_start, s0.node_len), (0, 2));
        assert_eq!((s1.node_start, s1.node_len), (2, 2));
        assert_eq!((s2.node_start, s2.node_len), (4, 1));
        assert_eq!((s1.idom, s2.idom), (b0, b0));
        assert_eq!(
            arena.ext_slice(s0.succ_start, s0.succ_len),
            Some(&[b1.raw(), b2.raw()][..])
        );
        assert_eq!(
            arena.ext_slice(s1.pred_start, s1.pred_len),
            Some(&[b0.raw()][..])
        );
        assert_eq!(
            arena.ext_slice(s2.pred_start, s2.pred_len),
            Some(&[b0.raw()][..])
        );
        for (prov, expected) in [(cond, 0), (br0, 1), (v1, 2), (ret1, 3), (trap2, 4)] {
            assert_eq!(node_map[prov.index()], NodeId(expected));
        }
    }
}
