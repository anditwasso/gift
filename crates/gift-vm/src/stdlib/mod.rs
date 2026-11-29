// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! Unified `StdBinding` table, deterministic fuel model, and pure-safe VM
//! execution semantics for all 19 registered `RustCrateIntrinsic` standard
//! library modules (`std.auth`, `std.bytes`, `std.codec`, `std.collections`,
//! `std.cps`, `std.crypto`, `std.decimal`, `std.float`, `std.json`,
//! `std.math`, `std.mem`, `std.observe`, `std.path`, `std.reconcile`,
//! `std.regex`, `std.saga`, `std.security`, `std.simd`, `std.text`).
//!
//! Fuel model:
//! - `base_fuel = 2 + arity`
//! - `var_fuel` scales deterministically with variable input length
//! - Host-capability operations remain fail-closed (`HostCapabilityRequired`).

mod data;
mod numerics;
mod systems;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// Canonical diagnostic code for unimplemented registered `std.*` intrinsics.
pub const ERR_E_VM_STD_UNIMPLEMENTED: &str = "E-VM-STD-UNIMPLEMENTED";

/// Canonical diagnostic code for host-port capabilities denied in pure VM execution.
pub const ERR_E_VM_STD_HOST_CAPABILITY_DENIED: &str = "E-VM-STD-HOST-CAPABILITY-DENIED";

/// Canonical IEEE-754 binary64 `+0.0` bit pattern.
pub const POS_ZERO_BITS: u64 = 0x0000_0000_0000_0000;

/// Canonical IEEE-754 binary64 `-0.0` bit pattern.
pub const NEG_ZERO_BITS: u64 = 0x8000_0000_0000_0000;

/// IEEE-754 binary64 exponent mask (bits 62..52).
pub const EXP_MASK: u64 = 0x7ff0_0000_0000_0000;

/// IEEE-754 binary64 fraction mask (bits 51..0).
pub const FRAC_MASK: u64 = 0x000f_ffff_ffff_ffff;

/// IEEE-754 binary64 sign-bit mask (bit 63).
pub const SIGN_MASK: u64 = 0x8000_0000_0000_0000;

/// Single canonical quiet NaN bit pattern (`+qNaN`) for `std.float`.
pub const CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// Static powers of ten (`10^0..=10^38`) fitting in signed `i128` for panic-free
/// `std.decimal` and `std.math` scaling.
pub const POW10_I128: [i128; 39] = [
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
];

/// All 19 `RustCrateIntrinsic` standard-library modules implemented by `gift-vm::stdlib`.
pub const STD_IMPLEMENTED_MODULES: &[&str] = &[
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

/// Canonicalizes raw IEEE-754 binary64 bits:
/// - `-0.0` (`0x8000_0000_0000_0000`) -> `+0.0` (`0`)
/// - All NaNs -> [`CANONICAL_NAN_BITS`] (`0x7ff8_0000_0000_0000`)
/// - All other bit patterns remain unchanged.
#[inline]
pub const fn canonicalize_f64_bits(bits: u64) -> u64 {
    if bits == NEG_ZERO_BITS {
        POS_ZERO_BITS
    } else if (bits & EXP_MASK) == EXP_MASK && (bits & FRAC_MASK) != 0 {
        CANONICAL_NAN_BITS
    } else {
        bits
    }
}

/// Monotone IEEE-754 `totalOrder` unsigned 64-bit comparison key.
#[inline]
pub const fn total_order_key_u64(bits: u64) -> u64 {
    let canonical = canonicalize_f64_bits(bits);
    if (canonical & SIGN_MASK) != 0 {
        !canonical
    } else {
        canonical ^ SIGN_MASK
    }
}

/// Panic-free lookup of `10^exp` from [`POW10_I128`].
#[inline]
pub fn pow10_i128(exp: usize) -> Option<i128> {
    POW10_I128.get(exp).copied()
}

/// Deterministic value domain shared between `gift-vm::stdlib` and bytecode frontends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StdVal {
    Int(i128),
    Bool(bool),
    Str(String),
    Record(BTreeMap<String, StdVal>),
    Enum { tag: u16, payload: i128 },
}

/// Execution tier of a `StdBinding` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StdExecutionTier {
    /// Deterministic pure-safe VM execution with zero ambient host authority.
    PureIntrinsic,
    /// Requires an external host capability / port; always fails closed in pure VM.
    HostCapabilityRequired,
}

/// Deterministic fuel cost breakdown for a single `std.*` intrinsic invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StdFuelCost {
    /// Fixed base cost: `2 + arity`.
    pub base_fuel: u64,
    /// Variable input-length cost (`0` for fixed-size scalar operations).
    pub var_fuel: u64,
}

impl StdFuelCost {
    /// Computes the total fuel cost (`base_fuel + var_fuel`) with saturation.
    #[inline]
    pub const fn total(self) -> u64 {
        self.base_fuel.saturating_add(self.var_fuel)
    }
}

/// Single-source-of-truth descriptor for a `std.<module>.<func>` intrinsic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StdBinding {
    pub module: &'static str,
    pub func: &'static str,
    pub min_arity: usize,
    pub max_arity: usize,
    pub tier: StdExecutionTier,
    /// Divisor for input-length `var_fuel` (`0` means `var_fuel = 0`).
    pub var_fuel_divisor: u64,
}

/// Structured error returned by `gift-vm::stdlib` execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StdError {
    Unimplemented {
        module: String,
        func: String,
    },
    HostCapabilityDenied {
        module: String,
        func: String,
        reason: String,
    },
    OutOfFuel {
        required: u64,
        limit: u64,
    },
    ArityMismatch {
        ctx: String,
        expected_min: usize,
        expected_max: usize,
        actual: usize,
    },
    Trap(String),
}

impl fmt::Display for StdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unimplemented { module, func } => write!(
                f,
                "{ERR_E_VM_STD_UNIMPLEMENTED}: `{module}.{func}` has no verified Gift VM implementation"
            ),
            Self::HostCapabilityDenied {
                module,
                func,
                reason,
            } => write!(
                f,
                "{ERR_E_VM_STD_HOST_CAPABILITY_DENIED}: `{module}.{func}` requires host capability ({reason})"
            ),
            Self::OutOfFuel { required, limit } => {
                write!(f, "out of fuel: required {required}, limit {limit}")
            }
            Self::ArityMismatch {
                ctx,
                expected_min,
                expected_max,
                actual,
            } => write!(
                f,
                "std intrinsic `{ctx}` expected {expected_min}..={expected_max} args, got {actual}"
            ),
            Self::Trap(msg) => f.write_str(msg),
        }
    }
}

impl Error for StdError {}

const fn pure_fixed(
    module: &'static str,
    func: &'static str,
    min_arity: usize,
    max_arity: usize,
) -> StdBinding {
    StdBinding {
        module,
        func,
        min_arity,
        max_arity,
        tier: StdExecutionTier::PureIntrinsic,
        var_fuel_divisor: 0,
    }
}

const fn pure_var(
    module: &'static str,
    func: &'static str,
    min_arity: usize,
    max_arity: usize,
    var_fuel_divisor: u64,
) -> StdBinding {
    StdBinding {
        module,
        func,
        min_arity,
        max_arity,
        tier: StdExecutionTier::PureIntrinsic,
        var_fuel_divisor,
    }
}

const fn host_only(
    module: &'static str,
    func: &'static str,
    min_arity: usize,
    max_arity: usize,
) -> StdBinding {
    StdBinding {
        module,
        func,
        min_arity,
        max_arity,
        tier: StdExecutionTier::HostCapabilityRequired,
        var_fuel_divisor: 0,
    }
}

/// Strictly sorted single `StdBinding` table covering all 19 `RustCrateIntrinsic`
/// modules (`(module, func)` in strict lexicographical order for `O(log N)` lookup).
pub const STD_BINDINGS: &[StdBinding] = &[
    // ---- 1. std.auth ----
    pure_fixed("std.auth", "_permission_label", 1, 1),
    pure_var("std.auth", "adjudicate_access", 2, 2, 32),
    host_only("std.auth", "adjudicate_with_store", 1, 1),
    pure_var("std.auth", "check_abac", 3, 3, 32),
    pure_fixed("std.auth", "check_rbac", 2, 2),
    pure_var("std.auth", "check_rebac", 2, 2, 32),
    pure_fixed("std.auth", "permission_rank", 1, 1),
    pure_fixed("std.auth", "role_rank", 1, 1),
    // ---- 2. std.bytes ----
    pure_fixed("std.bytes", "check_u8", 1, 1),
    pure_fixed("std.bytes", "decode_u16", 3, 3),
    pure_fixed("std.bytes", "decode_u32", 5, 5),
    pure_fixed("std.bytes", "encode_u16", 2, 2),
    pure_fixed("std.bytes", "encode_u32", 2, 2),
    pure_var("std.bytes", "rolling_checksum_step", 2, 2, 16),
    // ---- 3. std.codec ----
    pure_var("std.codec", "check_frame_dos_bounds", 2, 2, 32),
    host_only("std.codec", "decode_verified_gfcbor1", 3, 3),
    pure_fixed("std.codec", "default_dos_limits", 0, 0),
    pure_var("std.codec", "validate_manifest", 1, 1, 32),
    // ---- 4. std.collections ----
    pure_fixed("std.collections", "compare_collection_len", 2, 2),
    pure_var("std.collections", "count_bounded_range", 3, 3, 16),
    pure_fixed("std.collections", "policy_rank", 1, 1),
    pure_fixed("std.collections", "require_deterministic_backing", 1, 1),
    // ---- 5. std.cps ----
    host_only("std.cps", "finalize_axiom_a2_cutover", 1, 1),
    host_only("std.cps", "persist_verified_cps", 2, 2),
    pure_var("std.cps", "verify_snapshot_integrity", 2, 2, 32),
    // ---- 6. std.crypto ----
    pure_var("std.crypto", "hash_blake3_domain", 2, 2, 16),
    pure_var("std.crypto", "hash_sha256_domain", 2, 2, 16),
    host_only("std.crypto", "open_secret_envelope", 3, 3),
    host_only("std.crypto", "seal_secret_envelope", 6, 6),
    pure_var("std.crypto", "validate_domain", 1, 1, 32),
    pure_var("std.crypto", "verify_digest_ct", 2, 2, 16),
    // ---- 7. std.decimal ----
    pure_fixed("std.decimal", "_pow10", 1, 1),
    pure_fixed("std.decimal", "add_decimal", 2, 2),
    pure_fixed("std.decimal", "compare_decimal", 2, 2),
    pure_fixed("std.decimal", "decimal_abs", 1, 1),
    pure_fixed("std.decimal", "decimal_zero", 1, 1),
    pure_fixed("std.decimal", "div_round", 3, 3),
    pure_fixed("std.decimal", "hamilton_split_two", 3, 3),
    pure_fixed("std.decimal", "mul_round", 3, 3),
    pure_fixed("std.decimal", "rescale", 3, 3),
    pure_fixed("std.decimal", "round_decimal", 2, 2),
    pure_fixed("std.decimal", "sub_decimal", 2, 2),
    // ---- 8. std.float ----
    pure_fixed("std.float", "add", 2, 2),
    pure_fixed("std.float", "canonicalize_bits", 1, 1),
    pure_fixed("std.float", "div", 2, 2),
    pure_fixed("std.float", "from_dec", 1, 1),
    pure_fixed("std.float", "mul", 2, 2),
    pure_fixed("std.float", "require_finite", 2, 2),
    pure_fixed("std.float", "sub", 2, 2),
    pure_fixed("std.float", "total_cmp", 2, 2),
    pure_fixed("std.float", "total_order_key", 1, 1),
    // ---- 9. std.json ----
    pure_var("std.json", "canonical_keys", 1, 2, 16),
    pure_var("std.json", "canonicalize", 1, 2, 16),
    pure_fixed("std.json", "default_json_budget", 0, 0),
    pure_fixed("std.json", "is_scalar_kind", 1, 1),
    pure_fixed("std.json", "validate_json_depth", 2, 2),
    // ---- 10. std.math ----
    pure_fixed("std.math", "_pow10_scaled", 1, 1),
    pure_fixed("std.math", "abs_int", 1, 1),
    pure_fixed("std.math", "checked_add", 4, 4),
    pure_fixed("std.math", "checked_sub", 4, 4),
    pure_fixed("std.math", "clamp_int_bounded", 3, 3),
    pure_fixed("std.math", "compare_fixed", 2, 2),
    pure_fixed("std.math", "fixed_div_round", 3, 3),
    pure_fixed("std.math", "fixed_make", 2, 2),
    pure_fixed("std.math", "fixed_mul_round", 3, 3),
    pure_fixed("std.math", "max_int", 2, 2),
    pure_fixed("std.math", "min_int", 2, 2),
    pure_fixed("std.math", "saturating_add", 4, 4),
    pure_fixed("std.math", "saturating_sub", 4, 4),
    // ---- 11. std.mem ----
    pure_fixed("std.mem", "align_up", 2, 2),
    pure_fixed("std.mem", "check_slab_handle", 2, 2),
    pure_fixed("std.mem", "is_valid_alignment", 1, 1),
    pure_fixed("std.mem", "verify_disjoint_spans", 2, 2),
    // ---- 12. std.observe ----
    pure_var("std.observe", "check_log_redaction", 1, 1, 32),
    host_only("std.observe", "finish_and_emit_span", 1, 1),
    host_only("std.observe", "flush_metric_counter", 4, 4),
    host_only("std.observe", "record_safe_log", 1, 1),
    pure_fixed("std.observe", "severity_rank", 1, 1),
    // ---- 13. std.path ----
    pure_var("std.path", "is_safe_segment", 1, 1, 16),
    pure_fixed("std.path", "join_depth", 2, 2),
    pure_var("std.path", "join_path", 2, 2, 16),
    pure_fixed("std.path", "max_path_depth", 0, 0),
    pure_var("std.path", "normalize_depth", 4, 4, 16),
    pure_var("std.path", "normalize_path", 1, 1, 16),
    // ---- 14. std.reconcile ----
    pure_fixed("std.reconcile", "abs_diff", 2, 2),
    pure_var("std.reconcile", "classify_tri_snapshot", 2, 2, 32),
    pure_fixed("std.reconcile", "compute_three_way_drift", 1, 1),
    pure_fixed("std.reconcile", "max_int", 2, 2),
    host_only("std.reconcile", "reconcile_batch_or_halt", 2, 2),
    // ---- 15. std.regex ----
    pure_var("std.regex", "is_match_bounded", 2, 3, 16),
    pure_fixed("std.regex", "make_regex_span", 3, 3),
    pure_fixed("std.regex", "span_length", 1, 1),
    pure_fixed("std.regex", "validate_no_backreference", 1, 1),
    pure_fixed("std.regex", "validate_state_budget", 2, 2),
    // ---- 16. std.saga ----
    pure_fixed("std.saga", "belnap_join", 2, 2),
    pure_fixed("std.saga", "evaluate_ctd_action", 1, 1),
    host_only("std.saga", "execute_guarded_compensation", 1, 1),
    // ---- 17. std.security ----
    pure_fixed("std.security", "check_flow_non_interference", 4, 4),
    pure_fixed("std.security", "conf_rank", 1, 1),
    pure_fixed("std.security", "endorse_verified", 2, 2),
    pure_fixed("std.security", "integ_rank", 1, 1),
    pure_fixed("std.security", "join_conf", 2, 2),
    pure_fixed("std.security", "join_integ", 2, 2),
    pure_var("std.security", "validate_authz_proof", 2, 2, 32),
    pure_var("std.security", "validate_principal_clearance", 2, 2, 32),
    pure_fixed("std.security", "wrap_secret", 1, 1),
    pure_fixed("std.security", "wrap_untrusted", 1, 1),
    // ---- 18. std.simd ----
    pure_fixed("std.simd", "add_i64x4", 2, 2),
    pure_fixed("std.simd", "clamp_i32", 1, 1),
    pure_fixed("std.simd", "extract_lane4", 2, 2),
    pure_fixed("std.simd", "lane_select", 3, 3),
    pure_fixed("std.simd", "mul_i64x4", 2, 2),
    pure_fixed("std.simd", "reduce_sum_i64x4", 1, 1),
    pure_fixed("std.simd", "saturating_add_i32x8", 2, 2),
    pure_fixed("std.simd", "splat_i32x8", 1, 1),
    pure_fixed("std.simd", "splat_i64x4", 1, 1),
    // ---- 19. std.text ----
    pure_fixed("std.text", "check_char_boundary", 3, 3),
    pure_fixed("std.text", "compare_text_len", 2, 2),
    pure_fixed("std.text", "is_utf8_continuation_byte", 1, 1),
    pure_fixed("std.text", "norm_form_rank", 1, 1),
    pure_fixed("std.text", "require_norm_form", 2, 2),
    pure_var("std.text", "scan_prefix_limit", 3, 3, 16),
];

/// Looks up a binding in [`STD_BINDINGS`] in `O(log N)` deterministic time.
#[must_use]
pub fn lookup_std_binding(module: &str, func: &str) -> Option<&'static StdBinding> {
    STD_BINDINGS
        .binary_search_by(|entry| (entry.module, entry.func).cmp(&(module, func)))
        .ok()
        .and_then(|idx| STD_BINDINGS.get(idx))
}

/// Returns `true` if `module` is one of the 19 `RustCrateIntrinsic` modules
/// backed by `gift-vm::stdlib`.
#[must_use]
pub fn is_implemented_std_module(module: &str) -> bool {
    STD_IMPLEMENTED_MODULES.binary_search(&module).is_ok()
}

/// Computes the deterministic fuel breakdown (`base_fuel = 2 + arity`, plus
/// input-length-dependent `var_fuel`) for an intrinsic call.
#[must_use]
pub fn compute_std_fuel(module: &str, func: &str, args: &[StdVal]) -> StdFuelCost {
    let base_fuel = 2_u64.saturating_add(args.len() as u64);
    let Some(binding) = lookup_std_binding(module, func) else {
        return StdFuelCost {
            base_fuel,
            var_fuel: 0,
        };
    };
    if binding.var_fuel_divisor == 0 {
        return StdFuelCost {
            base_fuel,
            var_fuel: 0,
        };
    }
    let units = measure_input_units(module, func, args);
    let var_fuel = if units == 0 {
        0
    } else {
        units.div_ceil(binding.var_fuel_divisor)
    };
    StdFuelCost {
        base_fuel,
        var_fuel,
    }
}

/// Convenience helper returning only the variable-length fuel component (`var_fuel`).
#[must_use]
pub fn std_var_fuel(module: &str, func: &str, args: &[StdVal]) -> u64 {
    compute_std_fuel(module, func, args).var_fuel
}

fn measure_val_bytes(val: &StdVal, depth: usize) -> u64 {
    if depth > 16 {
        return 0;
    }
    match val {
        StdVal::Str(s) => s.len() as u64,
        StdVal::Record(map) => map.iter().fold(0_u64, |acc, (k, v)| {
            acc.saturating_add(k.len() as u64)
                .saturating_add(measure_val_bytes(v, depth + 1))
        }),
        StdVal::Int(_) | StdVal::Bool(_) | StdVal::Enum { .. } => 0,
    }
}

fn measure_input_units(module: &str, func: &str, args: &[StdVal]) -> u64 {
    let explicit_count = match (module, func) {
        ("std.bytes", "rolling_checksum_step") => match args.first() {
            Some(StdVal::Int(n)) if *n > 0 => u64::try_from(*n).unwrap_or(u64::MAX),
            _ => 0,
        },
        ("std.text", "scan_prefix_limit") => match args.get(1) {
            Some(StdVal::Int(n)) if *n > 0 => u64::try_from(*n).unwrap_or(u64::MAX),
            _ => 0,
        },
        ("std.collections", "count_bounded_range") => match (args.first(), args.get(1)) {
            (Some(StdVal::Int(start)), Some(StdVal::Int(end))) if *end > *start => {
                let diff = end.saturating_sub(*start);
                u64::try_from(diff).unwrap_or(u64::MAX)
            }
            _ => 0,
        },
        _ => 0,
    };
    let payload_bytes = args.iter().fold(0_u64, |acc, arg| {
        acc.saturating_add(measure_val_bytes(arg, 0))
    });
    explicit_count.saturating_add(payload_bytes)
}

/// Executes a registered `std.<module>.<func>` intrinsic deterministically,
/// returning `(result_value, fuel_cost)`.
pub fn execute_std_binding(
    module: &str,
    func: &str,
    args: &[StdVal],
) -> Result<(StdVal, StdFuelCost), StdError> {
    let Some(binding) = lookup_std_binding(module, func) else {
        return Err(StdError::Unimplemented {
            module: module.to_string(),
            func: func.to_string(),
        });
    };

    if binding.tier == StdExecutionTier::HostCapabilityRequired {
        return Err(StdError::HostCapabilityDenied {
            module: module.to_string(),
            func: func.to_string(),
            reason: "port-backed host operation is disabled in pure deterministic VM".to_string(),
        });
    }

    if args.len() < binding.min_arity || args.len() > binding.max_arity {
        return Err(StdError::ArityMismatch {
            ctx: format!("{module}.{func}"),
            expected_min: binding.min_arity,
            expected_max: binding.max_arity,
            actual: args.len(),
        });
    }

    let fuel = compute_std_fuel(module, func, args);
    let value = match module {
        "std.math" | "std.decimal" | "std.float" | "std.simd" => {
            numerics::dispatch(module, func, args)?
        }
        "std.text" | "std.bytes" | "std.path" | "std.json" | "std.regex" | "std.collections"
        | "std.codec" => data::dispatch(module, func, args)?,
        "std.crypto" | "std.security" | "std.auth" | "std.cps" | "std.mem" | "std.observe"
        | "std.reconcile" | "std.saga" => systems::dispatch(module, func, args)?,
        _ => {
            return Err(StdError::Unimplemented {
                module: module.to_string(),
                func: func.to_string(),
            });
        }
    };
    Ok((value, fuel))
}

/// Executes a registered `std.<module>.<func>` intrinsic under an explicit fuel
/// limit, rejecting with [`StdError::OutOfFuel`] before running variable-length
/// work when `fuel_cost.total() > fuel_limit`.
pub fn execute_std_binding_with_fuel(
    module: &str,
    func: &str,
    args: &[StdVal],
    fuel_limit: u64,
) -> Result<(StdVal, StdFuelCost), StdError> {
    let fuel = compute_std_fuel(module, func, args);
    if fuel.total() > fuel_limit {
        return Err(StdError::OutOfFuel {
            required: fuel.total(),
            limit: fuel_limit,
        });
    }
    execute_std_binding(module, func, args)
}

// ---- Shared panic-free argument extraction helpers ----

pub(crate) fn expect_int(args: &[StdVal], idx: usize, ctx: &str) -> Result<i128, StdError> {
    match args.get(idx) {
        Some(StdVal::Int(v)) => Ok(*v),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Int at arg {idx}, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Int argument at index {idx}"
        ))),
    }
}

pub(crate) fn expect_bool(args: &[StdVal], idx: usize, ctx: &str) -> Result<bool, StdError> {
    match args.get(idx) {
        Some(StdVal::Bool(b)) => Ok(*b),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Bool at arg {idx}, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Bool argument at index {idx}"
        ))),
    }
}

pub(crate) fn expect_str<'a>(args: &'a [StdVal], idx: usize, ctx: &str) -> Result<&'a str, StdError> {
    match args.get(idx) {
        Some(StdVal::Str(s)) => Ok(s.as_str()),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Str at arg {idx}, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Str argument at index {idx}"
        ))),
    }
}

pub(crate) fn expect_record<'a>(
    args: &'a [StdVal],
    idx: usize,
    ctx: &str,
) -> Result<&'a BTreeMap<String, StdVal>, StdError> {
    match args.get(idx) {
        Some(StdVal::Record(map)) => Ok(map),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Record at arg {idx}, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Record argument at index {idx}"
        ))),
    }
}

pub(crate) fn rec_int(
    map: &BTreeMap<String, StdVal>,
    field: &str,
    ctx: &str,
) -> Result<i128, StdError> {
    match map.get(field) {
        Some(StdVal::Int(v)) => Ok(*v),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Int field `{field}`, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Int field `{field}`"
        ))),
    }
}

pub(crate) fn rec_bool(
    map: &BTreeMap<String, StdVal>,
    field: &str,
    ctx: &str,
) -> Result<bool, StdError> {
    match map.get(field) {
        Some(StdVal::Bool(b)) => Ok(*b),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Bool field `{field}`, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Bool field `{field}`"
        ))),
    }
}

pub(crate) fn rec_str<'a>(
    map: &'a BTreeMap<String, StdVal>,
    field: &str,
    ctx: &str,
) -> Result<&'a str, StdError> {
    match map.get(field) {
        Some(StdVal::Str(s)) => Ok(s.as_str()),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Str field `{field}`, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Str field `{field}`"
        ))),
    }
}

pub(crate) fn rec_record<'a>(
    map: &'a BTreeMap<String, StdVal>,
    field: &str,
    ctx: &str,
) -> Result<&'a BTreeMap<String, StdVal>, StdError> {
    match map.get(field) {
        Some(StdVal::Record(inner)) => Ok(inner),
        Some(other) => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` expected Record field `{field}`, got {other:?}"
        ))),
        None => Err(StdError::Trap(format!(
            "std intrinsic `{ctx}` missing Record field `{field}`"
        ))),
    }
}

pub(crate) fn cmp_to_i128(ord: std::cmp::Ordering) -> i128 {
    match ord {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}
