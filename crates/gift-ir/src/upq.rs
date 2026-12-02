// SPDX-License-Identifier: MPL-2.0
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
                /// Returns `true` if this handle is the `NONE` sentinel.
                #[must_use]
                pub const fn is_none(self) -> bool { self.0 == u32::MAX }
                /// Returns `true` if this handle refers to a valid slot.
                #[must_use]
                pub const fn is_some(self) -> bool { self.0 != u32::MAX }
                /// Returns the raw `u32` handle value.
                #[must_use]
                pub const fn raw(self) -> u32 { self.0 }
                /// Returns the handle index as a `usize`.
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

        /// Canonical ordered table of all 101 frozen `GPQ-SSA` opcodes (`0x00..=0x64`).
        pub const ALL_OPCODES: [OpCode; 101] = [
            $( OpCode::$variant, )*
        ];
    };
}

/// Pairwise-disjoint 12-family algebraic MECE partition of all 101 frozen `OpCode` variants.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OpCodeFamily {
    /// Integer arithmetic opcodes (`IAdd`, `ISub`, `IMul`, `IDivS`, `IDivU`, `IRemS`, `IRemU`, `INeg`).
    Arithmetic,
    /// IEEE-754 floating-point arithmetic opcodes (`FAdd`, `FSub`, `FMul`, `FDiv`, `FNeg`, `FRem`).
    Float,
    /// Bitwise and shift opcodes (`BitAnd`, `BitOr`, `BitXor`, `BitNot`, `Shl`, `ShrU`, `ShrS`).
    BitwiseShift,
    /// Scalar comparison and conditional selection opcodes (`ICmp`, `FCmp`, `Select`).
    ComparisonSelect,
    /// Scalar width, sign, bitcast, and int/float conversion opcodes (`SExt`, `ZExt`, `Trunc`, `BitCast`, `IntToFloat`, `FloatToInt`).
    ConversionCast,
    /// SSA parameters, phi merges, calls, and control-flow terminators (`Param`, `Phi`, `Jump`, `Branch`, `Switch`, `Return`, `Call`, `TailCall`, `CallIndirect`, `Trap`, `Unreachable`).
    ControlFlow,
    /// Stack/heap memory, address calculation, NLL borrows, and Perceus RC/reuse opcodes (`StackSlot`, `Load`, `Store`, `FieldAddr`, `IndexAddr`, `BorrowShared`, `BorrowMut`, `EndLoan`, `Alloc`, `Dup`, `Drop`, `DropReuse`, `ReuseConstruct`, `CowCheck`, `MemCopy`).
    MemoryPerceus,
    /// Aggregate tuple/struct/enum/array/slice and closure opcodes (`TupleNew`, `TupleProj`, `StructNew`, `StructProj`, `EnumNew`, `EnumTag`, `EnumPayload`, `ArrayNew`, `SliceNew`, `SliceLen`, `SliceGet`, `SliceSet`, `ClosureNew`, `ClosureEnv`).
    AggregateClosure,
    /// Algebraic effects, evidence vectors, contracts, AARA cost, and zone bridges (`EffPerform`, `EffHandle`, `EffResume`, `EffAbort`, `EvidenceGet`, `EvidencePush`, `EvidencePop`, `Assert`, `Assume`, `ProofWitness`, `GhostEval`, `CostTick`, `PotentialShift`, `ZoneBridge`).
    EffectContractCost,
    /// Memory ordering fences and epoch synchronization barriers (`Fence`, `EpochBarrier`).
    ConcurrencyBarrier,
    /// SIMD / vector lane splat, memory, binary, reduction, and shuffle opcodes (`VecSplat`, `VecLoad`, `VecStore`, `VecBinOp`, `VecReduce`, `VecShuffle`).
    SimdVector,
    /// No-op, scalar/symbol/zero constants, and constant-time primitives (`Nop`, `ConstInt`, `ConstFloat`, `ConstBool`, `ConstSym`, `ConstUnit`, `ZeroInit`, `CtDeclassify`, `CtSelect`).
    SystemConstant,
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
    let mut counts = [0usize; 12];
    while i < UPQ_OPCODE_COUNT {
        assert!(OP_TABLE[i].op as usize == i);
        assert!(ALL_OPCODES[i] as usize == i);
        let f = ALL_OPCODES[i].family() as usize;
        counts[f] += 1;
        i += 1;
    }
    assert!(counts[OpCodeFamily::Arithmetic as usize] == 8);
    assert!(counts[OpCodeFamily::Float as usize] == 6);
    assert!(counts[OpCodeFamily::BitwiseShift as usize] == 7);
    assert!(counts[OpCodeFamily::ComparisonSelect as usize] == 3);
    assert!(counts[OpCodeFamily::ConversionCast as usize] == 6);
    assert!(counts[OpCodeFamily::ControlFlow as usize] == 11);
    assert!(counts[OpCodeFamily::MemoryPerceus as usize] == 15);
    assert!(counts[OpCodeFamily::AggregateClosure as usize] == 14);
    assert!(counts[OpCodeFamily::EffectContractCost as usize] == 14);
    assert!(counts[OpCodeFamily::ConcurrencyBarrier as usize] == 2);
    assert!(counts[OpCodeFamily::SimdVector as usize] == 6);
    assert!(counts[OpCodeFamily::SystemConstant as usize] == 9);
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

    /// Returns the pairwise-disjoint algebraic [`OpCodeFamily`] for this opcode.
    ///
    /// Exhaustively matches all 101 frozen [`OpCode`] variants without a wildcard arm so
    /// the Rust compiler enforces completeness and disjointness at compile time.
    #[must_use]
    pub const fn family(self) -> OpCodeFamily {
        match self {
            Self::IAdd
            | Self::ISub
            | Self::IMul
            | Self::IDivS
            | Self::IDivU
            | Self::IRemS
            | Self::IRemU
            | Self::INeg => OpCodeFamily::Arithmetic,

            Self::FAdd | Self::FSub | Self::FMul | Self::FDiv | Self::FNeg | Self::FRem => {
                OpCodeFamily::Float
            }

            Self::BitAnd
            | Self::BitOr
            | Self::BitXor
            | Self::BitNot
            | Self::Shl
            | Self::ShrU
            | Self::ShrS => OpCodeFamily::BitwiseShift,

            Self::ICmp | Self::FCmp | Self::Select => OpCodeFamily::ComparisonSelect,

            Self::SExt
            | Self::ZExt
            | Self::Trunc
            | Self::BitCast
            | Self::IntToFloat
            | Self::FloatToInt => OpCodeFamily::ConversionCast,

            Self::Param
            | Self::Phi
            | Self::Jump
            | Self::Branch
            | Self::Switch
            | Self::Return
            | Self::Call
            | Self::TailCall
            | Self::CallIndirect
            | Self::Trap
            | Self::Unreachable => OpCodeFamily::ControlFlow,

            Self::StackSlot
            | Self::Load
            | Self::Store
            | Self::FieldAddr
            | Self::IndexAddr
            | Self::BorrowShared
            | Self::BorrowMut
            | Self::EndLoan
            | Self::Alloc
            | Self::Dup
            | Self::Drop
            | Self::DropReuse
            | Self::ReuseConstruct
            | Self::CowCheck
            | Self::MemCopy => OpCodeFamily::MemoryPerceus,

            Self::TupleNew
            | Self::TupleProj
            | Self::StructNew
            | Self::StructProj
            | Self::EnumNew
            | Self::EnumTag
            | Self::EnumPayload
            | Self::ArrayNew
            | Self::SliceNew
            | Self::SliceLen
            | Self::SliceGet
            | Self::SliceSet
            | Self::ClosureNew
            | Self::ClosureEnv => OpCodeFamily::AggregateClosure,

            Self::EffPerform
            | Self::EffHandle
            | Self::EffResume
            | Self::EffAbort
            | Self::EvidenceGet
            | Self::EvidencePush
            | Self::EvidencePop
            | Self::Assert
            | Self::Assume
            | Self::ProofWitness
            | Self::GhostEval
            | Self::CostTick
            | Self::PotentialShift
            | Self::ZoneBridge => OpCodeFamily::EffectContractCost,

            Self::Fence | Self::EpochBarrier => OpCodeFamily::ConcurrencyBarrier,

            Self::VecSplat
            | Self::VecLoad
            | Self::VecStore
            | Self::VecBinOp
            | Self::VecReduce
            | Self::VecShuffle => OpCodeFamily::SimdVector,

            Self::Nop
            | Self::ConstInt
            | Self::ConstFloat
            | Self::ConstBool
            | Self::ConstSym
            | Self::ConstUnit
            | Self::ZeroInit
            | Self::CtDeclassify
            | Self::CtSelect => OpCodeFamily::SystemConstant,
        }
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

    /// Constructs a [`NodeMeta`] from a raw packed byte.
    #[must_use]
    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }
    /// Returns the raw packed `u8` representation.
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }
    /// Extracts the [`ZoneTag`] field from the packed metadata.
    #[must_use]
    pub const fn zone(self) -> ZoneTag {
        ZoneTag::from_bits(self.0 & Self::ZONE_MASK)
    }
    /// Extracts the [`UnwindTier`] field from the packed metadata.
    #[must_use]
    pub const fn unwind_tier(self) -> UnwindTier {
        UnwindTier::from_bits((self.0 & Self::UNWIND_MASK) >> 2)
    }
    /// Extracts the [`MultGrade`] field from the packed metadata.
    #[must_use]
    pub const fn mult_grade(self) -> MultGrade {
        MultGrade::from_bits((self.0 & Self::MULT_MASK) >> 4)
    }
    /// Extracts the [`OperandEnc`] field from the packed metadata.
    #[must_use]
    pub const fn operand_enc(self) -> OperandEnc {
        OperandEnc::from_bits((self.0 & Self::OPERAND_ENC_MASK) >> 6)
    }
    /// Unpacks all four metadata fields as `(ZoneTag, UnwindTier, MultGrade, OperandEnc)`.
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

    /// Constructs [`NodeFlags`] from a raw `u16` if no reserved bits are set.
    #[must_use]
    pub const fn from_raw(raw: u16) -> Option<Self> {
        if (raw & Self::RESERVED_ZERO) != 0 {
            None
        } else {
            Some(Self(raw))
        }
    }
    /// Returns the raw `u16` bitmask.
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }
    /// Returns `true` if no reserved flag bits are set.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        (self.0 & Self::RESERVED_ZERO) == 0
    }
    /// Returns `true` if all bits in `mask` are set.
    #[must_use]
    pub const fn contains(self, mask: u16) -> bool {
        (self.0 & mask) == mask
    }
    /// Returns a copy with the valid bits in `mask` set.
    #[must_use]
    pub const fn with(self, mask: u16) -> Self {
        Self((self.0 | mask) & Self::VALID_MASK)
    }
    /// Returns a copy with the bits in `mask` cleared.
    #[must_use]
    pub const fn without(self, mask: u16) -> Self {
        Self(self.0 & !mask)
    }
    /// Returns the bitwise union of `self` and `other`.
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

    /// Decodes the node's [`OpCode`], returning `None` if unknown.
    #[must_use]
    pub const fn opcode(self) -> Option<OpCode> {
        OpCode::from_u8(self.op)
    }
    /// Returns the decoded [`NodeMeta`] for this node.
    #[must_use]
    pub const fn meta_decoded(self) -> NodeMeta {
        NodeMeta::from_raw(self.meta)
    }
    /// Returns validated [`NodeFlags`], or `None` if reserved bits are set.
    #[must_use]
    pub const fn flags_checked(self) -> Option<NodeFlags> {
        NodeFlags::from_raw(self.flags)
    }
    /// Returns `true` if both opcode and flag bits are valid.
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

    /// Constructs a [`VecDesc`] from a raw packed `u32`.
    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }
    /// Returns the raw packed `u32` descriptor.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
    /// Extracts the element type nibble.
    #[must_use]
    pub const fn elem(self) -> u8 {
        (self.0 & Self::ELEM_MASK) as u8
    }
    /// Extracts the vector lane-width nibble.
    #[must_use]
    pub const fn width(self) -> u8 {
        ((self.0 & Self::WIDTH_MASK) >> 4) as u8
    }
    /// Extracts the vector mode nibble.
    #[must_use]
    pub const fn mode(self) -> u8 {
        ((self.0 & Self::MODE_MASK) >> 6) as u8
    }
    /// Extracts the base-2 logarithm of the tile size.
    #[must_use]
    pub const fn tile_log2(self) -> u8 {
        ((self.0 & Self::TILE_LOG2_MASK) >> 10) as u8
    }
    /// Extracts the 15-bit mask delta.
    #[must_use]
    pub const fn mask_delta(self) -> u16 {
        ((self.0 & Self::MASK_DELTA_MASK) >> 16) as u16
    }
    /// Returns `true` if the mask delta overflows into an extension table.
    #[must_use]
    pub const fn has_mask_overflow(self) -> bool {
        self.mask_delta() == Self::MASK_DELTA_OVERFLOW
    }
    /// Unpacks `(elem, width, mode, tile_log2, mask_delta)` from the descriptor.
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
    /// Constructs a [`BlockSpan`] covering `[node_start, node_start + node_len)`.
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
    /// Returns the loop nesting depth of this block.
    #[must_use]
    pub const fn loop_depth(self) -> u16 {
        (self.loop_depth_and_flags & 0xFFFF) as u16
    }
    /// Returns the raw block flags.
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
            /// Attaches or updates a sparse side-table entry on its target node.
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

            /// Looks up the sparse side-table entry for `id`, if present.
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
    /// Creates an empty [`UpqFunctionArena`] for the given function and epoch.
    #[must_use]
    pub fn new(fn_def_id: u64, spine_epoch: u64) -> Self {
        Self {
            spine_epoch,
            fn_def_id,
            ..Self::default()
        }
    }

    /// Appends a node with its type and source span, returning its [`NodeId`].
    pub fn push_node(&mut self, node: UpqNode, ty: TypeId, span: DebugSpan) -> NodeId {
        let idx = u32::try_from(self.nodes.len()).expect("UpqFunctionArena node count overflow");
        self.nodes.push(node);
        self.types.push(ty);
        self.debug_spans.push(span);
        NodeId(idx)
    }

    /// Appends extended operand words and returns `(offset, len)`.
    pub fn push_ext_operands(&mut self, operands: &[u32]) -> (u32, u32) {
        let offset =
            u32::try_from(self.ext_operands.len()).expect("UpqFunctionArena ext_operands overflow");
        let len = u32::try_from(operands.len()).expect("ext_operands slice len overflow");
        self.ext_operands.extend_from_slice(operands);
        (offset, len)
    }

    /// Returns the extended operand slice at `(offset, len)`, or `None` if out of bounds.
    #[must_use]
    pub fn ext_slice(&self, offset: u32, len: u32) -> Option<&[u32]> {
        let start = offset as usize;
        self.ext_operands
            .get(start..start.checked_add(len as usize)?)
    }

    /// Appends a basic block span and returns its [`BlockId`].
    pub fn push_block(&mut self, block: BlockSpan) -> BlockId {
        let idx = u32::try_from(self.block_spans.len()).expect("UpqFunctionArena block overflow");
        self.block_spans.push(block);
        BlockId(idx)
    }

    /// Returns the number of nodes in the arena.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    /// Returns the number of basic blocks in the arena.
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.block_spans.len()
    }
    /// Returns an immutable reference to the node for `id`.
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&UpqNode> {
        if id.is_none() {
            None
        } else {
            self.nodes.get(id.index())
        }
    }
    /// Returns a mutable reference to the node for `id`.
    #[must_use]
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut UpqNode> {
        if id.is_none() {
            None
        } else {
            self.nodes.get_mut(id.index())
        }
    }
    /// Returns the [`TypeId`] associated with `id`.
    #[must_use]
    pub fn node_type(&self, id: NodeId) -> Option<TypeId> {
        if id.is_none() {
            None
        } else {
            self.types.get(id.index()).copied()
        }
    }
    /// Returns the [`DebugSpan`] associated with `id`.
    #[must_use]
    pub fn node_span(&self, id: NodeId) -> Option<DebugSpan> {
        if id.is_none() {
            None
        } else {
            self.debug_spans.get(id.index()).copied()
        }
    }
    /// Returns the [`DebugSpan`] for `id`, if within bounds.
    #[must_use]
    pub fn span_by_id(&self, id: SpanId) -> Option<DebugSpan> {
        if id.is_none() {
            None
        } else {
            self.debug_spans.get(id.index()).copied()
        }
    }

    /// Resolves a `GFTSPAN1` source span for `node` for reverse traceability.
    #[must_use]
    pub fn node_trace_span(&self, node: NodeId) -> Option<DebugSpan> {
        self.node_span(node)
    }

    /// Collects all `GFTSPAN1` [`DebugSpan`] entries in node-index order.
    #[must_use]
    pub fn collect_gftspan1_spans(&self) -> Vec<DebugSpan> {
        self.debug_spans
            .iter()
            .map(|&s| {
                if s.start <= s.end {
                    s
                } else {
                    DebugSpan::new(s.start, s.start).unwrap_or(DebugSpan::DUMMY)
                }
            })
            .collect()
    }

    /// Encodes this arena's `debug_spans` as contiguous 8-byte little-endian `GFTSPAN1` records.
    #[must_use]
    pub fn encode_debug_spans_le(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.debug_spans.len() * 8);
        for span in self.collect_gftspan1_spans() {
            out.extend_from_slice(&span.to_le_bytes());
        }
        out
    }
    /// Returns an immutable reference to the [`BlockSpan`] for `id`.
    #[must_use]
    pub fn block(&self, id: BlockId) -> Option<&BlockSpan> {
        if id.is_none() {
            None
        } else {
            self.block_spans.get(id.index())
        }
    }
    /// Returns the slice of [`UpqNode`] items belonging to block `id`.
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

    /// Returns the byte size of the hot working set (`nodes` + `ext_operands` + `blocks`).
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

    /// Validates structural invariants, basic-block termination, and typed operand/cast
    /// constraints across all 12 [`OpCodeFamily`] partitions against `module`.
    ///
    /// # Errors
    ///
    /// Returns a descriptive `Err(String)` if structural validation fails, any non-empty
    /// basic block lacks a terminator, an `ExtSlice` operand range is out of bounds, a
    /// `ConstSym` string-pool symbol is unresolved, a `Phi` node has malformed incoming
    /// pairs, or an arithmetic/float/cast node violates scalar type or width invariants.
    pub fn validate_typed(&self, module: &crate::module::UpqModule) -> Result<(), String> {
        if !self.validate() {
            return Err(String::from(
                "UpqFunctionArena failed structural validate() check",
            ));
        }

        let is_float_ty = |ty: TypeId| -> bool {
            if ty == crate::module::TY_F64 {
                return true;
            }
            module
                .type_by_id(ty)
                .is_some_and(|info| matches!(info.name.as_str(), "F32" | "F64"))
        };

        let int_width_bits = |ty: TypeId| -> Option<u16> {
            if ty == crate::module::TY_I64 || ty == crate::module::TY_U64 {
                return Some(64);
            }
            if ty == crate::module::TY_BOOL {
                return Some(1);
            }
            let name = module.type_by_id(ty)?.name.as_str();
            match name {
                "Bool" => Some(1),
                "I8" | "U8" => Some(8),
                "I16" | "U16" => Some(16),
                "I32" | "U32" => Some(32),
                "I64" | "U64" => Some(64),
                "I128" | "U128" => Some(128),
                _ => None,
            }
        };

        for (blk_idx, span) in self.block_spans.iter().enumerate() {
            if span.node_len == 0 {
                continue;
            }
            let last_idx = (span.node_start as usize) + (span.node_len as usize) - 1;
            let last_node = self.nodes.get(last_idx).ok_or_else(|| {
                format!("block {blk_idx}: last node index {last_idx} out of bounds")
            })?;
            let Some(last_op) = last_node.opcode() else {
                return Err(format!("block {blk_idx}: invalid terminator opcode"));
            };
            if !last_op.is_terminator() {
                return Err(format!(
                    "block {blk_idx}: unterminated block ends with non-terminator `{}`",
                    last_op.name()
                ));
            }
        }

        for (idx, &node) in self.nodes.iter().enumerate() {
            let Some(op) = node.opcode() else {
                return Err(format!("node {idx}: invalid opcode 0x{:02x}", node.op));
            };
            let res_ty = self
                .types
                .get(idx)
                .copied()
                .ok_or_else(|| format!("node {idx}: missing TypeId"))?;

            if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                let (ext_off, ext_len) = match op {
                    OpCode::Call
                    | OpCode::TailCall
                    | OpCode::CallIndirect
                    | OpCode::EnumNew
                    | OpCode::ReuseConstruct
                    | OpCode::EffPerform
                    | OpCode::Switch => (node.b, node.c),
                    _ => (node.a, node.b),
                };
                if self.ext_slice(ext_off, ext_len).is_none() {
                    return Err(format!(
                        "node {idx} ({}): ExtSlice ({ext_off}, {ext_len}) out of bounds",
                        op.name()
                    ));
                }
            }

            let op_ty = |id: u32| -> Option<TypeId> { self.types.get(id as usize).copied() };

            match op.family() {
                OpCodeFamily::Float => {
                    if !is_float_ty(res_ty) {
                        return Err(format!(
                            "node {idx} ({}): float op requires float result type, got {:?}",
                            op.name(),
                            res_ty
                        ));
                    }
                    if let Some(ta) = op_ty(node.a)
                        && !is_float_ty(ta)
                    {
                        return Err(format!(
                            "node {idx} ({}): lhs operand {} has non-float type {:?}",
                            op.name(),
                            node.a,
                            ta
                        ));
                    }
                    if op != OpCode::FNeg
                        && let Some(tb) = op_ty(node.b)
                        && !is_float_ty(tb)
                    {
                        return Err(format!(
                            "node {idx} ({}): rhs operand {} has non-float type {:?}",
                            op.name(),
                            node.b,
                            tb
                        ));
                    }
                }
                OpCodeFamily::Arithmetic | OpCodeFamily::BitwiseShift => {
                    if is_float_ty(res_ty) {
                        return Err(format!(
                            "node {idx} ({}): integer/bitwise op cannot produce float type {:?}",
                            op.name(),
                            res_ty
                        ));
                    }
                    if let Some(ta) = op_ty(node.a)
                        && is_float_ty(ta)
                    {
                        return Err(format!(
                            "node {idx} ({}): lhs operand {} has float type {:?}",
                            op.name(),
                            node.a,
                            ta
                        ));
                    }
                    if !matches!(op, OpCode::INeg | OpCode::BitNot)
                        && let Some(tb) = op_ty(node.b)
                        && is_float_ty(tb)
                    {
                        return Err(format!(
                            "node {idx} ({}): rhs operand {} has float type {:?}",
                            op.name(),
                            node.b,
                            tb
                        ));
                    }
                }
                OpCodeFamily::ConversionCast => {
                    if let Some(src_ty) = op_ty(node.a) {
                        match op {
                            OpCode::SExt | OpCode::ZExt => {
                                if let (Some(sw), Some(dw)) =
                                    (int_width_bits(src_ty), int_width_bits(res_ty))
                                    && dw < sw
                                {
                                    return Err(format!(
                                        "node {idx} ({}): widening cast shrinks {sw}-bit to {dw}-bit",
                                        op.name()
                                    ));
                                }
                            }
                            OpCode::Trunc => {
                                if let (Some(sw), Some(dw)) =
                                    (int_width_bits(src_ty), int_width_bits(res_ty))
                                    && dw > sw
                                {
                                    return Err(format!(
                                        "node {idx} ({}): Trunc widens {sw}-bit to {dw}-bit",
                                        op.name()
                                    ));
                                }
                            }
                            OpCode::IntToFloat => {
                                if is_float_ty(src_ty) || !is_float_ty(res_ty) {
                                    return Err(format!(
                                        "node {idx} (IntToFloat): invalid types {:?} -> {:?}",
                                        src_ty, res_ty
                                    ));
                                }
                            }
                            OpCode::FloatToInt => {
                                if !is_float_ty(src_ty) || is_float_ty(res_ty) {
                                    return Err(format!(
                                        "node {idx} (FloatToInt): invalid types {:?} -> {:?}",
                                        src_ty, res_ty
                                    ));
                                }
                            }
                            OpCode::BitCast => {}
                            _ => {}
                        }
                    }
                }
                OpCodeFamily::SystemConstant => {
                    if op == OpCode::ConstSym
                        && res_ty == crate::module::TY_STR
                        && module.resolve_str_lit(node.a).is_none()
                    {
                        return Err(format!(
                            "node {idx} (ConstSym): unresolved string pool sym_id {}",
                            node.a
                        ));
                    }
                }
                OpCodeFamily::ControlFlow => {
                    if op == OpCode::Phi
                        && node.meta_decoded().operand_enc() == OperandEnc::ExtSlice
                    {
                        let slice = self
                            .ext_slice(node.a, node.b)
                            .ok_or_else(|| format!("node {idx} (Phi): ExtSlice out of bounds"))?;
                        if !slice.len().is_multiple_of(2) {
                            return Err(format!(
                                "node {idx} (Phi): incoming ExtSlice len {} must be even (block, val) pairs",
                                slice.len()
                            ));
                        }
                    }
                }
                OpCodeFamily::ComparisonSelect
                | OpCodeFamily::MemoryPerceus
                | OpCodeFamily::AggregateClosure
                | OpCodeFamily::EffectContractCost
                | OpCodeFamily::ConcurrencyBarrier
                | OpCodeFamily::SimdVector => {}
            }
        }

        Ok(())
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
    /// Returns an empty [`UpqSliceRef`] with the given element stride.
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

    /// Returns an empty [`UpqViewV1`] for the given epoch and function ID.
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
#[path = "upq_p1_tests.rs"]
mod p1_tests;

#[cfg(test)]
#[path = "upq_p2_tests.rs"]
mod p2_tests;
