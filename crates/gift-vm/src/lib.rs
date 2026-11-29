// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
//! @spec(SPEC-M4)

//! `gift-vm`: Register-based typed bytecode VM with weighted fuel metering,
//! checked integer arithmetic, bounded linear memory, deterministic `GFVM1`
//! binary framing, and Path-C DDC expression compilation.
//!
//! 1:1 aligned with Lean 4 `Gift23_GiftVmBytecodeIsaAndFuel.lean` and Vol. 6 `GFVM1`.

pub mod debug;
pub mod stdlib;

use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;

/// Vol. 6 `GFVM1` bytecode module wire-format magic header string.
pub const GFVM1_MAGIC: &str = "GFVM1";

/// Vol. 6 `GFVM1` binary wire-format magic header bytes.
pub const GFVM1_MAGIC_BYTES: &[u8; 5] = b"GFVM1";

/// Current `GFVM1` binary wire-format version byte.
pub const GFVM1_FORMAT_VERSION: u8 = 1;

/// Maximum permitted AST nesting depth for `ArithExpr` evaluation, WCF bound
/// calculation, and bytecode compilation (prevents stack exhaustion).
/// Class 2 configurable VM limits (`gift.toml [limits.vm]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmLimits {
    pub default_fuel: u64,
    pub max_expr_depth: usize,
    pub default_mem_cells: usize,
    pub max_mem_cells: usize,
    pub max_instructions: usize,
}

impl Default for VmLimits {
    fn default() -> Self {
        Self {
            default_fuel: 100_000,
            max_expr_depth: MAX_EXPR_DEPTH,
            default_mem_cells: DEFAULT_VM_MEM_CELLS,
            max_mem_cells: MAX_VM_MEM_CELLS,
            max_instructions: MAX_GFVM1_INSTRUCTIONS,
        }
    }
}

/// Structured host yield descriptor for deterministic Zone B/C boundary replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostYieldRequest {
    pub effect_name: String,
    pub op_name: String,
    pub payload: Vec<u8>,
}

pub const MAX_EXPR_DEPTH: usize = 128;

/// Default bounded linear memory size (in `i128` cells) for [`vm_run`].
pub const DEFAULT_VM_MEM_CELLS: usize = 4096;

/// Hard upper bound on linear memory cells allocated by [`vm_run_with_mem`].
pub const MAX_VM_MEM_CELLS: usize = 65_536;

/// Hard upper bound on instructions decoded from a single `GFVM1` binary frame.
pub const MAX_GFVM1_INSTRUCTIONS: usize = 1_048_576;

const OP_LOAD_IMM: u8 = 0x01;
const OP_MOV: u8 = 0x02;
const OP_ADD: u8 = 0x03;
const OP_SUB: u8 = 0x04;
const OP_MUL: u8 = 0x05;
const OP_DIV: u8 = 0x06;
const OP_MOD: u8 = 0x07;
const OP_CMP_LT: u8 = 0x08;
const OP_CMP_EQ: u8 = 0x09;
const OP_BIT_AND: u8 = 0x0A;
const OP_BIT_OR: u8 = 0x0B;
const OP_BIT_XOR: u8 = 0x0C;
const OP_LOAD_MEM: u8 = 0x0D;
const OP_STORE_MEM: u8 = 0x0E;
const OP_JMP: u8 = 0x0F;
const OP_BR_ZERO: u8 = 0x10;
const OP_RET: u8 = 0x11;

/// Register-based bytecode instructions for `gift-vm` (aligned with `Gift23.Instr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Instr {
    LoadImm { dst: u16, val: i128 },
    Mov { dst: u16, src: u16 },
    Add { dst: u16, r1: u16, r2: u16 },
    Sub { dst: u16, r1: u16, r2: u16 },
    Mul { dst: u16, r1: u16, r2: u16 },
    Div { dst: u16, r1: u16, r2: u16 },
    Mod { dst: u16, r1: u16, r2: u16 },
    CmpLt { dst: u16, r1: u16, r2: u16 },
    CmpEq { dst: u16, r1: u16, r2: u16 },
    BitAnd { dst: u16, r1: u16, r2: u16 },
    BitOr { dst: u16, r1: u16, r2: u16 },
    BitXor { dst: u16, r1: u16, r2: u16 },
    LoadMem { dst: u16, addr_reg: u16 },
    StoreMem { addr_reg: u16, src: u16 },
    Jmp { target: u32 },
    BrZero { reg: u16, target: u32 },
    Ret { reg: u16 },
}

/// Positive weighted fuel cost per instruction (`>= 1` for every instruction).
///
/// Aligned with `Gift23.fuelCost` and `Gift23.fuelCost_pos`.
#[inline]
pub const fn fuel_cost(i: &Instr) -> u64 {
    match i {
        Instr::LoadImm { .. } => 1,
        Instr::Mov { .. } => 1,
        Instr::Add { .. } => 1,
        Instr::Sub { .. } => 1,
        Instr::Mul { .. } => 2,
        Instr::Div { .. } => 4,
        Instr::Mod { .. } => 4,
        Instr::CmpLt { .. } => 1,
        Instr::CmpEq { .. } => 1,
        Instr::BitAnd { .. } => 1,
        Instr::BitOr { .. } => 1,
        Instr::BitXor { .. } => 1,
        Instr::LoadMem { .. } => 2,
        Instr::StoreMem { .. } => 2,
        Instr::Jmp { .. } => 1,
        Instr::BrZero { .. } => 1,
        Instr::Ret { .. } => 1,
    }
}

/// Terminal outcome of executing a `gift-vm` bytecode program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VmOutcome {
    Halted(i128),
    OutOfFuel,
    ArithmeticOverflow,
    DivisionByZero,
    PcOutOfBounds,
    UninitializedRegister(u16),
    MemoryOutOfBounds,
}

/// Errors produced by expression evaluation, bytecode compilation, or `GFVM1`
/// binary encoding/decoding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VmError {
    /// Expression recursion depth exceeded [`MAX_EXPR_DEPTH`].
    ExprDepthExceeded { depth: usize, max_depth: usize },
    /// Checked `i128` arithmetic overflowed during expression evaluation.
    ArithmeticOverflow,
    /// Expression compiler exhausted the `u16` register index space.
    RegisterAllocationOverflow,
    /// `GFVM1` binary frame has missing or mismatched magic bytes (`b"GFVM1"`).
    InvalidMagic,
    /// `GFVM1` binary frame has an unsupported version byte.
    UnsupportedVersion(u8),
    /// `GFVM1` binary frame has a non-canonical `wcf_upper_bound` presence flag.
    InvalidWcfFlag(u8),
    /// `GFVM1` binary frame contains an unknown instruction opcode.
    InvalidOpcode(u8),
    /// `GFVM1` binary frame BLAKE3 integrity digest did not match payload bytes.
    DigestMismatch,
    /// `GFVM1` binary frame ended unexpectedly before all fields were decoded.
    UnexpectedEof,
    /// `GFVM1` binary frame had unconsumed bytes before its trailing digest.
    TrailingBytes { remaining: usize },
    /// `GFVM1` instruction count exceeds `u32::MAX` or [`MAX_GFVM1_INSTRUCTIONS`].
    InstructionCountOverflow,
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExprDepthExceeded { depth, max_depth } => {
                write!(f, "expression depth {depth} exceeded limit {max_depth}")
            }
            Self::ArithmeticOverflow => write!(f, "arithmetic overflow in expression evaluation"),
            Self::RegisterAllocationOverflow => {
                write!(f, "register allocation exceeded u16::MAX")
            }
            Self::InvalidMagic => write!(f, "invalid GFVM1 binary magic header"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported GFVM1 version: {v}"),
            Self::InvalidWcfFlag(flag) => write!(f, "invalid GFVM1 wcf flag: 0x{flag:02x}"),
            Self::InvalidOpcode(op) => write!(f, "invalid GFVM1 opcode: 0x{op:02x}"),
            Self::DigestMismatch => write!(f, "GFVM1 BLAKE3 digest mismatch"),
            Self::UnexpectedEof => write!(f, "unexpected EOF while decoding GFVM1 frame"),
            Self::TrailingBytes { remaining } => {
                write!(f, "trailing bytes in GFVM1 frame: {remaining}")
            }
            Self::InstructionCountOverflow => {
                write!(f, "GFVM1 instruction count exceeded allowed bound")
            }
        }
    }
}

impl Error for VmError {}

/// Serializable Vol. 6 `GFVM1` bytecode module container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gfvm1Module {
    pub magic: String,
    pub instructions: Vec<Instr>,
    pub wcf_upper_bound: Option<u64>,
}

impl Gfvm1Module {
    /// Construct a new `GFVM1` module envelope.
    pub fn new(instructions: Vec<Instr>, wcf_upper_bound: Option<u64>) -> Self {
        Self {
            magic: GFVM1_MAGIC.to_string(),
            instructions,
            wcf_upper_bound,
        }
    }
}

/// Encodes a [`Gfvm1Module`] into the canonical deterministic `GFVM1` binary format:
/// `b"GFVM1" || version(u8) || has_wcf(u8) || wcf_upper_bound(u64 BE) || instr_count(u32 BE) || instrs || blake3(32 bytes)`.
pub fn encode_gfvm1(module: &Gfvm1Module) -> Result<Vec<u8>, VmError> {
    if module.magic != GFVM1_MAGIC {
        return Err(VmError::InvalidMagic);
    }
    if module.instructions.len() > MAX_GFVM1_INSTRUCTIONS {
        return Err(VmError::InstructionCountOverflow);
    }
    let instr_count =
        u32::try_from(module.instructions.len()).map_err(|_| VmError::InstructionCountOverflow)?;

    let instr_bytes = module.instructions.iter().fold(0usize, |acc, instr| {
        acc.saturating_add(encoded_instr_len(instr))
    });
    let mut out = Vec::with_capacity(51usize.saturating_add(instr_bytes));
    out.extend_from_slice(GFVM1_MAGIC_BYTES);
    out.push(GFVM1_FORMAT_VERSION);
    match module.wcf_upper_bound {
        Some(bound) => {
            out.push(0x01);
            out.extend_from_slice(&bound.to_be_bytes());
        }
        None => {
            out.push(0x00);
            out.extend_from_slice(&0_u64.to_be_bytes());
        }
    }
    out.extend_from_slice(&instr_count.to_be_bytes());

    for instr in &module.instructions {
        encode_instr(instr, &mut out);
    }

    let digest = blake3::hash(&out);
    out.extend_from_slice(digest.as_bytes());
    Ok(out)
}

/// Decodes and verifies a canonical `GFVM1` binary frame, checking the `b"GFVM1"`
/// magic header, version byte, `wcf_upper_bound`, instruction encodings, and
/// trailing 32-byte BLAKE3 integrity digest.
pub fn decode_gfvm1(bytes: &[u8]) -> Result<Gfvm1Module, VmError> {
    const HEADER_LEN: usize = 5 + 1 + 1 + 8 + 4;
    const DIGEST_LEN: usize = 32;

    if bytes.len() < HEADER_LEN + DIGEST_LEN {
        return Err(VmError::UnexpectedEof);
    }

    let body_len = bytes
        .len()
        .checked_sub(DIGEST_LEN)
        .ok_or(VmError::UnexpectedEof)?;
    let payload = bytes.get(..body_len).ok_or(VmError::UnexpectedEof)?;
    let expected_digest = bytes.get(body_len..).ok_or(VmError::UnexpectedEof)?;

    let magic = payload.get(0..5).ok_or(VmError::UnexpectedEof)?;
    if magic != GFVM1_MAGIC_BYTES {
        return Err(VmError::InvalidMagic);
    }
    let version = *payload.get(5).ok_or(VmError::UnexpectedEof)?;
    if version != GFVM1_FORMAT_VERSION {
        return Err(VmError::UnsupportedVersion(version));
    }

    let actual_digest = blake3::hash(payload);
    if actual_digest.as_bytes() != expected_digest {
        return Err(VmError::DigestMismatch);
    }

    let rest = payload.get(6..).ok_or(VmError::UnexpectedEof)?;
    let mut cursor = BinaryCursor::new(rest);
    let wcf_flag = cursor.read_u8()?;
    let wcf_raw = cursor.read_u64_be()?;
    let wcf_upper_bound = match wcf_flag {
        0x00 => {
            if wcf_raw != 0 {
                return Err(VmError::InvalidWcfFlag(wcf_flag));
            }
            None
        }
        0x01 => Some(wcf_raw),
        other => return Err(VmError::InvalidWcfFlag(other)),
    };

    let instr_count_u32 = cursor.read_u32_be()?;
    let instr_count =
        usize::try_from(instr_count_u32).map_err(|_| VmError::InstructionCountOverflow)?;
    if instr_count > MAX_GFVM1_INSTRUCTIONS {
        return Err(VmError::InstructionCountOverflow);
    }
    // Shortest instruction (`Ret`) occupies 3 bytes (1-byte opcode + 2-byte reg).
    if instr_count > cursor.remaining() / 3 {
        return Err(VmError::UnexpectedEof);
    }

    let mut instructions = Vec::with_capacity(instr_count);
    for _ in 0..instr_count {
        instructions.push(decode_instr(&mut cursor)?);
    }

    if cursor.remaining() != 0 {
        return Err(VmError::TrailingBytes {
            remaining: cursor.remaining(),
        });
    }

    Ok(Gfvm1Module::new(instructions, wcf_upper_bound))
}

#[inline]
const fn encoded_instr_len(instr: &Instr) -> usize {
    match *instr {
        Instr::LoadImm { .. } => 19,
        Instr::Mov { .. } | Instr::LoadMem { .. } | Instr::StoreMem { .. } | Instr::Jmp { .. } => 5,
        Instr::Add { .. }
        | Instr::Sub { .. }
        | Instr::Mul { .. }
        | Instr::Div { .. }
        | Instr::Mod { .. }
        | Instr::CmpLt { .. }
        | Instr::CmpEq { .. }
        | Instr::BitAnd { .. }
        | Instr::BitOr { .. }
        | Instr::BitXor { .. }
        | Instr::BrZero { .. } => 7,
        Instr::Ret { .. } => 3,
    }
}

#[inline]
fn encode_instr(instr: &Instr, out: &mut Vec<u8>) {
    match *instr {
        Instr::LoadImm { dst, val } => {
            out.push(OP_LOAD_IMM);
            out.extend_from_slice(&dst.to_be_bytes());
            out.extend_from_slice(&val.to_be_bytes());
        }
        Instr::Mov { dst, src } => {
            out.push(OP_MOV);
            out.extend_from_slice(&dst.to_be_bytes());
            out.extend_from_slice(&src.to_be_bytes());
        }
        Instr::Add { dst, r1, r2 } => encode_rrr(OP_ADD, dst, r1, r2, out),
        Instr::Sub { dst, r1, r2 } => encode_rrr(OP_SUB, dst, r1, r2, out),
        Instr::Mul { dst, r1, r2 } => encode_rrr(OP_MUL, dst, r1, r2, out),
        Instr::Div { dst, r1, r2 } => encode_rrr(OP_DIV, dst, r1, r2, out),
        Instr::Mod { dst, r1, r2 } => encode_rrr(OP_MOD, dst, r1, r2, out),
        Instr::CmpLt { dst, r1, r2 } => encode_rrr(OP_CMP_LT, dst, r1, r2, out),
        Instr::CmpEq { dst, r1, r2 } => encode_rrr(OP_CMP_EQ, dst, r1, r2, out),
        Instr::BitAnd { dst, r1, r2 } => encode_rrr(OP_BIT_AND, dst, r1, r2, out),
        Instr::BitOr { dst, r1, r2 } => encode_rrr(OP_BIT_OR, dst, r1, r2, out),
        Instr::BitXor { dst, r1, r2 } => encode_rrr(OP_BIT_XOR, dst, r1, r2, out),
        Instr::LoadMem { dst, addr_reg } => {
            out.push(OP_LOAD_MEM);
            out.extend_from_slice(&dst.to_be_bytes());
            out.extend_from_slice(&addr_reg.to_be_bytes());
        }
        Instr::StoreMem { addr_reg, src } => {
            out.push(OP_STORE_MEM);
            out.extend_from_slice(&addr_reg.to_be_bytes());
            out.extend_from_slice(&src.to_be_bytes());
        }
        Instr::Jmp { target } => {
            out.push(OP_JMP);
            out.extend_from_slice(&target.to_be_bytes());
        }
        Instr::BrZero { reg, target } => {
            out.push(OP_BR_ZERO);
            out.extend_from_slice(&reg.to_be_bytes());
            out.extend_from_slice(&target.to_be_bytes());
        }
        Instr::Ret { reg } => {
            out.push(OP_RET);
            out.extend_from_slice(&reg.to_be_bytes());
        }
    }
}

#[inline]
fn encode_rrr(op: u8, dst: u16, r1: u16, r2: u16, out: &mut Vec<u8>) {
    let [d0, d1] = dst.to_be_bytes();
    let [a0, a1] = r1.to_be_bytes();
    let [b0, b1] = r2.to_be_bytes();
    out.extend_from_slice(&[op, d0, d1, a0, a1, b0, b1]);
}

#[inline]
fn decode_instr(cursor: &mut BinaryCursor<'_>) -> Result<Instr, VmError> {
    let op = cursor.read_u8()?;
    match op {
        OP_LOAD_IMM => Ok(Instr::LoadImm {
            dst: cursor.read_u16_be()?,
            val: cursor.read_i128_be()?,
        }),
        OP_MOV => Ok(Instr::Mov {
            dst: cursor.read_u16_be()?,
            src: cursor.read_u16_be()?,
        }),
        OP_ADD => Ok(Instr::Add {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_SUB => Ok(Instr::Sub {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_MUL => Ok(Instr::Mul {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_DIV => Ok(Instr::Div {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_MOD => Ok(Instr::Mod {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_CMP_LT => Ok(Instr::CmpLt {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_CMP_EQ => Ok(Instr::CmpEq {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_BIT_AND => Ok(Instr::BitAnd {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_BIT_OR => Ok(Instr::BitOr {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_BIT_XOR => Ok(Instr::BitXor {
            dst: cursor.read_u16_be()?,
            r1: cursor.read_u16_be()?,
            r2: cursor.read_u16_be()?,
        }),
        OP_LOAD_MEM => Ok(Instr::LoadMem {
            dst: cursor.read_u16_be()?,
            addr_reg: cursor.read_u16_be()?,
        }),
        OP_STORE_MEM => Ok(Instr::StoreMem {
            addr_reg: cursor.read_u16_be()?,
            src: cursor.read_u16_be()?,
        }),
        OP_JMP => Ok(Instr::Jmp {
            target: cursor.read_u32_be()?,
        }),
        OP_BR_ZERO => Ok(Instr::BrZero {
            reg: cursor.read_u16_be()?,
            target: cursor.read_u32_be()?,
        }),
        OP_RET => Ok(Instr::Ret {
            reg: cursor.read_u16_be()?,
        }),
        other => Err(VmError::InvalidOpcode(other)),
    }
}

struct BinaryCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> BinaryCursor<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    #[inline]
    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], VmError> {
        let end = self.pos.checked_add(len).ok_or(VmError::UnexpectedEof)?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(VmError::UnexpectedEof)?;
        self.pos = end;
        Ok(slice)
    }

    #[inline]
    fn read_u8(&mut self) -> Result<u8, VmError> {
        let Some(&b) = self.bytes.get(self.pos) else {
            return Err(VmError::UnexpectedEof);
        };
        self.pos += 1;
        Ok(b)
    }

    #[inline]
    fn read_u16_be(&mut self) -> Result<u16, VmError> {
        let arr: [u8; 2] = self
            .read_exact(2)?
            .try_into()
            .map_err(|_| VmError::UnexpectedEof)?;
        Ok(u16::from_be_bytes(arr))
    }

    #[inline]
    fn read_u32_be(&mut self) -> Result<u32, VmError> {
        let arr: [u8; 4] = self
            .read_exact(4)?
            .try_into()
            .map_err(|_| VmError::UnexpectedEof)?;
        Ok(u32::from_be_bytes(arr))
    }

    #[inline]
    fn read_u64_be(&mut self) -> Result<u64, VmError> {
        let arr: [u8; 8] = self
            .read_exact(8)?
            .try_into()
            .map_err(|_| VmError::UnexpectedEof)?;
        Ok(u64::from_be_bytes(arr))
    }

    #[inline]
    fn read_i128_be(&mut self) -> Result<i128, VmError> {
        let arr: [u8; 16] = self
            .read_exact(16)?
            .try_into()
            .map_err(|_| VmError::UnexpectedEof)?;
        Ok(i128::from_be_bytes(arr))
    }
}

fn scan_program_resources(prog: &[Instr]) -> (Option<u16>, bool) {
    let mut max_reg: Option<u16> = None;
    let mut uses_mem = false;
    let mut record = |r: u16| {
        max_reg = Some(match max_reg {
            Some(cur) if cur >= r => cur,
            _ => r,
        });
    };
    for instr in prog {
        match *instr {
            Instr::LoadImm { dst, .. } => record(dst),
            Instr::Mov { dst, src } => {
                record(dst);
                record(src);
            }
            Instr::Add { dst, r1, r2 }
            | Instr::Sub { dst, r1, r2 }
            | Instr::Mul { dst, r1, r2 }
            | Instr::Div { dst, r1, r2 }
            | Instr::Mod { dst, r1, r2 }
            | Instr::CmpLt { dst, r1, r2 }
            | Instr::CmpEq { dst, r1, r2 }
            | Instr::BitAnd { dst, r1, r2 }
            | Instr::BitOr { dst, r1, r2 }
            | Instr::BitXor { dst, r1, r2 } => {
                record(dst);
                record(r1);
                record(r2);
            }
            Instr::LoadMem { dst, addr_reg } => {
                uses_mem = true;
                record(dst);
                record(addr_reg);
            }
            Instr::StoreMem { addr_reg, src } => {
                uses_mem = true;
                record(addr_reg);
                record(src);
            }
            Instr::Jmp { .. } => {}
            Instr::BrZero { reg, .. } | Instr::Ret { reg } => record(reg),
        }
    }
    (max_reg, uses_mem)
}

#[inline]
fn read_reg(regs: &[Option<i128>], reg: u16) -> Result<i128, VmOutcome> {
    regs.get(usize::from(reg))
        .copied()
        .flatten()
        .ok_or(VmOutcome::UninitializedRegister(reg))
}

#[inline]
fn write_reg(regs: &mut [Option<i128>], dst: u16, val: i128) {
    if let Some(slot) = regs.get_mut(usize::from(dst)) {
        *slot = Some(val);
    }
}

/// Execute a bytecode program under a strict weighted fuel budget with the
/// default bounded linear memory ([`DEFAULT_VM_MEM_CELLS`]).
///
/// Returns `(outcome, steps_executed)`.
///
/// Guarantees:
/// - Zero silent integer overflow (`checked_add`, `checked_sub`, `checked_mul`, `checked_div`, `checked_rem`).
/// - Explicit `VmOutcome::UninitializedRegister` trap on reads of unwritten registers.
/// - Bounded linear memory (`Vec<i128>`) with explicit `VmOutcome::MemoryOutOfBounds` trap.
/// - Strict fuel decrement (`>= 1`) on every executed instruction.
/// - Guaranteed deterministic termination in `<= init_fuel` executed steps.
#[inline]
pub fn vm_run(prog: &[Instr], init_fuel: u64) -> (VmOutcome, u64) {
    vm_run_with_mem(prog, init_fuel, DEFAULT_VM_MEM_CELLS)
}

/// Execute a bytecode program under a strict weighted fuel budget with an
/// explicit bounded linear memory size (clamped to [`MAX_VM_MEM_CELLS`]).
pub fn vm_run_with_mem(prog: &[Instr], init_fuel: u64, mem_cells: usize) -> (VmOutcome, u64) {
    let mut pc: usize = 0;
    let (max_reg, uses_mem) = scan_program_resources(prog);
    let reg_file_len = max_reg.map_or(0, |r| usize::from(r) + 1);
    let mut regs: Vec<Option<i128>> = vec![None; reg_file_len];
    let mut mem: Vec<i128> = if uses_mem {
        vec![0; mem_cells.min(MAX_VM_MEM_CELLS)]
    } else {
        Vec::new()
    };
    let mut fuel: u64 = init_fuel;
    let mut steps: u64 = 0;

    loop {
        let Some(instr) = prog.get(pc) else {
            return (VmOutcome::PcOutOfBounds, steps);
        };

        let cost = fuel_cost(instr);
        if fuel < cost {
            return (VmOutcome::OutOfFuel, steps);
        }

        fuel -= cost;
        steps = steps.saturating_add(1);

        match *instr {
            Instr::LoadImm { dst, val } => {
                write_reg(&mut regs, dst, val);
                pc += 1;
            }
            Instr::Mov { dst, src } => {
                let v = match read_reg(&regs, src) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                write_reg(&mut regs, dst, v);
                pc += 1;
            }
            Instr::Add { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let Some(res) = a.checked_add(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                write_reg(&mut regs, dst, res);
                pc += 1;
            }
            Instr::Sub { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let Some(res) = a.checked_sub(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                write_reg(&mut regs, dst, res);
                pc += 1;
            }
            Instr::Mul { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let Some(res) = a.checked_mul(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                write_reg(&mut regs, dst, res);
                pc += 1;
            }
            Instr::Div { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                if b == 0 {
                    return (VmOutcome::DivisionByZero, steps);
                }
                let Some(res) = a.checked_div(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                write_reg(&mut regs, dst, res);
                pc += 1;
            }
            Instr::Mod { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                if b == 0 {
                    return (VmOutcome::DivisionByZero, steps);
                }
                let Some(res) = a.checked_rem(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                write_reg(&mut regs, dst, res);
                pc += 1;
            }
            Instr::CmpLt { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                write_reg(&mut regs, dst, i128::from(a < b));
                pc += 1;
            }
            Instr::CmpEq { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                write_reg(&mut regs, dst, i128::from(a == b));
                pc += 1;
            }
            Instr::BitAnd { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                write_reg(&mut regs, dst, a & b);
                pc += 1;
            }
            Instr::BitOr { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                write_reg(&mut regs, dst, a | b);
                pc += 1;
            }
            Instr::BitXor { dst, r1, r2 } => {
                let a = match read_reg(&regs, r1) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let b = match read_reg(&regs, r2) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                write_reg(&mut regs, dst, a ^ b);
                pc += 1;
            }
            Instr::LoadMem { dst, addr_reg } => {
                let addr = match read_reg(&regs, addr_reg) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let Ok(idx) = usize::try_from(addr) else {
                    return (VmOutcome::MemoryOutOfBounds, steps);
                };
                let Some(&val) = mem.get(idx) else {
                    return (VmOutcome::MemoryOutOfBounds, steps);
                };
                write_reg(&mut regs, dst, val);
                pc += 1;
            }
            Instr::StoreMem { addr_reg, src } => {
                let addr = match read_reg(&regs, addr_reg) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let val = match read_reg(&regs, src) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                let Ok(idx) = usize::try_from(addr) else {
                    return (VmOutcome::MemoryOutOfBounds, steps);
                };
                let Some(cell) = mem.get_mut(idx) else {
                    return (VmOutcome::MemoryOutOfBounds, steps);
                };
                *cell = val;
                pc += 1;
            }
            Instr::Jmp { target } => {
                let Ok(next_pc) = usize::try_from(target) else {
                    return (VmOutcome::PcOutOfBounds, steps);
                };
                pc = next_pc;
            }
            Instr::BrZero { reg, target } => {
                let v = match read_reg(&regs, reg) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                if v == 0 {
                    let Ok(next_pc) = usize::try_from(target) else {
                        return (VmOutcome::PcOutOfBounds, steps);
                    };
                    pc = next_pc;
                } else {
                    pc += 1;
                }
            }
            Instr::Ret { reg } => {
                let v = match read_reg(&regs, reg) {
                    Ok(v) => v,
                    Err(trap) => return (trap, steps),
                };
                return (VmOutcome::Halted(v), steps);
            }
        }
    }
}

/// Arithmetic expression AST for Path-C DDC compiler-to-VM semantic equivalence
/// (aligned with `Gift23.ArithExpr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArithExpr {
    Lit(i128),
    Add(Box<ArithExpr>, Box<ArithExpr>),
    Sub(Box<ArithExpr>, Box<ArithExpr>),
    Mul(Box<ArithExpr>, Box<ArithExpr>),
}

/// Checked reference evaluator for `ArithExpr`, enforcing [`MAX_EXPR_DEPTH`] and
/// returning `Err(VmError::ArithmeticOverflow)` on `i128` overflow.
#[inline]
pub fn eval_expr_checked(e: &ArithExpr) -> Result<i128, VmError> {
    eval_expr_checked_depth(e, 0)
}

fn eval_expr_checked_depth(e: &ArithExpr, depth: usize) -> Result<i128, VmError> {
    if depth > MAX_EXPR_DEPTH {
        return Err(VmError::ExprDepthExceeded {
            depth,
            max_depth: MAX_EXPR_DEPTH,
        });
    }
    let next_depth = depth.saturating_add(1);
    match e {
        ArithExpr::Lit(v) => Ok(*v),
        ArithExpr::Add(e1, e2) => {
            let a = eval_expr_checked_depth(e1, next_depth)?;
            let b = eval_expr_checked_depth(e2, next_depth)?;
            a.checked_add(b).ok_or(VmError::ArithmeticOverflow)
        }
        ArithExpr::Sub(e1, e2) => {
            let a = eval_expr_checked_depth(e1, next_depth)?;
            let b = eval_expr_checked_depth(e2, next_depth)?;
            a.checked_sub(b).ok_or(VmError::ArithmeticOverflow)
        }
        ArithExpr::Mul(e1, e2) => {
            let a = eval_expr_checked_depth(e1, next_depth)?;
            let b = eval_expr_checked_depth(e2, next_depth)?;
            a.checked_mul(b).ok_or(VmError::ArithmeticOverflow)
        }
    }
}

/// Reference evaluator for `ArithExpr` (aligned with `Gift23.evalExpr`).
///
/// Returns `Result<i128, VmError>` with zero panics, enforcing [`MAX_EXPR_DEPTH`]
/// and checked `i128` arithmetic.
#[inline]
pub fn eval_expr(e: &ArithExpr) -> Result<i128, VmError> {
    eval_expr_checked(e)
}

/// Static worst-case fuel upper bound `WCF_upper` for straight-line expression code
/// (aligned with `Gift23.wcfUpper`), enforcing [`MAX_EXPR_DEPTH`].
#[inline]
pub fn wcf_upper(e: &ArithExpr) -> Result<u64, VmError> {
    wcf_upper_depth(e, 0)
}

fn wcf_upper_depth(e: &ArithExpr, depth: usize) -> Result<u64, VmError> {
    if depth > MAX_EXPR_DEPTH {
        return Err(VmError::ExprDepthExceeded {
            depth,
            max_depth: MAX_EXPR_DEPTH,
        });
    }
    let next_depth = depth.saturating_add(1);
    match e {
        ArithExpr::Lit(_) => Ok(1),
        ArithExpr::Add(e1, e2) => Ok(wcf_upper_depth(e1, next_depth)?
            .saturating_add(wcf_upper_depth(e2, next_depth)?)
            .saturating_add(1)),
        ArithExpr::Sub(e1, e2) => Ok(wcf_upper_depth(e1, next_depth)?
            .saturating_add(wcf_upper_depth(e2, next_depth)?)
            .saturating_add(1)),
        ArithExpr::Mul(e1, e2) => Ok(wcf_upper_depth(e1, next_depth)?
            .saturating_add(wcf_upper_depth(e2, next_depth)?)
            .saturating_add(2)),
    }
}

/// Compile an `ArithExpr` to straight-line register bytecode placing its result in `dst`,
/// using only registers `>= dst` (aligned with `Gift23.compileExpr` and `Gift23.compileExpr_sound`).
///
/// Enforces [`MAX_EXPR_DEPTH`] and returns `Err(VmError::RegisterAllocationOverflow)`
/// if register allocation would exceed `u16::MAX`.
pub fn compile_expr(e: &ArithExpr, dst: u16) -> Result<Vec<Instr>, VmError> {
    let init_cap = if matches!(e, ArithExpr::Lit(_)) {
        1
    } else {
        16
    };
    let mut out = Vec::with_capacity(init_cap);
    compile_expr_into(e, dst, 0, &mut out)?;
    Ok(out)
}

fn compile_expr_into(
    e: &ArithExpr,
    dst: u16,
    depth: usize,
    out: &mut Vec<Instr>,
) -> Result<(), VmError> {
    if depth > MAX_EXPR_DEPTH {
        return Err(VmError::ExprDepthExceeded {
            depth,
            max_depth: MAX_EXPR_DEPTH,
        });
    }
    let next_depth = depth.saturating_add(1);
    match e {
        ArithExpr::Lit(v) => {
            out.push(Instr::LoadImm { dst, val: *v });
            Ok(())
        }
        ArithExpr::Add(e1, e2) => {
            let tmp = dst
                .checked_add(1)
                .ok_or(VmError::RegisterAllocationOverflow)?;
            compile_expr_into(e1, dst, next_depth, out)?;
            compile_expr_into(e2, tmp, next_depth, out)?;
            out.push(Instr::Add {
                dst,
                r1: dst,
                r2: tmp,
            });
            Ok(())
        }
        ArithExpr::Sub(e1, e2) => {
            let tmp = dst
                .checked_add(1)
                .ok_or(VmError::RegisterAllocationOverflow)?;
            compile_expr_into(e1, dst, next_depth, out)?;
            compile_expr_into(e2, tmp, next_depth, out)?;
            out.push(Instr::Sub {
                dst,
                r1: dst,
                r2: tmp,
            });
            Ok(())
        }
        ArithExpr::Mul(e1, e2) => {
            let tmp = dst
                .checked_add(1)
                .ok_or(VmError::RegisterAllocationOverflow)?;
            compile_expr_into(e1, dst, next_depth, out)?;
            compile_expr_into(e2, tmp, next_depth, out)?;
            out.push(Instr::Mul {
                dst,
                r1: dst,
                r2: tmp,
            });
            Ok(())
        }
    }
}

#[cfg(test)]
mod vm_adversarial_unit_tests {
    use super::*;

    #[test]
    fn fuel_zero_returns_exact_out_of_fuel() {
        let prog = [Instr::LoadImm { dst: 0, val: 42 }, Instr::Ret { reg: 0 }];
        assert_eq!(vm_run(&prog, 0), (VmOutcome::OutOfFuel, 0));
    }

    #[test]
    fn fuel_one_exhausts_before_second_instruction_and_before_mul() {
        let prog_two = [Instr::LoadImm { dst: 0, val: 42 }, Instr::Ret { reg: 0 }];
        assert_eq!(vm_run(&prog_two, 1), (VmOutcome::OutOfFuel, 1));

        let prog_mul = [
            Instr::LoadImm { dst: 0, val: 3 },
            Instr::LoadImm { dst: 1, val: 4 },
            Instr::Mul {
                dst: 2,
                r1: 0,
                r2: 1,
            },
            Instr::Ret { reg: 2 },
        ];
        assert_eq!(vm_run(&prog_mul, 3), (VmOutcome::OutOfFuel, 2));
        assert_eq!(vm_run(&prog_mul, 4), (VmOutcome::OutOfFuel, 3));
        assert_eq!(vm_run(&prog_mul, 5), (VmOutcome::Halted(12), 4));
    }

    #[test]
    fn add_overflow_i128_max_plus_one_traps() {
        let prog = [
            Instr::LoadImm {
                dst: 0,
                val: i128::MAX,
            },
            Instr::LoadImm { dst: 1, val: 1 },
            Instr::Add {
                dst: 2,
                r1: 0,
                r2: 1,
            },
            Instr::Ret { reg: 2 },
        ];
        assert_eq!(vm_run(&prog, 10), (VmOutcome::ArithmeticOverflow, 3));
    }

    #[test]
    fn sub_underflow_i128_min_minus_one_traps() {
        let prog = [
            Instr::LoadImm {
                dst: 0,
                val: i128::MIN,
            },
            Instr::LoadImm { dst: 1, val: 1 },
            Instr::Sub {
                dst: 2,
                r1: 0,
                r2: 1,
            },
            Instr::Ret { reg: 2 },
        ];
        assert_eq!(vm_run(&prog, 10), (VmOutcome::ArithmeticOverflow, 3));
    }

    #[test]
    fn mul_overflow_i128_max_times_two_and_min_times_neg_one_traps() {
        let prog_max = [
            Instr::LoadImm {
                dst: 0,
                val: i128::MAX,
            },
            Instr::LoadImm { dst: 1, val: 2 },
            Instr::Mul {
                dst: 2,
                r1: 0,
                r2: 1,
            },
            Instr::Ret { reg: 2 },
        ];
        assert_eq!(vm_run(&prog_max, 10), (VmOutcome::ArithmeticOverflow, 3));

        let prog_min_neg_one = [
            Instr::LoadImm {
                dst: 0,
                val: i128::MIN,
            },
            Instr::LoadImm { dst: 1, val: -1 },
            Instr::Mul {
                dst: 2,
                r1: 0,
                r2: 1,
            },
            Instr::Ret { reg: 2 },
        ];
        assert_eq!(
            vm_run(&prog_min_neg_one, 10),
            (VmOutcome::ArithmeticOverflow, 3)
        );
    }

    #[test]
    fn extended_isa_div_mod_cmp_bitwise_and_bounded_memory() {
        let prog = [
            Instr::LoadImm { dst: 0, val: 29 },
            Instr::LoadImm { dst: 1, val: 6 },
            Instr::Div {
                dst: 2,
                r1: 0,
                r2: 1,
            }, // 4
            Instr::Mod {
                dst: 3,
                r1: 0,
                r2: 1,
            }, // 5
            Instr::CmpLt {
                dst: 4,
                r1: 2,
                r2: 3,
            }, // 1
            Instr::CmpEq {
                dst: 5,
                r1: 2,
                r2: 2,
            }, // 1
            Instr::BitOr {
                dst: 6,
                r1: 2,
                r2: 3,
            }, // 4 | 5 = 5
            Instr::BitAnd {
                dst: 7,
                r1: 6,
                r2: 2,
            }, // 5 & 4 = 4
            Instr::BitXor {
                dst: 8,
                r1: 7,
                r2: 4,
            }, // 4 ^ 1 = 5
            Instr::StoreMem {
                addr_reg: 5,
                src: 8,
            }, // mem[1] = 5
            Instr::LoadMem {
                dst: 9,
                addr_reg: 5,
            }, // r9 = 5
            Instr::Ret { reg: 9 },
        ];
        assert_eq!(vm_run(&prog, 100), (VmOutcome::Halted(5), 12));

        // Division by zero traps cleanly.
        let div_zero = [
            Instr::LoadImm { dst: 0, val: 10 },
            Instr::LoadImm { dst: 1, val: 0 },
            Instr::Div {
                dst: 2,
                r1: 0,
                r2: 1,
            },
            Instr::Ret { reg: 2 },
        ];
        assert_eq!(vm_run(&div_zero, 20), (VmOutcome::DivisionByZero, 3));

        // Out-of-bounds memory access traps cleanly.
        let oob_mem = [
            Instr::LoadImm { dst: 0, val: 16 },
            Instr::LoadMem {
                dst: 1,
                addr_reg: 0,
            },
            Instr::Ret { reg: 1 },
        ];
        assert_eq!(
            vm_run_with_mem(&oob_mem, 20, 8),
            (VmOutcome::MemoryOutOfBounds, 2)
        );
    }

    #[test]
    fn empty_program_and_missing_ret_return_pc_out_of_bounds() {
        assert_eq!(vm_run(&[], 10), (VmOutcome::PcOutOfBounds, 0));

        let prog_no_ret = [
            Instr::LoadImm { dst: 0, val: 7 },
            Instr::Mov { dst: 1, src: 0 },
        ];
        assert_eq!(vm_run(&prog_no_ret, 10), (VmOutcome::PcOutOfBounds, 2));
    }

    #[test]
    fn out_of_bounds_jump_and_br_zero_return_pc_out_of_bounds() {
        let prog_jmp = [Instr::Jmp { target: 999 }];
        assert_eq!(vm_run(&prog_jmp, 10), (VmOutcome::PcOutOfBounds, 1));

        let prog_br_oob = [
            Instr::LoadImm { dst: 0, val: 0 },
            Instr::BrZero { reg: 0, target: 42 },
            Instr::Ret { reg: 0 },
        ];
        assert_eq!(vm_run(&prog_br_oob, 10), (VmOutcome::PcOutOfBounds, 2));
    }

    #[test]
    fn br_zero_non_zero_falls_through_and_uninitialized_reg_traps() {
        let prog_fall = [
            Instr::LoadImm { dst: 0, val: 1 },
            Instr::BrZero {
                reg: 0,
                target: 999,
            },
            Instr::Ret { reg: 0 },
        ];
        assert_eq!(vm_run(&prog_fall, 10), (VmOutcome::Halted(1), 3));

        let prog_uninit = [Instr::Mov { dst: 1, src: 7 }, Instr::Ret { reg: 1 }];
        assert_eq!(
            vm_run(&prog_uninit, 10),
            (VmOutcome::UninitializedRegister(7), 1)
        );
    }

    #[test]
    fn infinite_jump_loop_terminates_deterministically_at_fuel_limit() {
        let prog = [Instr::Jmp { target: 0 }];
        assert_eq!(vm_run(&prog, 17), (VmOutcome::OutOfFuel, 17));
    }

    #[test]
    fn differential_eval_expr_vs_compiled_vm_across_boundary_values() {
        let bounds: [i128; 5] = [0, 1, -1, i128::from(i64::MAX), i128::from(i64::MIN)];

        for a in bounds {
            for b in bounds {
                let exprs = [
                    ArithExpr::Add(Box::new(ArithExpr::Lit(a)), Box::new(ArithExpr::Lit(b))),
                    ArithExpr::Sub(Box::new(ArithExpr::Lit(a)), Box::new(ArithExpr::Lit(b))),
                    ArithExpr::Mul(Box::new(ArithExpr::Lit(a)), Box::new(ArithExpr::Lit(b))),
                ];
                for expr in exprs {
                    let expected = eval_expr(&expr).expect("in-range expr");
                    let mut prog = compile_expr(&expr, 0).expect("compile expr");
                    let expected_steps = (prog.len() + 1) as u64;
                    prog.push(Instr::Ret { reg: 0 });
                    let fuel = wcf_upper(&expr).expect("wcf") + 1;
                    assert_eq!(
                        vm_run(&prog, fuel),
                        (VmOutcome::Halted(expected), expected_steps)
                    );
                }
            }
        }
    }

    #[test]
    fn eval_expr_checked_overflow_and_depth_limit() {
        let expr = ArithExpr::Add(
            Box::new(ArithExpr::Lit(i128::MAX)),
            Box::new(ArithExpr::Lit(1)),
        );
        assert_eq!(eval_expr_checked(&expr), Err(VmError::ArithmeticOverflow));

        let mut deep = ArithExpr::Lit(1);
        for _ in 0..=MAX_EXPR_DEPTH {
            deep = ArithExpr::Add(Box::new(deep), Box::new(ArithExpr::Lit(0)));
        }
        assert_eq!(
            eval_expr_checked(&deep),
            Err(VmError::ExprDepthExceeded {
                depth: MAX_EXPR_DEPTH + 1,
                max_depth: MAX_EXPR_DEPTH,
            })
        );
        assert_eq!(
            wcf_upper(&deep),
            Err(VmError::ExprDepthExceeded {
                depth: MAX_EXPR_DEPTH + 1,
                max_depth: MAX_EXPR_DEPTH,
            })
        );
        assert_eq!(
            compile_expr(&deep, 0),
            Err(VmError::ExprDepthExceeded {
                depth: MAX_EXPR_DEPTH + 1,
                max_depth: MAX_EXPR_DEPTH,
            })
        );

        let reg_overflow = ArithExpr::Add(Box::new(ArithExpr::Lit(1)), Box::new(ArithExpr::Lit(2)));
        assert_eq!(
            compile_expr(&reg_overflow, u16::MAX),
            Err(VmError::RegisterAllocationOverflow)
        );
    }

    #[test]
    fn gfvm1_binary_codec_roundtrip_and_tamper_rejection() {
        let expr = ArithExpr::Mul(Box::new(ArithExpr::Lit(6)), Box::new(ArithExpr::Lit(7)));
        let mut prog = compile_expr(&expr, 0).expect("compile");
        prog.push(Instr::Ret { reg: 0 });
        let bound = wcf_upper(&expr).expect("wcf") + 1;

        let module = Gfvm1Module::new(prog, Some(bound));
        let encoded = encode_gfvm1(&module).expect("encode gfvm1");
        assert_eq!(&encoded[..5], GFVM1_MAGIC_BYTES);

        let decoded = decode_gfvm1(&encoded).expect("decode gfvm1");
        assert_eq!(decoded, module);
        assert_eq!(
            vm_run(&decoded.instructions, bound),
            (VmOutcome::Halted(42), 4)
        );

        // Corrupting a payload byte triggers DigestMismatch.
        let mut bad_digest = encoded.clone();
        bad_digest[10] ^= 0xFF;
        assert_eq!(decode_gfvm1(&bad_digest), Err(VmError::DigestMismatch));

        // Corrupting magic triggers InvalidMagic.
        let mut bad_magic = encoded;
        bad_magic[0] = b'X';
        assert_eq!(decode_gfvm1(&bad_magic), Err(VmError::InvalidMagic));
    }
}
