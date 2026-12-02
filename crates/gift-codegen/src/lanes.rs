// SPDX-License-Identifier: MPL-2.0
//! 0-`rustc` 6-Lane Direct-IR backend router and semantic invariant configuration (`R-01..R-03`).

/// Six direct-IR compilation lanes (zero `rustc` on the primary path).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackendLane {
    CraneliftDev,
    LlvmRelease,
    WasmDet,
    Rv64Native,
    A64Native,
    SpirvGpu,
}

/// R-01 integer overflow handling mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverflowPolicy {
    TrapOnOverflow,
    Saturating,
    WrappingExplicit,
}

/// R-03 canonical trap codes (`0x0010..=0x0015`, including `BoundsFault`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum TrapCode {
    IntOverflow = 0x0010,
    DivByZero = 0x0011,
    NullOrUninit = 0x0012,
    StackOverflow = 0x0013,
    ContractViolation = 0x0014,
    BoundsFault = 0x0015,
}

impl TrapCode {
    /// Returns the canonical `u16` wire discriminant for this trap code.
    pub const fn as_u16(self) -> u16 {
        self as u16
    }

    /// Decodes a canonical `u16` trap code (`0x0010..=0x0015`), returning `None` if unknown.
    pub const fn from_u16(code: u16) -> Option<Self> {
        match code {
            0x0010 => Some(Self::IntOverflow),
            0x0011 => Some(Self::DivByZero),
            0x0012 => Some(Self::NullOrUninit),
            0x0013 => Some(Self::StackOverflow),
            0x0014 => Some(Self::ContractViolation),
            0x0015 => Some(Self::BoundsFault),
            _ => None,
        }
    }
}

/// R-02 canonical quiet NaN bit pattern for IEEE-754 `f64`.
pub const CANONICAL_F64_NAN_BITS: u64 = 0x7FF8_0000_0000_0000;
/// R-02 canonical quiet NaN bit pattern for IEEE-754 `f32`.
pub const CANONICAL_F32_NAN_BITS: u32 = 0x7FC0_0000;

/// Canonicalizes IEEE-754 `f64` NaN bit patterns under R-02 at observable bit boundaries.
#[inline]
pub const fn canonicalize_f64_bits(bits: u64) -> u64 {
    let exp = (bits >> 52) & 0x7FF;
    let frac = bits & 0x000F_FFFF_FFFF_FFFF;
    if exp == 0x7FF && frac != 0 {
        CANONICAL_F64_NAN_BITS
    } else {
        bits
    }
}

/// Canonicalizes IEEE-754 `f32` NaN bit patterns under R-02 at observable bit boundaries.
#[inline]
pub const fn canonicalize_f32_bits(bits: u32) -> u32 {
    let exp = (bits >> 23) & 0xFF;
    let frac = bits & 0x007F_FFFF;
    if exp == 0xFF && frac != 0 {
        CANONICAL_F32_NAN_BITS
    } else {
        bits
    }
}

/// Per-lane capability descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackendCapabilities {
    pub lane: BackendLane,
    pub supports_ct_section: bool,
    pub supports_simd: bool,
    pub deterministic_fp: bool,
    pub uses_rustc: bool,
}

/// Codegen invocation configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenConfig {
    pub lane: BackendLane,
    pub opt_level: u8,
    pub ct_mode: bool,
    pub overflow: OverflowPolicy,
    pub canonicalize_nan: bool,
    pub max_wasm_pages: u32,
}

impl Default for CodegenConfig {
    fn default() -> Self {
        Self {
            lane: BackendLane::CraneliftDev,
            opt_level: 1,
            ct_mode: false,
            overflow: OverflowPolicy::TrapOnOverflow,
            canonicalize_nan: true,
            max_wasm_pages: 256,
        }
    }
}

impl BackendLane {
    /// All six zero-`rustc` direct-IR compilation lanes.
    pub const ALL: [BackendLane; 6] = [
        BackendLane::CraneliftDev,
        BackendLane::LlvmRelease,
        BackendLane::WasmDet,
        BackendLane::Rv64Native,
        BackendLane::A64Native,
        BackendLane::SpirvGpu,
    ];

    /// Returns the static capability descriptor for this compilation lane.
    pub const fn capabilities(self) -> BackendCapabilities {
        match self {
            BackendLane::CraneliftDev => BackendCapabilities {
                lane: self,
                supports_ct_section: true,
                supports_simd: true,
                deterministic_fp: true,
                uses_rustc: false,
            },
            BackendLane::LlvmRelease => BackendCapabilities {
                lane: self,
                supports_ct_section: true,
                supports_simd: true,
                deterministic_fp: true,
                uses_rustc: false,
            },
            BackendLane::WasmDet => BackendCapabilities {
                lane: self,
                supports_ct_section: false,
                supports_simd: true,
                deterministic_fp: true,
                uses_rustc: false,
            },
            BackendLane::Rv64Native => BackendCapabilities {
                lane: self,
                supports_ct_section: true,
                supports_simd: true,
                deterministic_fp: true,
                uses_rustc: false,
            },
            BackendLane::A64Native => BackendCapabilities {
                lane: self,
                supports_ct_section: true,
                supports_simd: true,
                deterministic_fp: true,
                uses_rustc: false,
            },
            BackendLane::SpirvGpu => BackendCapabilities {
                lane: self,
                supports_ct_section: false,
                supports_simd: true,
                deterministic_fp: true,
                uses_rustc: false,
            },
        }
    }

    /// Returns the canonical target triple string for this compilation lane.
    pub const fn target_triple(self) -> &'static str {
        match self {
            BackendLane::CraneliftDev => "x86_64-unknown-linux-gnu",
            BackendLane::LlvmRelease => "x86_64-unknown-linux-musl",
            BackendLane::WasmDet => "wasm32-wasip2",
            BackendLane::Rv64Native => "riscv64imac-unknown-none-elf",
            BackendLane::A64Native => "aarch64-unknown-linux-musl",
            BackendLane::SpirvGpu => "spirv-unknown-vulkan1.3",
        }
    }
}
