// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-073:EB-3)

//! Canonical `std.prelude` and 34-Module `std.*` Static Signature Registry for Gift 0.1.0.
//!
//! Provides a strictly deterministic, zero-`unsafe` static registry of:
//!
//!   Auto-imported `std.prelude` types, constructors, and coherent effects
//!
//!   Canonical P1 core prelude symbols (`CORE_P1_PRELUDE_SYMBOLS`) eliminating
//!   repetitive top-of-file `bind` boilerplate in `.gift` sources
//!
//!   Zero-keyword deterministic bounded iteration method combinators
//!   (`DETERMINISTIC_ITER_COMBINATORS`)
//!
//!   All 34 on-disk `std.*` modules: 30 canonical modules plus `std.ffi` and `std.test`
//!   helpers and the 2 core kernel modules (`std.core`, `std.security`)
//!
//!   Layer-2 function signatures (`StdFnSig`) encoding required effect capabilities
//!   and taint-boundary (`returns_untrusted`) contracts.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Zero ambient authority: every effectful or boundary-crossing call declares its
//!   exact `required_effect` and whether its return value is wrapped in `Untrusted<T>`.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Static Layer-2 signature record for a canonical Gift 0.1.0 standard-library function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct StdFnSig {
    /// Canonical module path (e.g. `"std.db"`, `"std.ai"`, `"std.ffi"`).
    pub module: &'static str,
    /// Unqualified function name within `module` (e.g. `"commit_serializable_idempotent"`, `"evaluate_policy_gate"`, `"call_zone_c_adapter"`).
    pub name: &'static str,
    /// Parameter list as declared in the canonical `std/*.gift` source.
    pub params: &'static str,
    /// Return type as declared in the canonical `std/*.gift` source.
    pub return_ty: &'static str,
    /// Required Layer-2 effect capability (e.g. `"Pure"`, `"Db"`, `"ModelGateway, HitlReviewQueue"`, `"ZoneCHost"`).
    pub required_effect: &'static str,
    /// `true` when the return value crosses an untrusted boundary and must be typed `Untrusted<T>`.
    pub returns_untrusted: bool,
}

impl StdFnSig {
    /// Constructs a backwards-compatible `StdFnSig` constant entry with empty parameter and return-type strings.
    pub const fn new(
        module: &'static str,
        name: &'static str,
        required_effect: &'static str,
        returns_untrusted: bool,
    ) -> Self {
        Self {
            module,
            name,
            params: "",
            return_ty: "",
            required_effect,
            returns_untrusted,
        }
    }

    /// Constructs a complete `StdFnSig` constant entry including source-aligned `params` and `return_ty`.
    pub const fn with_signature(
        module: &'static str,
        name: &'static str,
        params: &'static str,
        return_ty: &'static str,
        required_effect: &'static str,
        returns_untrusted: bool,
    ) -> Self {
        Self {
            module,
            name,
            params,
            return_ty,
            required_effect,
            returns_untrusted,
        }
    }
}

/// The 30 canonical `std.*` modules frozen for Gift v1.0.
pub const CANONICAL_STD_MODULES: [&str; 30] = [
    "std.mem",
    "std.collections",
    "std.math",
    "std.decimal",
    "std.units",
    "std.text",
    "std.bytes",
    "std.simd",
    "std.sync",
    "std.task",
    "std.stream",
    "std.time",
    "std.cron",
    "std.cps",
    "std.saga",
    "std.codec",
    "std.db",
    "std.events",
    "std.search",
    "std.analytics",
    "std.cdc",
    "std.reconcile",
    "std.net",
    "std.http",
    "std.auth",
    "std.crypto",
    "std.observe",
    "std.env",
    "std.ai",
    "std.ui",
];

/// Helper `std.*` modules registered alongside the 30 canonical modules.
pub const HELPER_STD_MODULES: [&str; 2] = ["std.ffi", "std.test"];

/// Core kernel `std.*` modules registered alongside the 30 canonical and 2 helper modules
/// to achieve 34/34 1:1 parity with `std/*.gift` on disk.
pub const CORE_KERNEL_STD_MODULES: [&str; 2] = ["std.core", "std.security"];

/// Minimal auto-imported `std.prelude` types, constructors, and coherent effects.
///
/// Scoped authority effects (`Db`, `Http`, `Clock`, `Ai`, `Ffi`, etc.) are intentionally
/// excluded and require explicit `bind std.*` imports.
pub const STD_PRELUDE_SYMBOLS: [&str; 35] = [
    "Unit",
    "Bool",
    "Int",
    "UInt",
    "Byte",
    "Char",
    "Float64",
    "Never",
    "ScaledI64",
    "RoundMode",
    "Text",
    "Bytes",
    "List",
    "Map",
    "Set",
    "Option",
    "Some",
    "None",
    "Result",
    "Ok",
    "Err",
    "Range",
    "Iter",
    "Ordering",
    "Less",
    "Equal",
    "Greater",
    "Untrusted",
    "view",
    "Eq",
    "Ord",
    "Hash",
    "Display",
    "Debug",
    "Into",
];

/// Canonical P1 core auto-imported prelude symbols available in every `.gift`
/// source file without repetitive top-of-file `bind` import boilerplate.
///
/// Scoped authority effects (`Db`, `Http`, `Clock`, `Ai`, `Ffi`, etc.) remain
/// strictly excluded and require explicit capability imports.
pub const CORE_P1_PRELUDE_SYMBOLS: [&str; 9] = [
    "Untrusted",
    "Outcome",
    "Option",
    "Result",
    "Decimal",
    "HalfEven",
    "Text",
    "Bytes",
    "Unit",
];

/// Zero-keyword deterministic bounded iteration method combinators registered on
/// Gift iterators and ranges:
///
///   `.rev()`
///
///   `.step(n)`
///
///   `.indexed()`
///
///   `.take(n)`
///
///   `.filter(...)`
///
///   `.map(...)`
///
///   `.fold(...)`
pub const DETERMINISTIC_ITER_COMBINATORS: [&str; 7] =
    ["rev", "step", "indexed", "take", "filter", "map", "fold"];

/// Complete static table of all 34 `std.*` module function signatures (30 canonical, `std.ffi`, `std.test`, `std.core`, and `std.security`),
/// 1:1 aligned with every top-level `fn` declaration in `std/*.gift` (zero ghost APIs).
pub const STD_FN_SIGNATURES: &[StdFnSig] = &[
    // 1. std.mem
    StdFnSig::with_signature(
        "std.mem",
        "is_valid_alignment",
        "align_bytes: Int",
        "Bool",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.mem",
        "align_up",
        "offset: Int, align_bytes: Int",
        "Outcome<Int, MemError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.mem",
        "verify_disjoint_spans",
        "left: RegionSpan, right: RegionSpan",
        "Outcome<(), MemError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.mem",
        "check_slab_handle",
        "handle: SlabHandle, capacity_slots: Int",
        "Outcome<(), MemError>",
        "Pure",
        false,
    ),
    // 2. std.collections
    StdFnSig::with_signature(
        "std.collections",
        "require_deterministic_backing",
        "uses_hash_table: Bool",
        "Outcome<Bool, CollectionError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.collections",
        "policy_rank",
        "policy: OrderPolicy",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.collections",
        "count_bounded_range",
        "start: Int, end: Int, cap: Int",
        "Outcome<Int, CollectionError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.collections",
        "compare_collection_len",
        "left_len: Int, right_len: Int",
        "Ordering",
        "Pure",
        false,
    ),
    // 3. std.math
    StdFnSig::with_signature("std.math", "abs_int", "value: Int", "Int", "Pure", false),
    StdFnSig::with_signature(
        "std.math",
        "min_int",
        "left: Int, right: Int",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "max_int",
        "left: Int, right: Int",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "clamp_int_bounded",
        "value: Int, lo: Int, hi: Int",
        "Outcome<Int, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "checked_add",
        "left: Int, right: Int, min_val: Int, max_val: Int",
        "Outcome<Int, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "checked_sub",
        "left: Int, right: Int, min_val: Int, max_val: Int",
        "Outcome<Int, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "saturating_add",
        "left: Int, right: Int, min_val: Int, max_val: Int",
        "Outcome<Int, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "saturating_sub",
        "left: Int, right: Int, min_val: Int, max_val: Int",
        "Outcome<Int, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "_pow10_scaled",
        "exp: Int",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "fixed_make",
        "raw: Int, scale: Int",
        "Outcome<FixedScaled, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "fixed_mul_round",
        "left: FixedScaled, right: FixedScaled, mode: RoundMode",
        "Outcome<FixedScaled, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "fixed_div_round",
        "numerator: FixedScaled, denominator: FixedScaled, mode: RoundMode",
        "Outcome<FixedScaled, MathError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.math",
        "compare_fixed",
        "left: FixedScaled, right: FixedScaled",
        "Outcome<Ordering, MathError>",
        "Pure",
        false,
    ),
    // 4. std.decimal
    StdFnSig::with_signature(
        "std.decimal",
        "decimal_zero",
        "scale: Int",
        "Outcome<Decimal, DecimalError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.decimal",
        "decimal_abs",
        "d: Decimal",
        "Decimal",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.decimal",
        "add_decimal",
        "left: Decimal, right: Decimal",
        "Outcome<Decimal, DecimalError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.decimal",
        "sub_decimal",
        "left: Decimal, right: Decimal",
        "Outcome<Decimal, DecimalError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.decimal",
        "compare_decimal",
        "left: Decimal, right: Decimal",
        "Outcome<Ordering, DecimalError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.decimal",
        "round_decimal",
        "value: Decimal, mode: RoundMode",
        "Decimal",
        "Pure",
        false,
    ),
    StdFnSig::with_signature("std.decimal", "_pow10", "exp: Int", "Int", "Pure", false),
    StdFnSig::with_signature(
        "std.decimal",
        "mul_round",
        "left: Decimal, right: Decimal, mode: RoundMode",
        "Outcome<Decimal, DecimalError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.decimal",
        "div_round",
        "numerator: Decimal, denominator: Decimal, mode: RoundMode",
        "Outcome<Decimal, DecimalError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.decimal",
        "hamilton_split_two",
        "total: Decimal, weight_left: Int, weight_right: Int",
        "Outcome<DecimalPair, DecimalError>",
        "Pure",
        false,
    ),
    // 5. std.units
    StdFnSig::with_signature(
        "std.units",
        "make_distance_meters",
        "raw: Int",
        "Outcome<DistanceMeters, UnitError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "make_time_seconds",
        "raw: Int",
        "Outcome<TimeSeconds, UnitError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "make_time_millis",
        "raw: Int",
        "Outcome<TimeMillis, UnitError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "make_rate_bps",
        "raw: Int",
        "Outcome<RateBps, UnitError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "make_money_cents",
        "raw: Int",
        "Outcome<MoneyCents, UnitError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "apply_bps_to_cents",
        "principal: MoneyCents, rate: RateBps, mode: RoundMode",
        "MoneyCents",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "speed_meters_per_second",
        "distance: DistanceMeters, elapsed: TimeSeconds",
        "Outcome<Int, UnitError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "unit_scale_to_base",
        "kind: UnitKind",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.units",
        "accumulate_millis_ticks",
        "tick_count: Int, step: TimeMillis",
        "Outcome<TimeMillis, UnitError>",
        "Pure",
        false,
    ),
    // 6. std.text
    StdFnSig::with_signature(
        "std.text",
        "is_utf8_continuation_byte",
        "byte_val: Int",
        "Bool",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.text",
        "check_char_boundary",
        "byte_val: Int, offset: Int, byte_len: Int",
        "Outcome<Int, TextError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.text",
        "norm_form_rank",
        "form: NormForm",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.text",
        "require_norm_form",
        "slice: TextSlice, expected: NormForm",
        "Outcome<TextSlice, TextError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.text",
        "scan_prefix_limit",
        "text_bytes: Int, prefix_bytes: Int, max_scan: Int",
        "Outcome<Int, TextError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.text",
        "compare_text_len",
        "left: TextSlice, right: TextSlice",
        "Ordering",
        "Pure",
        false,
    ),
    // 7. std.bytes
    StdFnSig::with_signature(
        "std.bytes",
        "check_u8",
        "value: Int",
        "Outcome<Int, BytesError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.bytes",
        "encode_u16",
        "value: Int, endian: Endian",
        "Outcome<EncodedU16, BytesError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.bytes",
        "decode_u16",
        "b0: Int, b1: Int, endian: Endian",
        "Outcome<Int, BytesError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.bytes",
        "encode_u32",
        "value: Int, endian: Endian",
        "Outcome<EncodedU32, BytesError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.bytes",
        "decode_u32",
        "b0: Int, b1: Int, b2: Int, b3: Int, endian: Endian",
        "Outcome<Int, BytesError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.bytes",
        "rolling_checksum_step",
        "byte_count: Int, seed: Int",
        "Outcome<Int, BytesError>",
        "Pure",
        false,
    ),
    // 8. std.simd
    StdFnSig::with_signature("std.simd", "clamp_i32", "value: Int", "Int", "Pure", false),
    StdFnSig::with_signature(
        "std.simd",
        "splat_i64x4",
        "value: Int",
        "Lane4I64",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.simd",
        "splat_i32x8",
        "value: Int",
        "Lane8I32",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.simd",
        "add_i64x4",
        "left: Lane4I64, right: Lane4I64",
        "Lane4I64",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.simd",
        "mul_i64x4",
        "left: Lane4I64, right: Lane4I64",
        "Lane4I64",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.simd",
        "reduce_sum_i64x4",
        "vec: Lane4I64",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.simd",
        "lane_select",
        "mask: LaneMask4, on_true: Lane4I64, on_false: Lane4I64",
        "Lane4I64",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.simd",
        "saturating_add_i32x8",
        "left: Lane8I32, right: Lane8I32",
        "Lane8I32",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.simd",
        "extract_lane4",
        "vec: Lane4I64, index: Int",
        "Outcome<Int, SimdError>",
        "Pure",
        false,
    ),
    // 9. std.sync
    StdFnSig::with_signature(
        "std.sync",
        "acquire_and_verify_lease",
        "resource_id: Text, holder_id: Text, ttl_ms: Int, min_seq: Int",
        "Outcome<FencingToken, SyncError>",
        "LockService",
        false,
    ),
    // 10. std.task
    StdFnSig::with_signature(
        "std.task",
        "check_token_active",
        "token: CancellationToken, task_id: Int",
        "Outcome<(), TaskError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.task",
        "combine_task_outcomes",
        "left: Outcome<T, TaskError>, right: Outcome<T, TaskError>",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.task",
        "spawn_bounded_task",
        "scope_id: Int, name: Text, budget_ms: Int, token: CancellationToken",
        "Outcome<TaskHandle, TaskError>",
        "TaskRuntime",
        false,
    ),
    StdFnSig::with_signature(
        "std.task",
        "await_with_cancellation",
        "handle: TaskHandle, token: CancellationToken",
        "Outcome<TaskStatus, TaskError>",
        "TaskRuntime",
        false,
    ),
    // 11. std.stream
    StdFnSig::with_signature(
        "std.stream",
        "validate_chunk",
        "chunk: StreamChunk",
        "Outcome<(), StreamError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.stream",
        "route_chunk_or_quarantine",
        "chunk: StreamChunk, attempts: Int, max_retries: Int, now_ms: Int, failure_reason: Text",
        "Outcome<StreamStatus, StreamError>",
        "StreamBroker",
        false,
    ),
    // 12. std.time
    StdFnSig::with_signature(
        "std.time",
        "duration_from_ms",
        "ms: Int",
        "Outcome<Duration, TimeError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.time",
        "require_monotonic_for_lease",
        "source: ClockSource",
        "Outcome<Bool, TimeError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.time",
        "acquire_lease_window",
        "ttl: Duration",
        "Outcome<LeaseWindow, TimeError>",
        "MonotonicClock",
        false,
    ),
    StdFnSig::with_signature(
        "std.time",
        "repeat_duration",
        "count: Int, step: Duration",
        "Outcome<Duration, TimeError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.time",
        "compare_duration",
        "left: Duration, right: Duration",
        "Ordering",
        "Pure",
        false,
    ),
    // 13. std.cron
    StdFnSig::with_signature(
        "std.cron",
        "next_scheduled_slot",
        "last_slot_ms: Int, interval_ms: Int",
        "Outcome<Int, CronError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.cron",
        "verify_lease_freshness",
        "lease: CronLease, now_ms: Int",
        "Outcome<(), CronError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.cron",
        "check_reentry_window",
        "job_id: Text, last_fired_ms: Int, reentry_window_ms: Int, now_ms: Int",
        "Outcome<(), CronError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.cron",
        "trigger_cron_tick",
        "manifest: CronManifest, holder_id: Text, last_fired_ms: Int, scheduled_ms: Int, tick_seq: Int",
        "Outcome<CronTick, CronError>",
        "CronClock, CronLeaseStore",
        false,
    ),
    // 14. std.cps
    StdFnSig::with_signature(
        "std.cps",
        "verify_snapshot_integrity",
        "snapshot: PersistedCps, active_epoch: EpochId",
        "Outcome<(), CpsError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.cps",
        "persist_verified_cps",
        "snapshot: PersistedCps, active_epoch: EpochId",
        "Outcome<Int, CpsError>",
        "CpsStore",
        false,
    ),
    StdFnSig::with_signature(
        "std.cps",
        "finalize_axiom_a2_cutover",
        "receipt: DrainReceipt",
        "Outcome<MigrationPhase, CpsError>",
        "CpsStore",
        false,
    ),
    // 15. std.saga
    StdFnSig::with_signature(
        "std.saga",
        "belnap_join",
        "left: BelnapTruth, right: BelnapTruth",
        "BelnapTruth",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.saga",
        "evaluate_ctd_action",
        "voucher: BelnapVoucher",
        "SagaAction",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.saga",
        "execute_guarded_compensation",
        "voucher: BelnapVoucher",
        "Outcome<VoucherState, SagaError>",
        "SagaCoordinator",
        false,
    ),
    // 16. std.codec
    StdFnSig::with_signature(
        "std.codec",
        "default_dos_limits",
        "",
        "DosLimits",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.codec",
        "validate_manifest",
        "manifest: SchemaWireManifest",
        "Outcome<SchemaWireManifest, CodecError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.codec",
        "check_frame_dos_bounds",
        "frame: EncodedFrame, limits: DosLimits",
        "Outcome<EncodedFrame, CodecError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.codec",
        "decode_verified_gfcbor1",
        "raw: Untrusted<EncodedFrame>, expected: SchemaWireManifest, limits: DosLimits",
        "Outcome<Verified<EncodedFrame>, CodecError>",
        "CanonicalCodec",
        false,
    ),
    // 17. std.db
    StdFnSig::with_signature(
        "std.db",
        "isolation_rank",
        "level: IsolationLevel",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.db",
        "verify_tx_tenant",
        "tx: TxHandle, token: IdempotencyToken",
        "Outcome<(), DbError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.db",
        "verify_occ_version",
        "expected: Int, actual: OccVersion",
        "Outcome<(), DbError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.db",
        "commit_serializable_idempotent",
        "ctx: TenantContext, entity_id: Text, token: IdempotencyToken",
        "Outcome<CommitReceipt, DbError>",
        "Db",
        false,
    ),
    // 18. std.events
    StdFnSig::with_signature(
        "std.events",
        "validate_envelope",
        "env: EventEnvelope",
        "Outcome<(), EventError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.events",
        "publish_transactional",
        "env: EventEnvelope",
        "Outcome<DeliveryStatus, EventError>",
        "Outbox",
        false,
    ),
    StdFnSig::with_signature(
        "std.events",
        "handle_inbox_or_quarantine",
        "env: EventEnvelope, attempts: Int, max_attempts: Int, now_ms: Int, failure_reason: Text",
        "Outcome<DeliveryStatus, EventError>",
        "Inbox",
        false,
    ),
    // 19. std.search
    StdFnSig::with_signature(
        "std.search",
        "compare_hits_deterministic",
        "left: SearchHit, right: SearchHit",
        "Ordering",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.search",
        "validate_search_query",
        "req: SearchQuery, hard_cap: Int",
        "Outcome<(), SearchError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.search",
        "verify_search_page",
        "wrapped: Untrusted<SearchPage>, budget: QueryBudget",
        "Outcome<SearchPage, SearchError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.search",
        "search_bounded",
        "req: SearchQuery, hard_cap: Int",
        "Outcome<SearchPage, SearchError>",
        "SearchIndex",
        false,
    ),
    // 20. std.analytics
    StdFnSig::with_signature(
        "std.analytics",
        "validate_window",
        "win: AggWindow",
        "Outcome<(), AnalyticsError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.analytics",
        "quantile_rank_ceil",
        "total_count: Int, quantile_bps: Int",
        "Outcome<Int, AnalyticsError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.analytics",
        "record_and_rollup",
        "fact: FactRecord, win: AggWindow, quantile_bps: Int",
        "Outcome<QuantileSummary, AnalyticsError>",
        "AnalyticsStore",
        false,
    ),
    // 21. std.cdc
    StdFnSig::with_signature(
        "std.cdc",
        "verify_cdc_event",
        "raw: Untrusted<CdcEvent>, max_bytes: Int",
        "Outcome<CdcEvent, CdcError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.cdc",
        "project_event",
        "ev: CdcEvent, current_version: Int",
        "TableProjection",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.cdc",
        "consume_and_project",
        "stream_name: Text, after_lsn: Int, current_version: Int, max_bytes: Int, now_ms: Int",
        "Outcome<ProjectionStatus, CdcError>",
        "WalSource, ProjectionSink",
        false,
    ),
    // 22. std.reconcile
    StdFnSig::with_signature(
        "std.reconcile",
        "abs_diff",
        "left: Int, right: Int",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.reconcile",
        "max_int",
        "left: Int, right: Int",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.reconcile",
        "compute_three_way_drift",
        "snap: TriLedgerSnapshot",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.reconcile",
        "classify_tri_snapshot",
        "snap: TriLedgerSnapshot, threshold: CanaryThreshold",
        "ReconcileReport",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.reconcile",
        "reconcile_batch_or_halt",
        "batch_id: Text, threshold: CanaryThreshold",
        "Outcome<ReconcileReport, ReconcileError>",
        "LedgerReconciler",
        false,
    ),
    // 23. std.net
    StdFnSig::with_signature(
        "std.net",
        "http_send_bounded",
        "req: HttpRequest, max_body_bytes: Int",
        "Outcome<HttpResponse, NetError>",
        "HttpClient",
        false,
    ),
    StdFnSig::with_signature(
        "std.net",
        "http_fetch_untrusted",
        "host: Text, path: Text, max_response_bytes: Int",
        "Outcome<Untrusted<HttpResponse>, NetError>",
        "HttpClient",
        true,
    ),
    StdFnSig::with_signature(
        "std.net",
        "rpc_call_bounded",
        "req: RpcRequest, max_payload_bytes: Int",
        "Outcome<RpcResponse, NetError>",
        "RpcClient",
        false,
    ),
    // 24. std.http
    StdFnSig::with_signature(
        "std.http",
        "classify_status",
        "code: Int",
        "Outcome<StatusClass, HttpError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.http",
        "method_requires_idempotency",
        "method: HttpMethod",
        "Bool",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.http",
        "validate_request_bounds",
        "req: HttpRequest, max_headers: Int, max_header_bytes: Int",
        "Outcome<HttpRequest, HttpError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.http",
        "send_idempotent_request",
        "req: HttpRequest, key: IdempotencyKey, max_headers: Int, max_header_bytes: Int",
        "Outcome<HttpResponse, HttpError>",
        "HttpTransport",
        false,
    ),
    // 25. std.auth
    StdFnSig::with_signature("std.auth", "role_rank", "role: Role", "Int", "Pure", false),
    StdFnSig::with_signature(
        "std.auth",
        "permission_rank",
        "perm: Permission",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.auth",
        "_permission_label",
        "perm: Permission",
        "Text",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.auth",
        "check_rbac",
        "role: Role, perm: Permission",
        "Outcome<(), AuthError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.auth",
        "check_abac",
        "principal: Principal, perm: Permission, ctx: AbacContext",
        "Outcome<(), AuthError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.auth",
        "check_rebac",
        "req: AccessRequest, rel: RebacTuple",
        "Outcome<(), AuthError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.auth",
        "adjudicate_access",
        "req: AccessRequest, rel: RebacTuple",
        "Outcome<AuthDecision, AuthError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.auth",
        "adjudicate_with_store",
        "req: AccessRequest",
        "Outcome<AuthDecision, AuthError>",
        "RelationStore",
        false,
    ),
    // 26. std.crypto
    StdFnSig::with_signature(
        "std.crypto",
        "validate_domain",
        "domain: DomainTag",
        "Outcome<DomainTag, CryptoError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.crypto",
        "hash_sha256_domain",
        "domain: DomainTag, payload: Text",
        "Outcome<Digest, CryptoError>",
        "CryptoEngine",
        false,
    ),
    StdFnSig::with_signature(
        "std.crypto",
        "hash_blake3_domain",
        "domain: DomainTag, payload: Text",
        "Outcome<Digest, CryptoError>",
        "CryptoEngine",
        false,
    ),
    StdFnSig::with_signature(
        "std.crypto",
        "verify_digest_ct",
        "expected: Digest, actual: Digest",
        "Outcome<(), CryptoError>",
        "CryptoEngine",
        false,
    ),
    StdFnSig::with_signature(
        "std.crypto",
        "seal_secret_envelope",
        "algorithm: AeadAlgorithm, key: Secret<Text>, key_id: Text, nonce_seq: Int, aad: Text, plaintext: Secret<Text>",
        "Outcome<SealedEnvelope, CryptoError>",
        "CryptoEngine",
        false,
    ),
    StdFnSig::with_signature(
        "std.crypto",
        "open_secret_envelope",
        "key: Secret<Text>, aad: Text, envelope: SealedEnvelope",
        "Outcome<Secret<Text>, CryptoError>",
        "CryptoEngine",
        false,
    ),
    // 27. std.observe
    StdFnSig::with_signature(
        "std.observe",
        "severity_rank",
        "level: LogSeverity",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.observe",
        "check_log_redaction",
        "entry: LogEntry",
        "Outcome<LogEntry, ObserveError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.observe",
        "record_safe_log",
        "entry: LogEntry",
        "Outcome<(), ObserveError>",
        "AuditLogPort",
        false,
    ),
    StdFnSig::with_signature(
        "std.observe",
        "finish_and_emit_span",
        "span: TraceSpan",
        "Outcome<Int, ObserveError>",
        "AuditLogPort",
        false,
    ),
    StdFnSig::with_signature(
        "std.observe",
        "flush_metric_counter",
        "name: Text, value: Int, cardinality: Int, max_cardinality: Int",
        "Outcome<(), ObserveError>",
        "AuditLogPort",
        false,
    ),
    // 28. std.env
    StdFnSig::with_signature(
        "std.env",
        "redact_secret",
        "key_name: Text, value_len: Int",
        "Outcome<RedactedValue, EnvError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.env",
        "require_text",
        "key: ConfigKey",
        "Outcome<Text, EnvError>",
        "EnvPort",
        false,
    ),
    StdFnSig::with_signature(
        "std.env",
        "require_bounded_int",
        "key: ConfigKey, lo: Int, hi: Int",
        "Outcome<Int, EnvError>",
        "EnvPort",
        false,
    ),
    StdFnSig::with_signature(
        "std.env",
        "load_secret_handle",
        "key: ConfigKey, rotation_epoch: Int, expected_len: Int",
        "Outcome<SecretHandle, EnvError>",
        "EnvPort",
        false,
    ),
    StdFnSig::with_signature(
        "std.env",
        "prevent_secret_export",
        "source_conf: ConfLevel, key_name: Text",
        "Outcome<(), EnvError>",
        "Pure",
        false,
    ),
    // 29. std.ai
    StdFnSig::with_signature(
        "std.ai",
        "evaluate_policy_gate",
        "wrapped: Untrusted<UntrustedProposal>, gate: ZoneAPolicyGate",
        "Outcome<Verified<UntrustedProposal>, AiError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.ai",
        "verify_hitl_approval",
        "proposal: UntrustedProposal, approval: HitlApproval, now_ms: Int",
        "Outcome<Verified<UntrustedProposal>, AiError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.ai",
        "adjudicate_proposal",
        "wrapped: Untrusted<UntrustedProposal>, gate: ZoneAPolicyGate, replay_seq: Int",
        "Outcome<GateVerdict, AiError>",
        "HitlReviewQueue",
        false,
    ),
    StdFnSig::with_signature(
        "std.ai",
        "request_and_adjudicate",
        "model_id: Text, prompt_hash: Text, now_ms: Int, gate: ZoneAPolicyGate, replay_seq: Int",
        "Outcome<GateVerdict, AiError>",
        "ModelGateway, HitlReviewQueue",
        false,
    ),
    // 30. std.ui
    StdFnSig::with_signature(
        "std.ui",
        "verify_causal_node",
        "node: CausalDagNode, current_epoch: Int",
        "Outcome<(), UiError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.ui",
        "clamp_viewport",
        "offset: Int, window_len: Int, total_rows: Int, overscan: Int",
        "Outcome<VirtualViewport, UiError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.ui",
        "build_field_diff",
        "node_id: Text, field_key: Text, op: DiffOpKind, prev_rev: Int",
        "Outcome<FieldDiff, UiError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.ui",
        "project_signed_update",
        "node: CausalDagNode, diff: FieldDiff, current_epoch: Int",
        "Outcome<Int, UiError>",
        "UiRenderer",
        false,
    ),
    StdFnSig::with_signature(
        "std.ui",
        "render_bounded_viewport",
        "vp: VirtualViewport, epoch: Int",
        "Outcome<(), UiError>",
        "UiRenderer",
        false,
    ),
    // Helper: std.ffi
    StdFnSig::with_signature(
        "std.ffi",
        "validate_call_frame",
        "spec: HostAdapterSpec, frame: FfiCallFrame",
        "Outcome<(), FfiError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.ffi",
        "inspect_panic_boundary",
        "wrapped: Untrusted<RawHostOutput>, spec: HostAdapterSpec, expected_out_bytes: Int",
        "Outcome<Untrusted<RawHostOutput>, FfiError>",
        "Pure",
        true,
    ),
    StdFnSig::with_signature(
        "std.ffi",
        "endorse_host_output",
        "wrapped: Untrusted<RawHostOutput>, schema_valid: Bool",
        "Outcome<Verified<RawHostOutput>, FfiError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.ffi",
        "call_zone_c_adapter",
        "spec: HostAdapterSpec, frame: FfiCallFrame, circuit_open: Bool, schema_valid: Bool",
        "Outcome<Verified<RawHostOutput>, FfiError>",
        "ZoneCHost",
        false,
    ),
    // Helper: std.test
    StdFnSig::with_signature(
        "std.test",
        "fault_point_rank",
        "point: FaultPoint",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.test",
        "assert_true",
        "label: Text, condition: Bool, step: Int",
        "Outcome<AssertionReport, TestError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.test",
        "assert_eq_int",
        "label: Text, expected: Int, actual: Int, step: Int",
        "Outcome<AssertionReport, TestError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.test",
        "assert_invariant",
        "label: Text, holds: Bool, step: Int",
        "Outcome<(), TestError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.test",
        "assert_replay_equal",
        "label: Text, first_hash: Text, second_hash: Text",
        "Outcome<(), TestError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.test",
        "run_fault_step",
        "seed: DstSeed, plan: FaultPlan",
        "Outcome<DstSeed, TestError>",
        "DstHarness",
        false,
    ),
    // Core kernel: std.core
    StdFnSig::with_signature(
        "std.core",
        "compare_int",
        "left: Int, right: Int",
        "Ordering",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "is_some",
        "opt: Option<T>",
        "Bool",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "option_unwrap_or",
        "opt: Option<T>, fallback: T",
        "T",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "is_ok",
        "res: Result<T, E>",
        "Bool",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "result_unwrap_or",
        "res: Result<T, E>, fallback: T",
        "T",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "outcome_rank",
        "out: Outcome<T, E>",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "join_outcome_rank",
        "left_rank: Int, right_rank: Int",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "clamp_int",
        "value: Int, lo: Int, hi: Int",
        "Outcome<Int, CoreError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.core",
        "check_index",
        "index: Int, len: Int",
        "Outcome<Int, CoreError>",
        "Pure",
        false,
    ),
    // Core kernel: std.security
    StdFnSig::with_signature(
        "std.security",
        "conf_rank",
        "level: ConfLevel",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "integ_rank",
        "level: IntegLevel",
        "Int",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "join_conf",
        "left: ConfLevel, right: ConfLevel",
        "ConfLevel",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "join_integ",
        "left: IntegLevel, right: IntegLevel",
        "IntegLevel",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "check_flow_non_interference",
        "source_conf: ConfLevel, sink_conf: ConfLevel, source_integ: IntegLevel, sink_integ: IntegLevel",
        "Outcome<(), SecurityError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "wrap_secret",
        "value: T",
        "Secret<T>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "wrap_untrusted",
        "value: T",
        "Untrusted<T>",
        "Pure",
        true,
    ),
    StdFnSig::with_signature(
        "std.security",
        "endorse_verified",
        "input: Untrusted<T>, validator_passed: Bool",
        "Outcome<Verified<T>, SecurityError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "validate_principal_clearance",
        "principal: Principal, required: ConfLevel",
        "Outcome<(), SecurityError>",
        "Pure",
        false,
    ),
    StdFnSig::with_signature(
        "std.security",
        "validate_authz_proof",
        "proof: AuthzProof, now_ms: Int",
        "Outcome<AuthzProof, SecurityError>",
        "Pure",
        false,
    ),
];

/// Returns the deterministic catalog of all 34 on-disk `std.*` modules:
/// 30 canonical modules, 2 helper modules (`std.ffi`, `std.test`), and
/// 2 core kernel modules (`std.core`, `std.security`).
pub fn std_module_catalog() -> BTreeSet<&'static str> {
    let mut modules = BTreeSet::new();
    for module in CANONICAL_STD_MODULES {
        modules.insert(module);
    }
    for helper in HELPER_STD_MODULES {
        modules.insert(helper);
    }
    for core_kernel in CORE_KERNEL_STD_MODULES {
        modules.insert(core_kernel);
    }
    modules
}

/// Returns the deterministic set of auto-imported `std.prelude` symbols.
pub fn std_prelude_symbols() -> BTreeSet<&'static str> {
    STD_PRELUDE_SYMBOLS.iter().copied().collect()
}

/// Returns `true` if `symbol` is auto-imported via `std.prelude`.
pub fn is_prelude_symbol(symbol: &str) -> bool {
    std_prelude_symbols().contains(symbol)
}

/// Returns the deterministic set of P1 core auto-imported prelude symbols.
pub fn core_p1_prelude_symbols() -> BTreeSet<&'static str> {
    CORE_P1_PRELUDE_SYMBOLS.iter().copied().collect()
}

/// Returns `true` if `name` is a canonical P1 core prelude symbol auto-imported
/// without explicit `bind` statements.
pub fn is_core_prelude_symbol(name: &str) -> bool {
    CORE_P1_PRELUDE_SYMBOLS.contains(&name)
}

/// Returns the deterministic set of zero-keyword bounded iteration combinators.
pub fn deterministic_iter_combinators() -> BTreeSet<&'static str> {
    DETERMINISTIC_ITER_COMBINATORS.iter().copied().collect()
}

/// Returns `true` if `name` is a registered zero-keyword deterministic bounded
/// iteration method combinator (`rev`, `step`, `indexed`, `take`, `filter`, `map`, `fold`).
pub fn is_deterministic_iter_combinator(name: &str) -> bool {
    DETERMINISTIC_ITER_COMBINATORS.contains(&name)
}

/// Builds the complete deterministic flat `BTreeMap` index of `(module, name) -> StdFnSig`.
pub fn std_fn_registry() -> BTreeMap<(&'static str, &'static str), StdFnSig> {
    let mut registry = BTreeMap::new();
    for sig in STD_FN_SIGNATURES {
        registry.insert((sig.module, sig.name), *sig);
    }
    registry
}

/// Builds a two-level deterministic `BTreeMap` index grouped by `module -> name -> StdFnSig`.
pub fn std_fn_registry_by_module() -> BTreeMap<&'static str, BTreeMap<&'static str, StdFnSig>> {
    let mut by_module: BTreeMap<&'static str, BTreeMap<&'static str, StdFnSig>> = BTreeMap::new();
    for sig in STD_FN_SIGNATURES {
        by_module
            .entry(sig.module)
            .or_default()
            .insert(sig.name, *sig);
    }
    by_module
}

/// Static Layer-2 untrusted port boundary signatures exposed by `std.ai` (`port ModelGateway`)
/// and `std.ffi` (`port ZoneCHost`). Kept distinct from `STD_FN_SIGNATURES` so the 1:1 bijection
/// between `STD_FN_SIGNATURES` and top-level `fn` declarations in `std/*.gift` remains exact
/// while `lookup_std_fn` resolves canonical port-boundary taint contracts.
pub const STD_PORT_BOUNDARY_SIGNATURES: &[StdFnSig] = &[
    StdFnSig::with_signature(
        "std.ai",
        "propose",
        "model_id: Text, prompt_hash: Text, now_ms: Int",
        "Outcome<Untrusted<UntrustedProposal>, AiError>",
        "Ai",
        true,
    ),
    StdFnSig::with_signature(
        "std.ffi",
        "call_host",
        "spec: HostAdapterSpec, frame: FfiCallFrame",
        "Outcome<Untrusted<RawHostOutput>, FfiError>",
        "Ffi",
        true,
    ),
];

/// Looks up the static Layer-2 signature for `module::name`, checking both
/// top-level `std.*` function signatures and canonical untrusted port boundary
/// operations (`std.ai::propose`, `std.ffi::call_host`).
pub fn lookup_std_fn(module: &str, name: &str) -> Option<StdFnSig> {
    std_fn_registry_by_module()
        .get(module)
        .and_then(|fns| fns.get(name).copied())
        .or_else(|| {
            STD_PORT_BOUNDARY_SIGNATURES
                .iter()
                .find(|sig| sig.module == module && sig.name == name)
                .copied()
        })
}

/// Returns all registered `StdFnSig` entries belonging to `module` in deterministic order.
pub fn module_functions(module: &str) -> Vec<StdFnSig> {
    std_fn_registry_by_module()
        .remove(module)
        .map(|fns| fns.into_values().collect())
        .unwrap_or_default()
}

/// Returns all registered `StdFnSig` entries whose return value is tainted (`returns_untrusted == true`).
pub fn untrusted_boundary_fns() -> Vec<StdFnSig> {
    std_fn_registry()
        .into_values()
        .filter(|sig| sig.returns_untrusted)
        .collect()
}

/// `ADR-073` `EB-3` phased engineering cutline tier for `std.*` modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Eb3StdTier {
    /// `v0.1` 5-Target Vertical Spine: minimal core pure and testing modules required
    /// to close the end-to-end vertical compiler/VM/check/build/run spine.
    V01VerticalSpine,
    /// `v0.5` Production Core: Zone A/B/C isolation, I/O ports, persistence,
    /// networking, observability, and deterministic simulation modules.
    V05ProductionCore,
    /// `v1.0` Full Ecosystem: advanced distributed, analytics, AI, and Pass-5 UI modules.
    V10FullEcosystem,
}

/// Classifies a `std.*` module path into its `ADR-073` `EB-3` phased engineering cutline tier.
pub fn classify_std_module_tier(module_name: &str) -> Eb3StdTier {
    match module_name {
        "std.prelude" | "std.core" | "std.mem" | "std.collections" | "std.math" | "std.decimal"
        | "std.units" | "std.text" | "std.bytes" | "std.codec" | "std.test" => {
            Eb3StdTier::V01VerticalSpine
        }
        "std.security" | "std.sync" | "std.task" | "std.stream" | "std.time" | "std.db"
        | "std.net" | "std.http" | "std.auth" | "std.crypto" | "std.observe" | "std.env"
        | "std.ffi" => Eb3StdTier::V05ProductionCore,
        _ => Eb3StdTier::V10FullEcosystem,
    }
}

/// Compile-time embedded `.gift` source for all 34 canonical, helper, and core kernel
/// `std.*` standard-library modules.
pub fn embedded_std_source(module: &str) -> Option<&'static str> {
    match module {
        "std.ai" => Some(include_str!("../../../../std/ai.gift")),
        "std.analytics" => Some(include_str!("../../../../std/analytics.gift")),
        "std.auth" => Some(include_str!("../../../../std/auth.gift")),
        "std.bytes" => Some(include_str!("../../../../std/bytes.gift")),
        "std.cdc" => Some(include_str!("../../../../std/cdc.gift")),
        "std.codec" => Some(include_str!("../../../../std/codec.gift")),
        "std.collections" => Some(include_str!("../../../../std/collections.gift")),
        "std.core" => Some(include_str!("../../../../std/core.gift")),
        "std.cps" => Some(include_str!("../../../../std/cps.gift")),
        "std.cron" => Some(include_str!("../../../../std/cron.gift")),
        "std.crypto" => Some(include_str!("../../../../std/crypto.gift")),
        "std.db" => Some(include_str!("../../../../std/db.gift")),
        "std.decimal" => Some(include_str!("../../../../std/decimal.gift")),
        "std.env" => Some(include_str!("../../../../std/env.gift")),
        "std.events" => Some(include_str!("../../../../std/events.gift")),
        "std.ffi" => Some(include_str!("../../../../std/ffi.gift")),
        "std.http" => Some(include_str!("../../../../std/http.gift")),
        "std.math" => Some(include_str!("../../../../std/math.gift")),
        "std.mem" => Some(include_str!("../../../../std/mem.gift")),
        "std.net" => Some(include_str!("../../../../std/net.gift")),
        "std.observe" => Some(include_str!("../../../../std/observe.gift")),
        "std.reconcile" => Some(include_str!("../../../../std/reconcile.gift")),
        "std.saga" => Some(include_str!("../../../../std/saga.gift")),
        "std.search" => Some(include_str!("../../../../std/search.gift")),
        "std.security" => Some(include_str!("../../../../std/security.gift")),
        "std.simd" => Some(include_str!("../../../../std/simd.gift")),
        "std.stream" => Some(include_str!("../../../../std/stream.gift")),
        "std.sync" => Some(include_str!("../../../../std/sync.gift")),
        "std.task" => Some(include_str!("../../../../std/task.gift")),
        "std.test" => Some(include_str!("../../../../std/test.gift")),
        "std.text" => Some(include_str!("../../../../std/text.gift")),
        "std.time" => Some(include_str!("../../../../std/time.gift")),
        "std.ui" => Some(include_str!("../../../../std/ui.gift")),
        "std.units" => Some(include_str!("../../../../std/units.gift")),
        _ => None,
    }
}

/// Top-level exported symbols extracted deterministically from an embedded `std/*.gift` module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct StdModuleExports {
    /// Canonical module path (e.g. `"std.core"`, `"std.security"`, `"std.db"`).
    pub module: String,
    /// Top-level `type` declarations exported by the module.
    pub types: Vec<String>,
    /// Top-level `fn` declarations exported by the module.
    pub fns: Vec<String>,
    /// Top-level `port` declarations exported by the module.
    pub ports: Vec<String>,
    /// Top-level `unit` declarations exported by the module.
    pub units: Vec<String>,
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut escaped = false;
    let mut idx = 0usize;
    while idx < bytes.len() {
        let b = bytes[idx];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && idx + 1 < bytes.len() && bytes[idx + 1] == b'/' {
            return &line[..idx];
        }
        idx += 1;
    }
    line
}

fn extract_decl_ident(after_keyword: &str) -> Option<&str> {
    let first = after_keyword.bytes().next()?;
    if !first.is_ascii_whitespace() {
        return None;
    }
    let trimmed = after_keyword.trim_start();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    while end < bytes.len() {
        let b = bytes[end];
        if b.is_ascii_alphanumeric() || b == b'_' {
            end += 1;
        } else {
            break;
        }
    }
    if end == 0 {
        None
    } else {
        Some(&trimmed[..end])
    }
}

fn update_brace_depth(code: &str, depth: &mut usize) {
    let mut in_str = false;
    let mut escaped = false;
    for ch in code.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else {
            match ch {
                '"' => in_str = true,
                '{' => *depth = depth.saturating_add(1),
                '}' => *depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
}

/// Deterministically scans the compile-time embedded `std/*.gift` source for top-level
/// `type`, `fn`, `port`, and `unit` declarations.
pub fn extract_std_exports(module: &str) -> Option<StdModuleExports> {
    let source = embedded_std_source(module)?;
    let mut types = Vec::new();
    let mut fns = Vec::new();
    let mut ports = Vec::new();
    let mut units = Vec::new();

    let mut seen_types: BTreeSet<String> = BTreeSet::new();
    let mut seen_fns: BTreeSet<String> = BTreeSet::new();
    let mut seen_ports: BTreeSet<String> = BTreeSet::new();
    let mut seen_units: BTreeSet<String> = BTreeSet::new();

    let mut brace_depth = 0usize;
    for raw_line in source.lines() {
        let code = strip_line_comment(raw_line);
        if brace_depth == 0 {
            let trimmed = code.trim();
            if let Some(rest) = trimmed.strip_prefix("type") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_types.insert(owned.clone()) {
                        types.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("fn") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_fns.insert(owned.clone()) {
                        fns.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("port") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_ports.insert(owned.clone()) {
                        ports.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("unit")
                && let Some(ident) = extract_decl_ident(rest)
            {
                let owned = ident.to_string();
                if seen_units.insert(owned.clone()) {
                    units.push(owned);
                }
            }
        }
        update_brace_depth(code, &mut brace_depth);
    }

    Some(StdModuleExports {
        module: module.to_string(),
        types,
        fns,
        ports,
        units,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_all_34_std_modules() {
        let catalog = std_module_catalog();
        assert_eq!(CANONICAL_STD_MODULES.len(), 30);
        assert_eq!(HELPER_STD_MODULES.len(), 2);
        assert_eq!(CORE_KERNEL_STD_MODULES.len(), 2);
        assert_eq!(catalog.len(), 34);

        for module in CANONICAL_STD_MODULES {
            assert!(
                catalog.contains(module),
                "missing canonical module: {module}"
            );
        }
        assert!(catalog.contains("std.ffi"));
        assert!(catalog.contains("std.test"));
        assert!(catalog.contains("std.core"));
        assert!(catalog.contains("std.security"));
    }

    #[test]
    fn std_core_and_std_security_resolve_in_catalog_and_registry() {
        let catalog = std_module_catalog();
        assert!(
            catalog.contains("std.core"),
            "std.core must be in std_module_catalog() to avoid E-MOD-UNKNOWN-STD"
        );
        assert!(
            catalog.contains("std.security"),
            "std.security must be in std_module_catalog() to avoid E-MOD-UNKNOWN-STD"
        );

        let core_fns = module_functions("std.core");
        assert!(
            !core_fns.is_empty(),
            "std.core must expose registered signatures"
        );
        let clamp_int = lookup_std_fn("std.core", "clamp_int").expect("std.core::clamp_int");
        assert_eq!(clamp_int.required_effect, "Pure");
        assert!(!clamp_int.returns_untrusted);

        let sec_fns = module_functions("std.security");
        assert!(
            !sec_fns.is_empty(),
            "std.security must expose registered signatures"
        );
        let wrap_untrusted =
            lookup_std_fn("std.security", "wrap_untrusted").expect("std.security::wrap_untrusted");
        assert_eq!(wrap_untrusted.required_effect, "Pure");
        assert!(wrap_untrusted.returns_untrusted);

        let flow_check = lookup_std_fn("std.security", "check_flow_non_interference")
            .expect("std.security::check_flow_non_interference");
        assert_eq!(flow_check.required_effect, "Pure");
        assert!(!flow_check.returns_untrusted);

        assert_eq!(
            classify_std_module_tier("std.core"),
            Eb3StdTier::V01VerticalSpine
        );
        assert_eq!(
            classify_std_module_tier("std.security"),
            Eb3StdTier::V05ProductionCore
        );
    }

    #[test]
    fn every_catalog_module_has_registered_signatures() {
        let catalog = std_module_catalog();
        let registry = std_fn_registry();

        // Ensure no duplicate (module, name) entries exist in STD_FN_SIGNATURES.
        assert_eq!(registry.len(), STD_FN_SIGNATURES.len());

        for module in &catalog {
            let fns = module_functions(module);
            assert!(
                !fns.is_empty(),
                "catalog module {module} has no registered StdFnSig entries"
            );
        }

        // Ensure every registered signature belongs to a module in the catalog.
        for ((module, _), sig) in &registry {
            assert!(
                catalog.contains(module),
                "signature {}::{} references unknown module {module}",
                sig.module,
                sig.name
            );
        }
    }

    #[test]
    fn layer2_core_contracts_are_enforced() {
        let ai_adjudicate = lookup_std_fn("std.ai", "request_and_adjudicate")
            .expect("std.ai::request_and_adjudicate");
        assert_eq!(
            ai_adjudicate.required_effect,
            "ModelGateway, HitlReviewQueue"
        );
        assert!(!ai_adjudicate.returns_untrusted);
        assert!(ai_adjudicate.params.contains("model_id: Text"));
        assert_eq!(ai_adjudicate.return_ty, "Outcome<GateVerdict, AiError>");

        let ffi_inspect = lookup_std_fn("std.ffi", "inspect_panic_boundary")
            .expect("std.ffi::inspect_panic_boundary");
        assert_eq!(ffi_inspect.required_effect, "Pure");
        assert!(ffi_inspect.returns_untrusted);
        assert_eq!(
            ffi_inspect.return_ty,
            "Outcome<Untrusted<RawHostOutput>, FfiError>"
        );

        let ffi_call =
            lookup_std_fn("std.ffi", "call_zone_c_adapter").expect("std.ffi::call_zone_c_adapter");
        assert_eq!(ffi_call.required_effect, "ZoneCHost");
        assert!(!ffi_call.returns_untrusted);

        let db_commit = lookup_std_fn("std.db", "commit_serializable_idempotent")
            .expect("std.db::commit_serializable_idempotent");
        assert_eq!(db_commit.required_effect, "Db");
        assert!(!db_commit.returns_untrusted);
        assert_eq!(db_commit.return_ty, "Outcome<CommitReceipt, DbError>");

        let codec_decode = lookup_std_fn("std.codec", "decode_verified_gfcbor1")
            .expect("std.codec::decode_verified_gfcbor1");
        assert_eq!(codec_decode.required_effect, "CanonicalCodec");
        assert!(!codec_decode.returns_untrusted);

        let http_send = lookup_std_fn("std.http", "send_idempotent_request")
            .expect("std.http::send_idempotent_request");
        assert_eq!(http_send.required_effect, "HttpTransport");
        assert!(!http_send.returns_untrusted);

        let net_fetch = lookup_std_fn("std.net", "http_fetch_untrusted")
            .expect("std.net::http_fetch_untrusted");
        assert_eq!(net_fetch.required_effect, "HttpClient");
        assert!(net_fetch.returns_untrusted);

        let time_lease = lookup_std_fn("std.time", "acquire_lease_window")
            .expect("std.time::acquire_lease_window");
        assert_eq!(time_lease.required_effect, "MonotonicClock");
        assert!(!time_lease.returns_untrusted);

        assert!(lookup_std_fn("std.unknown", "missing").is_none());
        assert!(lookup_std_fn("std.db", "nonexistent").is_none());
    }

    #[test]
    fn prelude_excludes_ambient_authority_effects() {
        assert!(is_prelude_symbol("Int"));
        assert!(is_prelude_symbol("Text"));
        assert!(is_prelude_symbol("Untrusted"));
        assert!(is_prelude_symbol("ScaledI64"));

        assert!(!is_prelude_symbol("Db"));
        assert!(!is_prelude_symbol("Http"));
        assert!(!is_prelude_symbol("Ai"));
        assert!(!is_prelude_symbol("Ffi"));
        assert!(!is_prelude_symbol("Clock"));
    }

    #[test]
    fn core_p1_prelude_symbols_are_complete_unique_and_pure() {
        let symbols = core_p1_prelude_symbols();
        assert_eq!(CORE_P1_PRELUDE_SYMBOLS.len(), 9);
        assert_eq!(symbols.len(), CORE_P1_PRELUDE_SYMBOLS.len());

        for expected in [
            "Untrusted",
            "Outcome",
            "Option",
            "Result",
            "Decimal",
            "HalfEven",
            "Text",
            "Bytes",
            "Unit",
        ] {
            assert!(
                is_core_prelude_symbol(expected),
                "missing core P1 prelude symbol: {expected}"
            );
            assert!(symbols.contains(expected));
        }

        let owned = String::from("Decimal");
        assert!(is_core_prelude_symbol(&owned));

        for rejected in ["Db", "Http", "Ai", "Ffi", "Clock", "decimal", "HashMap", ""] {
            assert!(
                !is_core_prelude_symbol(rejected),
                "unexpected core P1 prelude symbol accepted: {rejected}"
            );
        }
    }

    #[test]
    fn deterministic_iter_combinators_cover_zero_keyword_methods() {
        let combinators = deterministic_iter_combinators();
        assert_eq!(DETERMINISTIC_ITER_COMBINATORS.len(), 7);
        assert_eq!(combinators.len(), DETERMINISTIC_ITER_COMBINATORS.len());

        for expected in ["rev", "step", "indexed", "take", "filter", "map", "fold"] {
            assert!(
                is_deterministic_iter_combinator(expected),
                "missing deterministic iter combinator: {expected}"
            );
            assert!(combinators.contains(expected));
        }

        let owned = String::from("indexed");
        assert!(is_deterministic_iter_combinator(&owned));

        for rejected in [
            "while",
            "loop",
            "par_iter",
            "unbounded",
            "for_each",
            "REV",
            ".rev",
            "",
        ] {
            assert!(
                !is_deterministic_iter_combinator(rejected),
                "unexpected iter combinator accepted: {rejected}"
            );
        }
    }

    #[test]
    fn eb3_std_tier_classification_partitions_catalog() {
        assert_eq!(
            classify_std_module_tier("std.collections"),
            Eb3StdTier::V01VerticalSpine
        );
        assert_eq!(
            classify_std_module_tier("std.decimal"),
            Eb3StdTier::V01VerticalSpine
        );
        assert_eq!(
            classify_std_module_tier("std.db"),
            Eb3StdTier::V05ProductionCore
        );
        assert_eq!(
            classify_std_module_tier("std.ffi"),
            Eb3StdTier::V05ProductionCore
        );
        assert_eq!(
            classify_std_module_tier("std.ai"),
            Eb3StdTier::V10FullEcosystem
        );
        assert_eq!(
            classify_std_module_tier("std.ui"),
            Eb3StdTier::V10FullEcosystem
        );

        let catalog = std_module_catalog();
        let mut v01 = 0usize;
        let mut v05 = 0usize;
        let mut v10 = 0usize;
        for module in &catalog {
            match classify_std_module_tier(module) {
                Eb3StdTier::V01VerticalSpine => v01 += 1,
                Eb3StdTier::V05ProductionCore => v05 += 1,
                Eb3StdTier::V10FullEcosystem => v10 += 1,
            }
        }
        assert!(v01 > 0 && v05 > 0 && v10 > 0);
        assert_eq!(v01 + v05 + v10, catalog.len());
    }

    #[test]
    fn embedded_std_source_loads_all_34_catalog_modules_non_empty() {
        let catalog = std_module_catalog();
        assert_eq!(catalog.len(), 34);
        for module in &catalog {
            let source = embedded_std_source(module)
                .unwrap_or_else(|| panic!("missing embedded std source for {module}"));
            assert!(
                !source.trim().is_empty(),
                "embedded std source for {module} must be non-empty"
            );
        }
        assert!(embedded_std_source("std.nonexistent").is_none());
        assert!(embedded_std_source("core").is_none());
        assert!(embedded_std_source("").is_none());
    }

    #[test]
    fn extract_std_exports_resolves_std_core_symbols() {
        let exports = extract_std_exports("std.core").expect("std.core exports");
        assert_eq!(exports.module, "std.core");
        assert!(exports.ports.is_empty());
        assert!(exports.units.is_empty());

        for expected_type in [
            "Ordering",
            "Option",
            "Result",
            "Outcome",
            "CoreError",
            "BoundedSlice",
            "BoundedCursor",
        ] {
            assert!(
                exports.types.iter().any(|name| name == expected_type),
                "missing std.core type: {expected_type}"
            );
        }

        for expected_fn in [
            "compare_int",
            "is_some",
            "option_unwrap_or",
            "is_ok",
            "result_unwrap_or",
            "outcome_rank",
            "join_outcome_rank",
            "clamp_int",
            "check_index",
        ] {
            assert!(
                exports.fns.iter().any(|name| name == expected_fn),
                "missing std.core fn: {expected_fn}"
            );
        }

        // Methods inside `type BoundedSlice` must not leak as top-level module functions.
        assert!(!exports.fns.iter().any(|name| name == "is_empty"));
        assert!(!exports.fns.iter().any(|name| name == "remaining_capacity"));
    }

    #[test]
    fn extract_std_exports_resolves_std_security_symbols() {
        let exports = extract_std_exports("std.security").expect("std.security exports");
        assert_eq!(exports.module, "std.security");

        for expected_type in [
            "ConfLevel",
            "IntegLevel",
            "SecurityError",
            "Qual",
            "Secret",
            "Untrusted",
            "Verified",
            "Principal",
            "AuthzProof",
            "InformationFlowGuard",
        ] {
            assert!(
                exports.types.iter().any(|name| name == expected_type),
                "missing std.security type: {expected_type}"
            );
        }

        for expected_fn in [
            "conf_rank",
            "integ_rank",
            "join_conf",
            "join_integ",
            "check_flow_non_interference",
            "wrap_secret",
            "wrap_untrusted",
            "endorse_verified",
            "validate_principal_clearance",
            "validate_authz_proof",
        ] {
            assert!(
                exports.fns.iter().any(|name| name == expected_fn),
                "missing std.security fn: {expected_fn}"
            );
        }
    }

    #[test]
    fn extract_std_exports_resolves_ports_and_units() {
        let db = extract_std_exports("std.db").expect("std.db exports");
        assert!(db.ports.iter().any(|name| name == "Db"));
        assert!(db.types.iter().any(|name| name == "TenantContext"));
        assert!(
            db.fns
                .iter()
                .any(|name| name == "commit_serializable_idempotent")
        );

        let http = extract_std_exports("std.http").expect("std.http exports");
        assert!(http.ports.iter().any(|name| name == "HttpTransport"));
        assert!(http.types.iter().any(|name| name == "HttpRequest"));
        assert!(
            http.fns
                .iter()
                .any(|name| name == "send_idempotent_request")
        );

        let units = extract_std_exports("std.units").expect("std.units exports");
        for expected_unit in [
            "Meter",
            "Second",
            "Millis",
            "BasisPoints",
            "Cents",
            "Speed",
            "MillisRate",
        ] {
            assert!(
                units.units.iter().any(|name| name == expected_unit),
                "missing std.units unit: {expected_unit}"
            );
        }
    }

    #[test]
    fn extract_std_exports_is_deterministic_across_all_34_modules() {
        let catalog = std_module_catalog();
        assert_eq!(catalog.len(), 34);
        for module in &catalog {
            let first = extract_std_exports(module)
                .unwrap_or_else(|| panic!("failed to extract exports for {module}"));
            let second = extract_std_exports(module)
                .unwrap_or_else(|| panic!("failed second extraction for {module}"));
            assert_eq!(first, second, "non-deterministic extraction for {module}");
            let total = first.types.len() + first.fns.len() + first.ports.len() + first.units.len();
            assert!(
                total > 0,
                "module {module} must export at least one real symbol"
            );
        }
        assert!(extract_std_exports("std.unknown").is_none());
    }

    #[test]
    fn all_std_fn_signatures_exist_verbatim_in_embedded_std_sources() {
        let catalog = std_module_catalog();
        assert_eq!(catalog.len(), 34);

        let mut registered_by_module: BTreeMap<&'static str, BTreeSet<&'static str>> =
            BTreeMap::new();

        for sig in STD_FN_SIGNATURES {
            let source = embedded_std_source(sig.module).unwrap_or_else(|| {
                panic!(
                    "missing embedded source for signature {}::{}",
                    sig.module, sig.name
                )
            });
            let exports = extract_std_exports(sig.module).unwrap_or_else(|| {
                panic!(
                    "failed to extract exports for signature {}::{}",
                    sig.module, sig.name
                )
            });
            assert!(
                exports.fns.iter().any(|name| name == sig.name),
                "ghost API detected: {}::{} is not a top-level fn in {}.gift",
                sig.module,
                sig.name,
                sig.module
            );
            let fn_decl_prefix = format!("fn {}", sig.name);
            assert!(
                source.contains(&fn_decl_prefix),
                "embedded source for {} missing `{}` declaration",
                sig.module,
                fn_decl_prefix
            );
            assert!(
                !sig.return_ty.trim().is_empty(),
                "signature {}::{} must record a non-empty return_ty",
                sig.module,
                sig.name
            );
            registered_by_module
                .entry(sig.module)
                .or_default()
                .insert(sig.name);
        }

        // Reverse completeness check: every top-level `fn` in every `std/*.gift` file
        // is registered in `STD_FN_SIGNATURES` (exact 1:1 bijection).
        for module in &catalog {
            let exports = extract_std_exports(module)
                .unwrap_or_else(|| panic!("missing exports for {module}"));
            let registered = registered_by_module
                .get(module)
                .unwrap_or_else(|| panic!("no registered signatures for {module}"));
            for fn_name in &exports.fns {
                assert!(
                    registered.contains(fn_name.as_str()),
                    "top-level fn {}::{} in std/*.gift is missing from STD_FN_SIGNATURES",
                    module,
                    fn_name
                );
            }
            assert_eq!(
                registered.len(),
                exports.fns.len(),
                "signature count mismatch for {module}"
            );
        }
    }
}
