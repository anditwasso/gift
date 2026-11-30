//! Frozen 16-byte `UpqNode` GPQ-SSA spine and `S4` `UpqViewV1` (208B) layout.
//!
//! Bit-exact with `Gift Core v1.0` Clean Spec (`04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`,
//! `machine/upq_spine_v1.json`, and `machine/wire_protocols_v1.json`).

use core::mem::{align_of, offset_of, size_of};

/// Dense index into the `UpqNode` spine array.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct NodeId(pub u32);

impl NodeId {
    /// Sentinel value denoting the absence of a node.
    pub const NONE: Self = Self(u32::MAX);

    /// Returns `true` if this identifier is [`NodeId::NONE`].
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.0 == u32::MAX
    }

    /// Returns `true` if this identifier refers to a concrete node.
    #[must_use]
    pub const fn is_some(self) -> bool {
        self.0 != u32::MAX
    }

    /// Returns the raw `u32` node index.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Highest frozen `UpqNode::op` slot (`0x00..=0x64`, 101 opcodes).
/// Values `0x65..=0xFF` are reserved and must be rejected fail-closed.
pub const UPQ_OP_MAX_VALID: u8 = 0x64;

/// Frozen 101-slot `GPQ-SSA` opcode table (`0x00..=0x64`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum UpqOp {
    // 0x00..=0x0B: ControlFlowAndSSA (12)
    Nop = 0x00,
    Param = 0x01,
    Phi = 0x02,
    Jump = 0x03,
    Branch = 0x04,
    Switch = 0x05,
    Return = 0x06,
    Call = 0x07,
    TailCall = 0x08,
    CallIndirect = 0x09,
    Trap = 0x0A,
    Unreachable = 0x0B,

    // 0x0C..=0x17: ConstAndScalarCast (12)
    ConstInt = 0x0C,
    ConstFloat = 0x0D,
    ConstBool = 0x0E,
    ConstSym = 0x0F,
    ConstUnit = 0x10,
    ZeroInit = 0x11,
    SExt = 0x12,
    ZExt = 0x13,
    Trunc = 0x14,
    BitCast = 0x15,
    IntToFloat = 0x16,
    FloatToInt = 0x17,

    // 0x18..=0x2F: ArithBitwiseCmp (24)
    IAdd = 0x18,
    ISub = 0x19,
    IMul = 0x1A,
    IDivS = 0x1B,
    IDivU = 0x1C,
    IRemS = 0x1D,
    IRemU = 0x1E,
    INeg = 0x1F,
    FAdd = 0x20,
    FSub = 0x21,
    FMul = 0x22,
    FDiv = 0x23,
    FNeg = 0x24,
    FRem = 0x25,
    BitAnd = 0x26,
    BitOr = 0x27,
    BitXor = 0x28,
    BitNot = 0x29,
    Shl = 0x2A,
    ShrU = 0x2B,
    ShrS = 0x2C,
    ICmp = 0x2D,
    FCmp = 0x2E,
    Select = 0x2F,

    // 0x30..=0x3F: MemoryBorrowPerceus (16)
    StackSlot = 0x30,
    Load = 0x31,
    Store = 0x32,
    FieldAddr = 0x33,
    IndexAddr = 0x34,
    BorrowShared = 0x35,
    BorrowMut = 0x36,
    EndLoan = 0x37,
    Alloc = 0x38,
    Dup = 0x39,
    Drop = 0x3A,
    DropReuse = 0x3B,
    ReuseConstruct = 0x3C,
    CowCheck = 0x3D,
    MemCopy = 0x3E,
    Fence = 0x3F,

    // 0x40..=0x4B: AdtAndSlice (12)
    TupleNew = 0x40,
    TupleProj = 0x41,
    StructNew = 0x42,
    StructProj = 0x43,
    EnumNew = 0x44,
    EnumTag = 0x45,
    EnumPayload = 0x46,
    ArrayNew = 0x47,
    SliceNew = 0x48,
    SliceLen = 0x49,
    SliceGet = 0x4A,
    SliceSet = 0x4B,

    // 0x4C..=0x55: EffectsAndCps (10)
    EffPerform = 0x4C,
    EffHandle = 0x4D,
    EffResume = 0x4E,
    EffAbort = 0x4F,
    EvidenceGet = 0x50,
    EvidencePush = 0x51,
    EvidencePop = 0x52,
    ClosureNew = 0x53,
    ClosureEnv = 0x54,
    EpochBarrier = 0x55,

    // 0x56..=0x5E: ProofCostInfoFlow (9)
    Assert = 0x56,
    Assume = 0x57,
    ProofWitness = 0x58,
    GhostEval = 0x59,
    CostTick = 0x5A,
    PotentialShift = 0x5B,
    CtDeclassify = 0x5C,
    CtSelect = 0x5D,
    ZoneBridge = 0x5E,

    // 0x5F..=0x64: VectorAndAggregate (6)
    VecSplat = 0x5F,
    VecLoad = 0x60,
    VecStore = 0x61,
    VecBinOp = 0x62,
    VecReduce = 0x63,
    VecShuffle = 0x64,
}

impl UpqOp {
    /// Decodes a raw `u8` opcode, returning `None` for reserved slots `0x65..=0xFF`.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0x00 => Some(Self::Nop),
            0x01 => Some(Self::Param),
            0x02 => Some(Self::Phi),
            0x03 => Some(Self::Jump),
            0x04 => Some(Self::Branch),
            0x05 => Some(Self::Switch),
            0x06 => Some(Self::Return),
            0x07 => Some(Self::Call),
            0x08 => Some(Self::TailCall),
            0x09 => Some(Self::CallIndirect),
            0x0A => Some(Self::Trap),
            0x0B => Some(Self::Unreachable),
            0x0C => Some(Self::ConstInt),
            0x0D => Some(Self::ConstFloat),
            0x0E => Some(Self::ConstBool),
            0x0F => Some(Self::ConstSym),
            0x10 => Some(Self::ConstUnit),
            0x11 => Some(Self::ZeroInit),
            0x12 => Some(Self::SExt),
            0x13 => Some(Self::ZExt),
            0x14 => Some(Self::Trunc),
            0x15 => Some(Self::BitCast),
            0x16 => Some(Self::IntToFloat),
            0x17 => Some(Self::FloatToInt),
            0x18 => Some(Self::IAdd),
            0x19 => Some(Self::ISub),
            0x1A => Some(Self::IMul),
            0x1B => Some(Self::IDivS),
            0x1C => Some(Self::IDivU),
            0x1D => Some(Self::IRemS),
            0x1E => Some(Self::IRemU),
            0x1F => Some(Self::INeg),
            0x20 => Some(Self::FAdd),
            0x21 => Some(Self::FSub),
            0x22 => Some(Self::FMul),
            0x23 => Some(Self::FDiv),
            0x24 => Some(Self::FNeg),
            0x25 => Some(Self::FRem),
            0x26 => Some(Self::BitAnd),
            0x27 => Some(Self::BitOr),
            0x28 => Some(Self::BitXor),
            0x29 => Some(Self::BitNot),
            0x2A => Some(Self::Shl),
            0x2B => Some(Self::ShrU),
            0x2C => Some(Self::ShrS),
            0x2D => Some(Self::ICmp),
            0x2E => Some(Self::FCmp),
            0x2F => Some(Self::Select),
            0x30 => Some(Self::StackSlot),
            0x31 => Some(Self::Load),
            0x32 => Some(Self::Store),
            0x33 => Some(Self::FieldAddr),
            0x34 => Some(Self::IndexAddr),
            0x35 => Some(Self::BorrowShared),
            0x36 => Some(Self::BorrowMut),
            0x37 => Some(Self::EndLoan),
            0x38 => Some(Self::Alloc),
            0x39 => Some(Self::Dup),
            0x3A => Some(Self::Drop),
            0x3B => Some(Self::DropReuse),
            0x3C => Some(Self::ReuseConstruct),
            0x3D => Some(Self::CowCheck),
            0x3E => Some(Self::MemCopy),
            0x3F => Some(Self::Fence),
            0x40 => Some(Self::TupleNew),
            0x41 => Some(Self::TupleProj),
            0x42 => Some(Self::StructNew),
            0x43 => Some(Self::StructProj),
            0x44 => Some(Self::EnumNew),
            0x45 => Some(Self::EnumTag),
            0x46 => Some(Self::EnumPayload),
            0x47 => Some(Self::ArrayNew),
            0x48 => Some(Self::SliceNew),
            0x49 => Some(Self::SliceLen),
            0x4A => Some(Self::SliceGet),
            0x4B => Some(Self::SliceSet),
            0x4C => Some(Self::EffPerform),
            0x4D => Some(Self::EffHandle),
            0x4E => Some(Self::EffResume),
            0x4F => Some(Self::EffAbort),
            0x50 => Some(Self::EvidenceGet),
            0x51 => Some(Self::EvidencePush),
            0x52 => Some(Self::EvidencePop),
            0x53 => Some(Self::ClosureNew),
            0x54 => Some(Self::ClosureEnv),
            0x55 => Some(Self::EpochBarrier),
            0x56 => Some(Self::Assert),
            0x57 => Some(Self::Assume),
            0x58 => Some(Self::ProofWitness),
            0x59 => Some(Self::GhostEval),
            0x5A => Some(Self::CostTick),
            0x5B => Some(Self::PotentialShift),
            0x5C => Some(Self::CtDeclassify),
            0x5D => Some(Self::CtSelect),
            0x5E => Some(Self::ZoneBridge),
            0x5F => Some(Self::VecSplat),
            0x60 => Some(Self::VecLoad),
            0x61 => Some(Self::VecStore),
            0x62 => Some(Self::VecBinOp),
            0x63 => Some(Self::VecReduce),
            0x64 => Some(Self::VecShuffle),
            _ => None,
        }
    }
}

/// 2-bit execution zone tag (`meta[1:0]`, mask `0x03`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub enum ZoneTag {
    #[default]
    ZoneA = 0b00,
    ZoneB = 0b01,
    ZoneC = 0b10,
    PolyZone = 0b11,
}

impl ZoneTag {
    /// Decodes from a 2-bit value (`0..=3`).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0b00 => Self::ZoneA,
            0b01 => Self::ZoneB,
            0b10 => Self::ZoneC,
            _ => Self::PolyZone,
        }
    }
}

/// 2-bit unwind / error-propagation tier (`meta[3:2]`, mask `0x0C`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub enum UnwindTier {
    #[default]
    NoUnwind = 0b00,
    TypedErr = 0b01,
    BoundedAbort = 0b10,
    HostPanic = 0b11,
}

impl UnwindTier {
    /// Decodes from a 2-bit value (`0..=3`).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0b00 => Self::NoUnwind,
            0b01 => Self::TypedErr,
            0b10 => Self::BoundedAbort,
            _ => Self::HostPanic,
        }
    }
}

/// 2-bit multiplicity grade (`meta[5:4]`, mask `0x30`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub enum MultGrade {
    #[default]
    Zero = 0b00,
    Linear = 0b01,
    Affine = 0b10,
    Unrestricted = 0b11,
}

impl MultGrade {
    /// Decodes from a 2-bit value (`0..=3`).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0b00 => Self::Zero,
            0b01 => Self::Linear,
            0b10 => Self::Affine,
            _ => Self::Unrestricted,
        }
    }
}

/// 2-bit operand payload encoding selector (`meta[7:6]`, mask `0xC0`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub enum OperandEnc {
    #[default]
    Inline3 = 0b00,
    Imm64 = 0b01,
    ExtSlice = 0b10,
    VecDesc = 0b11,
}

impl OperandEnc {
    /// Decodes from a 2-bit value (`0..=3`).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0b00 => Self::Inline3,
            0b01 => Self::Imm64,
            0b10 => Self::ExtSlice,
            _ => Self::VecDesc,
        }
    }
}

/// Packed 1-byte `UpqNode::meta` word (`4 × 2-bit` fields).
///
/// Layout (LSB0):
/// - bits `0..=1` (`0x03`): [`ZoneTag`]
/// - bits `2..=3` (`0x0C`): [`UnwindTier`]
/// - bits `4..=5` (`0x30`): [`MultGrade`]
/// - bits `6..=7` (`0xC0`): [`OperandEnc`]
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
    pub const fn pack(
        zone: ZoneTag,
        unwind: UnwindTier,
        mult: MultGrade,
        enc: OperandEnc,
    ) -> Self {
        let raw = (zone as u8)
            | ((unwind as u8) << 2)
            | ((mult as u8) << 4)
            | ((enc as u8) << 6);
        Self(raw)
    }

    /// Wraps a raw `u8` metadata byte.
    #[must_use]
    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }

    /// Returns the raw packed byte.
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }

    /// Decodes the [`ZoneTag`] (bits `0..=1`).
    #[must_use]
    pub const fn zone(self) -> ZoneTag {
        ZoneTag::from_bits(self.0 & Self::ZONE_MASK)
    }

    /// Decodes the [`UnwindTier`] (bits `2..=3`).
    #[must_use]
    pub const fn unwind_tier(self) -> UnwindTier {
        UnwindTier::from_bits((self.0 & Self::UNWIND_MASK) >> 2)
    }

    /// Decodes the [`MultGrade`] (bits `4..=5`).
    #[must_use]
    pub const fn mult_grade(self) -> MultGrade {
        MultGrade::from_bits((self.0 & Self::MULT_MASK) >> 4)
    }

    /// Decodes the [`OperandEnc`] (bits `6..=7`).
    #[must_use]
    pub const fn operand_enc(self) -> OperandEnc {
        OperandEnc::from_bits((self.0 & Self::OPERAND_ENC_MASK) >> 6)
    }

    /// Unpacks all four 2-bit metadata fields simultaneously.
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
///
/// Bit 15 (`RESERVED_ZERO = 0x8000`) MUST always be `0`; non-zero values are
/// rejected fail-closed by [`NodeFlags::from_raw`].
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

    /// Validates and wraps a raw `u16` flag word, rejecting `RESERVED_ZERO`.
    #[must_use]
    pub const fn from_raw(raw: u16) -> Option<Self> {
        if (raw & Self::RESERVED_ZERO) != 0 {
            None
        } else {
            Some(Self(raw))
        }
    }

    /// Returns the underlying `u16` bitmask.
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// Returns `true` if `RESERVED_ZERO` is clear.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        (self.0 & Self::RESERVED_ZERO) == 0
    }

    /// Returns `true` if all bits in `mask` are set.
    #[must_use]
    pub const fn contains(self, mask: u16) -> bool {
        (self.0 & mask) == mask
    }

    /// Returns a new [`NodeFlags`] with all valid bits in `mask` set.
    #[must_use]
    pub const fn with(self, mask: u16) -> Self {
        Self((self.0 | mask) & Self::VALID_MASK)
    }

    /// Returns a new [`NodeFlags`] with all bits in `mask` cleared.
    #[must_use]
    pub const fn without(self, mask: u16) -> Self {
        Self(self.0 & !mask)
    }

    /// Bitwise union of two [`NodeFlags`] values (preserving `RESERVED_ZERO == 0`).
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self((self.0 | other.0) & Self::VALID_MASK)
    }
}

/// Frozen 16-byte, 16-byte-aligned `GPQ-SSA` IR node.
#[repr(C, align(16))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct UpqNode {
    /// Opcode slot (`0x00..=0x64` frozen; `0x65..=0xFF` reserved).
    pub op: u8,
    /// Packed 4 × 2-bit metadata ([`NodeMeta`]).
    pub meta: u8,
    /// 15 hot flags + 1 `RESERVED_ZERO` bit ([`NodeFlags`]).
    pub flags: u16,
    /// Operand slot `a` (interpretation selected by `meta.OperandEnc`).
    pub a: u32,
    /// Operand slot `b` (interpretation selected by `meta.OperandEnc`).
    pub b: u32,
    /// Operand slot `c` (interpretation selected by `meta.OperandEnc`).
    pub c: u32,
}

impl UpqNode {
    /// Constructs a new `UpqNode` from typed header fields and raw operands.
    #[must_use]
    pub const fn new(op: UpqOp, meta: NodeMeta, flags: NodeFlags, a: u32, b: u32, c: u32) -> Self {
        Self {
            op: op as u8,
            meta: meta.raw(),
            flags: flags.raw() & NodeFlags::VALID_MASK,
            a,
            b,
            c,
        }
    }

    /// Decodes the opcode fail-closed (`None` if `op > 0x64`).
    #[must_use]
    pub const fn opcode(self) -> Option<UpqOp> {
        UpqOp::from_u8(self.op)
    }

    /// Returns the typed [`NodeMeta`] wrapper.
    #[must_use]
    pub const fn meta_decoded(self) -> NodeMeta {
        NodeMeta::from_raw(self.meta)
    }

    /// Validates and returns [`NodeFlags`] (`None` if `RESERVED_ZERO` is set).
    #[must_use]
    pub const fn flags_checked(self) -> Option<NodeFlags> {
        NodeFlags::from_raw(self.flags)
    }

    /// Checks both opcode range (`<= 0x64`) and `RESERVED_ZERO == 0`.
    #[must_use]
    pub const fn is_valid_header(self) -> bool {
        self.op <= UPQ_OP_MAX_VALID && (self.flags & NodeFlags::RESERVED_ZERO) == 0
    }
}

/// 32-bit packed vector descriptor stored in `UpqNode::c` when
/// `meta.OperandEnc == OperandEnc::VecDesc`.
///
/// Layout (LSB0):
/// - `elem`: bits `0..=3` (4 bits, mask `0x0000_000F`)
/// - `width`: bits `4..=5` (2 bits, mask `0x0000_0030`)
/// - `mode`: bits `6..=9` (4 bits, mask `0x0000_03C0`)
/// - `tile_log2`: bits `10..=15` (6 bits, mask `0x0000_FC00`)
/// - `mask_delta`: bits `16..=31` (16 bits, mask `0xFFFF_0000`; `0xFFFF` overflows to `ext_operands`)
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
        let raw = (elem as u32)
            | ((width as u32) << 4)
            | ((mode as u32) << 6)
            | ((tile_log2 as u32) << 10)
            | ((mask_delta as u32) << 16);
        Some(Self(raw))
    }

    /// Wraps a raw `u32` word.
    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw `u32` packed word.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Decodes the 4-bit element kind (`0..=15`).
    #[must_use]
    pub const fn elem(self) -> u8 {
        (self.0 & Self::ELEM_MASK) as u8
    }

    /// Decodes the 2-bit vector width selector (`0..=3`).
    #[must_use]
    pub const fn width(self) -> u8 {
        ((self.0 & Self::WIDTH_MASK) >> 4) as u8
    }

    /// Decodes the 4-bit execution/rounding mode (`0..=15`).
    #[must_use]
    pub const fn mode(self) -> u8 {
        ((self.0 & Self::MODE_MASK) >> 6) as u8
    }

    /// Decodes the 6-bit `tile_log2` parameter (`0..=63`).
    #[must_use]
    pub const fn tile_log2(self) -> u8 {
        ((self.0 & Self::TILE_LOG2_MASK) >> 10) as u8
    }

    /// Decodes the 16-bit relative mask node delta (`0xFFFF` = overflow to `ext_operands`).
    #[must_use]
    pub const fn mask_delta(self) -> u16 {
        ((self.0 & Self::MASK_DELTA_MASK) >> 16) as u16
    }

    /// Returns `true` if `mask_delta` signals overflow into `ext_operands`.
    #[must_use]
    pub const fn has_mask_overflow(self) -> bool {
        self.mask_delta() == Self::MASK_DELTA_OVERFLOW
    }

    /// Unpacks all five fields as `(elem, width, mode, tile_log2, mask_delta)`.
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

/// 16-byte ABI-stable slice descriptor used inside [`UpqViewV1`].
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct UpqSliceRef {
    /// Base address (opaque integer address; zero when `len == 0`).
    pub ptr: u64,
    /// Number of elements in the slice.
    pub len: u32,
    /// Byte stride per element.
    pub elem_stride: u32,
}

impl UpqSliceRef {
    /// An empty slice reference with the given element stride.
    #[must_use]
    pub const fn empty(elem_stride: u32) -> Self {
        Self {
            ptr: 0,
            len: 0,
            elem_stride,
        }
    }
}

/// Frozen 208-byte `S4` read-only zero-copy view across the `UpqNode` spine
/// and its 9 cold/warm/hot SoA side tables.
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

    /// Creates an empty, header-valid `UpqViewV1` with canonical element strides.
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
        let mut ext_zero = true;
        while i < 16 {
            if self.reserved_ext[i] != 0 {
                ext_zero = false;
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
            && ext_zero
    }
}

// Compile-time byte-layout locks (bit-exact with machine/upq_spine_v1.json
// and machine/wire_protocols_v1.json).
const _: () = {
    assert!(size_of::<NodeId>() == 4);
    assert!(align_of::<NodeId>() == 4);

    assert!(size_of::<NodeMeta>() == 1);
    assert!(align_of::<NodeMeta>() == 1);

    assert!(size_of::<NodeFlags>() == 2);
    assert!(align_of::<NodeFlags>() == 2);

    assert!(size_of::<VecDesc>() == 4);
    assert!(align_of::<VecDesc>() == 4);

    assert!(size_of::<UpqNode>() == 16);
    assert!(align_of::<UpqNode>() == 16);
    assert!(offset_of!(UpqNode, op) == 0);
    assert!(offset_of!(UpqNode, meta) == 1);
    assert!(offset_of!(UpqNode, flags) == 2);
    assert!(offset_of!(UpqNode, a) == 4);
    assert!(offset_of!(UpqNode, b) == 8);
    assert!(offset_of!(UpqNode, c) == 12);

    assert!(size_of::<UpqSliceRef>() == 16);
    assert!(align_of::<UpqSliceRef>() == 8);
    assert!(offset_of!(UpqSliceRef, ptr) == 0);
    assert!(offset_of!(UpqSliceRef, len) == 8);
    assert!(offset_of!(UpqSliceRef, elem_stride) == 12);

    assert!(size_of::<UpqViewV1>() == 208);
    assert!(align_of::<UpqViewV1>() == 8);
    assert!(offset_of!(UpqViewV1, magic) == 0);
    assert!(offset_of!(UpqViewV1, version) == 4);
    assert!(offset_of!(UpqViewV1, flags) == 6);
    assert!(offset_of!(UpqViewV1, struct_size) == 8);
    assert!(offset_of!(UpqViewV1, reserved_zero) == 12);
    assert!(offset_of!(UpqViewV1, spine_epoch) == 16);
    assert!(offset_of!(UpqViewV1, fn_def_id) == 24);
    assert!(offset_of!(UpqViewV1, nodes) == 32);
    assert!(offset_of!(UpqViewV1, ext_operands) == 48);
    assert!(offset_of!(UpqViewV1, block_spans) == 64);
    assert!(offset_of!(UpqViewV1, types) == 80);
    assert!(offset_of!(UpqViewV1, quant_weights) == 96);
    assert!(offset_of!(UpqViewV1, res_cons) == 112);
    assert!(offset_of!(UpqViewV1, debug_spans) == 128);
    assert!(offset_of!(UpqViewV1, proof_obls) == 144);
    assert!(offset_of!(UpqViewV1, unwind_edges) == 160);
    assert!(offset_of!(UpqViewV1, cov_hooks) == 176);
    assert!(offset_of!(UpqViewV1, reserved_ext) == 192);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_meta_full_256_bijection() {
        for raw in 0u8..=u8::MAX {
            let meta = NodeMeta::from_raw(raw);
            let (zone, unwind, mult, enc) = meta.unpack();
            let repacked = NodeMeta::pack(zone, unwind, mult, enc);
            assert_eq!(repacked.raw(), raw, "meta bijection failed at {raw:#04x}");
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
        let samples = [
            (0u8, 0u8, 0u8, 0u8, 0u16),
            (15, 3, 15, 63, 0xFFFF),
            (7, 2, 9, 42, 0x1234),
            (1, 1, 0, 5, 0x00FF),
        ];
        for (elem, width, mode, tile_log2, mask_delta) in samples {
            let desc = VecDesc::pack(elem, width, mode, tile_log2, mask_delta)
                .expect("in-range VecDesc fields must pack");
            assert_eq!(desc.unpack(), (elem, width, mode, tile_log2, mask_delta));
            assert_eq!(
                desc.has_mask_overflow(),
                mask_delta == VecDesc::MASK_DELTA_OVERFLOW
            );
        }

        // Out-of-range narrow fields must fail closed.
        assert!(VecDesc::pack(16, 0, 0, 0, 0).is_none());
        assert!(VecDesc::pack(0, 4, 0, 0, 0).is_none());
        assert!(VecDesc::pack(0, 0, 16, 0, 0).is_none());
        assert!(VecDesc::pack(0, 0, 0, 64, 0).is_none());
    }

    #[test]
    fn upq_opcode_and_alignment_checks() {
        assert_eq!(size_of::<UpqNode>(), 16);
        assert_eq!(align_of::<UpqNode>(), 16);
        assert_eq!(size_of::<UpqSliceRef>(), 16);
        assert_eq!(size_of::<UpqViewV1>(), 208);

        for op in 0u8..=UPQ_OP_MAX_VALID {
            let decoded = UpqOp::from_u8(op).expect("frozen opcode must decode");
            assert_eq!(decoded as u8, op);
        }
        for op in (UPQ_OP_MAX_VALID + 1)..=u8::MAX {
            assert!(UpqOp::from_u8(op).is_none(), "reserved opcode {op:#04x} must fail closed");
        }

        let node = UpqNode::new(
            UpqOp::IAdd,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_CFG_PINNED),
            1,
            2,
            0,
        );
        assert!(node.is_valid_header());
        assert_eq!(node.opcode(), Some(UpqOp::IAdd));
        assert_eq!(node.meta_decoded().zone(), ZoneTag::ZoneA);
        assert!(node.flags_checked().expect("valid flags").contains(NodeFlags::IS_CFG_PINNED));

        let mut view = UpqViewV1::empty(1, 42);
        assert!(view.validate_header());
        view.reserved_ext[15] = 1;
        assert!(!view.validate_header());
    }
}
