//! Frozen 16-byte `UpqNode` GPQ-SSA spine, 9-table SoA `UpqFunctionArena`,
//! and `S4` `UpqViewV1` (208B) layout.
//!
//! Bit-exact with `Gift Core v1.0` Clean Spec (`04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`,
//! `machine/upq_spine_v1.json`, and `machine/wire_protocols_v1.json`).

use core::mem::{align_of, offset_of, size_of};

use crate::span::DebugSpan;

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

    /// Returns the `usize` index for slice indexing.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Dense index into the `block_spans` SoA table (`BlockSpan`).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct BlockId(pub u32);

impl BlockId {
    /// Sentinel value denoting the absence of a basic block.
    pub const NONE: Self = Self(u32::MAX);

    /// Returns `true` if this identifier is [`BlockId::NONE`].
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.0 == u32::MAX
    }

    /// Returns `true` if this identifier refers to a concrete basic block.
    #[must_use]
    pub const fn is_some(self) -> bool {
        self.0 != u32::MAX
    }

    /// Returns the raw `u32` block index.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Returns the `usize` index for slice indexing.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Dense 4-byte type interning handle stored in the hot `types` SoA table.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct TypeId(pub u32);

impl TypeId {
    /// Canonical unit / void type handle (`0`).
    pub const UNIT: Self = Self(0);

    /// Sentinel value denoting an unresolved or absent type.
    pub const NONE: Self = Self(u32::MAX);

    /// Returns `true` if this identifier is [`TypeId::NONE`].
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.0 == u32::MAX
    }

    /// Returns `true` if this identifier refers to a concrete type.
    #[must_use]
    pub const fn is_some(self) -> bool {
        self.0 != u32::MAX
    }

    /// Returns the raw `u32` type handle.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Returns the `usize` index for slice indexing.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Dense index into the cold `debug_spans` (`GFTSPAN1`) SoA table.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct SpanId(pub u32);

impl SpanId {
    /// Sentinel value denoting the absence of a source span.
    pub const NONE: Self = Self(u32::MAX);

    /// Returns `true` if this identifier is [`SpanId::NONE`].
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.0 == u32::MAX
    }

    /// Returns `true` if this identifier refers to a concrete span.
    #[must_use]
    pub const fn is_some(self) -> bool {
        self.0 != u32::MAX
    }

    /// Returns the raw `u32` span index.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Returns the `usize` index for slice indexing.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Highest frozen `UpqNode::op` slot (`0x00..=0x64`, 101 opcodes).
/// Values `0x65..=0xFF` are reserved and must be rejected fail-closed.
pub const UPQ_OP_MAX_VALID: u8 = 0x64;

/// Exact count of frozen `GPQ-SSA` opcodes (`0x00..=0x64`).
pub const UPQ_OPCODE_COUNT: usize = 101;

/// Frozen 101-slot `GPQ-SSA` opcode table (`0x00..=0x64`).
///
/// Matches `spec/machine/upq_spine_v1.json::opcode_families` verbatim.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum OpCode {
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

/// Backwards-compatible alias for [`OpCode`].
pub type UpqOp = OpCode;

impl OpCode {
    /// Total number of frozen opcodes (`101`).
    pub const COUNT: usize = UPQ_OPCODE_COUNT;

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

    /// Returns the frozen `u8` opcode discriminant (`0x00..=0x64`).
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Returns the canonical mnemonic name matching `spec/machine/upq_spine_v1.json`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nop => "Nop",
            Self::Param => "Param",
            Self::Phi => "Phi",
            Self::Jump => "Jump",
            Self::Branch => "Branch",
            Self::Switch => "Switch",
            Self::Return => "Return",
            Self::Call => "Call",
            Self::TailCall => "TailCall",
            Self::CallIndirect => "CallIndirect",
            Self::Trap => "Trap",
            Self::Unreachable => "Unreachable",
            Self::ConstInt => "ConstInt",
            Self::ConstFloat => "ConstFloat",
            Self::ConstBool => "ConstBool",
            Self::ConstSym => "ConstSym",
            Self::ConstUnit => "ConstUnit",
            Self::ZeroInit => "ZeroInit",
            Self::SExt => "SExt",
            Self::ZExt => "ZExt",
            Self::Trunc => "Trunc",
            Self::BitCast => "BitCast",
            Self::IntToFloat => "IntToFloat",
            Self::FloatToInt => "FloatToInt",
            Self::IAdd => "IAdd",
            Self::ISub => "ISub",
            Self::IMul => "IMul",
            Self::IDivS => "IDivS",
            Self::IDivU => "IDivU",
            Self::IRemS => "IRemS",
            Self::IRemU => "IRemU",
            Self::INeg => "INeg",
            Self::FAdd => "FAdd",
            Self::FSub => "FSub",
            Self::FMul => "FMul",
            Self::FDiv => "FDiv",
            Self::FNeg => "FNeg",
            Self::FRem => "FRem",
            Self::BitAnd => "BitAnd",
            Self::BitOr => "BitOr",
            Self::BitXor => "BitXor",
            Self::BitNot => "BitNot",
            Self::Shl => "Shl",
            Self::ShrU => "ShrU",
            Self::ShrS => "ShrS",
            Self::ICmp => "ICmp",
            Self::FCmp => "FCmp",
            Self::Select => "Select",
            Self::StackSlot => "StackSlot",
            Self::Load => "Load",
            Self::Store => "Store",
            Self::FieldAddr => "FieldAddr",
            Self::IndexAddr => "IndexAddr",
            Self::BorrowShared => "BorrowShared",
            Self::BorrowMut => "BorrowMut",
            Self::EndLoan => "EndLoan",
            Self::Alloc => "Alloc",
            Self::Dup => "Dup",
            Self::Drop => "Drop",
            Self::DropReuse => "DropReuse",
            Self::ReuseConstruct => "ReuseConstruct",
            Self::CowCheck => "CowCheck",
            Self::MemCopy => "MemCopy",
            Self::Fence => "Fence",
            Self::TupleNew => "TupleNew",
            Self::TupleProj => "TupleProj",
            Self::StructNew => "StructNew",
            Self::StructProj => "StructProj",
            Self::EnumNew => "EnumNew",
            Self::EnumTag => "EnumTag",
            Self::EnumPayload => "EnumPayload",
            Self::ArrayNew => "ArrayNew",
            Self::SliceNew => "SliceNew",
            Self::SliceLen => "SliceLen",
            Self::SliceGet => "SliceGet",
            Self::SliceSet => "SliceSet",
            Self::EffPerform => "EffPerform",
            Self::EffHandle => "EffHandle",
            Self::EffResume => "EffResume",
            Self::EffAbort => "EffAbort",
            Self::EvidenceGet => "EvidenceGet",
            Self::EvidencePush => "EvidencePush",
            Self::EvidencePop => "EvidencePop",
            Self::ClosureNew => "ClosureNew",
            Self::ClosureEnv => "ClosureEnv",
            Self::EpochBarrier => "EpochBarrier",
            Self::Assert => "Assert",
            Self::Assume => "Assume",
            Self::ProofWitness => "ProofWitness",
            Self::GhostEval => "GhostEval",
            Self::CostTick => "CostTick",
            Self::PotentialShift => "PotentialShift",
            Self::CtDeclassify => "CtDeclassify",
            Self::CtSelect => "CtSelect",
            Self::ZoneBridge => "ZoneBridge",
            Self::VecSplat => "VecSplat",
            Self::VecLoad => "VecLoad",
            Self::VecStore => "VecStore",
            Self::VecBinOp => "VecBinOp",
            Self::VecReduce => "VecReduce",
            Self::VecShuffle => "VecShuffle",
        }
    }

    /// Returns `true` if this opcode terminates a basic block's control flow.
    #[must_use]
    pub const fn is_terminator(self) -> bool {
        matches!(
            self,
            Self::Jump
                | Self::Branch
                | Self::Switch
                | Self::Return
                | Self::TailCall
                | Self::Trap
                | Self::Unreachable
                | Self::EffAbort
        )
    }

    /// Returns `true` if this opcode is referentially transparent (no memory writes,
    /// no observable side effects, no control-flow transfer, and non-trapping).
    #[must_use]
    pub const fn is_pure(self) -> bool {
        matches!(
            self,
            Self::Nop
                | Self::Param
                | Self::Phi
                | Self::ConstInt
                | Self::ConstFloat
                | Self::ConstBool
                | Self::ConstSym
                | Self::ConstUnit
                | Self::ZeroInit
                | Self::SExt
                | Self::ZExt
                | Self::Trunc
                | Self::BitCast
                | Self::IntToFloat
                | Self::FloatToInt
                | Self::IAdd
                | Self::ISub
                | Self::IMul
                | Self::INeg
                | Self::FAdd
                | Self::FSub
                | Self::FMul
                | Self::FDiv
                | Self::FNeg
                | Self::FRem
                | Self::BitAnd
                | Self::BitOr
                | Self::BitXor
                | Self::BitNot
                | Self::Shl
                | Self::ShrU
                | Self::ShrS
                | Self::ICmp
                | Self::FCmp
                | Self::Select
                | Self::FieldAddr
                | Self::IndexAddr
                | Self::TupleNew
                | Self::TupleProj
                | Self::StructNew
                | Self::StructProj
                | Self::EnumNew
                | Self::EnumTag
                | Self::EnumPayload
                | Self::ArrayNew
                | Self::SliceNew
                | Self::SliceLen
                | Self::EvidenceGet
                | Self::ClosureEnv
                | Self::ProofWitness
                | Self::GhostEval
                | Self::CtSelect
                | Self::VecSplat
                | Self::VecBinOp
                | Self::VecReduce
                | Self::VecShuffle
        )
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

const _: () = assert!(core::mem::size_of::<UpqNode>() == 16);

impl UpqNode {
    /// Constructs a new `UpqNode` from typed header fields and raw operands.
    #[must_use]
    pub const fn new(
        op: OpCode,
        meta: NodeMeta,
        flags: NodeFlags,
        a: u32,
        b: u32,
        c: u32,
    ) -> Self {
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

    /// Decodes the opcode fail-closed (`None` if `op > 0x64`).
    #[must_use]
    pub const fn opcode(self) -> Option<OpCode> {
        OpCode::from_u8(self.op)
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

// ============================================================================
// Frozen 9 SoA Side-Table Element Records (upq_spine_v1.json::soa_side_tables)
// ============================================================================

/// Hot side-table #2 (`block_spans`, 32B, align 16): contiguous basic-block
/// slice over the `UpqNode` spine plus CFG/dominator metadata.
#[repr(C, align(16))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct BlockSpan {
    /// Start index in `UpqFunctionArena::nodes`.
    pub node_start: u32,
    /// Number of nodes in this basic block.
    pub node_len: u32,
    /// Start offset into `ext_operands` for predecessor `BlockId`s.
    pub pred_start: u32,
    /// Number of predecessor blocks.
    pub pred_len: u32,
    /// Start offset into `ext_operands` for successor `BlockId`s.
    pub succ_start: u32,
    /// Number of successor blocks.
    pub succ_len: u32,
    /// Immediate dominator (`BlockId::NONE` for entry or uncomputed).
    pub idom: BlockId,
    /// Packed loop depth (low 16 bits) and block flags (high 16 bits).
    pub loop_depth_and_flags: u32,
}

impl BlockSpan {
    /// Constructs a new `BlockSpan` covering `[node_start, node_start + node_len)`.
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

    /// Returns the loop nesting depth (low 16 bits).
    #[must_use]
    pub const fn loop_depth(self) -> u16 {
        (self.loop_depth_and_flags & 0xFFFF) as u16
    }

    /// Returns the block flags (high 16 bits).
    #[must_use]
    pub const fn block_flags(self) -> u16 {
        (self.loop_depth_and_flags >> 16) as u16
    }
}

/// Warm sparse side-table #4 (`quant_weights`, 16B, align 4): quantitative cost
/// and E-Graph extraction weights attached when `NodeFlags::HAS_QUANT_WEIGHT` is set.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct QuantWeight {
    /// Owning node ID.
    pub node: NodeId,
    /// Estimated execution latency in abstract cycles.
    pub latency_cycles: u32,
    /// Estimated emitted machine-code size in bytes.
    pub code_size: u32,
    /// Net heap allocation delta (negative for Perceus reuse / drop).
    pub alloc_delta: i32,
}

/// Warm sparse side-table #5 (`res_cons`, 24B, align 4): AARA fractional potential
/// and multiplicity resource constraint attached when `NodeFlags::HAS_RES_CONS` is set.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct ResCons {
    /// Owning node ID.
    pub node: NodeId,
    /// Fractional potential numerator (`frac_num_den`).
    pub frac_num: u32,
    /// Fractional potential denominator (`frac_num_den`, non-zero).
    pub frac_den: u32,
    /// Polynomial potential degree (`<= 2` for `A09-Core`).
    pub potential_degree: u16,
    /// Aligned multiplicity budget (`MultGrade::Affine` / `Linear`).
    pub mult_budget: u16,
    /// Signed AARA cost coefficient.
    pub cost_coeff: i32,
    /// Auxiliary constraint flags.
    pub flags: u32,
}

/// Cold sparse side-table #7 (`proof_obls`, 24B, align 8): verification condition
/// obligation attached when `NodeFlags::HAS_PROOF_OBL` is set.
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct ProofObl {
    /// Owning node ID.
    pub node: NodeId,
    /// Proof obligation discriminator.
    pub obl_kind: u16,
    /// Required execution zone (`ZoneTag as u16`).
    pub zone: u16,
    /// Canonical 64-bit truncated BLAKE3 digest of the VC formula.
    pub formula_hash: u64,
    /// Deterministic `rlimit` budget for discharging this obligation.
    pub rlimit_budget: u64,
}

/// Cold sparse side-table #8 (`unwind_edges`, 16B, align 4): exceptional / typed-error
/// unwind target attached when `NodeFlags::HAS_UNWIND_EDGE` is set.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct UnwindEdge {
    /// Owning node ID.
    pub node: NodeId,
    /// Destination cleanup / handler basic block.
    pub target_block: BlockId,
    /// Effect or error handler node (`NodeId::NONE` if pure cleanup).
    pub handler_node: NodeId,
    /// Encoded `UnwindTier` (low 8 bits) and edge flags (high 24 bits).
    pub tier_and_flags: u32,
}

/// Cold sparse side-table #9 (`cov_hooks`, 12B, align 4): deterministic coverage /
/// observability hook attached when `NodeFlags::HAS_COV_HOOK` is set.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct CovHook {
    /// Owning node ID.
    pub node: NodeId,
    /// Deterministic coverage counter ID.
    pub counter_id: u32,
    /// Associated `GFTSPAN1` span index.
    pub span_id: SpanId,
}

/// Single-spine `GPQ-SSA` function arena owning the 16-byte `UpqNode` spine
/// and all 9 cold/warm/hot SoA side tables defined in `spec/machine/upq_spine_v1.json`.
///
/// Sparse side tables (`quant_weights`, `res_cons`, `proof_obls`, `unwind_edges`,
/// `cov_hooks`) MUST only be queried when the corresponding `HAS_*` bit in
/// `UpqNode::flags` is set.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct UpqFunctionArena {
    /// Monotonic spine epoch for `S4` view invalidation.
    pub spine_epoch: u64,
    /// Canonical function definition identifier.
    pub fn_def_id: u64,

    /// Core 16-byte `GPQ-SSA` node spine.
    pub nodes: Vec<UpqNode>,

    // --- Hot SoA side tables (3) ---
    /// Side table 1 (hot, 4B): out-of-line operands (`ExtSlice`) and block edge lists.
    pub ext_operands: Vec<u32>,
    /// Side table 2 (hot, 32B): basic-block slices over `nodes`.
    pub block_spans: Vec<BlockSpan>,
    /// Side table 3 (hot, 4B): dense 1:1 per-node [`TypeId`].
    pub types: Vec<TypeId>,

    // --- Warm sparse SoA side tables (2) ---
    /// Side table 4 (warm, 16B sparse): quantitative weights (`HAS_QUANT_WEIGHT`).
    pub quant_weights: Vec<QuantWeight>,
    /// Side table 5 (warm, 24B sparse): AARA resource constraints (`HAS_RES_CONS`).
    pub res_cons: Vec<ResCons>,

    // --- Cold SoA side tables (4) ---
    /// Side table 6 (cold, 8B): dense 1:1 per-node `GFTSPAN1` [`DebugSpan`].
    pub debug_spans: Vec<DebugSpan>,
    /// Side table 7 (cold, 24B sparse): proof obligations (`HAS_PROOF_OBL`).
    pub proof_obls: Vec<ProofObl>,
    /// Side table 8 (cold, 16B sparse): unwind edges (`HAS_UNWIND_EDGE`).
    pub unwind_edges: Vec<UnwindEdge>,
    /// Side table 9 (cold, 12B sparse): coverage hooks (`HAS_COV_HOOK`).
    pub cov_hooks: Vec<CovHook>,
}

impl UpqFunctionArena {
    /// Creates an empty function arena for `fn_def_id` at `spine_epoch`.
    #[must_use]
    pub fn new(fn_def_id: u64, spine_epoch: u64) -> Self {
        Self {
            spine_epoch,
            fn_def_id,
            nodes: Vec::new(),
            ext_operands: Vec::new(),
            block_spans: Vec::new(),
            types: Vec::new(),
            quant_weights: Vec::new(),
            res_cons: Vec::new(),
            debug_spans: Vec::new(),
            proof_obls: Vec::new(),
            unwind_edges: Vec::new(),
            cov_hooks: Vec::new(),
        }
    }

    /// Appends a node together with its dense `TypeId` and `DebugSpan`, returning its [`NodeId`].
    pub fn push_node(&mut self, node: UpqNode, ty: TypeId, span: DebugSpan) -> NodeId {
        let idx = u32::try_from(self.nodes.len()).expect("UpqFunctionArena node count overflow");
        self.nodes.push(node);
        self.types.push(ty);
        self.debug_spans.push(span);
        NodeId(idx)
    }

    /// Appends a slice of extended `u32` operands, returning `(offset, len)`.
    pub fn push_ext_operands(&mut self, operands: &[u32]) -> (u32, u32) {
        let offset = u32::try_from(self.ext_operands.len())
            .expect("UpqFunctionArena ext_operands overflow");
        let len = u32::try_from(operands.len()).expect("ext_operands slice len overflow");
        self.ext_operands.extend_from_slice(operands);
        (offset, len)
    }

    /// Reads an extended operand slice previously stored by [`Self::push_ext_operands`].
    #[must_use]
    pub fn ext_slice(&self, offset: u32, len: u32) -> Option<&[u32]> {
        let start = offset as usize;
        let end = start.checked_add(len as usize)?;
        self.ext_operands.get(start..end)
    }

    /// Appends a [`BlockSpan`] and returns its [`BlockId`].
    pub fn push_block(&mut self, block: BlockSpan) -> BlockId {
        let idx = u32::try_from(self.block_spans.len()).expect("UpqFunctionArena block overflow");
        self.block_spans.push(block);
        BlockId(idx)
    }

    /// Returns the number of nodes in the spine.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the number of basic blocks in `block_spans`.
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.block_spans.len()
    }

    /// Looks up a node by [`NodeId`].
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&UpqNode> {
        if id.is_none() {
            return None;
        }
        self.nodes.get(id.index())
    }

    /// Looks up a mutable node by [`NodeId`].
    #[must_use]
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut UpqNode> {
        if id.is_none() {
            return None;
        }
        self.nodes.get_mut(id.index())
    }

    /// Looks up a node's [`TypeId`] from the hot `types` table.
    #[must_use]
    pub fn node_type(&self, id: NodeId) -> Option<TypeId> {
        if id.is_none() {
            return None;
        }
        self.types.get(id.index()).copied()
    }

    /// Looks up a node's [`DebugSpan`] from the cold `debug_spans` table.
    #[must_use]
    pub fn node_span(&self, id: NodeId) -> Option<DebugSpan> {
        if id.is_none() {
            return None;
        }
        self.debug_spans.get(id.index()).copied()
    }

    /// Looks up a [`DebugSpan`] directly by [`SpanId`].
    #[must_use]
    pub fn span_by_id(&self, id: SpanId) -> Option<DebugSpan> {
        if id.is_none() {
            return None;
        }
        self.debug_spans.get(id.index()).copied()
    }

    /// Looks up a [`BlockSpan`] by [`BlockId`].
    #[must_use]
    pub fn block(&self, id: BlockId) -> Option<&BlockSpan> {
        if id.is_none() {
            return None;
        }
        self.block_spans.get(id.index())
    }

    /// Returns the slice of [`UpqNode`]s belonging to `block_id`.
    #[must_use]
    pub fn block_nodes(&self, id: BlockId) -> Option<&[UpqNode]> {
        let span = self.block(id)?;
        let start = span.node_start as usize;
        let end = start.checked_add(span.node_len as usize)?;
        self.nodes.get(start..end)
    }

    /// Attaches a sparse [`QuantWeight`] to `weight.node` and sets `HAS_QUANT_WEIGHT`.
    pub fn attach_quant_weight(&mut self, weight: QuantWeight) -> bool {
        let Some(node) = self.node_mut(weight.node) else {
            return false;
        };
        node.flags = (node.flags | NodeFlags::HAS_QUANT_WEIGHT) & NodeFlags::VALID_MASK;
        if let Some(existing) = self
            .quant_weights
            .iter_mut()
            .find(|w| w.node == weight.node)
        {
            *existing = weight;
        } else {
            self.quant_weights.push(weight);
        }
        true
    }

    /// Looks up a node's [`QuantWeight`], gated on `NodeFlags::HAS_QUANT_WEIGHT`.
    #[must_use]
    pub fn quant_weight(&self, id: NodeId) -> Option<&QuantWeight> {
        let node = self.node(id)?;
        if (node.flags & NodeFlags::HAS_QUANT_WEIGHT) == 0 {
            return None;
        }
        self.quant_weights.iter().find(|w| w.node == id)
    }

    /// Attaches a sparse [`ResCons`] to `rc.node` and sets `HAS_RES_CONS`.
    pub fn attach_res_cons(&mut self, rc: ResCons) -> bool {
        let Some(node) = self.node_mut(rc.node) else {
            return false;
        };
        node.flags = (node.flags | NodeFlags::HAS_RES_CONS) & NodeFlags::VALID_MASK;
        if let Some(existing) = self.res_cons.iter_mut().find(|r| r.node == rc.node) {
            *existing = rc;
        } else {
            self.res_cons.push(rc);
        }
        true
    }

    /// Looks up a node's [`ResCons`], gated on `NodeFlags::HAS_RES_CONS`.
    #[must_use]
    pub fn res_cons(&self, id: NodeId) -> Option<&ResCons> {
        let node = self.node(id)?;
        if (node.flags & NodeFlags::HAS_RES_CONS) == 0 {
            return None;
        }
        self.res_cons.iter().find(|r| r.node == id)
    }

    /// Attaches a sparse [`ProofObl`] to `obl.node` and sets `HAS_PROOF_OBL`.
    pub fn attach_proof_obl(&mut self, obl: ProofObl) -> bool {
        let Some(node) = self.node_mut(obl.node) else {
            return false;
        };
        node.flags = (node.flags | NodeFlags::HAS_PROOF_OBL) & NodeFlags::VALID_MASK;
        if let Some(existing) = self.proof_obls.iter_mut().find(|p| p.node == obl.node) {
            *existing = obl;
        } else {
            self.proof_obls.push(obl);
        }
        true
    }

    /// Looks up a node's [`ProofObl`], gated on `NodeFlags::HAS_PROOF_OBL`.
    #[must_use]
    pub fn proof_obl(&self, id: NodeId) -> Option<&ProofObl> {
        let node = self.node(id)?;
        if (node.flags & NodeFlags::HAS_PROOF_OBL) == 0 {
            return None;
        }
        self.proof_obls.iter().find(|p| p.node == id)
    }

    /// Attaches a sparse [`UnwindEdge`] to `edge.node` and sets `HAS_UNWIND_EDGE`.
    pub fn attach_unwind_edge(&mut self, edge: UnwindEdge) -> bool {
        let Some(node) = self.node_mut(edge.node) else {
            return false;
        };
        node.flags = (node.flags | NodeFlags::HAS_UNWIND_EDGE) & NodeFlags::VALID_MASK;
        if let Some(existing) = self
            .unwind_edges
            .iter_mut()
            .find(|u| u.node == edge.node)
        {
            *existing = edge;
        } else {
            self.unwind_edges.push(edge);
        }
        true
    }

    /// Looks up a node's [`UnwindEdge`], gated on `NodeFlags::HAS_UNWIND_EDGE`.
    #[must_use]
    pub fn unwind_edge(&self, id: NodeId) -> Option<&UnwindEdge> {
        let node = self.node(id)?;
        if (node.flags & NodeFlags::HAS_UNWIND_EDGE) == 0 {
            return None;
        }
        self.unwind_edges.iter().find(|u| u.node == id)
    }

    /// Attaches a sparse [`CovHook`] to `hook.node` and sets `HAS_COV_HOOK`.
    pub fn attach_cov_hook(&mut self, hook: CovHook) -> bool {
        let Some(node) = self.node_mut(hook.node) else {
            return false;
        };
        node.flags = (node.flags | NodeFlags::HAS_COV_HOOK) & NodeFlags::VALID_MASK;
        if let Some(existing) = self.cov_hooks.iter_mut().find(|c| c.node == hook.node) {
            *existing = hook;
        } else {
            self.cov_hooks.push(hook);
        }
        true
    }

    /// Looks up a node's [`CovHook`], gated on `NodeFlags::HAS_COV_HOOK`.
    #[must_use]
    pub fn cov_hook(&self, id: NodeId) -> Option<&CovHook> {
        let node = self.node(id)?;
        if (node.flags & NodeFlags::HAS_COV_HOOK) == 0 {
            return None;
        }
        self.cov_hooks.iter().find(|c| c.node == id)
    }

    /// Returns the total byte footprint of the hot working set
    /// (`nodes` + `types` + `block_spans` + `ext_operands`).
    #[must_use]
    pub fn hot_working_set_bytes(&self) -> usize {
        self.nodes.len() * size_of::<UpqNode>()
            + self.types.len() * size_of::<TypeId>()
            + self.block_spans.len() * size_of::<BlockSpan>()
            + self.ext_operands.len() * size_of::<u32>()
    }

    /// Validates structural arena invariants fail-closed:
    /// - 1:1 dense alignment across `nodes`, `types`, and `debug_spans`
    /// - Every node has a valid frozen opcode (`<= 0x64`) and `RESERVED_ZERO == 0`
    /// - Every `BlockSpan` lies within `nodes` and `ext_operands` bounds
    #[must_use]
    pub fn validate(&self) -> bool {
        if self.nodes.len() != self.types.len() || self.nodes.len() != self.debug_spans.len() {
            return false;
        }
        if !self.nodes.iter().all(|n| n.is_valid_header()) {
            return false;
        }
        for blk in &self.block_spans {
            let Some(node_end) = (blk.node_start as usize).checked_add(blk.node_len as usize)
            else {
                return false;
            };
            if node_end > self.nodes.len() {
                return false;
            }
            let Some(pred_end) = (blk.pred_start as usize).checked_add(blk.pred_len as usize)
            else {
                return false;
            };
            if pred_end > self.ext_operands.len() {
                return false;
            }
            let Some(succ_end) = (blk.succ_start as usize).checked_add(blk.succ_len as usize)
            else {
                return false;
            };
            if succ_end > self.ext_operands.len() {
                return false;
            }
        }
        true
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

    assert!(size_of::<BlockId>() == 4);
    assert!(align_of::<BlockId>() == 4);

    assert!(size_of::<TypeId>() == 4);
    assert!(align_of::<TypeId>() == 4);

    assert!(size_of::<SpanId>() == 4);
    assert!(align_of::<SpanId>() == 4);

    assert!(size_of::<OpCode>() == 1);
    assert!(align_of::<OpCode>() == 1);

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

    // 9 SoA side-table element sizes and alignments from upq_spine_v1.json
    assert!(size_of::<u32>() == 4 && align_of::<u32>() == 4); // ext_operands
    assert!(size_of::<BlockSpan>() == 32 && align_of::<BlockSpan>() == 16); // block_spans
    assert!(size_of::<TypeId>() == 4 && align_of::<TypeId>() == 4); // types
    assert!(size_of::<QuantWeight>() == 16 && align_of::<QuantWeight>() == 4); // quant_weights
    assert!(size_of::<ResCons>() == 24 && align_of::<ResCons>() == 4); // res_cons
    assert!(size_of::<DebugSpan>() == 8 && align_of::<DebugSpan>() == 8); // debug_spans
    assert!(size_of::<ProofObl>() == 24 && align_of::<ProofObl>() == 8); // proof_obls
    assert!(size_of::<UnwindEdge>() == 16 && align_of::<UnwindEdge>() == 4); // unwind_edges
    assert!(size_of::<CovHook>() == 12 && align_of::<CovHook>() == 4); // cov_hooks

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
    fn all_101_opcodes_roundtrip_names_and_properties() {
        let mut count = 0usize;
        for raw in 0u8..=UPQ_OP_MAX_VALID {
            let op = OpCode::from_u8(raw).expect("frozen opcode must decode");
            assert_eq!(op.as_u8(), raw);
            assert!(!op.name().is_empty());
            assert!(!op.family_name().is_empty());
            // Terminators are never pure.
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

        // Reserved slots 0x65..=0xFF must fail closed.
        for raw in (UPQ_OP_MAX_VALID + 1)..=u8::MAX {
            assert!(
                OpCode::from_u8(raw).is_none(),
                "reserved opcode {raw:#04x} must fail closed"
            );
        }

        // Spot-check family boundaries and semantics.
        assert_eq!(OpCode::Nop.name(), "Nop");
        assert_eq!(OpCode::VecShuffle.name(), "VecShuffle");
        assert_eq!(OpCode::VecShuffle.as_u8(), 0x64);
        assert!(OpCode::Jump.is_terminator());
        assert!(OpCode::Branch.is_terminator());
        assert!(OpCode::Switch.is_terminator());
        assert!(OpCode::Return.is_terminator());
        assert!(OpCode::TailCall.is_terminator());
        assert!(OpCode::Trap.is_terminator());
        assert!(OpCode::Unreachable.is_terminator());
        assert!(OpCode::EffAbort.is_terminator());
        assert!(!OpCode::Call.is_terminator());
        assert!(!OpCode::IAdd.is_terminator());

        assert!(OpCode::IAdd.is_pure());
        assert!(OpCode::ConstInt.is_pure());
        assert!(OpCode::Select.is_pure());
        assert!(OpCode::VecBinOp.is_pure());
        assert!(!OpCode::IDivS.is_pure());
        assert!(!OpCode::Store.is_pure());
        assert!(!OpCode::Load.is_pure());
        assert!(!OpCode::EffPerform.is_pure());
        assert!(!OpCode::Assert.is_pure());
    }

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

        let p0 = arena.push_node(
            UpqNode::new(
                OpCode::Param,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Linear,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                0,
                0,
                0,
            ),
            TypeId(1),
            DebugSpan::new(0, 5).expect("valid span"),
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
            DebugSpan::new(6, 8).expect("valid span"),
        );

        let add = arena.push_node(
            UpqNode::new(
                OpCode::IAdd,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Affine,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY
                    .with(NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE | NodeFlags::IS_ASSOCIATIVE),
                p0.raw(),
                c0.raw(),
                0,
            ),
            TypeId(1),
            DebugSpan::new(9, 15).expect("valid span"),
        );

        let (ext_off, ext_len) = arena.push_ext_operands(&[p0.raw(), c0.raw(), add.raw()]);
        assert_eq!(arena.ext_slice(ext_off, ext_len), Some(&[0, 1, 2][..]));

        let ret = arena.push_node(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                add.raw(),
                0,
                0,
            ),
            TypeId::UNIT,
            DebugSpan::new(16, 24).expect("valid span"),
        );

        let b0 = arena.push_block(BlockSpan::new(0, 4));
        assert_eq!(b0, BlockId(0));
        assert_eq!(arena.block_nodes(b0).map(<[UpqNode]>::len), Some(4));
        assert_eq!(arena.node_type(add), Some(TypeId(1)));
        assert_eq!(arena.node_span(ret), DebugSpan::new(16, 24));
        assert_eq!(arena.span_by_id(SpanId(3)), DebugSpan::new(16, 24));

        // Sparse side-table lookups return None before attachment.
        assert!(arena.quant_weight(add).is_none());
        assert!(arena.res_cons(add).is_none());
        assert!(arena.proof_obl(add).is_none());
        assert!(arena.unwind_edge(ret).is_none());
        assert!(arena.cov_hook(ret).is_none());

        // Attach all 5 sparse tables and verify round-trip + flag gating.
        assert!(arena.attach_quant_weight(QuantWeight {
            node: add,
            latency_cycles: 1,
            code_size: 4,
            alloc_delta: 0,
        }));
        assert!(arena.attach_res_cons(ResCons {
            node: add,
            frac_num: 1,
            frac_den: 2,
            potential_degree: 1,
            mult_budget: 1,
            cost_coeff: 3,
            flags: 0,
        }));
        assert!(arena.attach_proof_obl(ProofObl {
            node: add,
            obl_kind: 2,
            zone: ZoneTag::ZoneA as u16,
            formula_hash: 0xDEAD_BEEF_CAFE_BABE,
            rlimit_budget: 10_000,
        }));
        assert!(arena.attach_unwind_edge(UnwindEdge {
            node: ret,
            target_block: b0,
            handler_node: NodeId::NONE,
            tier_and_flags: UnwindTier::TypedErr as u32,
        }));
        assert!(arena.attach_cov_hook(CovHook {
            node: ret,
            counter_id: 99,
            span_id: SpanId(3),
        }));

        assert_eq!(arena.quant_weight(add).map(|w| w.latency_cycles), Some(1));
        assert_eq!(arena.res_cons(add).map(|r| (r.frac_num, r.frac_den)), Some((1, 2)));
        assert_eq!(
            arena.proof_obl(add).map(|p| p.formula_hash),
            Some(0xDEAD_BEEF_CAFE_BABE)
        );
        assert_eq!(arena.unwind_edge(ret).map(|u| u.target_block), Some(b0));
        assert_eq!(arena.cov_hook(ret).map(|c| c.counter_id), Some(99));

        // Invalid node IDs fail closed.
        assert!(!arena.attach_quant_weight(QuantWeight {
            node: NodeId::NONE,
            ..QuantWeight::default()
        }));
        assert!(arena.node(NodeId::NONE).is_none());
        assert!(arena.validate());

        // 4 nodes (64B) + 4 types (16B) + 1 block (32B) + 3 ext_operands (12B) = 124B.
        assert_eq!(arena.hot_working_set_bytes(), 124);
    }
}
