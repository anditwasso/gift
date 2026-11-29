// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Deterministic Rust-0 `StdBinding` Shim Generator for the 19 `RustCrateIntrinsic`
//! standard-library modules.
//!
//! Guarantees:
//! - Bit-for-bit alignment with the Gift VM and `gift-numerics` canonical semantics.
//! - Strict on-demand pruning: only referenced `pub mod gift_std_<mod>` modules and
//!   their transitively required functions, constants, and error enums are emitted,
//!   ensuring zero `dead_code` warnings under `rustc --edition 2024 --deny warnings`.
//! - Zero `unsafe`, zero `#[allow(...)]`, zero panics (no `.unwrap()`, `.expect()`,
//!   `panic!()`, or unchecked slice indexing in either generator or emitted code).
//! - `std.float` enforces `CANONICAL_NAN_BITS = 0x7ff8_0000_0000_0000` and `-0.0 -> +0.0`.
//! - `std.decimal` uses static `POW10_I128: [i128; 39]` with checked arithmetic (zero panic).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Strictly sorted canonical list of the 19 `RustCrateIntrinsic` modules covered by
/// this Rust-0 `StdBinding` shim generator.
pub const RUST0_STD_19_MODULES: [&str; 19] = [
    "std.auth",
    "std.bytes",
    "std.codec",
    "std.collections",
    "std.cps",
    "std.crypto",
    "std.decimal",
    "std.float",
    "std.json",
    "std.math",
    "std.mem",
    "std.observe",
    "std.path",
    "std.reconcile",
    "std.regex",
    "std.saga",
    "std.security",
    "std.simd",
    "std.text",
];

/// Reference to a single `std.<module>.<func>` call site discovered during lowering.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StdShimCallRef {
    pub module: String,
    pub func: String,
}

impl StdShimCallRef {
    /// Creates a new `(module, func)` shim call reference.
    #[must_use]
    pub fn new(module: impl Into<String>, func: impl Into<String>) -> Self {
        Self {
            module: module.into(),
            func: func.into(),
        }
    }

    /// Parses a qualified call path such as `"std.float.total_order_key"`.
    #[must_use]
    pub fn parse_qualified(path: &str) -> Option<Self> {
        if !path.starts_with("std.") {
            return None;
        }
        let (module, func) = path.rsplit_once('.')?;
        if module.is_empty() || func.is_empty() {
            return None;
        }
        Some(Self {
            module: module.to_owned(),
            func: func.to_owned(),
        })
    }
}

/// Fail-closed error returned when a requested `StdBinding` shim is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StdShimError {
    UnknownModule { module: String },
    UnknownFunction { module: String, func: String },
}

impl fmt::Display for StdShimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownModule { module } => {
                write!(
                    f,
                    "E-CGN-STD-SHIM-UNKNOWN-MODULE: `{module}` is not in the 19-module Rust-0 StdBinding shim table"
                )
            }
            Self::UnknownFunction { module, func } => {
                write!(
                    f,
                    "E-CGN-STD-SHIM-UNKNOWN-FN: `{module}.{func}` has no verified Rust-0 shim binding"
                )
            }
        }
    }
}

impl std::error::Error for StdShimError {}

/// Static metadata for one support item (constant, type, or helper) inside a shim module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ShimSupportItem {
    id: &'static str,
    deps: &'static [&'static str],
    code: &'static str,
}

/// Static metadata for one exported function inside a shim module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShimFnSpec {
    pub module: &'static str,
    pub func: &'static str,
    pub backing_crate: &'static str,
    support_deps: &'static [&'static str],
    fn_deps: &'static [&'static str],
    code: &'static str,
}

/// Output artifact produced by [`emit_pruned_std_shims`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedStdShims {
    pub rust_source: String,
    pub emitted_modules: Vec<String>,
    pub emitted_functions: Vec<(String, String)>,
}

// ============================================================================
// Support Items (Emitted Strictly On-Demand — Zero Dead Code)
// ============================================================================

const SUPPORT_ITEMS: &[ShimSupportItem] = &[
    // --- std.auth ---
    ShimSupportItem {
        id: "auth_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AuthError {
        Forbidden,
    }"#,
    },
    // --- std.bytes ---
    ShimSupportItem {
        id: "bytes_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BytesError {
        OutOfRange,
        NegativeLength,
    }"#,
    },
    // --- std.codec ---
    ShimSupportItem {
        id: "codec_dos",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DosLimits {
        pub max_depth: i128,
        pub max_bytes: i128,
        pub max_items: i128,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum CodecError {
        DepthExceeded,
        SizeExceeded,
        ItemLimitExceeded,
    }"#,
    },
    // --- std.collections ---
    ShimSupportItem {
        id: "collections_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum CollectionError {
        NonDeterministicBacking,
        CapacityExceeded,
        InvalidRange,
    }"#,
    },
    // --- std.cps ---
    ShimSupportItem {
        id: "cps_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum CpsShimError {
        SchemaHashMismatch,
        InvalidStateTag,
    }"#,
    },
    // --- std.decimal ---
    ShimSupportItem {
        id: "decimal_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DecimalError {
        InvalidScale,
        ScaleOverflow,
        ArithmeticOverflow,
        DivisionByZero,
    }"#,
    },
    ShimSupportItem {
        id: "decimal_type",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Decimal {
        pub mantissa: i128,
        pub scale: u8,
    }"#,
    },
    ShimSupportItem {
        id: "decimal_pow10",
        deps: &[],
        code: r#"    const POW10_I128: [i128; 39] = [
        1,
        10,
        100,
        1_000,
        10_000,
        100_000,
        1_000_000,
        10_000_000,
        100_000_000,
        1_000_000_000,
        10_000_000_000,
        100_000_000_000,
        1_000_000_000_000,
        10_000_000_000_000,
        100_000_000_000_000,
        1_000_000_000_000_000,
        10_000_000_000_000_000,
        100_000_000_000_000_000,
        1_000_000_000_000_000_000,
        10_000_000_000_000_000_000,
        100_000_000_000_000_000_000,
        1_000_000_000_000_000_000_000,
        10_000_000_000_000_000_000_000,
        100_000_000_000_000_000_000_000,
        1_000_000_000_000_000_000_000_000,
        10_000_000_000_000_000_000_000_000,
        100_000_000_000_000_000_000_000_000,
        1_000_000_000_000_000_000_000_000_000,
        10_000_000_000_000_000_000_000_000_000,
        100_000_000_000_000_000_000_000_000_000,
        1_000_000_000_000_000_000_000_000_000_000,
        10_000_000_000_000_000_000_000_000_000_000,
        100_000_000_000_000_000_000_000_000_000_000,
        1_000_000_000_000_000_000_000_000_000_000_000,
        10_000_000_000_000_000_000_000_000_000_000_000,
        100_000_000_000_000_000_000_000_000_000_000_000,
        1_000_000_000_000_000_000_000_000_000_000_000_000,
        10_000_000_000_000_000_000_000_000_000_000_000_000,
        100_000_000_000_000_000_000_000_000_000_000_000_000,
    ];"#,
    },
    // --- std.float ---
    ShimSupportItem {
        id: "float_consts",
        deps: &[],
        code: r#"    pub const POS_ZERO_BITS: u64 = 0x0000_0000_0000_0000;
    pub const NEG_ZERO_BITS: u64 = 0x8000_0000_0000_0000;
    pub const EXP_MASK: u64 = 0x7ff0_0000_0000_0000;
    pub const FRAC_MASK: u64 = 0x000f_ffff_ffff_ffff;
    pub const CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;"#,
    },
    ShimSupportItem {
        id: "float_sign_mask",
        deps: &["float_consts"],
        code: r#"    pub const SIGN_MASK: u64 = 0x8000_0000_0000_0000;"#,
    },
    ShimSupportItem {
        id: "float_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum FloatError {
        NonFinite,
        DivisionByZero,
    }"#,
    },
    // --- std.json ---
    ShimSupportItem {
        id: "json_budget",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct JsonBudget {
        pub max_depth: i128,
        pub max_bytes: i128,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum JsonError {
        DepthExceeded,
    }"#,
    },
    // --- std.math ---
    ShimSupportItem {
        id: "math_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MathError {
        InvalidBounds,
        Overflow,
    }"#,
    },
    // --- std.mem ---
    ShimSupportItem {
        id: "mem_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MemError {
        InvalidAlignment,
        Overflow,
        OverlappingSpans,
    }"#,
    },
    // --- std.observe ---
    ShimSupportItem {
        id: "observe_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ObserveError {
        UnredactedSecret,
    }"#,
    },
    // --- std.path ---
    ShimSupportItem {
        id: "path_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum PathError {
        DepthExceeded,
        NegativeDepth,
    }"#,
    },
    // --- std.regex ---
    ShimSupportItem {
        id: "regex_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum RegexError {
        StateBudgetExceeded,
        BackreferenceForbidden,
        InvalidSpan,
    }"#,
    },
    // --- std.saga ---
    ShimSupportItem {
        id: "saga_types",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BelnapTruth {
        Unknown,
        Committed,
        Aborted,
        Conflict,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SagaAction {
        HoldLockedAndProbe,
        Compensate,
        NoOp,
        EscalateArbitration,
    }"#,
    },
    // --- std.security ---
    ShimSupportItem {
        id: "security_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SecurityError {
        ConfidentialityLeak,
        IntegrityViolation,
    }"#,
    },
    // --- std.simd ---
    ShimSupportItem {
        id: "simd_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SimdError {
        LaneOutOfBounds,
    }"#,
    },
    // --- std.text ---
    ShimSupportItem {
        id: "text_err",
        deps: &[],
        code: r#"    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TextError {
        InvalidUtf8Boundary,
    }"#,
    },
];

// ============================================================================
// 19-Module Exported Function Specs
// ============================================================================

const SHIM_FN_SPECS: &[ShimFnSpec] = &[
    // ---- 1. std.auth ----
    ShimFnSpec {
        module: "std.auth",
        func: "role_rank",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn role_rank(role_code: i128) -> i128 {
        if role_code < 0 { 0 } else { role_code }
    }"#,
    },
    ShimFnSpec {
        module: "std.auth",
        func: "permission_rank",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn permission_rank(perm_code: i128) -> i128 {
        if perm_code < 0 { 0 } else { perm_code }
    }"#,
    },
    ShimFnSpec {
        module: "std.auth",
        func: "check_rbac",
        backing_crate: "gift-security",
        support_deps: &["auth_err"],
        fn_deps: &["role_rank", "permission_rank"],
        code: r#"    pub const fn check_rbac(role_code: i128, perm_code: i128) -> Result<(), AuthError> {
        if role_rank(role_code) >= permission_rank(perm_code) {
            Ok(())
        } else {
            Err(AuthError::Forbidden)
        }
    }"#,
    },
    // ---- 2. std.bytes ----
    ShimFnSpec {
        module: "std.bytes",
        func: "check_u8",
        backing_crate: "gift-codec",
        support_deps: &["bytes_err"],
        fn_deps: &[],
        code: r#"    pub const fn check_u8(value: i128) -> Result<i128, BytesError> {
        if value >= 0 && value <= 255 {
            Ok(value)
        } else {
            Err(BytesError::OutOfRange)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.bytes",
        func: "encode_u16",
        backing_crate: "gift-codec",
        support_deps: &["bytes_err"],
        fn_deps: &[],
        code: r#"    pub const fn encode_u16(value: i128, big_endian: bool) -> Result<(i128, i128), BytesError> {
        if value < 0 || value > 65_535 {
            return Err(BytesError::OutOfRange);
        }
        let hi = (value >> 8) & 0xff;
        let lo = value & 0xff;
        if big_endian { Ok((hi, lo)) } else { Ok((lo, hi)) }
    }"#,
    },
    ShimFnSpec {
        module: "std.bytes",
        func: "decode_u16",
        backing_crate: "gift-codec",
        support_deps: &["bytes_err"],
        fn_deps: &["check_u8"],
        code: r#"    pub const fn decode_u16(b0: i128, b1: i128, big_endian: bool) -> Result<i128, BytesError> {
        let Ok(v0) = check_u8(b0) else {
            return Err(BytesError::OutOfRange);
        };
        let Ok(v1) = check_u8(b1) else {
            return Err(BytesError::OutOfRange);
        };
        if big_endian {
            Ok((v0 << 8) | v1)
        } else {
            Ok((v1 << 8) | v0)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.bytes",
        func: "rolling_checksum_step",
        backing_crate: "gift-codec",
        support_deps: &["bytes_err"],
        fn_deps: &[],
        code: r#"    pub const fn rolling_checksum_step(byte_count: i128, seed: i128) -> Result<i128, BytesError> {
        if byte_count < 0 {
            return Err(BytesError::NegativeLength);
        }
        Ok(seed.wrapping_mul(31).wrapping_add(byte_count) & 0x7fff_ffff)
    }"#,
    },
    // ---- 3. std.codec ----
    ShimFnSpec {
        module: "std.codec",
        func: "default_dos_limits",
        backing_crate: "gift-codec",
        support_deps: &["codec_dos"],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn default_dos_limits() -> DosLimits {
        DosLimits {
            max_depth: 64,
            max_bytes: 16_777_216,
            max_items: 65_536,
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.codec",
        func: "check_frame_dos_bounds",
        backing_crate: "gift-codec",
        support_deps: &["codec_dos"],
        fn_deps: &[],
        code: r#"    pub const fn check_frame_dos_bounds(
        depth: i128,
        bytes: i128,
        items: i128,
        limits: DosLimits,
    ) -> Result<(), CodecError> {
        if depth < 0 || depth > limits.max_depth {
            return Err(CodecError::DepthExceeded);
        }
        if bytes < 0 || bytes > limits.max_bytes {
            return Err(CodecError::SizeExceeded);
        }
        if items < 0 || items > limits.max_items {
            return Err(CodecError::ItemLimitExceeded);
        }
        Ok(())
    }"#,
    },
    // ---- 4. std.collections ----
    ShimFnSpec {
        module: "std.collections",
        func: "require_deterministic_backing",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["collections_err"],
        fn_deps: &[],
        code: r#"    pub const fn require_deterministic_backing(
        uses_hash_table: bool,
    ) -> Result<bool, CollectionError> {
        if uses_hash_table {
            Err(CollectionError::NonDeterministicBacking)
        } else {
            Ok(true)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.collections",
        func: "count_bounded_range",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["collections_err"],
        fn_deps: &[],
        code: r#"    pub const fn count_bounded_range(
        start: i128,
        end: i128,
        cap: i128,
    ) -> Result<i128, CollectionError> {
        if end < start || cap < 0 {
            return Err(CollectionError::InvalidRange);
        }
        let Some(len) = end.checked_sub(start) else {
            return Err(CollectionError::InvalidRange);
        };
        if len > cap {
            return Err(CollectionError::CapacityExceeded);
        }
        Ok(len)
    }"#,
    },
    ShimFnSpec {
        module: "std.collections",
        func: "compare_collection_len",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn compare_collection_len(left_len: i128, right_len: i128) -> i8 {
        if left_len < right_len {
            -1
        } else if left_len > right_len {
            1
        } else {
            0
        }
    }"#,
    },
    // ---- 5. std.cps ----
    ShimFnSpec {
        module: "std.cps",
        func: "verify_snapshot_integrity",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["cps_err"],
        fn_deps: &[],
        code: r#"    pub const fn verify_snapshot_integrity(
        expected_schema_hash: u64,
        actual_schema_hash: u64,
        state_tag: u32,
        max_state_tag: u32,
    ) -> Result<(), CpsShimError> {
        if expected_schema_hash != actual_schema_hash {
            return Err(CpsShimError::SchemaHashMismatch);
        }
        if state_tag > max_state_tag {
            return Err(CpsShimError::InvalidStateTag);
        }
        Ok(())
    }"#,
    },
    // ---- 6. std.crypto ----
    ShimFnSpec {
        module: "std.crypto",
        func: "verify_digest_ct",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub fn verify_digest_ct(lhs: &[u8], rhs: &[u8]) -> bool {
        if lhs.len() != rhs.len() {
            return false;
        }
        let mut diff: u8 = 0;
        for (&a, &b) in lhs.iter().zip(rhs.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    }"#,
    },
    ShimFnSpec {
        module: "std.crypto",
        func: "fnv1a_domain_mix",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub fn fnv1a_domain_mix(domain: &[u8], payload: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in domain {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        for &b in payload {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }"#,
    },
    // ---- 7. std.decimal (static POW10_I128, zero panic) ----
    ShimFnSpec {
        module: "std.decimal",
        func: "pow10_i128",
        backing_crate: "gift-numerics",
        support_deps: &["decimal_err", "decimal_pow10"],
        fn_deps: &[],
        code: r#"    #[inline]
    pub fn pow10_i128(exp: u8) -> Result<i128, DecimalError> {
        POW10_I128
            .get(usize::from(exp))
            .copied()
            .ok_or(DecimalError::ScaleOverflow)
    }"#,
    },
    ShimFnSpec {
        module: "std.decimal",
        func: "rescale",
        backing_crate: "gift-numerics",
        support_deps: &["decimal_err", "decimal_pow10"],
        fn_deps: &["pow10_i128"],
        code: r#"    #[inline]
    pub fn rescale(mantissa: i128, from_scale: u8, to_scale: u8) -> Result<i128, DecimalError> {
        if to_scale < from_scale {
            return Err(DecimalError::ScaleOverflow);
        }
        let diff = to_scale - from_scale;
        let factor = pow10_i128(diff)?;
        mantissa
            .checked_mul(factor)
            .ok_or(DecimalError::ArithmeticOverflow)
    }"#,
    },
    ShimFnSpec {
        module: "std.decimal",
        func: "decimal_zero",
        backing_crate: "gift-numerics",
        support_deps: &["decimal_err", "decimal_type"],
        fn_deps: &[],
        code: r#"    pub const fn decimal_zero(scale: u8) -> Result<Decimal, DecimalError> {
        if scale > 38 {
            return Err(DecimalError::InvalidScale);
        }
        Ok(Decimal { mantissa: 0, scale })
    }"#,
    },
    ShimFnSpec {
        module: "std.decimal",
        func: "decimal_abs",
        backing_crate: "gift-numerics",
        support_deps: &["decimal_err", "decimal_type"],
        fn_deps: &[],
        code: r#"    pub const fn decimal_abs(d: Decimal) -> Result<Decimal, DecimalError> {
        let Some(m) = d.mantissa.checked_abs() else {
            return Err(DecimalError::ArithmeticOverflow);
        };
        Ok(Decimal {
            mantissa: m,
            scale: d.scale,
        })
    }"#,
    },
    ShimFnSpec {
        module: "std.decimal",
        func: "add_decimal",
        backing_crate: "gift-numerics",
        support_deps: &["decimal_err", "decimal_type", "decimal_pow10"],
        fn_deps: &["rescale"],
        code: r#"    pub fn add_decimal(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
        let target_scale = left.scale.max(right.scale);
        let lhs = rescale(left.mantissa, left.scale, target_scale)?;
        let rhs = rescale(right.mantissa, right.scale, target_scale)?;
        let sum = lhs
            .checked_add(rhs)
            .ok_or(DecimalError::ArithmeticOverflow)?;
        Ok(Decimal {
            mantissa: sum,
            scale: target_scale,
        })
    }"#,
    },
    ShimFnSpec {
        module: "std.decimal",
        func: "sub_decimal",
        backing_crate: "gift-numerics",
        support_deps: &["decimal_err", "decimal_type", "decimal_pow10"],
        fn_deps: &["rescale"],
        code: r#"    pub fn sub_decimal(left: Decimal, right: Decimal) -> Result<Decimal, DecimalError> {
        let target_scale = left.scale.max(right.scale);
        let lhs = rescale(left.mantissa, left.scale, target_scale)?;
        let rhs = rescale(right.mantissa, right.scale, target_scale)?;
        let diff = lhs
            .checked_sub(rhs)
            .ok_or(DecimalError::ArithmeticOverflow)?;
        Ok(Decimal {
            mantissa: diff,
            scale: target_scale,
        })
    }"#,
    },
    ShimFnSpec {
        module: "std.decimal",
        func: "compare_decimal",
        backing_crate: "gift-numerics",
        support_deps: &["decimal_err", "decimal_type", "decimal_pow10"],
        fn_deps: &["rescale"],
        code: r#"    pub fn compare_decimal(left: Decimal, right: Decimal) -> Result<i8, DecimalError> {
        let target_scale = left.scale.max(right.scale);
        let lhs = rescale(left.mantissa, left.scale, target_scale)?;
        let rhs = rescale(right.mantissa, right.scale, target_scale)?;
        if lhs < rhs {
            Ok(-1)
        } else if lhs > rhs {
            Ok(1)
        } else {
            Ok(0)
        }
    }"#,
    },
    // ---- 8. std.float (CANONICAL_NAN_BITS = 0x7ff8_0000_0000_0000) ----
    ShimFnSpec {
        module: "std.float",
        func: "canonicalize_f64_bits",
        backing_crate: "gift-numerics",
        support_deps: &["float_consts"],
        fn_deps: &[],
        code: r#"    #[inline]
    #[must_use]
    pub const fn canonicalize_f64_bits(bits: u64) -> u64 {
        if bits == NEG_ZERO_BITS {
            POS_ZERO_BITS
        } else if (bits & EXP_MASK) == EXP_MASK && (bits & FRAC_MASK) != 0 {
            CANONICAL_NAN_BITS
        } else {
            bits
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.float",
        func: "total_order_key",
        backing_crate: "gift-numerics",
        support_deps: &["float_sign_mask"],
        fn_deps: &["canonicalize_f64_bits"],
        code: r#"    #[inline]
    #[must_use]
    pub const fn total_order_key(bits: u64) -> u64 {
        let c = canonicalize_f64_bits(bits);
        let mask = ((c as i64) >> 63) as u64;
        c ^ (mask | SIGN_MASK)
    }"#,
    },
    ShimFnSpec {
        module: "std.float",
        func: "total_cmp",
        backing_crate: "gift-numerics",
        support_deps: &["float_consts"],
        fn_deps: &["total_order_key"],
        code: r#"    #[inline]
    #[must_use]
    pub const fn total_cmp(left_bits: u64, right_bits: u64) -> i8 {
        let lk = total_order_key(left_bits);
        let rk = total_order_key(right_bits);
        if lk < rk {
            -1
        } else if lk > rk {
            1
        } else {
            0
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.float",
        func: "require_finite",
        backing_crate: "gift-numerics",
        support_deps: &["float_consts", "float_err"],
        fn_deps: &["canonicalize_f64_bits"],
        code: r#"    #[inline]
    pub const fn require_finite(bits: u64) -> Result<u64, FloatError> {
        let c = canonicalize_f64_bits(bits);
        if (c & EXP_MASK) == EXP_MASK {
            Err(FloatError::NonFinite)
        } else {
            Ok(c)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.float",
        func: "add",
        backing_crate: "gift-numerics",
        support_deps: &["float_consts"],
        fn_deps: &["canonicalize_f64_bits"],
        code: r#"    #[inline]
    #[must_use]
    pub fn add(left_bits: u64, right_bits: u64) -> u64 {
        let l = f64::from_bits(canonicalize_f64_bits(left_bits));
        let r = f64::from_bits(canonicalize_f64_bits(right_bits));
        canonicalize_f64_bits((l + r).to_bits())
    }"#,
    },
    ShimFnSpec {
        module: "std.float",
        func: "sub",
        backing_crate: "gift-numerics",
        support_deps: &["float_consts"],
        fn_deps: &["canonicalize_f64_bits"],
        code: r#"    #[inline]
    #[must_use]
    pub fn sub(left_bits: u64, right_bits: u64) -> u64 {
        let l = f64::from_bits(canonicalize_f64_bits(left_bits));
        let r = f64::from_bits(canonicalize_f64_bits(right_bits));
        canonicalize_f64_bits((l - r).to_bits())
    }"#,
    },
    ShimFnSpec {
        module: "std.float",
        func: "mul",
        backing_crate: "gift-numerics",
        support_deps: &["float_consts"],
        fn_deps: &["canonicalize_f64_bits"],
        code: r#"    #[inline]
    #[must_use]
    pub fn mul(left_bits: u64, right_bits: u64) -> u64 {
        let l = f64::from_bits(canonicalize_f64_bits(left_bits));
        let r = f64::from_bits(canonicalize_f64_bits(right_bits));
        canonicalize_f64_bits((l * r).to_bits())
    }"#,
    },
    ShimFnSpec {
        module: "std.float",
        func: "div",
        backing_crate: "gift-numerics",
        support_deps: &["float_consts", "float_err"],
        fn_deps: &["canonicalize_f64_bits"],
        code: r#"    #[inline]
    pub fn div(left_bits: u64, right_bits: u64) -> Result<u64, FloatError> {
        let r_canon = canonicalize_f64_bits(right_bits);
        if r_canon == POS_ZERO_BITS {
            return Err(FloatError::DivisionByZero);
        }
        let l = f64::from_bits(canonicalize_f64_bits(left_bits));
        let r = f64::from_bits(r_canon);
        Ok(canonicalize_f64_bits((l / r).to_bits()))
    }"#,
    },
    // ---- 9. std.json ----
    ShimFnSpec {
        module: "std.json",
        func: "default_json_budget",
        backing_crate: "gift-codec",
        support_deps: &["json_budget"],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn default_json_budget() -> JsonBudget {
        JsonBudget {
            max_depth: 64,
            max_bytes: 1_048_576,
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.json",
        func: "validate_json_depth",
        backing_crate: "gift-codec",
        support_deps: &["json_budget"],
        fn_deps: &[],
        code: r#"    pub const fn validate_json_depth(depth: i128, budget: JsonBudget) -> Result<i128, JsonError> {
        if depth >= 0 && depth <= budget.max_depth {
            Ok(depth)
        } else {
            Err(JsonError::DepthExceeded)
        }
    }"#,
    },
    // ---- 10. std.math ----
    ShimFnSpec {
        module: "std.math",
        func: "abs_int",
        backing_crate: "gift-numerics",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn abs_int(value: i128) -> i128 {
        value.saturating_abs()
    }"#,
    },
    ShimFnSpec {
        module: "std.math",
        func: "min_int",
        backing_crate: "gift-numerics",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn min_int(left: i128, right: i128) -> i128 {
        if left <= right { left } else { right }
    }"#,
    },
    ShimFnSpec {
        module: "std.math",
        func: "max_int",
        backing_crate: "gift-numerics",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn max_int(left: i128, right: i128) -> i128 {
        if left >= right { left } else { right }
    }"#,
    },
    ShimFnSpec {
        module: "std.math",
        func: "clamp_int_bounded",
        backing_crate: "gift-numerics",
        support_deps: &["math_err"],
        fn_deps: &[],
        code: r#"    pub const fn clamp_int_bounded(
        value: i128,
        lo: i128,
        hi: i128,
    ) -> Result<i128, MathError> {
        if lo > hi {
            return Err(MathError::InvalidBounds);
        }
        if value < lo {
            Ok(lo)
        } else if value > hi {
            Ok(hi)
        } else {
            Ok(value)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.math",
        func: "checked_add",
        backing_crate: "gift-numerics",
        support_deps: &["math_err"],
        fn_deps: &[],
        code: r#"    pub const fn checked_add(
        left: i128,
        right: i128,
        min_val: i128,
        max_val: i128,
    ) -> Result<i128, MathError> {
        let Some(sum) = left.checked_add(right) else {
            return Err(MathError::Overflow);
        };
        if sum < min_val || sum > max_val {
            return Err(MathError::Overflow);
        }
        Ok(sum)
    }"#,
    },
    ShimFnSpec {
        module: "std.math",
        func: "checked_sub",
        backing_crate: "gift-numerics",
        support_deps: &["math_err"],
        fn_deps: &[],
        code: r#"    pub const fn checked_sub(
        left: i128,
        right: i128,
        min_val: i128,
        max_val: i128,
    ) -> Result<i128, MathError> {
        let Some(diff) = left.checked_sub(right) else {
            return Err(MathError::Overflow);
        };
        if diff < min_val || diff > max_val {
            return Err(MathError::Overflow);
        }
        Ok(diff)
    }"#,
    },
    // ---- 11. std.mem ----
    ShimFnSpec {
        module: "std.mem",
        func: "is_valid_alignment",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn is_valid_alignment(align_bytes: i128) -> bool {
        align_bytes > 0 && (align_bytes & (align_bytes - 1)) == 0
    }"#,
    },
    ShimFnSpec {
        module: "std.mem",
        func: "align_up",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["mem_err"],
        fn_deps: &["is_valid_alignment"],
        code: r#"    pub const fn align_up(offset: i128, align_bytes: i128) -> Result<i128, MemError> {
        if offset < 0 || !is_valid_alignment(align_bytes) {
            return Err(MemError::InvalidAlignment);
        }
        let mask = align_bytes - 1;
        let Some(added) = offset.checked_add(mask) else {
            return Err(MemError::Overflow);
        };
        Ok(added & !mask)
    }"#,
    },
    ShimFnSpec {
        module: "std.mem",
        func: "verify_disjoint_spans",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["mem_err"],
        fn_deps: &[],
        code: r#"    pub const fn verify_disjoint_spans(
        a_start: i128,
        a_len: i128,
        b_start: i128,
        b_len: i128,
    ) -> Result<(), MemError> {
        if a_start < 0 || a_len < 0 || b_start < 0 || b_len < 0 {
            return Err(MemError::InvalidAlignment);
        }
        let Some(a_end) = a_start.checked_add(a_len) else {
            return Err(MemError::Overflow);
        };
        let Some(b_end) = b_start.checked_add(b_len) else {
            return Err(MemError::Overflow);
        };
        if a_end <= b_start || b_end <= a_start {
            Ok(())
        } else {
            Err(MemError::OverlappingSpans)
        }
    }"#,
    },
    // ---- 12. std.observe ----
    ShimFnSpec {
        module: "std.observe",
        func: "severity_rank",
        backing_crate: "gift-ops",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn severity_rank(level_code: i128) -> i128 {
        if level_code < 0 { 0 } else { level_code }
    }"#,
    },
    ShimFnSpec {
        module: "std.observe",
        func: "check_log_redaction",
        backing_crate: "gift-ops",
        support_deps: &["observe_err"],
        fn_deps: &[],
        code: r#"    pub fn check_log_redaction(message: &str) -> Result<(), ObserveError> {
        if message.contains("Bearer ") || message.contains("password=") || message.contains("secret=") {
            Err(ObserveError::UnredactedSecret)
        } else {
            Ok(())
        }
    }"#,
    },
    // ---- 13. std.path ----
    ShimFnSpec {
        module: "std.path",
        func: "max_path_depth",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn max_path_depth() -> i128 {
        64
    }"#,
    },
    ShimFnSpec {
        module: "std.path",
        func: "is_safe_segment",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub fn is_safe_segment(segment: &str) -> bool {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && !segment.contains('/')
            && !segment.contains('\\')
            && !segment.contains('\0')
    }"#,
    },
    ShimFnSpec {
        module: "std.path",
        func: "join_depth",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["path_err"],
        fn_deps: &["max_path_depth"],
        code: r#"    pub const fn join_depth(base_depth: i128, added_segments: i128) -> Result<i128, PathError> {
        if base_depth < 0 || added_segments < 0 {
            return Err(PathError::NegativeDepth);
        }
        let Some(total) = base_depth.checked_add(added_segments) else {
            return Err(PathError::DepthExceeded);
        };
        if total > max_path_depth() {
            return Err(PathError::DepthExceeded);
        }
        Ok(total)
    }"#,
    },
    // ---- 14. std.reconcile ----
    ShimFnSpec {
        module: "std.reconcile",
        func: "abs_diff",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn abs_diff(left: i128, right: i128) -> i128 {
        if left >= right {
            left.saturating_sub(right)
        } else {
            right.saturating_sub(left)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.reconcile",
        func: "compute_three_way_drift",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &["abs_diff"],
        code: r#"    #[must_use]
    pub const fn compute_three_way_drift(a: i128, b: i128, c: i128) -> i128 {
        let ab = abs_diff(a, b);
        let bc = abs_diff(b, c);
        let ac = abs_diff(a, c);
        let m1 = if ab >= bc { ab } else { bc };
        if m1 >= ac { m1 } else { ac }
    }"#,
    },
    // ---- 15. std.regex ----
    ShimFnSpec {
        module: "std.regex",
        func: "validate_state_budget",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["regex_err"],
        fn_deps: &[],
        code: r#"    pub const fn validate_state_budget(states: i128, max_states: i128) -> Result<i128, RegexError> {
        if states >= 0 && max_states > 0 && states <= max_states {
            Ok(states)
        } else {
            Err(RegexError::StateBudgetExceeded)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.regex",
        func: "validate_no_backreference",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["regex_err"],
        fn_deps: &[],
        code: r#"    pub const fn validate_no_backreference(has_backref: bool) -> Result<(), RegexError> {
        if has_backref {
            Err(RegexError::BackreferenceForbidden)
        } else {
            Ok(())
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.regex",
        func: "span_length",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["regex_err"],
        fn_deps: &[],
        code: r#"    pub const fn span_length(start: i128, end_pos: i128) -> Result<i128, RegexError> {
        if start < 0 || end_pos < start {
            return Err(RegexError::InvalidSpan);
        }
        Ok(end_pos - start)
    }"#,
    },
    // ---- 16. std.saga ----
    ShimFnSpec {
        module: "std.saga",
        func: "belnap_join",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["saga_types"],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn belnap_join(left: BelnapTruth, right: BelnapTruth) -> BelnapTruth {
        match (left, right) {
            (BelnapTruth::Conflict, _) | (_, BelnapTruth::Conflict) => BelnapTruth::Conflict,
            (BelnapTruth::Unknown, other) | (other, BelnapTruth::Unknown) => other,
            (BelnapTruth::Committed, BelnapTruth::Committed) => BelnapTruth::Committed,
            (BelnapTruth::Aborted, BelnapTruth::Aborted) => BelnapTruth::Aborted,
            (BelnapTruth::Committed, BelnapTruth::Aborted)
            | (BelnapTruth::Aborted, BelnapTruth::Committed) => BelnapTruth::Conflict,
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.saga",
        func: "evaluate_ctd_action",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["saga_types"],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn evaluate_ctd_action(state: BelnapTruth, irreversible: bool) -> SagaAction {
        match state {
            BelnapTruth::Unknown => SagaAction::HoldLockedAndProbe,
            BelnapTruth::Committed => {
                if irreversible {
                    SagaAction::EscalateArbitration
                } else {
                    SagaAction::Compensate
                }
            }
            BelnapTruth::Aborted => SagaAction::NoOp,
            BelnapTruth::Conflict => SagaAction::EscalateArbitration,
        }
    }"#,
    },
    // ---- 17. std.security ----
    ShimFnSpec {
        module: "std.security",
        func: "conf_rank",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn conf_rank(level: i128) -> i128 {
        if level < 0 { 0 } else { level }
    }"#,
    },
    ShimFnSpec {
        module: "std.security",
        func: "integ_rank",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn integ_rank(level: i128) -> i128 {
        if level < 0 { 0 } else { level }
    }"#,
    },
    ShimFnSpec {
        module: "std.security",
        func: "join_conf",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &["conf_rank"],
        code: r#"    #[must_use]
    pub const fn join_conf(left: i128, right: i128) -> i128 {
        let l = conf_rank(left);
        let r = conf_rank(right);
        if l >= r { l } else { r }
    }"#,
    },
    ShimFnSpec {
        module: "std.security",
        func: "join_integ",
        backing_crate: "gift-security",
        support_deps: &[],
        fn_deps: &["integ_rank"],
        code: r#"    #[must_use]
    pub const fn join_integ(left: i128, right: i128) -> i128 {
        let l = integ_rank(left);
        let r = integ_rank(right);
        if l <= r { l } else { r }
    }"#,
    },
    ShimFnSpec {
        module: "std.security",
        func: "check_flow_non_interference",
        backing_crate: "gift-security",
        support_deps: &["security_err"],
        fn_deps: &["conf_rank", "integ_rank"],
        code: r#"    pub const fn check_flow_non_interference(
        src_conf: i128,
        dst_conf: i128,
        src_integ: i128,
        dst_integ: i128,
    ) -> Result<(), SecurityError> {
        if conf_rank(src_conf) > conf_rank(dst_conf) {
            return Err(SecurityError::ConfidentialityLeak);
        }
        if integ_rank(src_integ) < integ_rank(dst_integ) {
            return Err(SecurityError::IntegrityViolation);
        }
        Ok(())
    }"#,
    },
    // ---- 18. std.simd ----
    ShimFnSpec {
        module: "std.simd",
        func: "clamp_i32",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn clamp_i32(value: i128) -> i128 {
        let lo = i32::MIN as i128;
        let hi = i32::MAX as i128;
        if value < lo {
            lo
        } else if value > hi {
            hi
        } else {
            value
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.simd",
        func: "splat_i64x4",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn splat_i64x4(value: i64) -> [i64; 4] {
        [value, value, value, value]
    }"#,
    },
    ShimFnSpec {
        module: "std.simd",
        func: "add_i64x4",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn add_i64x4(left: [i64; 4], right: [i64; 4]) -> [i64; 4] {
        let [l0, l1, l2, l3] = left;
        let [r0, r1, r2, r3] = right;
        [
            l0.saturating_add(r0),
            l1.saturating_add(r1),
            l2.saturating_add(r2),
            l3.saturating_add(r3),
        ]
    }"#,
    },
    ShimFnSpec {
        module: "std.simd",
        func: "mul_i64x4",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn mul_i64x4(left: [i64; 4], right: [i64; 4]) -> [i64; 4] {
        let [l0, l1, l2, l3] = left;
        let [r0, r1, r2, r3] = right;
        [
            l0.saturating_mul(r0),
            l1.saturating_mul(r1),
            l2.saturating_mul(r2),
            l3.saturating_mul(r3),
        ]
    }"#,
    },
    ShimFnSpec {
        module: "std.simd",
        func: "reduce_sum_i64x4",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn reduce_sum_i64x4(vec: [i64; 4]) -> i128 {
        let [v0, v1, v2, v3] = vec;
        (v0 as i128) + (v1 as i128) + (v2 as i128) + (v3 as i128)
    }"#,
    },
    ShimFnSpec {
        module: "std.simd",
        func: "extract_lane4",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["simd_err"],
        fn_deps: &[],
        code: r#"    pub const fn extract_lane4(vec: [i64; 4], index: usize) -> Result<i64, SimdError> {
        let [v0, v1, v2, v3] = vec;
        match index {
            0 => Ok(v0),
            1 => Ok(v1),
            2 => Ok(v2),
            3 => Ok(v3),
            _ => Err(SimdError::LaneOutOfBounds),
        }
    }"#,
    },
    // ---- 19. std.text ----
    ShimFnSpec {
        module: "std.text",
        func: "is_utf8_continuation_byte",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn is_utf8_continuation_byte(byte_val: i128) -> bool {
        byte_val >= 0x80 && byte_val <= 0xbf
    }"#,
    },
    ShimFnSpec {
        module: "std.text",
        func: "check_char_boundary",
        backing_crate: "gift-runtime-ledger",
        support_deps: &["text_err"],
        fn_deps: &[],
        code: r#"    pub fn check_char_boundary(s: &str, idx: usize) -> Result<usize, TextError> {
        if s.is_char_boundary(idx) {
            Ok(idx)
        } else {
            Err(TextError::InvalidUtf8Boundary)
        }
    }"#,
    },
    ShimFnSpec {
        module: "std.text",
        func: "compare_text_len",
        backing_crate: "gift-runtime-ledger",
        support_deps: &[],
        fn_deps: &[],
        code: r#"    #[must_use]
    pub const fn compare_text_len(left_len: i128, right_len: i128) -> i8 {
        if left_len < right_len {
            -1
        } else if left_len > right_len {
            1
        } else {
            0
        }
    }"#,
    },
];

/// Returns `true` if `module` is one of the 19 `RustCrateIntrinsic` shim modules.
#[must_use]
pub fn is_rust0_std_19_module(module: &str) -> bool {
    RUST0_STD_19_MODULES.binary_search(&module).is_ok()
}

/// Looks up a verified Rust-0 `StdBinding` shim function specification.
#[must_use]
pub fn lookup_std_shim_fn(module: &str, func: &str) -> Option<&'static ShimFnSpec> {
    SHIM_FN_SPECS
        .iter()
        .find(|spec| spec.module == module && spec.func == func)
}

/// Lists all registered shim function specifications for `module`.
#[must_use]
pub fn module_shim_functions(module: &str) -> Vec<&'static ShimFnSpec> {
    SHIM_FN_SPECS
        .iter()
        .filter(|spec| spec.module == module)
        .collect()
}

fn lookup_support_item(id: &str) -> Option<&'static ShimSupportItem> {
    SUPPORT_ITEMS.iter().find(|item| item.id == id)
}

fn collect_support_closure(id: &'static str, needed: &mut BTreeSet<&'static str>) {
    if !needed.insert(id) {
        return;
    }
    if let Some(item) = lookup_support_item(id) {
        for dep in item.deps {
            collect_support_closure(dep, needed);
        }
    }
}

fn collect_fn_closure(
    module: &str,
    func: &str,
    needed_fns: &mut BTreeSet<&'static str>,
    needed_support: &mut BTreeSet<&'static str>,
) -> Result<(), StdShimError> {
    let Some(spec) = lookup_std_shim_fn(module, func) else {
        return Err(StdShimError::UnknownFunction {
            module: module.to_owned(),
            func: func.to_owned(),
        });
    };
    if !needed_fns.insert(spec.func) {
        return Ok(());
    }
    for sup in spec.support_deps {
        collect_support_closure(sup, needed_support);
    }
    for dep_fn in spec.fn_deps {
        collect_fn_closure(module, dep_fn, needed_fns, needed_support)?;
    }
    Ok(())
}

/// Generates pruned, zero-`dead_code`, zero-`unsafe` Rust-0 `gift_std_<mod>` shim modules
/// covering strictly the requested `calls` and their transitive dependencies.
pub fn emit_pruned_std_shims(calls: &[StdShimCallRef]) -> Result<EmittedStdShims, StdShimError> {
    if calls.is_empty() {
        return Ok(EmittedStdShims {
            rust_source: String::new(),
            emitted_modules: Vec::new(),
            emitted_functions: Vec::new(),
        });
    }

    // Group requested functions deterministically by canonical module path.
    let mut per_module_roots: BTreeMap<&'static str, BTreeSet<&'static str>> = BTreeMap::new();
    for call in calls {
        if !is_rust0_std_19_module(&call.module) {
            return Err(StdShimError::UnknownModule {
                module: call.module.clone(),
            });
        }
        let Some(spec) = lookup_std_shim_fn(&call.module, &call.func) else {
            return Err(StdShimError::UnknownFunction {
                module: call.module.clone(),
                func: call.func.clone(),
            });
        };
        per_module_roots
            .entry(spec.module)
            .or_default()
            .insert(spec.func);
    }

    let mut out = String::new();
    let mut emitted_modules = Vec::new();
    let mut emitted_functions = Vec::new();

    for (module_path, root_fns) in per_module_roots {
        let mut needed_fns: BTreeSet<&'static str> = BTreeSet::new();
        let mut needed_support: BTreeSet<&'static str> = BTreeSet::new();
        for root_fn in root_fns {
            collect_fn_closure(module_path, root_fn, &mut needed_fns, &mut needed_support)?;
        }

        let mod_ident = module_path.strip_prefix("std.").unwrap_or(module_path);
        emitted_modules.push(module_path.to_owned());

        let _ = writeln!(out, "pub mod gift_std_{mod_ident} {{");
        // Emit support items in canonical declaration order.
        for item in SUPPORT_ITEMS {
            if needed_support.contains(item.id) {
                let _ = writeln!(out, "{}\n", item.code);
            }
        }
        // Emit functions in canonical declaration order.
        for spec in SHIM_FN_SPECS {
            if spec.module == module_path && needed_fns.contains(spec.func) {
                emitted_functions.push((module_path.to_owned(), spec.func.to_owned()));
                let _ = writeln!(out, "{}\n", spec.code);
            }
        }
        let _ = writeln!(out, "}}\n");
    }

    Ok(EmittedStdShims {
        rust_source: out,
        emitted_modules,
        emitted_functions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_all_19_sorted_modules_with_functions() {
        assert_eq!(RUST0_STD_19_MODULES.len(), 19);
        for pair in RUST0_STD_19_MODULES.windows(2) {
            if let [prev, next] = pair {
                assert!(prev < next, "modules must be strictly sorted");
            }
        }
        for module in RUST0_STD_19_MODULES {
            assert!(is_rust0_std_19_module(module));
            assert!(
                !module_shim_functions(module).is_empty(),
                "module `{module}` must expose at least one shim function"
            );
        }
    }

    #[test]
    fn on_demand_pruning_emits_only_referenced_float_and_canonical_nan() {
        let calls = [StdShimCallRef::new("std.float", "total_order_key")];
        let emitted = emit_pruned_std_shims(&calls).expect("float shim emission must succeed");
        assert_eq!(emitted.emitted_modules, vec!["std.float".to_owned()]);
        assert!(
            emitted
                .rust_source
                .contains("CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000")
        );
        assert!(emitted.rust_source.contains("pub mod gift_std_float"));
        assert!(emitted.rust_source.contains("fn canonicalize_f64_bits"));
        assert!(emitted.rust_source.contains("fn total_order_key"));
        assert!(
            !emitted.rust_source.contains("fn total_cmp"),
            "unreferenced sibling function must be pruned for zero dead_code"
        );
        assert!(
            !emitted.rust_source.contains("gift_std_decimal"),
            "unreferenced module must not be emitted"
        );
    }

    #[test]
    fn on_demand_decimal_shim_uses_static_pow10_i128_zero_panic() {
        let calls = [StdShimCallRef::new("std.decimal", "add_decimal")];
        let emitted = emit_pruned_std_shims(&calls).expect("decimal shim emission must succeed");
        assert_eq!(emitted.emitted_modules, vec!["std.decimal".to_owned()]);
        assert!(emitted.rust_source.contains("const POW10_I128: [i128; 39]"));
        assert!(emitted.rust_source.contains("POW10_I128"));
        assert!(emitted.rust_source.contains(".get(usize::from(exp))"));
        assert!(!emitted.rust_source.contains("unsafe"));
        assert!(!emitted.rust_source.contains(".unwrap("));
        assert!(!emitted.rust_source.contains(".expect("));
        assert!(!emitted.rust_source.contains("panic!"));
    }

    #[test]
    fn full_19_module_emission_is_safe_and_hygienic() {
        let all_calls: Vec<StdShimCallRef> = SHIM_FN_SPECS
            .iter()
            .map(|s| StdShimCallRef::new(s.module, s.func))
            .collect();
        let emitted = emit_pruned_std_shims(&all_calls).expect("full 19-module emission must pass");
        assert_eq!(emitted.emitted_modules.len(), 19);
        for forbidden in ["unsafe", "#[allow(", ".unwrap(", ".expect(", "panic!("] {
            assert!(
                !emitted.rust_source.contains(forbidden),
                "emitted shims must not contain `{forbidden}`"
            );
        }
    }

    #[test]
    fn unknown_module_or_fn_fails_closed() {
        let bad_mod = [StdShimCallRef::new("std.nonexistent", "foo")];
        assert!(matches!(
            emit_pruned_std_shims(&bad_mod),
            Err(StdShimError::UnknownModule { .. })
        ));
        let bad_fn = [StdShimCallRef::new("std.float", "nonexistent_fn")];
        assert!(matches!(
            emit_pruned_std_shims(&bad_fn),
            Err(StdShimError::UnknownFunction { .. })
        ));
    }

    #[test]
    fn empty_calls_emit_empty_source() {
        let emitted = emit_pruned_std_shims(&[]).expect("empty call set must succeed");
        assert!(emitted.rust_source.is_empty());
        assert!(emitted.emitted_modules.is_empty());
        assert!(emitted.emitted_functions.is_empty());
    }
}
