// SPDX-License-Identifier: MPL-2.0
// @spec(OPT-ABI-REGISTER-SRET)
#![forbid(unsafe_code)]

//! Register ABI Return-Value Packing & SRET Elimination Optimizer
//! (`p1_abi_register_opt`).
//!
//! Deterministic, integer-only, zero-unsafe calling-convention optimizer for
//! Gift P-1 Rust/LLVM/Wasm lowering. Eliminates hidden `sret` pointers and
//! large stack `memcpy` traffic across hot state-machine loops by aligning
//! function return and parameter layouts with hardware register ceilings:
//!
//!
//!   **Target ABI Register Ceilings** ([`TargetAbi`]):
//!
//!   `SysVAmd64`: `16 B` direct register return (`RAX:RDX`), 6 integer
//!      argument registers (`RDI`, `RSI`, `RDX`, `RCX`, `R8`, `R9`), hidden
//!      `sret` consumes `RDI` (8-byte pointer).
//!
//!   `Aapcs64`: `16 B` direct register return (`X0:X1`), 8 integer argument
//!      registers (`X0..X7`), hidden `sret` uses dedicated `X8` (8-byte pointer).
//!
//!   `Wasm32`: `8 B` scalar fast path (`i64` value stack), hidden `sret`
//!      prepends a 4-byte `i32` linear-memory out-pointer parameter.
//!
//!   **Return-Value ABI Classification** ([`analyze_fn_abi_layout`]):
//!
//!   Keeps `<= ceiling` (`<= 16 B` on SysV AMD64 / AAPCS64, `<= 8 B` on
//!      Wasm32) hot returns directly in registers with zero `sret` hidden
//!      pointer;
//!
//!   For Zone A returns `> ceiling`, rewrites to the double-buffered
//!      `&mut StepScratch` out-parameter ABI
//!      (`fn step(state: &State, out: &mut StepScratch) -> StepDecision`),
//!      preserving zero-allocation `core_m0` execution while eliminating large
//!      stack `memcpy`;
//!
//!   For Zone B returns `> 1_024 B`, recommends `Box<T>` heap return (single
//!      pointer register) to prevent stack overflow and multi-kilobyte copies;
//!      Zone B returns in `(ceiling, 1_024]` also use `&mut StepScratch`
//!      out-parameter passing to avoid heap churn.
//!
//!   **Return Struct Packing** ([`pack_return_struct_for_registers`]):
//!
//!   Reorders record fields by descending alignment (then descending size,
//!      then canonical field name) to strip internal padding and rescue structs
//!      back under the 16-byte / 8-byte register ceiling.
//!
//!   **Parameter Passing ABI Planner** ([`analyze_fn_param_abi`]):
//!
//!   Evaluates parameter register-slot budgets, recommends `&T` for large
//!      read-only arguments exceeding the register ceiling, and tracks stack
//!      spill pressure.
//!
//!   **Aggregate SRET Savings Accounting** ([`compute_abi_sret_savings`]):
//!
//!   Produces exact integer summaries using `BTreeMap` / `BTreeSet` and
//!      basis-point elimination rates (`10_000 bps = 100%`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// Exact basis-point scale (`10_000` bps equals 100%).
pub const BPS_SCALE: u32 = 10_000;

/// SysV AMD64 direct integer register return ceiling (`RAX:RDX`, 16 bytes).
pub const SYSV_AMD64_RET_CEILING_BYTES: usize = 16;

/// AAPCS64 direct integer register return ceiling (`X0:X1`, 16 bytes).
pub const AAPCS64_RET_CEILING_BYTES: usize = 16;

/// Wasm32 scalar fast-path direct return ceiling (`i64`, 8 bytes).
pub const WASM32_RET_CEILING_BYTES: usize = 8;

/// Zone B heap-boxing threshold: returns strictly larger than `1_024` bytes
/// in Zone B are promoted to `Box<T>` to avoid stack frame bloat and copies.
pub const ZONE_B_BOX_THRESHOLD_BYTES: usize = 1_024;

/// SysV AMD64 integer/pointer argument register count (`RDI..R9`).
pub const SYSV_AMD64_INT_ARG_REGS: usize = 6;

/// AAPCS64 integer/pointer argument register count (`X0..X7`).
pub const AAPCS64_INT_ARG_REGS: usize = 8;

/// Wasm32 fast-path scalar parameter slot budget before recommending reference packing.
pub const WASM32_FAST_PARAM_SLOTS: usize = 4;

/// Supported hardware and virtual-machine calling conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TargetAbi {
    /// System V AMD64 ABI (Linux, macOS x86_64, BSDs).
    SysVAmd64,
    /// ARM64 Procedure Call Standard (AArch64 Linux, Apple Silicon).
    Aapcs64,
    /// WebAssembly 32-bit C/Rust ABI (linear memory `i32` pointers, `i64` scalar fast path).
    Wasm32,
}

impl TargetAbi {
    /// Canonical stable identifier for deterministic reporting and map keys.
    pub const fn abi_name(self) -> &'static str {
        match self {
            Self::SysVAmd64 => "sysv-amd64",
            Self::Aapcs64 => "aapcs64",
            Self::Wasm32 => "wasm32",
        }
    }

    /// Maximum direct register return size in bytes before hidden `sret` triggers.
    pub const fn register_return_ceiling_bytes(self) -> usize {
        match self {
            Self::SysVAmd64 => SYSV_AMD64_RET_CEILING_BYTES,
            Self::Aapcs64 => AAPCS64_RET_CEILING_BYTES,
            Self::Wasm32 => WASM32_RET_CEILING_BYTES,
        }
    }

    /// Native pointer / machine word size in bytes.
    pub const fn word_bytes(self) -> usize {
        match self {
            Self::SysVAmd64 | Self::Aapcs64 => 8,
            Self::Wasm32 => 4,
        }
    }

    /// Size in bytes of the hidden `sret` pointer injected on overflow returns.
    pub const fn sret_hidden_ptr_bytes(self) -> usize {
        self.word_bytes()
    }

    /// Number of integer/pointer argument registers (or fast-path scalar slots on Wasm32).
    pub const fn int_arg_register_budget(self) -> usize {
        match self {
            Self::SysVAmd64 => SYSV_AMD64_INT_ARG_REGS,
            Self::Aapcs64 => AAPCS64_INT_ARG_REGS,
            Self::Wasm32 => WASM32_FAST_PARAM_SLOTS,
        }
    }

    /// Whether a hidden `sret` pointer consumes one regular argument register/slot.
    ///
    /// On SysV AMD64 (`RDI`) and Wasm32 (prepended `i32` param), `sret` steals an
    /// argument slot. On AAPCS64, `X8` is dedicated exclusively to indirect result
    /// pointers so `X0..X7` remain intact.
    pub const fn sret_consumes_arg_register(self) -> bool {
        match self {
            Self::SysVAmd64 | Self::Wasm32 => true,
            Self::Aapcs64 => false,
        }
    }

    /// Human-readable description of the primary register return pair/slot.
    pub const fn return_register_pair(self) -> &'static str {
        match self {
            Self::SysVAmd64 => "RAX:RDX",
            Self::Aapcs64 => "X0:X1",
            Self::Wasm32 => "i64-scalar",
        }
    }

    /// Human-readable description of the single-word register used for pointers or scalar tags.
    pub const fn single_return_register(self) -> &'static str {
        match self {
            Self::SysVAmd64 => "RAX",
            Self::Aapcs64 => "X0",
            Self::Wasm32 => "i32-scalar",
        }
    }

    /// Human-readable description of the hidden `sret` register or parameter slot.
    pub const fn sret_pointer_location(self) -> &'static str {
        match self {
            Self::SysVAmd64 => "RDI (consumes 1st arg register)",
            Self::Aapcs64 => "X8 (dedicated indirect result register)",
            Self::Wasm32 => "param[0]: i32 (linear-memory out-ptr)",
        }
    }
}

/// ABI lowering decision for a function's return value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ReturnAbiDecision {
    /// Return fits within the target ABI register ceiling (`<= 16 B` on SysV/AAPCS64,
    /// `<= 8 B` on Wasm32) and is returned directly in registers with zero `sret`.
    RegisterDirect {
        /// Return payload size in bytes.
        bytes: usize,
    },
    /// Return exceeds the register ceiling and is lowered to an explicit caller-owned
    /// `&mut StepScratch` out-parameter (`fn step(state: &State, out: &mut StepScratch) -> StepDecision`),
    /// eliminating hidden `sret` and large stack `memcpy` with zero heap allocation.
    OutParamStepScratch {
        /// Return payload size in bytes written in-place to scratch memory.
        bytes: usize,
    },
    /// Zone B return exceeds `1_024 B` and is heap-boxed (`Box<T>`), returning a
    /// single pointer register and keeping large payloads off the call stack.
    BoxedHeapZoneB {
        /// Heap-allocated return payload size in bytes.
        bytes: usize,
    },
}

impl ReturnAbiDecision {
    /// Returns the underlying payload size in bytes.
    pub const fn payload_bytes(self) -> usize {
        match self {
            Self::RegisterDirect { bytes }
            | Self::OutParamStepScratch { bytes }
            | Self::BoxedHeapZoneB { bytes } => bytes,
        }
    }

    /// Returns a concise static tag name for deterministic diagnostics.
    pub const fn kind_name(self) -> &'static str {
        match self {
            Self::RegisterDirect { .. } => "RegisterDirect",
            Self::OutParamStepScratch { .. } => "OutParamStepScratch",
            Self::BoxedHeapZoneB { .. } => "BoxedHeapZoneB",
        }
    }
}

/// Complete return-value ABI plan and savings analysis for a single function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FnAbiPlan {
    /// Canonical function name.
    pub fn_name: String,
    /// Target calling convention analyzed.
    pub target: TargetAbi,
    /// True when the function belongs to Zone A (`core_m0`, strictly zero-allocation).
    pub is_zone_a: bool,
    /// Original unoptimized return value size in bytes.
    pub ret_bytes: usize,
    /// Direct register return ceiling in bytes for `target`.
    pub register_ceiling_bytes: usize,
    /// Selected return ABI decision.
    pub decision: ReturnAbiDecision,
    /// True if naive by-value lowering would have injected a hidden `sret` pointer.
    pub naive_required_sret: bool,
    /// True if the chosen decision eliminates a hidden `sret` pointer.
    pub sret_eliminated: bool,
    /// True if the final lowered signature returns in hardware/VM registers.
    pub returns_in_registers: bool,
    /// Number of return registers/slots used by the lowered signature (`0`, `1`, or `2`).
    pub return_registers_used: usize,
    /// Hidden `sret` pointer bytes saved per call.
    pub hidden_sret_ptr_bytes_saved: usize,
    /// Stack `memcpy` bytes avoided per call.
    pub stack_memcpy_bytes_saved: usize,
    /// Per-call stack frame bytes saved by avoiding a stack return slot.
    pub stack_frame_bytes_saved: usize,
    /// Recommended lowered Rust function signature template.
    pub recommended_signature: String,
    /// Target-specific register allocation note.
    pub register_note: String,
}

/// Aggregate SRET elimination and stack-traffic savings summary across a batch of functions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbiOptimizationSummary {
    /// Total number of functions analyzed.
    pub total_functions: usize,
    /// Count of functions kept in direct register return (`RegisterDirect`).
    pub register_direct_count: usize,
    /// Count of functions rewritten to `&mut StepScratch` out-parameter ABI.
    pub out_param_scratch_count: usize,
    /// Count of Zone B functions promoted to `Box<T>` heap return.
    pub boxed_zone_b_count: usize,
    /// Count of functions that naively required a hidden `sret` pointer.
    pub naive_sret_count: usize,
    /// Count of hidden `sret` pointers eliminated by this pass.
    pub sret_eliminated_count: usize,
    /// Total hidden `sret` pointer bytes saved across one call to each analyzed function.
    pub total_hidden_ptr_bytes_saved: usize,
    /// Total stack `memcpy` bytes avoided across one call to each analyzed function.
    pub total_stack_memcpy_bytes_saved: usize,
    /// Total stack frame bytes saved across one call to each analyzed function.
    pub total_stack_frame_bytes_saved: usize,
    /// Exact integer SRET elimination rate in basis points (`0..=10_000`).
    /// Equals `10_000` when `naive_sret_count == 0` (zero residual `sret`).
    pub sret_elimination_rate_bps: u32,
    /// Deterministic count of analyzed functions grouped by target ABI name.
    pub per_target_counts: BTreeMap<String, usize>,
    /// Deterministic set of function names where hidden `sret` was eliminated.
    pub sret_eliminated_functions: BTreeSet<String>,
    /// Largest return value size (in bytes) seen across all analyzed functions.
    pub max_ret_bytes: usize,
}

/// Descriptor for a single struct/record field used by [`pack_return_struct_for_registers`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AbiField {
    /// Field identifier.
    pub name: String,
    /// Field size in bytes.
    pub size_bytes: usize,
    /// Field alignment in bytes (values `< 1` are normalized to `1`).
    pub align_bytes: usize,
}

/// Result of padding-minimizing struct layout packing for register-return eligibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackedReturnLayout {
    /// Total struct size in bytes in original declaration order (including tail padding).
    pub original_bytes: usize,
    /// Total struct size in bytes after alignment-descending packing.
    pub packed_bytes: usize,
    /// Maximum field alignment in bytes (`>= 1`).
    pub max_align: usize,
    /// Number of 8-byte register slots (eightbytes) required by the packed layout.
    pub eightbyte_slots: usize,
    /// True if `packed_bytes <= target.register_return_ceiling_bytes()`.
    pub fits_in_registers: bool,
    /// True if packing rescued the struct from `sret` into direct register return.
    pub rescued_from_sret: bool,
    /// Padding bytes eliminated by field reordering.
    pub padding_eliminated_bytes: usize,
    /// Optimal field order after descending-alignment packing.
    pub field_order: Vec<String>,
}

/// Input descriptor for a single function parameter analyzed by [`analyze_fn_param_abi`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FnParamDescriptor {
    /// Parameter name.
    pub name: String,
    /// Parameter type size in bytes.
    pub size_bytes: usize,
    /// Parameter type alignment in bytes.
    pub align_bytes: usize,
    /// True if this parameter is an explicit mutable out-buffer (`&mut StepScratch`).
    pub is_mut_out: bool,
}

/// Parameter-passing ABI decision for an individual function parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParamAbiDecision {
    /// Passed directly by value in registers (or scalar Wasm local).
    ByValueRegister {
        /// Value size in bytes.
        bytes: usize,
    },
    /// Large read-only value rewritten to shared reference `&T` (1 register slot).
    BySharedRef {
        /// Original value size in bytes.
        bytes: usize,
        /// Reference pointer size in bytes.
        ref_bytes: usize,
    },
    /// Explicit mutable scratch out-parameter `&mut StepScratch` (1 register slot).
    ByMutScratchOutParam {
        /// Target scratch buffer size in bytes.
        bytes: usize,
        /// Mutable reference pointer size in bytes.
        ref_bytes: usize,
    },
}

/// Planned ABI lowering for a single function parameter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedParamAbi {
    /// Parameter name.
    pub name: String,
    /// Original by-value parameter size in bytes.
    pub original_bytes: usize,
    /// Actual bytes passed across the ABI boundary after optimization.
    pub passed_bytes: usize,
    /// Number of integer/pointer register slots consumed (`0`, `1`, or `2`).
    pub reg_slots_used: usize,
    /// Selected parameter-passing decision.
    pub decision: ParamAbiDecision,
    /// Stack/copy bytes saved per call by passing by reference instead of by value.
    pub bytes_saved_per_call: usize,
}

/// Parameter-passing ABI plan for a complete function signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnParamAbiPlan {
    /// Canonical function name.
    pub fn_name: String,
    /// Target calling convention.
    pub target: TargetAbi,
    /// Per-parameter ABI decisions in signature order.
    pub params: Vec<PlannedParamAbi>,
    /// Total register slots consumed across all parameters.
    pub total_reg_slots_used: usize,
    /// Target register argument budget.
    pub target_reg_budget: usize,
    /// Number of register slots spilling onto the stack (`total_reg_slots_used.saturating_sub(budget)`).
    pub stack_spill_slots: usize,
    /// Total bytes saved per call across all parameters.
    pub total_param_bytes_saved: usize,
}

/// Analyzes a function's return-value size, memory zone, and target calling
/// convention to produce a deterministic register-ABI and SRET-elimination plan.
///
/// Rules:
///
///   `ret_bytes <= target.register_return_ceiling_bytes()` (`16 B` on SysV AMD64
///   and AAPCS64; `8 B` on Wasm32): returns directly in registers
///   (`ReturnAbiDecision::RegisterDirect`) with zero `sret`.
///
///   `ret_bytes > ceiling` and `is_zone_a`: returns via caller-owned
///   `&mut StepScratch` out-parameter (`ReturnAbiDecision::OutParamStepScratch`),
///   preserving strict zero-allocation Zone A invariants for any payload size.
///
///   `ret_bytes > 1_024` and `!is_zone_a`: promotes to heap-allocated `Box<T>`
///   (`ReturnAbiDecision::BoxedHeapZoneB`), returning a single pointer register.
///
///   `ceiling < ret_bytes <= 1_024` and `!is_zone_a`: uses `&mut StepScratch`
///   out-parameter (`ReturnAbiDecision::OutParamStepScratch`) to eliminate hidden
///   `sret` without unnecessary Zone B heap allocations.
pub fn analyze_fn_abi_layout(
    fn_name: &str,
    ret_bytes: usize,
    is_zone_a: bool,
    target: TargetAbi,
) -> FnAbiPlan {
    let ceiling = target.register_return_ceiling_bytes();
    let ptr_bytes = target.sret_hidden_ptr_bytes();

    if ret_bytes <= ceiling {
        let return_registers_used = if ret_bytes == 0 {
            0
        } else if target == TargetAbi::Wasm32 || ret_bytes <= 8 {
            1
        } else {
            2
        };

        let reg_label = if return_registers_used == 0 {
            "none (ZST)"
        } else if return_registers_used == 1 {
            if target == TargetAbi::Wasm32 {
                target.return_register_pair()
            } else {
                target.single_return_register()
            }
        } else {
            target.return_register_pair()
        };

        let recommended_signature =
            format!("fn {fn_name}(...) -> Ret /* {ret_bytes}B direct in {reg_label}, zero sret */");
        let register_note = format!(
            "{}: {}B <= {}B ceiling -> direct register return via {} ({} reg slot(s), zero sret)",
            target.abi_name(),
            ret_bytes,
            ceiling,
            reg_label,
            return_registers_used
        );

        return FnAbiPlan {
            fn_name: fn_name.to_string(),
            target,
            is_zone_a,
            ret_bytes,
            register_ceiling_bytes: ceiling,
            decision: ReturnAbiDecision::RegisterDirect { bytes: ret_bytes },
            naive_required_sret: false,
            sret_eliminated: false,
            returns_in_registers: true,
            return_registers_used,
            hidden_sret_ptr_bytes_saved: 0,
            stack_memcpy_bytes_saved: 0,
            stack_frame_bytes_saved: 0,
            recommended_signature,
            register_note,
        };
    }

    if !is_zone_a && ret_bytes > ZONE_B_BOX_THRESHOLD_BYTES {
        let stack_frame_bytes_saved = ret_bytes.saturating_sub(target.word_bytes());
        let single_reg = target.single_return_register();
        let recommended_signature = format!(
            "fn {fn_name}(...) -> Box<Ret> /* {ret_bytes}B Zone B heap ptr in {single_reg} */"
        );
        let register_note = format!(
            "{}: Zone B {}B > {}B threshold -> Box<T> pointer in {} (eliminates hidden sret at {} and {}B stack copy)",
            target.abi_name(),
            ret_bytes,
            ZONE_B_BOX_THRESHOLD_BYTES,
            single_reg,
            target.sret_pointer_location(),
            ret_bytes
        );

        return FnAbiPlan {
            fn_name: fn_name.to_string(),
            target,
            is_zone_a,
            ret_bytes,
            register_ceiling_bytes: ceiling,
            decision: ReturnAbiDecision::BoxedHeapZoneB { bytes: ret_bytes },
            naive_required_sret: true,
            sret_eliminated: true,
            returns_in_registers: true,
            return_registers_used: 1,
            hidden_sret_ptr_bytes_saved: ptr_bytes,
            stack_memcpy_bytes_saved: ret_bytes,
            stack_frame_bytes_saved,
            recommended_signature,
            register_note,
        };
    }

    let single_reg = target.single_return_register();
    let zone_label = if is_zone_a { "Zone A" } else { "Zone B <=1KiB" };
    let recommended_signature =
        format!("fn {fn_name}(state: &State, out: &mut StepScratch) -> StepDecision");
    let register_note = format!(
        "{}: {} {}B > {}B ceiling -> &mut StepScratch out-param + StepDecision in {} (eliminates hidden sret at {} and {}B stack memcpy)",
        target.abi_name(),
        zone_label,
        ret_bytes,
        ceiling,
        single_reg,
        target.sret_pointer_location(),
        ret_bytes
    );

    FnAbiPlan {
        fn_name: fn_name.to_string(),
        target,
        is_zone_a,
        ret_bytes,
        register_ceiling_bytes: ceiling,
        decision: ReturnAbiDecision::OutParamStepScratch { bytes: ret_bytes },
        naive_required_sret: true,
        sret_eliminated: true,
        returns_in_registers: true,
        return_registers_used: 1,
        hidden_sret_ptr_bytes_saved: ptr_bytes,
        stack_memcpy_bytes_saved: ret_bytes,
        stack_frame_bytes_saved: ret_bytes,
        recommended_signature,
        register_note,
    }
}

/// Computes exact aggregate SRET elimination and stack-copy savings across a
/// slice of [`FnAbiPlan`] entries using deterministic ordered collections and
/// exact integer basis-point arithmetic.
pub fn compute_abi_sret_savings(plans: &[FnAbiPlan]) -> AbiOptimizationSummary {
    let mut register_direct_count: usize = 0;
    let mut out_param_scratch_count: usize = 0;
    let mut boxed_zone_b_count: usize = 0;
    let mut naive_sret_count: usize = 0;
    let mut sret_eliminated_count: usize = 0;
    let mut total_hidden_ptr_bytes_saved: usize = 0;
    let mut total_stack_memcpy_bytes_saved: usize = 0;
    let mut total_stack_frame_bytes_saved: usize = 0;
    let mut max_ret_bytes: usize = 0;
    let mut per_target_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut sret_eliminated_functions: BTreeSet<String> = BTreeSet::new();

    for plan in plans {
        match plan.decision {
            ReturnAbiDecision::RegisterDirect { .. } => {
                register_direct_count = register_direct_count.saturating_add(1);
            }
            ReturnAbiDecision::OutParamStepScratch { .. } => {
                out_param_scratch_count = out_param_scratch_count.saturating_add(1);
            }
            ReturnAbiDecision::BoxedHeapZoneB { .. } => {
                boxed_zone_b_count = boxed_zone_b_count.saturating_add(1);
            }
        }

        if plan.naive_required_sret {
            naive_sret_count = naive_sret_count.saturating_add(1);
        }
        if plan.sret_eliminated {
            sret_eliminated_count = sret_eliminated_count.saturating_add(1);
            sret_eliminated_functions.insert(plan.fn_name.clone());
        }

        total_hidden_ptr_bytes_saved =
            total_hidden_ptr_bytes_saved.saturating_add(plan.hidden_sret_ptr_bytes_saved);
        total_stack_memcpy_bytes_saved =
            total_stack_memcpy_bytes_saved.saturating_add(plan.stack_memcpy_bytes_saved);
        total_stack_frame_bytes_saved =
            total_stack_frame_bytes_saved.saturating_add(plan.stack_frame_bytes_saved);

        if plan.ret_bytes > max_ret_bytes {
            max_ret_bytes = plan.ret_bytes;
        }

        let target_key = plan.target.abi_name().to_string();
        let entry = per_target_counts.entry(target_key).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    let sret_elimination_rate_bps = if naive_sret_count == 0 {
        BPS_SCALE
    } else {
        let scaled = (sret_eliminated_count as u128).saturating_mul(BPS_SCALE as u128)
            / (naive_sret_count as u128);
        if scaled > BPS_SCALE as u128 {
            BPS_SCALE
        } else {
            scaled as u32
        }
    };

    AbiOptimizationSummary {
        total_functions: plans.len(),
        register_direct_count,
        out_param_scratch_count,
        boxed_zone_b_count,
        naive_sret_count,
        sret_eliminated_count,
        total_hidden_ptr_bytes_saved,
        total_stack_memcpy_bytes_saved,
        total_stack_frame_bytes_saved,
        sret_elimination_rate_bps,
        per_target_counts,
        sret_eliminated_functions,
        max_ret_bytes,
    }
}

/// Convenience helper that analyzes a batch of `(fn_name, ret_bytes, is_zone_a)`
/// descriptors for a target ABI and returns both the per-function plans and the
/// aggregate summary.
pub fn analyze_batch_abi_layouts(
    specs: &[(&str, usize, bool)],
    target: TargetAbi,
) -> (Vec<FnAbiPlan>, AbiOptimizationSummary) {
    let mut plans = Vec::with_capacity(specs.len());
    for &(fn_name, ret_bytes, is_zone_a) in specs {
        plans.push(analyze_fn_abi_layout(fn_name, ret_bytes, is_zone_a, target));
    }
    let summary = compute_abi_sret_savings(&plans);
    (plans, summary)
}

/// Rounds `offset` up to the next multiple of `align` (with `align` clamped to `>= 1`).
const fn align_up(offset: usize, align: usize) -> usize {
    let a = if align == 0 { 1 } else { align };
    let rem = offset % a;
    if rem == 0 {
        offset
    } else {
        offset.saturating_add(a - rem)
    }
}

/// Computes C-style repr layout size `(total_bytes, max_align)` for an ordered slice of fields.
fn compute_struct_size_and_align(fields: &[AbiField]) -> (usize, usize) {
    let mut offset: usize = 0;
    let mut max_align: usize = 1;
    for field in fields {
        let align = if field.align_bytes == 0 {
            1
        } else {
            field.align_bytes
        };
        if align > max_align {
            max_align = align;
        }
        offset = align_up(offset, align).saturating_add(field.size_bytes);
    }
    (align_up(offset, max_align), max_align)
}

/// Reorders struct fields by descending alignment (tie-breaking by descending
/// size, then lexicographic field name) to eliminate internal padding and check
/// whether the packed return type fits inside the target ABI register ceiling.
pub fn pack_return_struct_for_registers(
    fields: &[AbiField],
    target: TargetAbi,
) -> PackedReturnLayout {
    let ceiling = target.register_return_ceiling_bytes();
    let (original_bytes, _) = compute_struct_size_and_align(fields);

    let mut sorted: Vec<AbiField> = fields.to_vec();
    sorted.sort_by(|a, b| {
        let a_align = if a.align_bytes == 0 { 1 } else { a.align_bytes };
        let b_align = if b.align_bytes == 0 { 1 } else { b.align_bytes };
        b_align
            .cmp(&a_align)
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
            .then_with(|| a.name.cmp(&b.name))
    });

    let (packed_bytes, max_align) = compute_struct_size_and_align(&sorted);
    let eightbyte_slots = if packed_bytes == 0 {
        0
    } else {
        packed_bytes.saturating_add(7) / 8
    };
    let fits_in_registers = packed_bytes <= ceiling;
    let rescued_from_sret = original_bytes > ceiling && fits_in_registers;
    let padding_eliminated_bytes = original_bytes.saturating_sub(packed_bytes);
    let field_order = sorted.into_iter().map(|f| f.name).collect();

    PackedReturnLayout {
        original_bytes,
        packed_bytes,
        max_align,
        eightbyte_slots,
        fits_in_registers,
        rescued_from_sret,
        padding_eliminated_bytes,
        field_order,
    }
}

/// Analyzes parameter passing for a function under `target` ABI.
///
///
///   Parameters marked `is_mut_out` are lowered to `&mut StepScratch` (1 register slot).
///
///   Read-only parameters `<= target.register_return_ceiling_bytes()` are passed
///   directly by value in `0..=2` register slots.
///
///   Read-only parameters `> target.register_return_ceiling_bytes()` are rewritten
///   to `&T` shared references (1 register slot), avoiding by-value stack copies.
pub fn analyze_fn_param_abi(
    fn_name: &str,
    params: &[FnParamDescriptor],
    target: TargetAbi,
) -> FnParamAbiPlan {
    let ceiling = target.register_return_ceiling_bytes();
    let ptr_bytes = target.word_bytes();
    let target_reg_budget = target.int_arg_register_budget();

    let mut planned = Vec::with_capacity(params.len());
    let mut total_reg_slots_used: usize = 0;
    let mut total_param_bytes_saved: usize = 0;

    for param in params {
        let (decision, passed_bytes, reg_slots_used, bytes_saved_per_call) = if param.is_mut_out {
            (
                ParamAbiDecision::ByMutScratchOutParam {
                    bytes: param.size_bytes,
                    ref_bytes: ptr_bytes,
                },
                ptr_bytes,
                1,
                param.size_bytes.saturating_sub(ptr_bytes),
            )
        } else if param.size_bytes <= ceiling {
            let slots = if param.size_bytes == 0 {
                0
            } else if target == TargetAbi::Wasm32 || param.size_bytes <= 8 {
                1
            } else {
                2
            };
            (
                ParamAbiDecision::ByValueRegister {
                    bytes: param.size_bytes,
                },
                param.size_bytes,
                slots,
                0,
            )
        } else {
            (
                ParamAbiDecision::BySharedRef {
                    bytes: param.size_bytes,
                    ref_bytes: ptr_bytes,
                },
                ptr_bytes,
                1,
                param.size_bytes.saturating_sub(ptr_bytes),
            )
        };

        total_reg_slots_used = total_reg_slots_used.saturating_add(reg_slots_used);
        total_param_bytes_saved = total_param_bytes_saved.saturating_add(bytes_saved_per_call);

        planned.push(PlannedParamAbi {
            name: param.name.clone(),
            original_bytes: param.size_bytes,
            passed_bytes,
            reg_slots_used,
            decision,
            bytes_saved_per_call,
        });
    }

    let stack_spill_slots = total_reg_slots_used.saturating_sub(target_reg_budget);

    FnParamAbiPlan {
        fn_name: fn_name.to_string(),
        target,
        params: planned,
        total_reg_slots_used,
        target_reg_budget,
        stack_spill_slots,
        total_param_bytes_saved,
    }
}

/// Formats a deterministic, human-readable audit report of ABI plans and SRET savings.
pub fn format_abi_optimization_report(
    plans: &[FnAbiPlan],
    summary: &AbiOptimizationSummary,
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "ABI Register-Return & SRET Optimization Report (functions={}, sret_eliminated={}/{}, rate={}bps)",
        summary.total_functions,
        summary.sret_eliminated_count,
        summary.naive_sret_count,
        summary.sret_elimination_rate_bps
    );
    let _ = writeln!(
        out,
        "  RegisterDirect={}, OutParamStepScratch={}, BoxedHeapZoneB={}",
        summary.register_direct_count, summary.out_param_scratch_count, summary.boxed_zone_b_count
    );
    let _ = writeln!(
        out,
        "  Saved per pass: hidden_sret_ptr={}B, stack_memcpy={}B, stack_frame={}B",
        summary.total_hidden_ptr_bytes_saved,
        summary.total_stack_memcpy_bytes_saved,
        summary.total_stack_frame_bytes_saved
    );
    for plan in plans {
        let _ = writeln!(
            out,
            "  - {} [{} | {}]: {} -> {} ({})",
            plan.fn_name,
            plan.target.abi_name(),
            if plan.is_zone_a { "ZoneA" } else { "ZoneB" },
            plan.decision.kind_name(),
            plan.recommended_signature,
            plan.register_note
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_target_abi_register_ceilings_and_metadata() {
        assert_eq!(TargetAbi::SysVAmd64.register_return_ceiling_bytes(), 16);
        assert_eq!(TargetAbi::Aapcs64.register_return_ceiling_bytes(), 16);
        assert_eq!(TargetAbi::Wasm32.register_return_ceiling_bytes(), 8);

        assert_eq!(TargetAbi::SysVAmd64.return_register_pair(), "RAX:RDX");
        assert_eq!(TargetAbi::Aapcs64.return_register_pair(), "X0:X1");
        assert_eq!(TargetAbi::Wasm32.return_register_pair(), "i64-scalar");

        assert!(TargetAbi::SysVAmd64.sret_consumes_arg_register());
        assert!(!TargetAbi::Aapcs64.sret_consumes_arg_register());
        assert!(TargetAbi::Wasm32.sret_consumes_arg_register());

        assert_eq!(TargetAbi::SysVAmd64.sret_hidden_ptr_bytes(), 8);
        assert_eq!(TargetAbi::Aapcs64.sret_hidden_ptr_bytes(), 8);
        assert_eq!(TargetAbi::Wasm32.sret_hidden_ptr_bytes(), 4);
    }

    #[test]
    fn test_hot_register_direct_returns_sysv_and_aapcs64() {
        let zst = analyze_fn_abi_layout("noop_tick", 0, true, TargetAbi::SysVAmd64);
        assert_eq!(zst.decision, ReturnAbiDecision::RegisterDirect { bytes: 0 });
        assert_eq!(zst.return_registers_used, 0);
        assert!(!zst.naive_required_sret);
        assert!(!zst.sret_eliminated);

        let scalar = analyze_fn_abi_layout("step_decision", 8, true, TargetAbi::Aapcs64);
        assert_eq!(
            scalar.decision,
            ReturnAbiDecision::RegisterDirect { bytes: 8 }
        );
        assert_eq!(scalar.return_registers_used, 1);
        assert!(scalar.register_note.contains("X0"));

        let pair = analyze_fn_abi_layout("hot_pair_16b", 16, true, TargetAbi::SysVAmd64);
        assert_eq!(
            pair.decision,
            ReturnAbiDecision::RegisterDirect { bytes: 16 }
        );
        assert_eq!(pair.return_registers_used, 2);
        assert!(!pair.naive_required_sret);
        assert!(pair.returns_in_registers);
        assert!(pair.register_note.contains("RAX:RDX"));
    }

    #[test]
    fn test_wasm32_8b_ceiling_triggers_out_param_at_9b() {
        let fast = analyze_fn_abi_layout("wasm_hash64", 8, true, TargetAbi::Wasm32);
        assert_eq!(
            fast.decision,
            ReturnAbiDecision::RegisterDirect { bytes: 8 }
        );
        assert_eq!(fast.return_registers_used, 1);
        assert!(!fast.naive_required_sret);

        let spill = analyze_fn_abi_layout("wasm_pair_16b", 16, true, TargetAbi::Wasm32);
        assert_eq!(
            spill.decision,
            ReturnAbiDecision::OutParamStepScratch { bytes: 16 }
        );
        assert!(spill.naive_required_sret);
        assert!(spill.sret_eliminated);
        assert_eq!(spill.hidden_sret_ptr_bytes_saved, 4);
        assert_eq!(spill.stack_memcpy_bytes_saved, 16);
        assert_eq!(
            spill.recommended_signature,
            "fn wasm_pair_16b(state: &State, out: &mut StepScratch) -> StepDecision"
        );
    }

    #[test]
    fn test_zone_a_large_return_uses_step_scratch_never_boxes() {
        let plan_17 = analyze_fn_abi_layout("step_17b", 17, true, TargetAbi::SysVAmd64);
        assert_eq!(
            plan_17.decision,
            ReturnAbiDecision::OutParamStepScratch { bytes: 17 }
        );
        assert!(plan_17.sret_eliminated);
        assert_eq!(plan_17.hidden_sret_ptr_bytes_saved, 8);
        assert_eq!(plan_17.stack_memcpy_bytes_saved, 17);
        assert_eq!(
            plan_17.recommended_signature,
            "fn step_17b(state: &State, out: &mut StepScratch) -> StepDecision"
        );

        // Even at 4 KiB, Zone A must stay strictly zero-allocation (never Box<T>).
        let plan_4k = analyze_fn_abi_layout("step_state_4k", 4_096, true, TargetAbi::Aapcs64);
        assert_eq!(
            plan_4k.decision,
            ReturnAbiDecision::OutParamStepScratch { bytes: 4_096 }
        );
        assert!(plan_4k.is_zone_a);
        assert!(plan_4k.sret_eliminated);
        assert_eq!(plan_4k.stack_memcpy_bytes_saved, 4_096);
        assert_eq!(plan_4k.stack_frame_bytes_saved, 4_096);
    }

    #[test]
    fn test_zone_b_boxing_threshold_exact_boundary() {
        // Exactly 1_024 B in Zone B stays on scratch out-param (threshold is strictly > 1_024).
        let boundary = analyze_fn_abi_layout("build_1k_buf", 1_024, false, TargetAbi::SysVAmd64);
        assert_eq!(
            boundary.decision,
            ReturnAbiDecision::OutParamStepScratch { bytes: 1_024 }
        );
        assert!(boundary.sret_eliminated);

        // 1_025 B in Zone B promotes to Box<T> heap return.
        let boxed = analyze_fn_abi_layout("build_big_ast", 1_025, false, TargetAbi::SysVAmd64);
        assert_eq!(
            boxed.decision,
            ReturnAbiDecision::BoxedHeapZoneB { bytes: 1_025 }
        );
        assert!(boxed.naive_required_sret);
        assert!(boxed.sret_eliminated);
        assert_eq!(boxed.return_registers_used, 1);
        assert_eq!(boxed.hidden_sret_ptr_bytes_saved, 8);
        assert_eq!(boxed.stack_memcpy_bytes_saved, 1_025);
        assert_eq!(boxed.stack_frame_bytes_saved, 1_017);
        assert!(boxed.recommended_signature.contains("Box<Ret>"));
    }

    #[test]
    fn test_compute_abi_sret_savings_aggregates_deterministically() {
        let plans = vec![
            analyze_fn_abi_layout("hot_tag", 8, true, TargetAbi::SysVAmd64),
            analyze_fn_abi_layout("hot_pair", 16, true, TargetAbi::Aapcs64),
            analyze_fn_abi_layout("step_kernel", 256, true, TargetAbi::SysVAmd64),
            analyze_fn_abi_layout("wasm_frame", 32, true, TargetAbi::Wasm32),
            analyze_fn_abi_layout("zone_b_report", 2_048, false, TargetAbi::Aapcs64),
        ];

        let summary = compute_abi_sret_savings(&plans);
        assert_eq!(summary.total_functions, 5);
        assert_eq!(summary.register_direct_count, 2);
        assert_eq!(summary.out_param_scratch_count, 2);
        assert_eq!(summary.boxed_zone_b_count, 1);
        assert_eq!(summary.naive_sret_count, 3);
        assert_eq!(summary.sret_eliminated_count, 3);
        assert_eq!(summary.sret_elimination_rate_bps, 10_000);
        assert_eq!(summary.total_hidden_ptr_bytes_saved, 8 + 4 + 8);
        assert_eq!(summary.total_stack_memcpy_bytes_saved, 256 + 32 + 2_048);
        assert_eq!(
            summary.total_stack_frame_bytes_saved,
            256 + 32 + (2_048 - 8)
        );
        assert_eq!(summary.max_ret_bytes, 2_048);

        assert_eq!(summary.per_target_counts.get("sysv-amd64"), Some(&2));
        assert_eq!(summary.per_target_counts.get("aapcs64"), Some(&2));
        assert_eq!(summary.per_target_counts.get("wasm32"), Some(&1));

        let eliminated: Vec<&str> = summary
            .sret_eliminated_functions
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(
            eliminated,
            vec!["step_kernel", "wasm_frame", "zone_b_report"]
        );
    }

    #[test]
    fn test_compute_abi_sret_savings_empty_slice() {
        let summary = compute_abi_sret_savings(&[]);
        assert_eq!(summary.total_functions, 0);
        assert_eq!(summary.naive_sret_count, 0);
        assert_eq!(summary.sret_eliminated_count, 0);
        assert_eq!(summary.sret_elimination_rate_bps, BPS_SCALE);
        assert!(summary.per_target_counts.is_empty());
        assert!(summary.sret_eliminated_functions.is_empty());
    }

    #[test]
    fn test_pack_return_struct_rescues_padded_24b_into_16b_registers() {
        // Unpacked order: u8 (1) + [7 pad] + u64 (8) + u8 (1) + [7 pad] = 24 bytes (forces sret!)
        // Packed order:   u64 (8) + u8 (1) + u8 (1) + [6 pad] = 16 bytes (fits in RAX:RDX!)
        let fields = vec![
            AbiField {
                name: "flag_a".to_string(),
                size_bytes: 1,
                align_bytes: 1,
            },
            AbiField {
                name: "epoch".to_string(),
                size_bytes: 8,
                align_bytes: 8,
            },
            AbiField {
                name: "flag_b".to_string(),
                size_bytes: 1,
                align_bytes: 1,
            },
        ];

        let packed = pack_return_struct_for_registers(&fields, TargetAbi::SysVAmd64);
        assert_eq!(packed.original_bytes, 24);
        assert_eq!(packed.packed_bytes, 16);
        assert_eq!(packed.max_align, 8);
        assert_eq!(packed.eightbyte_slots, 2);
        assert!(packed.fits_in_registers);
        assert!(packed.rescued_from_sret);
        assert_eq!(packed.padding_eliminated_bytes, 8);
        assert_eq!(packed.field_order, vec!["epoch", "flag_a", "flag_b"]);
    }

    #[test]
    fn test_analyze_fn_param_abi_register_budget_and_spills() {
        let params = vec![
            FnParamDescriptor {
                name: "state".to_string(),
                size_bytes: 128,
                align_bytes: 8,
                is_mut_out: false,
            },
            FnParamDescriptor {
                name: "out_scratch".to_string(),
                size_bytes: 256,
                align_bytes: 8,
                is_mut_out: true,
            },
            FnParamDescriptor {
                name: "pair_arg".to_string(),
                size_bytes: 16,
                align_bytes: 8,
                is_mut_out: false,
            },
            FnParamDescriptor {
                name: "a".to_string(),
                size_bytes: 8,
                align_bytes: 8,
                is_mut_out: false,
            },
            FnParamDescriptor {
                name: "b".to_string(),
                size_bytes: 8,
                align_bytes: 8,
                is_mut_out: false,
            },
            FnParamDescriptor {
                name: "c".to_string(),
                size_bytes: 8,
                align_bytes: 8,
                is_mut_out: false,
            },
        ];

        // Total slots: 1 (&State) + 1 (&mut StepScratch) + 2 (pair_arg) + 1 + 1 + 1 = 7 slots.
        // SysV AMD64 budget = 6 => 1 spill slot; AAPCS64 budget = 8 => 0 spill slots.
        let sysv = analyze_fn_param_abi("step_fn", &params, TargetAbi::SysVAmd64);
        assert_eq!(sysv.total_reg_slots_used, 7);
        assert_eq!(sysv.target_reg_budget, 6);
        assert_eq!(sysv.stack_spill_slots, 1);
        assert_eq!(sysv.total_param_bytes_saved, (128 - 8) + (256 - 8));
        assert_eq!(
            sysv.params[0].decision,
            ParamAbiDecision::BySharedRef {
                bytes: 128,
                ref_bytes: 8,
            }
        );
        assert_eq!(
            sysv.params[1].decision,
            ParamAbiDecision::ByMutScratchOutParam {
                bytes: 256,
                ref_bytes: 8,
            }
        );

        let arm = analyze_fn_param_abi("step_fn", &params, TargetAbi::Aapcs64);
        assert_eq!(arm.total_reg_slots_used, 7);
        assert_eq!(arm.target_reg_budget, 8);
        assert_eq!(arm.stack_spill_slots, 0);
    }

    #[test]
    fn test_batch_analysis_and_report_formatting() {
        let specs = [
            ("fast_id", 8, true),
            ("step_engine", 64, true),
            ("load_manifest", 4_096, false),
        ];
        let (plans, summary) = analyze_batch_abi_layouts(&specs, TargetAbi::SysVAmd64);
        assert_eq!(plans.len(), 3);
        assert_eq!(summary.sret_eliminated_count, 2);

        let report = format_abi_optimization_report(&plans, &summary);
        assert!(report.contains("functions=3"));
        assert!(report.contains("sret_eliminated=2/2"));
        assert!(report.contains("rate=10000bps"));
        assert!(report.contains("OutParamStepScratch"));
        assert!(report.contains("BoxedHeapZoneB"));
    }
}
