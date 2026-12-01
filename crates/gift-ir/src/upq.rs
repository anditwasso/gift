//! Frozen 16-byte `UpqNode` GPQ-SSA spine, 9-table SoA `UpqFunctionArena`,
//! and `S4` `UpqViewV1` (208B) layout.
//!
//! Bit-exact with `Gift Core v1.0` Clean Spec (`04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`,
//! `machine/upq_spine_v1.json`, and `machine/wire_protocols_v1.json`).

use core::mem::{align_of, offset_of, size_of};

use crate::span::DebugSpan;

macro_rules! define_u32_id {
    ($($(#[$doc:meta])* $name:ident;)*) => {
        $(
            $(#[$doc])*
            #[repr(transparent)]
            #[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
            pub struct $name(pub u32);

            impl $name {
                /// Sentinel value denoting absence.
                pub const NONE: Self = Self(u32::MAX);
                #[must_use]
                pub const fn is_none(self) -> bool { self.0 == u32::MAX }
                #[must_use]
                pub const fn is_some(self) -> bool { self.0 != u32::MAX }
                #[must_use]
                pub const fn raw(self) -> u32 { self.0 }
                #[must_use]
                pub const fn index(self) -> usize { self.0 as usize }
            }
        )*
    };
}

define_u32_id! {
    /// Dense index into the `UpqNode` spine array.
    NodeId;
    /// Dense index into the `block_spans` SoA table (`BlockSpan`).
    BlockId;
    /// Dense 4-byte type interning handle stored in the hot `types` SoA table.
    TypeId;
    /// Dense index into the cold `debug_spans` (`GFTSPAN1`) SoA table.
    SpanId;
}

impl TypeId {
    /// Canonical unit / void type handle (`0`).
    pub const UNIT: Self = Self(0);
}

/// Highest frozen `UpqNode::op` slot (`0x00..=0x64`, 101 opcodes).
/// Values `0x65..=0xFF` are reserved and must be rejected fail-closed.
pub const UPQ_OP_MAX_VALID: u8 = 0x64;

/// Exact count of frozen `GPQ-SSA` opcodes (`0x00..=0x64`).
pub const UPQ_OPCODE_COUNT: usize = 101;

const OP_NONE: u8 = 0;
const OP_PURE: u8 = 1 << 0;
const OP_TERM: u8 = 1 << 1;

#[derive(Copy, Clone)]
struct OpMeta {
    op: OpCode,
    name: &'static str,
    flags: u8,
}

macro_rules! define_opcodes {
    ($( $variant:ident = $code:literal => $flags:expr ),* $(,)?) => {
        /// Frozen 101-slot `GPQ-SSA` opcode table (`0x00..=0x64`).
        /// Matches `spec/machine/upq_spine_v1.json::opcode_families` verbatim.
        #[repr(u8)]
        #[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
        pub enum OpCode {
            $( $variant = $code, )*
        }

        const OP_TABLE: [OpMeta; UPQ_OPCODE_COUNT] = [
            $( OpMeta { op: OpCode::$variant, name: stringify!($variant), flags: $flags }, )*
        ];
    };
}

define_opcodes! {
    // 0x00..=0x0B: ControlFlowAndSSA (12)
    Nop = 0x00 => OP_PURE,
    Param = 0x01 => OP_PURE,
    Phi = 0x02 => OP_PURE,
    Jump = 0x03 => OP_TERM,
    Branch = 0x04 => OP_TERM,
    Switch = 0x05 => OP_TERM,
    Return = 0x06 => OP_TERM,
    Call = 0x07 => OP_NONE,
    TailCall = 0x08 => OP_TERM,
    CallIndirect = 0x09 => OP_NONE,
    Trap = 0x0A => OP_TERM,
    Unreachable = 0x0B => OP_TERM,
    // 0x0C..=0x17: ConstAndScalarCast (12)
    ConstInt = 0x0C => OP_PURE,
    ConstFloat = 0x0D => OP_PURE,
    ConstBool = 0x0E => OP_PURE,
    ConstSym = 0x0F => OP_PURE,
    ConstUnit = 0x10 => OP_PURE,
    ZeroInit = 0x11 => OP_PURE,
    SExt = 0x12 => OP_PURE,
    ZExt = 0x13 => OP_PURE,
    Trunc = 0x14 => OP_PURE,
    BitCast = 0x15 => OP_PURE,
    IntToFloat = 0x16 => OP_PURE,
    FloatToInt = 0x17 => OP_PURE,
    // 0x18..=0x2F: ArithBitwiseCmp (24)
    IAdd = 0x18 => OP_PURE,
    ISub = 0x19 => OP_PURE,
    IMul = 0x1A => OP_PURE,
    IDivS = 0x1B => OP_NONE,
    IDivU = 0x1C => OP_NONE,
    IRemS = 0x1D => OP_NONE,
    IRemU = 0x1E => OP_NONE,
    INeg = 0x1F => OP_PURE,
    FAdd = 0x20 => OP_PURE,
    FSub = 0x21 => OP_PURE,
    FMul = 0x22 => OP_PURE,
    FDiv = 0x23 => OP_PURE,
    FNeg = 0x24 => OP_PURE,
    FRem = 0x25 => OP_PURE,
    BitAnd = 0x26 => OP_PURE,
    BitOr = 0x27 => OP_PURE,
    BitXor = 0x28 => OP_PURE,
    BitNot = 0x29 => OP_PURE,
    Shl = 0x2A => OP_PURE,
    ShrU = 0x2B => OP_PURE,
    ShrS = 0x2C => OP_PURE,
    ICmp = 0x2D => OP_PURE,
    FCmp = 0x2E => OP_PURE,
    Select = 0x2F => OP_PURE,
    // 0x30..=0x3F: MemoryBorrowPerceus (16)
    StackSlot = 0x30 => OP_NONE,
    Load = 0x31 => OP_NONE,
    Store = 0x32 => OP_NONE,
    FieldAddr = 0x33 => OP_PURE,
    IndexAddr = 0x34 => OP_PURE,
    BorrowShared = 0x35 => OP_NONE,
    BorrowMut = 0x36 => OP_NONE,
    EndLoan = 0x37 => OP_NONE,
    Alloc = 0x38 => OP_NONE,
    Dup = 0x39 => OP_NONE,
    Drop = 0x3A => OP_NONE,
    DropReuse = 0x3B => OP_NONE,
    ReuseConstruct = 0x3C => OP_NONE,
    CowCheck = 0x3D => OP_NONE,
    MemCopy = 0x3E => OP_NONE,
    Fence = 0x3F => OP_NONE,
    // 0x40..=0x4B: AdtAndSlice (12)
    TupleNew = 0x40 => OP_PURE,
    TupleProj = 0x41 => OP_PURE,
    StructNew = 0x42 => OP_PURE,
    StructProj = 0x43 => OP_PURE,
    EnumNew = 0x44 => OP_PURE,
    EnumTag = 0x45 => OP_PURE,
    EnumPayload = 0x46 => OP_PURE,
    ArrayNew = 0x47 => OP_PURE,
    SliceNew = 0x48 => OP_PURE,
    SliceLen = 0x49 => OP_PURE,
    SliceGet = 0x4A => OP_NONE,
    SliceSet = 0x4B => OP_NONE,
    // 0x4C..=0x55: EffectsAndCps (10)
    EffPerform = 0x4C => OP_NONE,
    EffHandle = 0x4D => OP_NONE,
    EffResume = 0x4E => OP_NONE,
    EffAbort = 0x4F => OP_TERM,
    EvidenceGet = 0x50 => OP_PURE,
    EvidencePush = 0x51 => OP_NONE,
    EvidencePop = 0x52 => OP_NONE,
    ClosureNew = 0x53 => OP_NONE,
    ClosureEnv = 0x54 => OP_PURE,
    EpochBarrier = 0x55 => OP_NONE,
    // 0x56..=0x5E: ProofCostInfoFlow (9)
    Assert = 0x56 => OP_NONE,
    Assume = 0x57 => OP_NONE,
    ProofWitness = 0x58 => OP_PURE,
    GhostEval = 0x59 => OP_PURE,
    CostTick = 0x5A => OP_NONE,
    PotentialShift = 0x5B => OP_NONE,
    CtDeclassify = 0x5C => OP_NONE,
    CtSelect = 0x5D => OP_PURE,
    ZoneBridge = 0x5E => OP_NONE,
    // 0x5F..=0x64: VectorAndAggregate (6)
    VecSplat = 0x5F => OP_PURE,
    VecLoad = 0x60 => OP_NONE,
    VecStore = 0x61 => OP_NONE,
    VecBinOp = 0x62 => OP_PURE,
    VecReduce = 0x63 => OP_PURE,
    VecShuffle = 0x64 => OP_PURE,
}

const _: () = {
    let mut i = 0;
    while i < UPQ_OPCODE_COUNT {
        assert!(OP_TABLE[i].op as usize == i);
        i += 1;
    }
};

/// Backwards-compatible alias for [`OpCode`].
pub type UpqOp = OpCode;

impl OpCode {
    /// Total number of frozen opcodes (`101`).
    pub const COUNT: usize = UPQ_OPCODE_COUNT;

    /// Decodes a raw `u8` opcode, returning `None` for reserved slots `0x65..=0xFF`.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        if (raw as usize) < UPQ_OPCODE_COUNT {
            Some(OP_TABLE[raw as usize].op)
        } else {
            None
        }
    }

    /// Returns the frozen `u8` opcode discriminant (`0x00..=0x64`).
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Returns the canonical mnemonic name matching `spec/machine/upq_spine_v1.json`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        OP_TABLE[self as usize].name
    }

    /// Returns `true` if this opcode terminates a basic block's control flow.
    #[must_use]
    pub const fn is_terminator(self) -> bool {
        (OP_TABLE[self as usize].flags & OP_TERM) != 0
    }

    /// Returns `true` if this opcode is referentially transparent (non-trapping, pure).
    #[must_use]
    pub const fn is_pure(self) -> bool {
        (OP_TABLE[self as usize].flags & OP_PURE) != 0
    }

    /// Returns the opcode family name from `spec/machine/upq_spine_v1.json`.
    #[must_use]
    pub const fn family_name(self) -> &'static str {
        match self.as_u8() {
            0x00..=0x0B => "ControlFlowAndSSA",
            0x0C..=0x17 => "ConstAndScalarCast",
            0x18..=0x2F => "ArithBitwiseCmp",
            0x30..=0x3F => "MemoryBorrowPerceus",
            0x40..=0x4B => "AdtAndSlice",
            0x4C..=0x55 => "EffectsAndCps",
            0x56..=0x5E => "ProofCostInfoFlow",
            _ => "VectorAndAggregate",
        }
    }
}

macro_rules! define_bits2_enum {
    ($($(#[$doc:meta])* $name:ident { $v0:ident, $v1:ident, $v2:ident, $v3:ident };)*) => {
        $(
            $(#[$doc])*
            #[repr(u8)]
            #[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
            pub enum $name { #[default] $v0 = 0b00, $v1 = 0b01, $v2 = 0b10, $v3 = 0b11 }

            impl $name {
                /// Decodes from a 2-bit value (`0..=3`).
                #[must_use]
                pub const fn from_bits(bits: u8) -> Self {
                    match bits & 0b11 { 0b00 => Self::$v0, 0b01 => Self::$v1, 0b10 => Self::$v2, _ => Self::$v3 }
                }
            }
        )*
    };
}

define_bits2_enum! {
    /// 2-bit execution zone tag (`meta[1:0]`, mask `0x03`).
    ZoneTag { ZoneA, ZoneB, ZoneC, PolyZone };
    /// 2-bit unwind / error-propagation tier (`meta[3:2]`, mask `0x0C`).
    UnwindTier { NoUnwind, TypedErr, BoundedAbort, HostPanic };
    /// 2-bit multiplicity grade (`meta[5:4]`, mask `0x30`).
    MultGrade { Zero, Linear, Affine, Unrestricted };
    /// 2-bit operand payload encoding selector (`meta[7:6]`, mask `0xC0`).
    OperandEnc { Inline3, Imm64, ExtSlice, VecDesc };
}

/// Packed 1-byte `UpqNode::meta` word (`4 × 2-bit` fields, LSB0: Zone, Unwind, Mult, Enc).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct NodeMeta(pub u8);

impl NodeMeta {
    pub const ZONE_MASK: u8 = 0x03;
    pub const UNWIND_MASK: u8 = 0x0C;
    pub const MULT_MASK: u8 = 0x30;
    pub const OPERAND_ENC_MASK: u8 = 0xC0;

    /// Packs the four 2-bit metadata enums into a single byte.
    #[must_use]
    pub const fn pack(zone: ZoneTag, unwind: UnwindTier, mult: MultGrade, enc: OperandEnc) -> Self {
        Self((zone as u8) | ((unwind as u8) << 2) | ((mult as u8) << 4) | ((enc as u8) << 6))
    }

    #[must_use]
    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }
    #[must_use]
    pub const fn zone(self) -> ZoneTag {
        ZoneTag::from_bits(self.0 & Self::ZONE_MASK)
    }
    #[must_use]
    pub const fn unwind_tier(self) -> UnwindTier {
        UnwindTier::from_bits((self.0 & Self::UNWIND_MASK) >> 2)
    }
    #[must_use]
    pub const fn mult_grade(self) -> MultGrade {
        MultGrade::from_bits((self.0 & Self::MULT_MASK) >> 4)
    }
    #[must_use]
    pub const fn operand_enc(self) -> OperandEnc {
        OperandEnc::from_bits((self.0 & Self::OPERAND_ENC_MASK) >> 6)
    }
    #[must_use]
    pub const fn unpack(self) -> (ZoneTag, UnwindTier, MultGrade, OperandEnc) {
        (
            self.zone(),
            self.unwind_tier(),
            self.mult_grade(),
            self.operand_enc(),
        )
    }
}

/// 15+1 bit hot flags mask stored in `UpqNode::flags`.
/// Bit 15 (`RESERVED_ZERO = 0x8000`) MUST always be `0`.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct NodeFlags(pub u16);

impl NodeFlags {
    pub const EMPTY: Self = Self(0x0000);
    pub const IS_PURE: u16 = 0x0001;
    pub const IS_COMMUTATIVE: u16 = 0x0002;
    pub const IS_ASSOCIATIVE: u16 = 0x0004;
    pub const IS_TERMINATOR: u16 = 0x0008;
    pub const IS_CFG_PINNED: u16 = 0x0010;
    pub const IS_CT_SECRET: u16 = 0x0020;
    pub const IS_REUSE_CANDIDATE: u16 = 0x0040;
    pub const IS_ZERO_ALLOC: u16 = 0x0080;
    pub const IS_LOOP_INVARIANT: u16 = 0x0100;
    pub const IS_DEAD_OR_ERASED: u16 = 0x0200;
    pub const HAS_PROOF_OBL: u16 = 0x0400;
    pub const HAS_QUANT_WEIGHT: u16 = 0x0800;
    pub const HAS_RES_CONS: u16 = 0x1000;
    pub const HAS_UNWIND_EDGE: u16 = 0x2000;
    pub const HAS_COV_HOOK: u16 = 0x4000;
    pub const RESERVED_ZERO: u16 = 0x8000;
    /// Bitmask of all 15 defined non-reserved flags (`0x7FFF`).
    pub const VALID_MASK: u16 = 0x7FFF;

    #[must_use]
    pub const fn from_raw(raw: u16) -> Option<Self> {
        if (raw & Self::RESERVED_ZERO) != 0 {
            None
        } else {
            Some(Self(raw))
        }
    }
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }
    #[must_use]
    pub const fn is_valid(self) -> bool {
        (self.0 & Self::RESERVED_ZERO) == 0
    }
    #[must_use]
    pub const fn contains(self, mask: u16) -> bool {
        (self.0 & mask) == mask
    }
    #[must_use]
    pub const fn with(self, mask: u16) -> Self {
        Self((self.0 | mask) & Self::VALID_MASK)
    }
    #[must_use]
    pub const fn without(self, mask: u16) -> Self {
        Self(self.0 & !mask)
    }
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self((self.0 | other.0) & Self::VALID_MASK)
    }
}

/// Frozen 16-byte, 16-byte-aligned `GPQ-SSA` IR node.
#[repr(C, align(16))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct UpqNode {
    pub op: u8,
    pub meta: u8,
    pub flags: u16,
    pub a: u32,
    pub b: u32,
    pub c: u32,
}

const _: () = assert!(core::mem::size_of::<UpqNode>() == 16);

impl UpqNode {
    /// Constructs a new `UpqNode` from typed header fields and raw operands.
    #[must_use]
    pub const fn new(op: OpCode, meta: NodeMeta, flags: NodeFlags, a: u32, b: u32, c: u32) -> Self {
        Self {
            op: op.as_u8(),
            meta: meta.raw(),
            flags: flags.raw() & NodeFlags::VALID_MASK,
            a,
            b,
            c,
        }
    }

    /// Constructs a new `UpqNode` carrying a 64-bit little-endian immediate in `(a, b)`.
    #[must_use]
    pub const fn with_imm64(
        op: OpCode,
        zone: ZoneTag,
        unwind: UnwindTier,
        mult: MultGrade,
        flags: NodeFlags,
        imm: u64,
        aux_c: u32,
    ) -> Self {
        let meta = NodeMeta::pack(zone, unwind, mult, OperandEnc::Imm64);
        Self::new(op, meta, flags, imm as u32, (imm >> 32) as u32, aux_c)
    }

    /// Decodes the 64-bit little-endian immediate from `(a, b)` when `OperandEnc::Imm64`.
    #[must_use]
    pub const fn imm64(self) -> Option<u64> {
        if matches!(self.meta_decoded().operand_enc(), OperandEnc::Imm64) {
            Some((self.a as u64) | ((self.b as u64) << 32))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn opcode(self) -> Option<OpCode> {
        OpCode::from_u8(self.op)
    }
    #[must_use]
    pub const fn meta_decoded(self) -> NodeMeta {
        NodeMeta::from_raw(self.meta)
    }
    #[must_use]
    pub const fn flags_checked(self) -> Option<NodeFlags> {
        NodeFlags::from_raw(self.flags)
    }
    #[must_use]
    pub const fn is_valid_header(self) -> bool {
        self.op <= UPQ_OP_MAX_VALID && (self.flags & NodeFlags::RESERVED_ZERO) == 0
    }
}

/// 32-bit packed vector descriptor stored in `UpqNode::c` when `OperandEnc::VecDesc`.
/// Layout (LSB0): `elem` (4b), `width` (2b), `mode` (4b), `tile_log2` (6b), `mask_delta` (16b).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct VecDesc(pub u32);

impl VecDesc {
    pub const ELEM_MASK: u32 = 0x0000_000F;
    pub const WIDTH_MASK: u32 = 0x0000_0030;
    pub const MODE_MASK: u32 = 0x0000_03C0;
    pub const TILE_LOG2_MASK: u32 = 0x0000_FC00;
    pub const MASK_DELTA_MASK: u32 = 0xFFFF_0000;

    pub const ELEM_MAX: u8 = 0x0F;
    pub const WIDTH_MAX: u8 = 0x03;
    pub const MODE_MAX: u8 = 0x0F;
    pub const TILE_LOG2_MAX: u8 = 0x3F;
    /// Sentinel `mask_delta` value indicating overflow into `ext_operands`.
    pub const MASK_DELTA_OVERFLOW: u16 = 0xFFFF;

    /// Packs all 5 fields into a `VecDesc`, returning `None` if any narrow field overflows.
    #[must_use]
    pub const fn pack(
        elem: u8,
        width: u8,
        mode: u8,
        tile_log2: u8,
        mask_delta: u16,
    ) -> Option<Self> {
        if elem > Self::ELEM_MAX
            || width > Self::WIDTH_MAX
            || mode > Self::MODE_MAX
            || tile_log2 > Self::TILE_LOG2_MAX
        {
            return None;
        }
        Some(Self(
            (elem as u32)
                | ((width as u32) << 4)
                | ((mode as u32) << 6)
                | ((tile_log2 as u32) << 10)
                | ((mask_delta as u32) << 16),
        ))
    }

    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
    #[must_use]
    pub const fn elem(self) -> u8 {
        (self.0 & Self::ELEM_MASK) as u8
    }
    #[must_use]
    pub const fn width(self) -> u8 {
        ((self.0 & Self::WIDTH_MASK) >> 4) as u8
    }
    #[must_use]
    pub const fn mode(self) -> u8 {
        ((self.0 & Self::MODE_MASK) >> 6) as u8
    }
    #[must_use]
    pub const fn tile_log2(self) -> u8 {
        ((self.0 & Self::TILE_LOG2_MASK) >> 10) as u8
    }
    #[must_use]
    pub const fn mask_delta(self) -> u16 {
        ((self.0 & Self::MASK_DELTA_MASK) >> 16) as u16
    }
    #[must_use]
    pub const fn has_mask_overflow(self) -> bool {
        self.mask_delta() == Self::MASK_DELTA_OVERFLOW
    }
    #[must_use]
    pub const fn unpack(self) -> (u8, u8, u8, u8, u16) {
        (
            self.elem(),
            self.width(),
            self.mode(),
            self.tile_log2(),
            self.mask_delta(),
        )
    }
}

// ============================================================================
// Frozen 9 SoA Side-Table Element Records (upq_spine_v1.json::soa_side_tables)
// ============================================================================

/// Hot side-table #2 (`block_spans`, 32B, align 16): basic-block slice + CFG/dominator metadata.
#[repr(C, align(16))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct BlockSpan {
    pub node_start: u32,
    pub node_len: u32,
    pub pred_start: u32,
    pub pred_len: u32,
    pub succ_start: u32,
    pub succ_len: u32,
    pub idom: BlockId,
    pub loop_depth_and_flags: u32,
}

impl BlockSpan {
    #[must_use]
    pub const fn new(node_start: u32, node_len: u32) -> Self {
        Self {
            node_start,
            node_len,
            pred_start: 0,
            pred_len: 0,
            succ_start: 0,
            succ_len: 0,
            idom: BlockId::NONE,
            loop_depth_and_flags: 0,
        }
    }
    #[must_use]
    pub const fn loop_depth(self) -> u16 {
        (self.loop_depth_and_flags & 0xFFFF) as u16
    }
    #[must_use]
    pub const fn block_flags(self) -> u16 {
        (self.loop_depth_and_flags >> 16) as u16
    }
}

/// Warm sparse side-table #4 (`quant_weights`, 16B, align 4; `HAS_QUANT_WEIGHT`).
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct QuantWeight {
    pub node: NodeId,
    pub latency_cycles: u32,
    pub code_size: u32,
    pub alloc_delta: i32,
}

/// Warm sparse side-table #5 (`res_cons`, 24B, align 4; `HAS_RES_CONS`).
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct ResCons {
    pub node: NodeId,
    pub frac_num: u32,
    pub frac_den: u32,
    pub potential_degree: u16,
    pub mult_budget: u16,
    pub cost_coeff: i32,
    pub flags: u32,
}

/// Cold sparse side-table #7 (`proof_obls`, 24B, align 8; `HAS_PROOF_OBL`).
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct ProofObl {
    pub node: NodeId,
    pub obl_kind: u16,
    pub zone: u16,
    pub formula_hash: u64,
    pub rlimit_budget: u64,
}

/// Cold sparse side-table #8 (`unwind_edges`, 16B, align 4; `HAS_UNWIND_EDGE`).
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct UnwindEdge {
    pub node: NodeId,
    pub target_block: BlockId,
    pub handler_node: NodeId,
    pub tier_and_flags: u32,
}

/// Cold sparse side-table #9 (`cov_hooks`, 12B, align 4; `HAS_COV_HOOK`).
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct CovHook {
    pub node: NodeId,
    pub counter_id: u32,
    pub span_id: SpanId,
}

/// Single-spine `GPQ-SSA` function arena owning the 16-byte `UpqNode` spine
/// and all 9 cold/warm/hot SoA side tables defined in `spec/machine/upq_spine_v1.json`.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct UpqFunctionArena {
    pub spine_epoch: u64,
    pub fn_def_id: u64,
    pub nodes: Vec<UpqNode>,
    pub ext_operands: Vec<u32>,
    pub block_spans: Vec<BlockSpan>,
    pub types: Vec<TypeId>,
    pub quant_weights: Vec<QuantWeight>,
    pub res_cons: Vec<ResCons>,
    pub debug_spans: Vec<DebugSpan>,
    pub proof_obls: Vec<ProofObl>,
    pub unwind_edges: Vec<UnwindEdge>,
    pub cov_hooks: Vec<CovHook>,
}

const fn range_in_bounds(start: u32, len: u32, cap: usize) -> bool {
    match (start as usize).checked_add(len as usize) {
        Some(end) => end <= cap,
        None => false,
    }
}

macro_rules! sparse_table_accessors {
    ($($attach:ident, $get:ident, $field:ident, $ty:ty, $flag:ident);* $(;)?) => {
        $(
            pub fn $attach(&mut self, item: $ty) -> bool {
                let Some(node) = self.node_mut(item.node) else { return false };
                node.flags = (node.flags | NodeFlags::$flag) & NodeFlags::VALID_MASK;
                if let Some(existing) = self.$field.iter_mut().find(|x| x.node == item.node) {
                    *existing = item;
                } else {
                    self.$field.push(item);
                }
                true
            }

            #[must_use]
            pub fn $get(&self, id: NodeId) -> Option<&$ty> {
                let node = self.node(id)?;
                if (node.flags & NodeFlags::$flag) == 0 { return None }
                self.$field.iter().find(|x| x.node == id)
            }
        )*
    };
}

impl UpqFunctionArena {
    #[must_use]
    pub fn new(fn_def_id: u64, spine_epoch: u64) -> Self {
        Self {
            spine_epoch,
            fn_def_id,
            ..Self::default()
        }
    }

    pub fn push_node(&mut self, node: UpqNode, ty: TypeId, span: DebugSpan) -> NodeId {
        let idx = u32::try_from(self.nodes.len()).expect("UpqFunctionArena node count overflow");
        self.nodes.push(node);
        self.types.push(ty);
        self.debug_spans.push(span);
        NodeId(idx)
    }

    pub fn push_ext_operands(&mut self, operands: &[u32]) -> (u32, u32) {
        let offset =
            u32::try_from(self.ext_operands.len()).expect("UpqFunctionArena ext_operands overflow");
        let len = u32::try_from(operands.len()).expect("ext_operands slice len overflow");
        self.ext_operands.extend_from_slice(operands);
        (offset, len)
    }

    #[must_use]
    pub fn ext_slice(&self, offset: u32, len: u32) -> Option<&[u32]> {
        let start = offset as usize;
        self.ext_operands
            .get(start..start.checked_add(len as usize)?)
    }

    pub fn push_block(&mut self, block: BlockSpan) -> BlockId {
        let idx = u32::try_from(self.block_spans.len()).expect("UpqFunctionArena block overflow");
        self.block_spans.push(block);
        BlockId(idx)
    }

    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.block_spans.len()
    }
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&UpqNode> {
        if id.is_none() {
            None
        } else {
            self.nodes.get(id.index())
        }
    }
    #[must_use]
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut UpqNode> {
        if id.is_none() {
            None
        } else {
            self.nodes.get_mut(id.index())
        }
    }
    #[must_use]
    pub fn node_type(&self, id: NodeId) -> Option<TypeId> {
        if id.is_none() {
            None
        } else {
            self.types.get(id.index()).copied()
        }
    }
    #[must_use]
    pub fn node_span(&self, id: NodeId) -> Option<DebugSpan> {
        if id.is_none() {
            None
        } else {
            self.debug_spans.get(id.index()).copied()
        }
    }
    #[must_use]
    pub fn span_by_id(&self, id: SpanId) -> Option<DebugSpan> {
        if id.is_none() {
            None
        } else {
            self.debug_spans.get(id.index()).copied()
        }
    }
    #[must_use]
    pub fn block(&self, id: BlockId) -> Option<&BlockSpan> {
        if id.is_none() {
            None
        } else {
            self.block_spans.get(id.index())
        }
    }
    #[must_use]
    pub fn block_nodes(&self, id: BlockId) -> Option<&[UpqNode]> {
        let span = self.block(id)?;
        let start = span.node_start as usize;
        self.nodes
            .get(start..start.checked_add(span.node_len as usize)?)
    }

    sparse_table_accessors! {
        attach_quant_weight, quant_weight, quant_weights, QuantWeight, HAS_QUANT_WEIGHT;
        attach_res_cons,     res_cons,     res_cons,      ResCons,     HAS_RES_CONS;
        attach_proof_obl,    proof_obl,    proof_obls,    ProofObl,    HAS_PROOF_OBL;
        attach_unwind_edge,  unwind_edge,  unwind_edges,  UnwindEdge,  HAS_UNWIND_EDGE;
        attach_cov_hook,     cov_hook,     cov_hooks,     CovHook,     HAS_COV_HOOK;
    }

    #[must_use]
    pub fn hot_working_set_bytes(&self) -> usize {
        self.nodes.len() * size_of::<UpqNode>()
            + self.types.len() * size_of::<TypeId>()
            + self.block_spans.len() * size_of::<BlockSpan>()
            + self.ext_operands.len() * size_of::<u32>()
    }

    /// Validates 1:1 dense alignment, node headers, and `BlockSpan` slice bounds fail-closed.
    #[must_use]
    pub fn validate(&self) -> bool {
        self.nodes.len() == self.types.len()
            && self.nodes.len() == self.debug_spans.len()
            && self.nodes.iter().all(|n| n.is_valid_header())
            && self.block_spans.iter().all(|b| {
                range_in_bounds(b.node_start, b.node_len, self.nodes.len())
                    && range_in_bounds(b.pred_start, b.pred_len, self.ext_operands.len())
                    && range_in_bounds(b.succ_start, b.succ_len, self.ext_operands.len())
            })
    }
}

/// 16-byte ABI-stable slice descriptor used inside [`UpqViewV1`].
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct UpqSliceRef {
    pub ptr: u64,
    pub len: u32,
    pub elem_stride: u32,
}

impl UpqSliceRef {
    #[must_use]
    pub const fn empty(elem_stride: u32) -> Self {
        Self {
            ptr: 0,
            len: 0,
            elem_stride,
        }
    }
}

/// Frozen 208-byte `S4` read-only zero-copy view across the `UpqNode` spine and 9 SoA tables.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct UpqViewV1 {
    pub magic: [u8; 4],
    pub version: u16,
    pub flags: u16,
    pub struct_size: u32,
    pub reserved_zero: u32,
    pub spine_epoch: u64,
    pub fn_def_id: u64,
    pub nodes: UpqSliceRef,
    pub ext_operands: UpqSliceRef,
    pub block_spans: UpqSliceRef,
    pub types: UpqSliceRef,
    pub quant_weights: UpqSliceRef,
    pub res_cons: UpqSliceRef,
    pub debug_spans: UpqSliceRef,
    pub proof_obls: UpqSliceRef,
    pub unwind_edges: UpqSliceRef,
    pub cov_hooks: UpqSliceRef,
    pub reserved_ext: [u8; 16],
}

impl UpqViewV1 {
    pub const MAGIC: [u8; 4] = *b"UPQV";
    pub const VERSION: u16 = 1;
    pub const STRUCT_SIZE: u32 = 208;

    #[must_use]
    pub const fn empty(spine_epoch: u64, fn_def_id: u64) -> Self {
        Self {
            magic: Self::MAGIC,
            version: Self::VERSION,
            flags: 0,
            struct_size: Self::STRUCT_SIZE,
            reserved_zero: 0,
            spine_epoch,
            fn_def_id,
            nodes: UpqSliceRef::empty(16),
            ext_operands: UpqSliceRef::empty(4),
            block_spans: UpqSliceRef::empty(32),
            types: UpqSliceRef::empty(4),
            quant_weights: UpqSliceRef::empty(16),
            res_cons: UpqSliceRef::empty(24),
            debug_spans: UpqSliceRef::empty(8),
            proof_obls: UpqSliceRef::empty(24),
            unwind_edges: UpqSliceRef::empty(16),
            cov_hooks: UpqSliceRef::empty(12),
            reserved_ext: [0u8; 16],
        }
    }

    /// Fail-closed header validation for `S4` boundary ingress.
    #[must_use]
    pub const fn validate_header(&self) -> bool {
        let mut i = 0;
        while i < 16 {
            if self.reserved_ext[i] != 0 {
                return false;
            }
            i += 1;
        }
        self.magic[0] == Self::MAGIC[0]
            && self.magic[1] == Self::MAGIC[1]
            && self.magic[2] == Self::MAGIC[2]
            && self.magic[3] == Self::MAGIC[3]
            && self.version == Self::VERSION
            && self.flags == 0
            && self.struct_size == Self::STRUCT_SIZE
            && self.reserved_zero == 0
    }
}

// Compile-time byte-layout locks (upq_spine_v1.json & wire_protocols_v1.json).
const _: () = {
    assert!(size_of::<NodeId>() == 4 && align_of::<NodeId>() == 4);
    assert!(size_of::<BlockId>() == 4 && align_of::<BlockId>() == 4);
    assert!(size_of::<TypeId>() == 4 && align_of::<TypeId>() == 4);
    assert!(size_of::<SpanId>() == 4 && align_of::<SpanId>() == 4);
    assert!(size_of::<OpCode>() == 1 && align_of::<OpCode>() == 1);
    assert!(size_of::<NodeMeta>() == 1 && align_of::<NodeMeta>() == 1);
    assert!(size_of::<NodeFlags>() == 2 && align_of::<NodeFlags>() == 2);
    assert!(size_of::<VecDesc>() == 4 && align_of::<VecDesc>() == 4);

    assert!(size_of::<UpqNode>() == 16 && align_of::<UpqNode>() == 16);
    assert!(offset_of!(UpqNode, op) == 0 && offset_of!(UpqNode, meta) == 1);
    assert!(offset_of!(UpqNode, flags) == 2 && offset_of!(UpqNode, a) == 4);
    assert!(offset_of!(UpqNode, b) == 8 && offset_of!(UpqNode, c) == 12);

    assert!(size_of::<u32>() == 4 && align_of::<u32>() == 4);
    assert!(size_of::<BlockSpan>() == 32 && align_of::<BlockSpan>() == 16);
    assert!(size_of::<QuantWeight>() == 16 && align_of::<QuantWeight>() == 4);
    assert!(size_of::<ResCons>() == 24 && align_of::<ResCons>() == 4);
    assert!(size_of::<DebugSpan>() == 8 && align_of::<DebugSpan>() == 8);
    assert!(size_of::<ProofObl>() == 24 && align_of::<ProofObl>() == 8);
    assert!(size_of::<UnwindEdge>() == 16 && align_of::<UnwindEdge>() == 4);
    assert!(size_of::<CovHook>() == 12 && align_of::<CovHook>() == 4);

    assert!(size_of::<UpqSliceRef>() == 16 && align_of::<UpqSliceRef>() == 8);
    assert!(offset_of!(UpqSliceRef, ptr) == 0 && offset_of!(UpqSliceRef, len) == 8);
    assert!(offset_of!(UpqSliceRef, elem_stride) == 12);

    assert!(size_of::<UpqViewV1>() == 208 && align_of::<UpqViewV1>() == 8);
    assert!(offset_of!(UpqViewV1, magic) == 0 && offset_of!(UpqViewV1, version) == 4);
    assert!(offset_of!(UpqViewV1, flags) == 6 && offset_of!(UpqViewV1, struct_size) == 8);
    assert!(offset_of!(UpqViewV1, reserved_zero) == 12 && offset_of!(UpqViewV1, spine_epoch) == 16);
    assert!(offset_of!(UpqViewV1, fn_def_id) == 24 && offset_of!(UpqViewV1, nodes) == 32);
    assert!(offset_of!(UpqViewV1, ext_operands) == 48 && offset_of!(UpqViewV1, block_spans) == 64);
    assert!(offset_of!(UpqViewV1, types) == 80 && offset_of!(UpqViewV1, quant_weights) == 96);
    assert!(offset_of!(UpqViewV1, res_cons) == 112 && offset_of!(UpqViewV1, debug_spans) == 128);
    assert!(offset_of!(UpqViewV1, proof_obls) == 144 && offset_of!(UpqViewV1, unwind_edges) == 160);
    assert!(offset_of!(UpqViewV1, cov_hooks) == 176 && offset_of!(UpqViewV1, reserved_ext) == 192);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_101_opcodes_roundtrip_names_and_properties() {
        let mut count = 0usize;
        for raw in 0u8..=UPQ_OP_MAX_VALID {
            let op = OpCode::from_u8(raw).expect("frozen opcode must decode");
            assert_eq!(op.as_u8(), raw);
            assert!(!op.name().is_empty());
            assert!(!op.family_name().is_empty());
            if op.is_terminator() {
                assert!(
                    !op.is_pure(),
                    "terminator opcode {} must not be pure",
                    op.name()
                );
            }
            count += 1;
        }
        assert_eq!(count, OpCode::COUNT);
        assert_eq!(count, 101);
        for raw in (UPQ_OP_MAX_VALID + 1)..=u8::MAX {
            assert!(
                OpCode::from_u8(raw).is_none(),
                "reserved opcode {raw:#04x} must fail closed"
            );
        }

        assert_eq!(OpCode::Nop.name(), "Nop");
        assert_eq!(OpCode::VecShuffle.name(), "VecShuffle");
        assert_eq!(OpCode::VecShuffle.as_u8(), 0x64);

        for op in [
            OpCode::Jump,
            OpCode::Branch,
            OpCode::Switch,
            OpCode::Return,
            OpCode::TailCall,
            OpCode::Trap,
            OpCode::Unreachable,
            OpCode::EffAbort,
        ] {
            assert!(op.is_terminator());
        }
        for op in [OpCode::Call, OpCode::IAdd] {
            assert!(!op.is_terminator());
        }
        for op in [
            OpCode::IAdd,
            OpCode::ConstInt,
            OpCode::Select,
            OpCode::VecBinOp,
        ] {
            assert!(op.is_pure());
        }
        for op in [
            OpCode::IDivS,
            OpCode::Store,
            OpCode::Load,
            OpCode::EffPerform,
            OpCode::Assert,
        ] {
            assert!(!op.is_pure());
        }
    }

    #[test]
    fn node_meta_full_256_bijection() {
        for raw in 0u8..=u8::MAX {
            let (zone, unwind, mult, enc) = NodeMeta::from_raw(raw).unpack();
            assert_eq!(
                NodeMeta::pack(zone, unwind, mult, enc).raw(),
                raw,
                "meta bijection failed at {raw:#04x}"
            );
        }
    }

    #[test]
    fn node_flags_masks_and_reserved_zero() {
        let all_15 = NodeFlags::IS_PURE
            | NodeFlags::IS_COMMUTATIVE
            | NodeFlags::IS_ASSOCIATIVE
            | NodeFlags::IS_TERMINATOR
            | NodeFlags::IS_CFG_PINNED
            | NodeFlags::IS_CT_SECRET
            | NodeFlags::IS_REUSE_CANDIDATE
            | NodeFlags::IS_ZERO_ALLOC
            | NodeFlags::IS_LOOP_INVARIANT
            | NodeFlags::IS_DEAD_OR_ERASED
            | NodeFlags::HAS_PROOF_OBL
            | NodeFlags::HAS_QUANT_WEIGHT
            | NodeFlags::HAS_RES_CONS
            | NodeFlags::HAS_UNWIND_EDGE
            | NodeFlags::HAS_COV_HOOK;
        assert_eq!(all_15, NodeFlags::VALID_MASK);
        assert_eq!(all_15 & NodeFlags::RESERVED_ZERO, 0);
        assert_eq!(all_15 | NodeFlags::RESERVED_ZERO, u16::MAX);
        assert!(NodeFlags::from_raw(NodeFlags::IS_CFG_PINNED).is_some());
        assert!(NodeFlags::from_raw(NodeFlags::VALID_MASK).is_some());
        assert!(NodeFlags::from_raw(NodeFlags::RESERVED_ZERO).is_none());
        assert!(NodeFlags::from_raw(NodeFlags::IS_PURE | NodeFlags::RESERVED_ZERO).is_none());
    }

    #[test]
    fn vec_desc_pack_unpack_bijection_and_overflow() {
        for (e, w, m, t, d) in [
            (0u8, 0u8, 0u8, 0u8, 0u16),
            (15, 3, 15, 63, 0xFFFF),
            (7, 2, 9, 42, 0x1234),
            (1, 1, 0, 5, 0x00FF),
        ] {
            let desc = VecDesc::pack(e, w, m, t, d).expect("in-range VecDesc fields must pack");
            assert_eq!(desc.unpack(), (e, w, m, t, d));
            assert_eq!(desc.has_mask_overflow(), d == VecDesc::MASK_DELTA_OVERFLOW);
        }
        for (e, w, m, t) in [(16, 0, 0, 0), (0, 4, 0, 0), (0, 0, 16, 0), (0, 0, 0, 64)] {
            assert!(VecDesc::pack(e, w, m, t, 0).is_none());
        }
    }

    #[test]
    fn upq_node_16b_and_imm64_roundtrip() {
        assert_eq!(size_of::<UpqNode>(), 16);
        assert_eq!(align_of::<UpqNode>(), 16);
        assert_eq!(size_of::<UpqSliceRef>(), 16);
        assert_eq!(size_of::<UpqViewV1>(), 208);

        let node = UpqNode::with_imm64(
            UpqOp::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            0x0123_4567_89AB_CDEF,
            7,
        );
        assert!(node.is_valid_header());
        assert_eq!(node.opcode(), Some(OpCode::ConstInt));
        assert_eq!(node.imm64(), Some(0x0123_4567_89AB_CDEF));
        assert_eq!(node.c, 7);

        let mut view = UpqViewV1::empty(1, 42);
        assert!(view.validate_header());
        view.reserved_ext[15] = 1;
        assert!(!view.validate_header());
    }

    #[test]
    fn arena_soa_construction_and_roundtrip_lookups() {
        let mut arena = UpqFunctionArena::new(1001, 7);
        let mk = |op, mult, flags, a, b| {
            UpqNode::new(
                op,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    mult,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(flags),
                a,
                b,
                0,
            )
        };
        let sp = |a, b| DebugSpan::new(a, b).expect("valid span");

        let p0 = arena.push_node(
            mk(OpCode::Param, MultGrade::Linear, NodeFlags::IS_PURE, 0, 0),
            TypeId(1),
            sp(0, 5),
        );
        let c0 = arena.push_node(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                42,
                0,
            ),
            TypeId(1),
            sp(6, 8),
        );
        let add = arena.push_node(
            mk(
                OpCode::IAdd,
                MultGrade::Affine,
                NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE | NodeFlags::IS_ASSOCIATIVE,
                p0.raw(),
                c0.raw(),
            ),
            TypeId(1),
            sp(9, 15),
        );
        let (ext_off, ext_len) = arena.push_ext_operands(&[p0.raw(), c0.raw(), add.raw()]);
        assert_eq!(arena.ext_slice(ext_off, ext_len), Some(&[0, 1, 2][..]));

        let ret = arena.push_node(
            mk(
                OpCode::Return,
                MultGrade::Zero,
                NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED,
                add.raw(),
                0,
            ),
            TypeId::UNIT,
            sp(16, 24),
        );

        let b0 = arena.push_block(BlockSpan::new(0, 4));
        assert_eq!(b0, BlockId(0));
        assert_eq!(arena.block_nodes(b0).map(<[UpqNode]>::len), Some(4));
        assert_eq!(arena.node_type(add), Some(TypeId(1)));
        assert_eq!(arena.node_span(ret), DebugSpan::new(16, 24));
        assert_eq!(arena.span_by_id(SpanId(3)), DebugSpan::new(16, 24));

        assert!(arena.quant_weight(add).is_none());
        assert!(arena.res_cons(add).is_none());
        assert!(arena.proof_obl(add).is_none());
        assert!(arena.unwind_edge(ret).is_none());
        assert!(arena.cov_hook(ret).is_none());

        assert!(arena.attach_quant_weight(QuantWeight {
            node: add,
            latency_cycles: 1,
            code_size: 4,
            alloc_delta: 0
        }));
        assert!(arena.attach_res_cons(ResCons {
            node: add,
            frac_num: 1,
            frac_den: 2,
            potential_degree: 1,
            mult_budget: 1,
            cost_coeff: 3,
            flags: 0
        }));
        assert!(arena.attach_proof_obl(ProofObl {
            node: add,
            obl_kind: 2,
            zone: ZoneTag::ZoneA as u16,
            formula_hash: 0xDEAD_BEEF_CAFE_BABE,
            rlimit_budget: 10_000
        }));
        assert!(arena.attach_unwind_edge(UnwindEdge {
            node: ret,
            target_block: b0,
            handler_node: NodeId::NONE,
            tier_and_flags: UnwindTier::TypedErr as u32
        }));
        assert!(arena.attach_cov_hook(CovHook {
            node: ret,
            counter_id: 99,
            span_id: SpanId(3)
        }));

        assert_eq!(arena.quant_weight(add).map(|w| w.latency_cycles), Some(1));
        assert_eq!(
            arena.res_cons(add).map(|r| (r.frac_num, r.frac_den)),
            Some((1, 2))
        );
        assert_eq!(
            arena.proof_obl(add).map(|p| p.formula_hash),
            Some(0xDEAD_BEEF_CAFE_BABE)
        );
        assert_eq!(arena.unwind_edge(ret).map(|u| u.target_block), Some(b0));
        assert_eq!(arena.cov_hook(ret).map(|c| c.counter_id), Some(99));

        assert!(!arena.attach_quant_weight(QuantWeight {
            node: NodeId::NONE,
            ..QuantWeight::default()
        }));
        assert!(arena.node(NodeId::NONE).is_none());
        assert!(arena.validate());
        assert_eq!(arena.hot_working_set_bytes(), 124);
    }
}
