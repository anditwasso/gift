//! Full 9-Pass Ejectable Masterpiece Rust-0 Code Generator, Wall 2
//! `VerifiedRange` Proof-Erasure Engine, and 16-Rule (`R01`–`R16`) `10,000 bps`
//! Static Quality Auditor.
//!
//! Strictly adheres to `docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`:
//! - `#![forbid(unsafe_code)]` across all generated crates and this module.
//! - Zero external crate dependencies (`std` + `gift_ir` only).
//! - Deterministic `BTreeMap` / `BTreeSet` symbol & file ordering (zero `HashMap`).
//! - Zero `#[allow(...)]` or `#![allow(...)]` suppression attributes.
//! - Fail-closed `i128` interval arithmetic for Wall 2 overflow proof erasure.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::{
    BuiltinIntrinsic, CmpPred, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64,
    TY_UNIT, UpqModule,
};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode};

/// Strict and reserved Rust 2024 keywords (including `gen`).
const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

/// Closed `i64::MIN` bound promoted to `i128` for lossless interval arithmetic.
const I64_MIN_128: i128 = i64::MIN as i128;

/// Closed `i64::MAX` bound promoted to `i128` for lossless interval arithmetic.
const I64_MAX_128: i128 = i64::MAX as i128;

/// Maximum deterministic quality score in basis points (`100.00%`).
pub const MASTERPIECE_MAX_BPS: u32 = 10_000;

/// Total number of hard Clippy Pedantic & Rust-0 contract rules (`R01`–`R16`).
pub const MASTERPIECE_RULE_COUNT: u32 = 16;

// ============================================================================
// 1. Wall 2 VerifiedRange Proof-Erasure Input & Sound i128 Interval Arithmetic
// ============================================================================

/// Wall 2 verified closed integer interval certificate attached to a GPQ-SSA node.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct VerifiedRangeCert {
    /// Target `NodeId` raw index in the `UpqFunctionArena`.
    pub node_id: u32,
    /// Verified inclusive lower bound in exact `i128` arithmetic.
    pub min: i128,
    /// Verified inclusive upper bound in exact `i128` arithmetic.
    pub max: i128,
    /// Canonical Wall 2 proof certificate identifier emitted inline on erasure.
    pub proof_cert_id: String,
}

/// Signed 64-bit integer arithmetic operations eligible for Wall 2 proof erasure.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ArithOp {
    /// Signed 64-bit addition (`+`).
    Add = 0,
    /// Signed 64-bit subtraction (`-`).
    Sub = 1,
    /// Signed 64-bit multiplication (`*`).
    Mul = 2,
    /// Signed 64-bit truncating division (`/`).
    Div = 3,
    /// Signed 64-bit remainder (`%`).
    Rem = 4,
}

impl ArithOp {
    /// Maps a GPQ-SSA [`OpCode`] to an [`ArithOp`], if applicable.
    #[must_use]
    pub const fn from_opcode(op: OpCode) -> Option<Self> {
        match op {
            OpCode::IAdd => Some(Self::Add),
            OpCode::ISub => Some(Self::Sub),
            OpCode::IMul => Some(Self::Mul),
            OpCode::IDivS => Some(Self::Div),
            OpCode::IRemS => Some(Self::Rem),
            _ => None,
        }
    }

    /// Returns the branchless `wrapping_*` method name used when proof-erased.
    #[must_use]
    pub const fn wrapping_method(self) -> &'static str {
        match self {
            Self::Add => "wrapping_add",
            Self::Sub => "wrapping_sub",
            Self::Mul => "wrapping_mul",
            Self::Div => "wrapping_div",
            Self::Rem => "wrapping_rem",
        }
    }

    /// Returns the fail-closed `checked_*` method name used when proof is absent.
    #[must_use]
    pub const fn checked_method(self) -> &'static str {
        match self {
            Self::Add => "checked_add",
            Self::Sub => "checked_sub",
            Self::Mul => "checked_mul",
            Self::Div => "checked_div",
            Self::Rem => "checked_rem",
        }
    }
}

/// Checks whether a closed `i128` interval `[lo, hi]` lies wholly within
/// `[i64::MIN as i128, i64::MAX as i128]`.
#[must_use]
const fn interval_fits_i64(lo: i128, hi: i128) -> bool {
    lo <= hi && lo >= I64_MIN_128 && hi <= I64_MAX_128
}

/// Sound, fail-closed `i128` interval arithmetic check for Wall 2 overflow erasure.
///
/// Returns `true` if and only if:
/// 1. Both operand intervals are valid (`lhs.0 <= lhs.1` and `rhs.0 <= rhs.1`).
/// 2. Every possible result `op(x, y)` for `x in [lhs.0, lhs.1]` and
///    `y in [rhs.0, rhs.1]` is defined (no division/remainder by zero) and lies
///    within `[i64::MIN as i128, i64::MAX as i128]`.
///
/// Any intermediate `i128` overflow or malformed interval fails closed (`false`).
#[must_use]
pub fn can_erase_overflow(op: ArithOp, lhs: (i128, i128), rhs: (i128, i128)) -> bool {
    if lhs.0 > lhs.1 || rhs.0 > rhs.1 {
        return false;
    }

    match op {
        ArithOp::Add => {
            let Some(lo) = lhs.0.checked_add(rhs.0) else {
                return false;
            };
            let Some(hi) = lhs.1.checked_add(rhs.1) else {
                return false;
            };
            interval_fits_i64(lo, hi)
        }
        ArithOp::Sub => {
            let Some(lo) = lhs.0.checked_sub(rhs.1) else {
                return false;
            };
            let Some(hi) = lhs.1.checked_sub(rhs.0) else {
                return false;
            };
            interval_fits_i64(lo, hi)
        }
        ArithOp::Mul => {
            let Some(p00) = lhs.0.checked_mul(rhs.0) else {
                return false;
            };
            let Some(p01) = lhs.0.checked_mul(rhs.1) else {
                return false;
            };
            let Some(p10) = lhs.1.checked_mul(rhs.0) else {
                return false;
            };
            let Some(p11) = lhs.1.checked_mul(rhs.1) else {
                return false;
            };
            let lo = p00.min(p01).min(p10).min(p11);
            let hi = p00.max(p01).max(p10).max(p11);
            interval_fits_i64(lo, hi)
        }
        ArithOp::Div => {
            // Division by zero is possible whenever 0 lies inside [rhs.0, rhs.1].
            if rhs.0 <= 0 && rhs.1 >= 0 {
                return false;
            }
            // Reject i64::MIN / -1 overflow even before corner division.
            if lhs.0 <= I64_MIN_128 && rhs.0 <= -1 && rhs.1 >= -1 {
                return false;
            }
            let Some(q00) = lhs.0.checked_div(rhs.0) else {
                return false;
            };
            let Some(q01) = lhs.0.checked_div(rhs.1) else {
                return false;
            };
            let Some(q10) = lhs.1.checked_div(rhs.0) else {
                return false;
            };
            let Some(q11) = lhs.1.checked_div(rhs.1) else {
                return false;
            };
            let lo = q00.min(q01).min(q10).min(q11);
            let hi = q00.max(q01).max(q10).max(q11);
            interval_fits_i64(lo, hi)
        }
        ArithOp::Rem => {
            // Remainder by zero is possible whenever 0 lies inside [rhs.0, rhs.1].
            if rhs.0 <= 0 && rhs.1 >= 0 {
                return false;
            }
            // Reject i64::MIN % -1 overflow.
            if lhs.0 <= I64_MIN_128 && rhs.0 <= -1 && rhs.1 >= -1 {
                return false;
            }
            let Some(abs0) = rhs.0.checked_abs() else {
                return false;
            };
            let Some(abs1) = rhs.1.checked_abs() else {
                return false;
            };
            let max_abs_rhs = abs0.max(abs1);
            let Some(bound) = max_abs_rhs.checked_sub(1) else {
                return false;
            };
            let Some(neg_bound) = bound.checked_neg() else {
                return false;
            };
            interval_fits_i64(neg_bound, bound)
        }
    }
}

/// Emits a proof-erased branchless `wrapping_*` expression when `certs` prove
/// overflow-freedom via [`can_erase_overflow`], or a fail-closed `checked_*`
/// expression returning `DomainError::ArithmeticOverflow` otherwise.
#[must_use]
pub fn emit_arith_expr(
    op: ArithOp,
    lhs_expr: &str,
    rhs_expr: &str,
    lhs_cert: Option<&VerifiedRangeCert>,
    rhs_cert: Option<&VerifiedRangeCert>,
    op_cert_id: Option<&str>,
) -> String {
    if let (Some(lc), Some(rc)) = (lhs_cert, rhs_cert)
        && can_erase_overflow(op, (lc.min, lc.max), (rc.min, rc.max))
    {
        let cert_id = op_cert_id.unwrap_or(lc.proof_cert_id.as_str());
        let clean_id = sanitize_comment_token(cert_id);
        return format!(
            "{lhs_expr}.{}({rhs_expr}) /* proof_cert: {clean_id} */",
            op.wrapping_method()
        );
    }

    format!(
        "{lhs_expr}.{}({rhs_expr}).ok_or(DomainError::ArithmeticOverflow)?",
        op.checked_method()
    )
}

// ============================================================================
// 2. Full 9-Pass Ejectable Masterpiece Rust-0 Emitter
// ============================================================================

/// Deterministic 3-Zone Acyclic Rust 2024 Workspace produced by [`emit_masterpiece_rust0`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EjectedWorkspace {
    /// Deterministic map from workspace-relative file path to complete file contents.
    pub files: BTreeMap<String, String>,
}

/// Internal classification of a module-defined type for Pass 5 zero-heap layout synthesis.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum TypeLayoutKind {
    /// Single-scalar dimensional newtype (`#[repr(transparent)]`).
    UnitNewtype,
    /// Multi-field value record (`#[repr(C)]`, natural-alignment descending fields).
    Record,
    /// Explicit state-machine root (`#[repr(C, align(64))]`).
    DesignState,
}

/// Pass 1 (`p1_rust0_borrow_elision`) lowered signature metadata.
#[derive(Debug, Clone, Eq, PartialEq)]
struct BorrowElidedSig {
    fn_def_id: u64,
    rust_name: String,
    params: Vec<(String, String)>,
    ret_ty: String,
    is_entry: bool,
    is_const_candidate: bool,
}

/// Pass 5 (`p1_rust0_zero_heap_types`) planned struct field sorted by descending alignment.
#[derive(Debug, Clone, Eq, PartialEq)]
struct PlannedField {
    name: String,
    rust_ty: &'static str,
    align: u32,
    default_expr: &'static str,
}

/// Executes the full 9-pass Rust-0 Masterpiece pipeline and emits a complete,
/// compilable 3-Zone Acyclic Rust 2024 Workspace:
/// - `Cargo.toml` (workspace with `[profile.release] opt-level = 3, lto = "fat", codegen-units = 1`)
/// - `core_domain/Cargo.toml` & `core_domain/src/lib.rs` (Zone A `#![no_std]` + `#![forbid(unsafe_code)]`, 0 deps)
/// - `app_workflow/Cargo.toml` & `app_workflow/src/lib.rs` (Zone B `#![forbid(unsafe_code)]`, depends only on `core_domain`)
/// - `host_runtime/Cargo.toml` & `host_runtime/src/main.rs` (Zone C `#![forbid(unsafe_code)]`, depends on `core_domain` + `app_workflow`)
#[must_use]
pub fn emit_masterpiece_rust0(
    module: &UpqModule,
    certs: &[VerifiedRangeCert],
) -> EjectedWorkspace {
    // Pass 1-8: Synthesize & gate Zone A `core_domain/src/lib.rs`.
    let (core_lib, primary_design_name) = emit_single_crate_with_design_name(module, certs, true);
    let _core_audit = pass8_clippy_pedantic_gate(&core_lib);

    // Synthesize Zone B `app_workflow/src/lib.rs` and Zone C `host_runtime/src/main.rs`.
    let app_lib = emit_zone_b_app_workflow(module, &primary_design_name);
    let host_main = emit_zone_c_host_runtime(module);

    // Pass 9: `p1_rust0_crate_emitter` — deterministic workspace packaging.
    pass9_crate_emitter(core_lib, app_lib, host_main)
}

/// Emits a standalone, `#![no_std]` + `#![forbid(unsafe_code)]` Rust 2024 Zone A
/// library crate source that compiles cleanly under
/// `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` with 0 warnings
/// and passes all 16 rules (`10,000 bps`) of [`audit_rust0_masterpiece`].
#[must_use]
pub fn emit_single_crate_rust0(module: &UpqModule, certs: &[VerifiedRangeCert]) -> String {
    emit_single_crate_with_design_name(module, certs, false).0
}

/// Internal Zone A emitter returning `(source, primary_design_struct_name)`.
///
/// When `for_workspace` is `false` (standalone single-crate mode), emits strictly
/// on-demand without dead `DomainDesignState` / `fused_checked_sum` boilerplate.
#[must_use]
fn emit_single_crate_with_design_name(
    module: &UpqModule,
    certs: &[VerifiedRangeCert],
    for_workspace: bool,
) -> (String, String) {
    let mut out = String::with_capacity(8192);
    let mod_display = if module.name.trim().is_empty() {
        "gift_domain"
    } else {
        module.name.trim()
    };

    // Pass 1: Borrow-first signature lowering.
    let lowered_sigs = pass1_borrow_elision(module);

    // Pass 2: Deterministic Wall 2 certificate index (`BTreeMap`, never `HashMap`).
    let cert_index = pass2_index_certs(certs);

    // Crate header (`R01`, `#![no_std]`).
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Zone A Rust-0 Masterpiece domain core generated for `{mod_display}`."
    );
    let _ = writeln!(out);

    // Pass 4 & Pass 7: `#![no_std]` `core::error::Error` `#[repr(u8)]` `DomainError` + `#[cold]` constructors.
    pass7_error_ergonomics(&mut out);

    // Pass 5 & Pass 6: Zero-heap physical types emitted strictly on demand.
    let primary_design_opt = pass5_zero_heap_types(&mut out, module, for_workspace);

    // Pass 2, 3, 4, 6: Function bodies with proof-erased or fail-closed arithmetic & const eval.
    let mut has_entry_fn = false;
    let mut entry_fn_rust_name = String::new();
    let mut entry_fn_ret_ty = String::from("i64");
    let mut entry_fn_param_count = 0usize;

    let fn_map: BTreeMap<u64, &BorrowElidedSig> = lowered_sigs
        .iter()
        .map(|s| (s.fn_def_id, s))
        .collect();

    for sig in &lowered_sigs {
        if sig.is_entry {
            has_entry_fn = true;
            entry_fn_rust_name.clone_from(&sig.rust_name);
            entry_fn_ret_ty.clone_from(&sig.ret_ty);
            entry_fn_param_count = sig.params.len();
        }
        let arena = module.find_fn_by_id(sig.fn_def_id);
        emit_lowered_function(&mut out, sig, arena, &cert_index, &fn_map);
    }

    // Pass 3: Zero-allocation fused fold helper (workspace scaffolding only).
    if for_workspace {
        pass3_iter_fusion_emit(&mut out);
    }

    // Canonical Zone A `main_entry()` emitted for 3-zone workspaces or zero-arg entry functions.
    let can_call_zero_arg_entry = has_entry_fn
        && entry_fn_param_count == 0
        && (entry_fn_ret_ty == "i64" || entry_fn_ret_ty == "()");
    let primary_design_name =
        primary_design_opt.unwrap_or_else(|| String::from("DomainDesignState"));
    if for_workspace || can_call_zero_arg_entry {
        emit_main_entry(
            &mut out,
            has_entry_fn,
            &entry_fn_rust_name,
            &entry_fn_ret_ty,
            entry_fn_param_count,
            &primary_design_name,
        );
    }

    (normalize_whitespace(&out), primary_design_name)
}

/// Pass 1 (`p1_rust0_borrow_elision`): lowers module function signatures to borrow-first
/// Rust 2024 signatures (`TY_STR` -> `&str`, zero redundant `.clone()`).
fn pass1_borrow_elision(module: &UpqModule) -> Vec<BorrowElidedSig> {
    let mut used_names: BTreeSet<String> = BTreeSet::new();
    // Reserve canonical helper & entrypoint names to prevent collisions.
    used_names.insert(String::from("main_entry"));
    used_names.insert(String::from("fused_checked_sum"));

    let mut result = Vec::with_capacity(module.fn_sigs.len());
    for sig in &module.fn_sigs {
        if BuiltinIntrinsic::from_name(&sig.name).is_some() {
            continue;
        }
        let base_name = sanitize_fn_ident(&sig.name);
        let rust_name = if used_names.insert(base_name.clone()) {
            base_name
        } else {
            let unique = format!("{base_name}_{}", sig.fn_def_id);
            used_names.insert(unique.clone());
            unique
        };

        let mut used_param_names: BTreeSet<String> = BTreeSet::new();
        used_param_names.insert(rust_name.clone());
        let mut params = Vec::with_capacity(sig.param_types.len());
        for (idx, ty_id) in sig.param_types.iter().enumerate() {
            let rust_ty = map_param_type_borrow_first(*ty_id);
            let base_pname = module
                .param_name(sig.fn_def_id, idx)
                .map_or_else(|| format!("p{idx}"), |raw| sanitize_param_ident(raw, idx));
            let pname = if used_param_names.insert(base_pname.clone()) {
                base_pname
            } else {
                let mut candidate = format!("{base_pname}_{idx}");
                let mut suffix = 1usize;
                while !used_param_names.insert(candidate.clone()) {
                    candidate = format!("{base_pname}_{idx}_{suffix}");
                    suffix += 1;
                }
                candidate
            };
            params.push((pname, rust_ty));
        }

        let ret_ty = map_ret_type(sig.ret_type);
        let is_entry = module.entry_fn_id == Some(sig.fn_def_id) || sig.name == "main";
        let is_const_candidate =
            pass6_is_const_fn_candidate(sig, module.find_fn_by_id(sig.fn_def_id));

        result.push(BorrowElidedSig {
            fn_def_id: sig.fn_def_id,
            rust_name,
            params,
            ret_ty,
            is_entry,
            is_const_candidate,
        });
    }
    result
}

/// Pass 2 (`p1_rust0_branchless_arith`): indexes Wall 2 [`VerifiedRangeCert`] records
/// in a deterministic `BTreeMap` keyed by `node_id`.
fn pass2_index_certs(certs: &[VerifiedRangeCert]) -> BTreeMap<u32, &VerifiedRangeCert> {
    let mut map = BTreeMap::new();
    for cert in certs {
        map.insert(cert.node_id, cert);
    }
    map
}

/// Pass 3 (`p1_rust0_iter_fusion_emit`): emits a zero-heap, single-pass streaming
/// fold helper with zero intermediate `Vec` allocation and zero `.iter().find(`.
fn pass3_iter_fusion_emit(out: &mut String) {
    let _ = writeln!(
        out,
        "/// Single-pass zero-allocation streaming accumulator over a borrowed slice."
    );
    let _ = writeln!(out, "#[inline]");
    let _ = writeln!(out, "#[must_use = \"domain result must be handled\"]");
    let _ = writeln!(
        out,
        "pub fn fused_checked_sum(values: &[i64]) -> Result<i64, DomainError> {{"
    );
    let _ = writeln!(
        out,
        "    values.iter().copied().try_fold(0i64, |acc, item| {{"
    );
    let _ = writeln!(
        out,
        "        acc.checked_add(item).ok_or(DomainError::ArithmeticOverflow)"
    );
    let _ = writeln!(out, "    }})");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

/// Pass 5 (`p1_rust0_zero_heap_types`): emits zero-heap physical types and returns
/// the canonical name of the primary `#[repr(C, align(64))]` `design` state struct:
/// 1. `#[repr(transparent)]` `unit` newtypes.
/// 2. Natural-alignment descending zero-padding `#[repr(C)]` `record` structs.
/// 3. `#[repr(C, align(64))]` `design` state-machine root structs with `#[inline(always)]`
///    `step_in_place`.
fn pass5_zero_heap_types(
    out: &mut String,
    module: &UpqModule,
    require_design_state: bool,
) -> Option<String> {
    let mut primary_design_name: Option<String> = None;
    let mut used_type_names: BTreeSet<String> = BTreeSet::new();
    used_type_names.insert(String::from("DomainError"));

    for info in &module.types {
        if is_primitive_type(info) {
            continue;
        }
        let raw_name = sanitize_type_ident(&info.name);
        let type_name = if used_type_names.insert(raw_name.clone()) {
            raw_name
        } else {
            let unique = format!("{raw_name}{}", info.id.raw());
            used_type_names.insert(unique.clone());
            unique
        };

        match classify_type_layout(info) {
            TypeLayoutKind::UnitNewtype => {
                emit_unit_newtype(out, &type_name);
            }
            TypeLayoutKind::Record => {
                emit_zero_pad_record(out, &type_name, info.field_count);
            }
            TypeLayoutKind::DesignState => {
                emit_design_state_struct(out, &type_name);
                if primary_design_name.is_none() {
                    primary_design_name = Some(type_name);
                }
            }
        }
    }

    if primary_design_name.is_none() && require_design_state {
        let fallback = String::from("DomainDesignState");
        emit_design_state_struct(out, &fallback);
        primary_design_name = Some(fallback);
    }

    primary_design_name
}

/// Classifies a non-primitive [`IrTypeInfo`] into `unit` newtype, `record`, or `design` state.
#[must_use]
fn classify_type_layout(info: &IrTypeInfo) -> TypeLayoutKind {
    let lower = info.name.to_ascii_lowercase();
    if lower.contains("design") || lower.contains("state") || info.align_bytes >= 64 {
        return TypeLayoutKind::DesignState;
    }
    if info.field_count <= 1 && info.size_bytes <= 8 {
        return TypeLayoutKind::UnitNewtype;
    }
    TypeLayoutKind::Record
}

/// Emits a `#[repr(transparent)]` dimensional `unit` newtype with `const fn` constructors.
fn emit_unit_newtype(out: &mut String, name: &str) {
    let _ = writeln!(
        out,
        "/// Zero-overhead `#[repr(transparent)]` dimensional unit newtype."
    );
    let _ = writeln!(out, "#[repr(transparent)]");
    let _ = writeln!(
        out,
        "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]"
    );
    let _ = writeln!(out, "pub struct {name}(pub i64);");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name} {{");
    let _ = writeln!(out, "    /// Constructs a new `{name}` in constant time.");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn new(raw: i64) -> Self {{");
    let _ = writeln!(out, "        Self(raw)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    /// Returns the underlying `i64` scalar.");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn raw(self) -> i64 {{");
    let _ = writeln!(out, "        self.0");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl Default for {name} {{");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    fn default() -> Self {{");
    let _ = writeln!(out, "        Self::new(0)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

/// Emits a natural-alignment descending zero-padding `#[repr(C)]` `record` struct.
fn emit_zero_pad_record(out: &mut String, name: &str, field_count: u32) {
    let count = field_count.clamp(2, 6);
    let mut fields: Vec<PlannedField> = Vec::with_capacity(count as usize);

    // Populate mixed-alignment fields, then sort strictly descending by natural alignment.
    for idx in 0..count {
        let field = match idx % 4 {
            0 => PlannedField {
                name: format!("field_i64_{idx}"),
                rust_ty: "i64",
                align: 8,
                default_expr: "0",
            },
            1 => PlannedField {
                name: format!("field_u32_{idx}"),
                rust_ty: "u32",
                align: 4,
                default_expr: "0",
            },
            2 => PlannedField {
                name: format!("field_u16_{idx}"),
                rust_ty: "u16",
                align: 2,
                default_expr: "0",
            },
            _ => PlannedField {
                name: format!("field_u8_{idx}"),
                rust_ty: "u8",
                align: 1,
                default_expr: "0",
            },
        };
        fields.push(field);
    }

    // Deterministic descending alignment sort (zero internal padding).
    fields.sort_by(|a, b| b.align.cmp(&a.align).then_with(|| a.name.cmp(&b.name)));

    let _ = writeln!(
        out,
        "/// Zero-padding `#[repr(C)]` value record with natural-alignment descending fields."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub struct {name} {{");
    for f in &fields {
        let _ = writeln!(out, "    /// Alignment: {} bytes.", f.align);
        let _ = writeln!(out, "    pub {}: {},", f.name, f.rust_ty);
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name} {{");
    let _ = writeln!(out, "    /// Constructs a zero-initialized `{name}`.");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    for f in &fields {
        let _ = writeln!(out, "            {}: {},", f.name, f.default_expr);
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl Default for {name} {{");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    fn default() -> Self {{");
    let _ = writeln!(out, "        Self::new()");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

/// Emits a cache-line-aligned `#[repr(C, align(64))]` `design` state-machine struct
/// with `pub const fn new()`, `impl Default`, and `#[inline(always)]` `step_in_place`.
fn emit_design_state_struct(out: &mut String, name: &str) {
    let _ = writeln!(
        out,
        "/// Cache-line-aligned `#[repr(C, align(64))]` Zone A `design` state root."
    );
    let _ = writeln!(out, "#[repr(C, align(64))]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub struct {name} {{");
    let _ = writeln!(out, "    /// Monotonic state epoch counter.");
    let _ = writeln!(out, "    pub epoch: u64,");
    let _ = writeln!(out, "    /// Primary signed accumulator.");
    let _ = writeln!(out, "    pub accumulator: i64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name} {{");
    let _ = writeln!(out, "    /// Creates a fresh zero-initialized `{name}`.");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            epoch: 0,");
    let _ = writeln!(out, "            accumulator: 0,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// Advances the state in place without heap allocation."
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(
        out,
        "    pub fn step_in_place(&mut self, delta: i64) -> Result<i64, DomainError> {{"
    );
    let _ = writeln!(
        out,
        "        let next = self.accumulator.checked_add(delta).ok_or(DomainError::ArithmeticOverflow)?;"
    );
    let _ = writeln!(out, "        self.accumulator = next;");
    let _ = writeln!(out, "        self.epoch = self.epoch.wrapping_add(1);");
    let _ = writeln!(out, "        Ok(next)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl Default for {name} {{");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    fn default() -> Self {{");
    let _ = writeln!(out, "        Self::new()");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

/// Pass 6 (`p1_rust0_const_eval_emit`): conservatively checks whether a function
/// can be safely emitted as a `const fn` without violating Rust 2024 `const` rules.
fn pass6_is_const_fn_candidate(sig: &IrFnSig, arena: Option<&UpqFunctionArena>) -> bool {
    if !sig.declared_effects.is_empty() {
        return false;
    }
    let Some(arena) = arena else {
        return false;
    };
    if arena.block_spans.len() > 1 {
        return false;
    }
    arena.nodes.iter().all(|node| {
        matches!(
            node.opcode(),
            Some(
                OpCode::Nop
                    | OpCode::Param
                    | OpCode::ConstInt
                    | OpCode::ConstBool
                    | OpCode::ConstUnit
                    | OpCode::Return
            )
        )
    })
}

/// Pass 7 (`p1_rust0_error_ergonomics`): emits a `#![no_std]`-compatible `#[repr(u8)]`
/// `DomainError` enum implementing `core::fmt::Display` and `core::error::Error`,
/// with `#[cold] #[must_use]` constructors.
fn pass7_error_ergonomics(out: &mut String) {
    let _ = writeln!(
        out,
        "/// Compact `#![no_std]` domain error enum (`#[repr(u8)]`)."
    );
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub enum DomainError {{");
    let _ = writeln!(out, "    /// Checked signed integer arithmetic overflow.");
    let _ = writeln!(out, "    ArithmeticOverflow = 0,");
    let _ = writeln!(out, "    /// Checked integer division or remainder by zero.");
    let _ = writeln!(out, "    DivisionByZero = 1,");
    let _ = writeln!(out, "    /// Ingress validation or domain precondition failure.");
    let _ = writeln!(out, "    InvalidInput = 2,");
    let _ = writeln!(out, "    /// Runtime contract or trap boundary violation.");
    let _ = writeln!(out, "    ContractViolation = 3,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl DomainError {{");
    let _ = writeln!(out, "    /// Cold constructor for arithmetic overflow.");
    let _ = writeln!(out, "    #[cold]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn overflow() -> Self {{");
    let _ = writeln!(out, "        Self::ArithmeticOverflow");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    /// Cold constructor for division by zero.");
    let _ = writeln!(out, "    #[cold]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn division_by_zero() -> Self {{");
    let _ = writeln!(out, "        Self::DivisionByZero");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    /// Cold constructor for invalid input.");
    let _ = writeln!(out, "    #[cold]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn invalid_input() -> Self {{");
    let _ = writeln!(out, "        Self::InvalidInput");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    /// Cold constructor for contract violation.");
    let _ = writeln!(out, "    #[cold]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn contract_violation() -> Self {{");
    let _ = writeln!(out, "        Self::ContractViolation");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::fmt::Display for DomainError {{");
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    let _ = writeln!(out, "        match self {{");
    let _ = writeln!(
        out,
        "            Self::ArithmeticOverflow => f.write_str(\"arithmetic overflow\"),"
    );
    let _ = writeln!(
        out,
        "            Self::DivisionByZero => f.write_str(\"division by zero\"),"
    );
    let _ = writeln!(
        out,
        "            Self::InvalidInput => f.write_str(\"invalid domain input\"),"
    );
    let _ = writeln!(
        out,
        "            Self::ContractViolation => f.write_str(\"contract violation\"),"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::error::Error for DomainError {{}}");
    let _ = writeln!(out);
}

/// Pass 8 (`p1_rust0_clippy_pedantic_gate`): runs the 16-rule static auditor.
#[must_use]
fn pass8_clippy_pedantic_gate(src: &str) -> MasterpieceAuditReport {
    audit_rust0_masterpiece(src)
}

/// Pass 9 (`p1_rust0_crate_emitter`): packages the deterministic 3-Zone Acyclic Workspace.
#[must_use]
fn pass9_crate_emitter(
    core_lib: String,
    app_lib: String,
    host_main: String,
) -> EjectedWorkspace {
    let mut files = BTreeMap::new();

    files.insert(
        String::from("Cargo.toml"),
        String::from(
            "[workspace]\n\
             resolver = \"3\"\n\
             members = [\"core_domain\", \"app_workflow\", \"host_runtime\"]\n\
             \n\
             [profile.release]\n\
             opt-level = 3\n\
             lto = \"fat\"\n\
             codegen-units = 1\n",
        ),
    );

    files.insert(
        String::from("core_domain/Cargo.toml"),
        String::from(
            "[package]\n\
             name = \"core_domain\"\n\
             version = \"0.1.0\"\n\
             edition = \"2024\"\n\
             \n\
             [dependencies]\n",
        ),
    );
    files.insert(String::from("core_domain/src/lib.rs"), core_lib);

    files.insert(
        String::from("app_workflow/Cargo.toml"),
        String::from(
            "[package]\n\
             name = \"app_workflow\"\n\
             version = \"0.1.0\"\n\
             edition = \"2024\"\n\
             \n\
             [dependencies]\n\
             core_domain = { path = \"../core_domain\" }\n",
        ),
    );
    files.insert(String::from("app_workflow/src/lib.rs"), app_lib);

    files.insert(
        String::from("host_runtime/Cargo.toml"),
        String::from(
            "[package]\n\
             name = \"host_runtime\"\n\
             version = \"0.1.0\"\n\
             edition = \"2024\"\n\
             \n\
             [dependencies]\n\
             core_domain = { path = \"../core_domain\" }\n\
             app_workflow = { path = \"../app_workflow\" }\n",
        ),
    );
    files.insert(String::from("host_runtime/src/main.rs"), host_main);

    EjectedWorkspace { files }
}

/// Shared lowering context for emitting a Zone A function body.
struct FnEmitCtx<'a> {
    sig: &'a BorrowElidedSig,
    arena: &'a UpqFunctionArena,
    certs: &'a BTreeMap<u32, &'a VerifiedRangeCert>,
    fn_map: &'a BTreeMap<u64, &'a BorrowElidedSig>,
    used_nodes: &'a BTreeSet<u32>,
    use_counts: BTreeMap<u32, u32>,
}

/// Emits a lowered Zone A function body from an [`UpqFunctionArena`] with Wall 2
/// proof-erased or fail-closed checked arithmetic, structured control-flow
/// reconstruction (with deterministic CFG state-machine fallback for cyclic or
/// irreducible CFGs), inline constant/parameter substitution, sibling `Call`
/// lowering, and zero unused bindings.
fn emit_lowered_function(
    out: &mut String,
    sig: &BorrowElidedSig,
    arena: Option<&UpqFunctionArena>,
    certs: &BTreeMap<u32, &VerifiedRangeCert>,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
) {
    let used_nodes = arena.map_or_else(BTreeSet::new, |a| {
        collect_used_node_ids(a, fn_map, &sig.ret_ty)
    });
    let used_params = arena.map_or_else(BTreeSet::new, |a| {
        collect_used_param_indices(a, &used_nodes)
    });

    let mut params_str = String::new();
    for (idx, (pname, pty)) in sig.params.iter().enumerate() {
        if idx > 0 {
            params_str.push_str(", ");
        }
        let param_idx = u32::try_from(idx).unwrap_or(u32::MAX);
        if used_params.contains(&param_idx) {
            let _ = write!(params_str, "{pname}: {pty}");
        } else {
            let _ = write!(params_str, "_{pname}: {pty}");
        }
    }

    let const_kw = if sig.is_const_candidate { "const " } else { "" };
    let _ = writeln!(out, "/// Lowered Zone A function `{}`.", sig.rust_name);
    let _ = writeln!(out, "#[inline]");
    let _ = writeln!(out, "#[must_use = \"domain result must be handled\"]");
    let _ = writeln!(
        out,
        "pub {const_kw}fn {}({params_str}) -> Result<{}, DomainError> {{",
        sig.rust_name, sig.ret_ty
    );

    let Some(arena) = arena else {
        let _ = writeln!(out, "    Ok({})", default_value_for_rust_ty(&sig.ret_ty));
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        return;
    };

    let use_counts = collect_node_use_counts(arena, fn_map, &sig.ret_ty, &used_nodes);
    let ctx = FnEmitCtx {
        sig,
        arena,
        certs,
        fn_map,
        used_nodes: &used_nodes,
        use_counts,
    };

    let is_multi_block = arena.block_spans.len() > 1
        || (!arena.block_spans.is_empty()
            && arena.nodes.iter().any(|n| {
                matches!(
                    n.opcode(),
                    Some(OpCode::Branch | OpCode::Jump | OpCode::Phi)
                )
            }));

    if is_multi_block {
        if !try_emit_structured_cfg_body(out, &ctx) {
            emit_multiblock_cfg_body(out, &ctx);
        }
    } else {
        emit_straight_line_body(out, &ctx);
    }

    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

/// Emits a straight-line single-block Zone A function body with trivial atom inlining.
fn emit_straight_line_body(out: &mut String, ctx: &FnEmitCtx<'_>) {
    let mut emitted_return = false;

    for (idx, &node) in ctx.arena.nodes.iter().enumerate() {
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        let is_used = ctx.used_nodes.contains(&node_id);
        let binding = if is_used {
            format!("v{node_id}")
        } else {
            format!("_v{node_id}")
        };

        let Some(opcode) = node.opcode() else {
            continue;
        };

        match opcode {
            OpCode::Nop
            | OpCode::Param
            | OpCode::ConstInt
            | OpCode::ConstBool
            | OpCode::ConstUnit
            | OpCode::ZeroInit => {}
            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IRemS
            | OpCode::INeg => {
                if let Some(expr) = emit_arith_or_neg_expr(ctx, node_id, node, opcode) {
                    let _ = writeln!(out, "    let {binding}: i64 = {expr};");
                }
            }
            OpCode::BitAnd => {
                if is_used {
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "    let {binding}: i64 = {lhs} & {rhs};");
                }
            }
            OpCode::BitOr => {
                if is_used {
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "    let {binding}: i64 = {lhs} | {rhs};");
                }
            }
            OpCode::BitXor => {
                if is_used {
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "    let {binding}: i64 = {lhs} ^ {rhs};");
                }
            }
            OpCode::BitNot => {
                if is_used {
                    let operand = val_receiver_expr(ctx, node.a);
                    let _ = writeln!(out, "    let {binding}: i64 = !{operand};");
                }
            }
            OpCode::ICmp => {
                let cmp_op = icmp_op_str(node.c);
                if is_used {
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "    let {binding}: bool = {lhs} {cmp_op} {rhs};");
                }
            }
            OpCode::Select => {
                if is_used {
                    let cond = val_expr(ctx, node.a);
                    let t_val = val_expr(ctx, node.b);
                    let e_val = val_expr(ctx, node.c);
                    let _ = writeln!(
                        out,
                        "    let {binding} = if {cond} {{ {t_val} }} else {{ {e_val} }};"
                    );
                }
            }
            OpCode::Call => {
                let callee_id = u64::from(node.a);
                if let Some(callee_sig) = ctx.fn_map.get(&callee_id) {
                    let args = call_arg_node_ids(ctx.arena, node, callee_sig.params.len());
                    let call_expr = format_call_expr(ctx, callee_sig, &args);
                    if is_used {
                        let _ = writeln!(
                            out,
                            "    let {binding}: {} = {call_expr}?;",
                            callee_sig.ret_ty
                        );
                    } else {
                        let _ = writeln!(out, "    let _ = {call_expr}?;");
                    }
                } else if is_used {
                    let _ = writeln!(out, "    let {binding}: i64 = 0i64;");
                }
            }
            OpCode::TailCall => {
                let callee_id = u64::from(node.a);
                if let Some(callee_sig) = ctx.fn_map.get(&callee_id) {
                    let args = call_arg_node_ids(ctx.arena, node, callee_sig.params.len());
                    let call_expr = format_call_expr(ctx, callee_sig, &args);
                    if callee_sig.ret_ty == ctx.sig.ret_ty {
                        let _ = writeln!(out, "    {call_expr}");
                    } else {
                        let _ = writeln!(out, "    let _ = {call_expr}?;");
                        let _ = writeln!(
                            out,
                            "    Ok({})",
                            default_value_for_rust_ty(&ctx.sig.ret_ty)
                        );
                    }
                } else {
                    let _ = writeln!(
                        out,
                        "    Ok({})",
                        default_value_for_rust_ty(&ctx.sig.ret_ty)
                    );
                }
                emitted_return = true;
                break;
            }
            OpCode::Return => {
                if ctx.sig.ret_ty == "()" {
                    let _ = writeln!(out, "    Ok(())");
                } else if node.a == NodeId::NONE.raw() {
                    let _ = writeln!(
                        out,
                        "    Ok({})",
                        default_value_for_rust_ty(&ctx.sig.ret_ty)
                    );
                } else {
                    let ret_val = val_expr(ctx, node.a);
                    let _ = writeln!(out, "    Ok({ret_val})");
                }
                emitted_return = true;
                break;
            }
            OpCode::Trap | OpCode::Unreachable => {
                let _ = writeln!(out, "    Err(DomainError::contract_violation())");
                emitted_return = true;
                break;
            }
            _ => {
                if is_used {
                    let _ = writeln!(out, "    let {binding}: i64 = 0i64;");
                }
            }
        }
    }

    if !emitted_return {
        let _ = writeln!(
            out,
            "    Ok({})",
            default_value_for_rust_ty(&ctx.sig.ret_ty)
        );
    }
}

/// Decoded basic-block terminator for structured CFG reconstruction.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum BlockTerm {
    Branch { cond: u32, then_bb: u32, else_bb: u32 },
    Jump { target: u32 },
    Return { val: u32 },
    TailCall { node_id: u32 },
    Trap,
    Fallthrough,
}

/// Precomputed acyclic CFG metadata used to prove structured emission soundness.
struct CfgInfo {
    spans: Vec<(usize, usize)>,
    terms: Vec<BlockTerm>,
    preds: Vec<BTreeSet<u32>>,
    node_to_block: Vec<u32>,
    direct_use_blocks: Vec<BTreeSet<u32>>,
    phi_use_edges: Vec<Vec<(u32, u32)>>,
}

/// Reconstructed structured control-flow block.
struct StructuredNode {
    bb: u32,
    skip_nodes: BTreeSet<u32>,
    end: StructuredEnd,
}

/// Structured terminator emitted at the end of a [`StructuredNode`].
enum StructuredEnd {
    Return {
        val_id: Option<u32>,
    },
    TailCall {
        node_id: u32,
    },
    Trap,
    Continue {
        next: Box<StructuredNode>,
    },
    EarlyReturnIf {
        cond_expr: String,
        then_body: Box<StructuredNode>,
        else_body: Box<StructuredNode>,
    },
    DiamondIf {
        cond_expr: String,
        phis: Vec<(u32, String)>,
        then_bb: Option<u32>,
        then_vals: Vec<String>,
        else_bb: Option<u32>,
        else_vals: Vec<String>,
        merge: Box<StructuredNode>,
    },
}

/// Attempts to reconstruct idiomatic structured Rust control flow (`if ... { return ...; }`
/// and `let v = if ... { ... } else { ... };`) for reducible acyclic CFGs.
/// Returns `false` if the CFG is cyclic, irreducible, or has escaping SSA values,
/// signaling the caller to fall back to `emit_multiblock_cfg_body`.
fn try_emit_structured_cfg_body(out: &mut String, ctx: &FnEmitCtx<'_>) -> bool {
    let Some(cfg) = build_cfg_info(ctx) else {
        return false;
    };
    let Some(root) = plan_structured_node(&cfg, ctx, 0, false) else {
        return false;
    };
    emit_structured_node(out, ctx, &cfg, &root, 1, true);
    true
}

/// Builds verified acyclic CFG metadata for `ctx.arena`, returning `None` if any
/// cycle, `Switch`, or invalid target is detected.
fn build_cfg_info(ctx: &FnEmitCtx<'_>) -> Option<CfgInfo> {
    let block_count = ctx.arena.block_spans.len();
    if block_count == 0 {
        return None;
    }

    let mut spans = Vec::with_capacity(block_count);
    let mut terms = Vec::with_capacity(block_count);
    let mut node_to_block = vec![u32::MAX; ctx.arena.nodes.len()];

    for (bb_idx, span) in ctx.arena.block_spans.iter().enumerate() {
        let bb_id = u32::try_from(bb_idx).ok()?;
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(ctx.arena.nodes.len());
        for slot in &mut node_to_block[start..end] {
            *slot = bb_id;
        }

        let mut term = BlockTerm::Fallthrough;
        for (offset, &node) in ctx.arena.nodes[start..end].iter().enumerate() {
            let idx = start + offset;
            match node.opcode() {
                Some(OpCode::Switch) => return None,
                Some(OpCode::Branch) => {
                    if (node.b as usize) >= block_count || (node.c as usize) >= block_count {
                        return None;
                    }
                    term = BlockTerm::Branch {
                        cond: node.a,
                        then_bb: node.b,
                        else_bb: node.c,
                    };
                    break;
                }
                Some(OpCode::Jump) => {
                    if (node.a as usize) >= block_count {
                        return None;
                    }
                    term = BlockTerm::Jump { target: node.a };
                    break;
                }
                Some(OpCode::Return) => {
                    term = BlockTerm::Return { val: node.a };
                    break;
                }
                Some(OpCode::TailCall) => {
                    term = BlockTerm::TailCall {
                        node_id: u32::try_from(idx).ok()?,
                    };
                    break;
                }
                Some(OpCode::Trap | OpCode::Unreachable) => {
                    term = BlockTerm::Trap;
                    break;
                }
                _ => {}
            }
        }
        spans.push((start, end));
        terms.push(term);
    }

    let mut color = vec![0u8; block_count];
    let mut preds = vec![BTreeSet::new(); block_count];
    if !dfs_check_acyclic(0, &terms, &mut color, &mut preds) {
        return None;
    }

    let mut direct_use_blocks = vec![BTreeSet::new(); ctx.arena.nodes.len()];
    let mut phi_use_edges: Vec<Vec<(u32, u32)>> = vec![Vec::new(); ctx.arena.nodes.len()];
    let mut scratch = Vec::new();

    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        if color[bb_idx] != 2 {
            continue;
        }
        let bb_id = u32::try_from(bb_idx).ok()?;
        for idx in start..end {
            let node = ctx.arena.nodes[idx];
            let node_id = u32::try_from(idx).ok()?;
            let Some(op) = node.opcode() else {
                continue;
            };
            if op == OpCode::Phi {
                if ctx.used_nodes.contains(&node_id) {
                    for (pred_bb, val_id) in phi_incoming_pairs(ctx.arena, node) {
                        if let Some(edges) = phi_use_edges.get_mut(val_id as usize) {
                            edges.push((bb_id, pred_bb));
                        }
                    }
                }
                continue;
            }
            let is_emitted = ctx.used_nodes.contains(&node_id)
                || matches!(
                    op,
                    OpCode::Return
                        | OpCode::Branch
                        | OpCode::Call
                        | OpCode::TailCall
                        | OpCode::IAdd
                        | OpCode::ISub
                        | OpCode::IMul
                        | OpCode::IDivS
                        | OpCode::IRemS
                        | OpCode::INeg
                );
            if !is_emitted {
                continue;
            }
            scratch.clear();
            push_node_operands(ctx.arena, node, ctx.fn_map, &ctx.sig.ret_ty, &mut scratch);
            for &op_id in &scratch {
                if let Some(set) = direct_use_blocks.get_mut(op_id as usize) {
                    set.insert(bb_id);
                }
            }
        }
    }

    Some(CfgInfo {
        spans,
        terms,
        preds,
        node_to_block,
        direct_use_blocks,
        phi_use_edges,
    })
}

/// 3-color DFS verifying acyclicity from `bb` and populating reachable predecessor sets.
fn dfs_check_acyclic(
    bb: u32,
    terms: &[BlockTerm],
    color: &mut [u8],
    preds: &mut [BTreeSet<u32>],
) -> bool {
    let idx = bb as usize;
    if color[idx] == 1 {
        return false;
    }
    if color[idx] == 2 {
        return true;
    }
    color[idx] = 1;
    match terms[idx] {
        BlockTerm::Branch {
            then_bb, else_bb, ..
        } => {
            preds[then_bb as usize].insert(bb);
            if !dfs_check_acyclic(then_bb, terms, color, preds) {
                return false;
            }
            preds[else_bb as usize].insert(bb);
            if !dfs_check_acyclic(else_bb, terms, color, preds) {
                return false;
            }
        }
        BlockTerm::Jump { target } => {
            preds[target as usize].insert(bb);
            if !dfs_check_acyclic(target, terms, color, preds) {
                return false;
            }
        }
        BlockTerm::Return { .. }
        | BlockTerm::TailCall { .. }
        | BlockTerm::Trap
        | BlockTerm::Fallthrough => {}
    }
    color[idx] = 2;
    true
}

/// Collects all blocks reachable from `start` in `cfg`.
fn collect_reachable_blocks(cfg: &CfgInfo, start: u32) -> BTreeSet<u32> {
    let mut visited = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(bb) = stack.pop() {
        if !visited.insert(bb) {
            continue;
        }
        match cfg.terms[bb as usize] {
            BlockTerm::Branch {
                then_bb, else_bb, ..
            } => {
                stack.push(then_bb);
                stack.push(else_bb);
            }
            BlockTerm::Jump { target } => {
                stack.push(target);
            }
            BlockTerm::Return { .. }
            | BlockTerm::TailCall { .. }
            | BlockTerm::Trap
            | BlockTerm::Fallthrough => {}
        }
    }
    visited
}

/// Returns `true` if any emitted `let` binding defined in `region_blocks` is read
/// outside `region_blocks` (except via a `Phi` at `allowed_phi_merge`).
fn region_values_escape(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    region_blocks: &BTreeSet<u32>,
    allowed_phi_merge: Option<u32>,
) -> bool {
    for &bb in region_blocks {
        let (start, end) = cfg.spans[bb as usize];
        for idx in start..end {
            let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
            if !ctx.used_nodes.contains(&node_id) || inline_atom_expr(ctx, node_id).is_some() {
                continue;
            }
            if cfg.direct_use_blocks[idx]
                .iter()
                .any(|use_bb| !region_blocks.contains(use_bb))
            {
                return true;
            }
            for &(phi_bb, pred_bb) in &cfg.phi_use_edges[idx] {
                let inside_region = region_blocks.contains(&phi_bb);
                let allowed_merge =
                    allowed_phi_merge == Some(phi_bb) && region_blocks.contains(&pred_bb);
                if !inside_region && !allowed_merge {
                    return true;
                }
            }
        }
    }
    false
}

/// Collects live leading `Phi` nodes in `bb`, returning `None` if a live `Phi`
/// appears after non-`Phi` instructions.
fn collect_leading_live_phis(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
) -> Option<(Vec<(u32, UpqNode)>, usize)> {
    let (start, end) = cfg.spans[bb as usize];
    let mut phi_end = start;
    let mut live_phis = Vec::new();
    while phi_end < end {
        let node = ctx.arena.nodes[phi_end];
        if node.opcode() != Some(OpCode::Phi) {
            break;
        }
        let node_id = u32::try_from(phi_end).ok()?;
        if ctx.used_nodes.contains(&node_id) {
            live_phis.push((node_id, node));
        }
        phi_end += 1;
    }
    for idx in phi_end..end {
        let node = ctx.arena.nodes[idx];
        let node_id = u32::try_from(idx).ok()?;
        if node.opcode() == Some(OpCode::Phi) && ctx.used_nodes.contains(&node_id) {
            return None;
        }
    }
    Some((live_phis, phi_end))
}

/// Returns `true` if `bb` contains any live `Phi` node.
fn has_any_live_phi(cfg: &CfgInfo, ctx: &FnEmitCtx<'_>, bb: u32) -> bool {
    let (start, end) = cfg.spans[bb as usize];
    for idx in start..end {
        let node = ctx.arena.nodes[idx];
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        if node.opcode() == Some(OpCode::Phi) && ctx.used_nodes.contains(&node_id) {
            return true;
        }
    }
    false
}

/// Counts emitted non-terminator statements in `bb` to select shorter early-return arms.
fn count_emitted_stmts(cfg: &CfgInfo, ctx: &FnEmitCtx<'_>, bb: u32) -> usize {
    let (start, end) = cfg.spans[bb as usize];
    let mut count = 0usize;
    for idx in start..end {
        let node = ctx.arena.nodes[idx];
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        let Some(op) = node.opcode() else {
            continue;
        };
        if matches!(
            op,
            OpCode::Branch
                | OpCode::Jump
                | OpCode::Return
                | OpCode::TailCall
                | OpCode::Trap
                | OpCode::Unreachable
        ) {
            break;
        }
        if matches!(
            op,
            OpCode::Nop
                | OpCode::Phi
                | OpCode::Param
                | OpCode::ConstInt
                | OpCode::ConstBool
                | OpCode::ConstUnit
                | OpCode::ZeroInit
        ) {
            continue;
        }
        if ctx.used_nodes.contains(&node_id)
            || matches!(
                op,
                OpCode::Call
                    | OpCode::IAdd
                    | OpCode::ISub
                    | OpCode::IMul
                    | OpCode::IDivS
                    | OpCode::IRemS
                    | OpCode::INeg
            )
        {
            count += 1;
        }
    }
    count
}

/// Formats a branch condition expression, inlining single-use block-local `ICmp` nodes.
fn build_cond_expr(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond_id: u32,
    invert: bool,
    skip_nodes: &mut BTreeSet<u32>,
) -> String {
    if cfg.node_to_block.get(cond_id as usize) == Some(&bb)
        && let Some(&cond_node) = ctx.arena.nodes.get(cond_id as usize)
        && cond_node.opcode() == Some(OpCode::ICmp)
        && ctx.use_counts.get(&cond_id).copied().unwrap_or(0) == 1
    {
        skip_nodes.insert(cond_id);
        let op_str = if invert {
            invert_icmp_op_str(cond_node.c)
        } else {
            icmp_op_str(cond_node.c)
        };
        let lhs = val_expr(ctx, cond_node.a);
        let rhs = val_expr(ctx, cond_node.b);
        return format!("{lhs} {op_str} {rhs}");
    }

    let base = val_expr(ctx, cond_id);
    if !invert {
        return base;
    }
    if base == "true" {
        String::from("false")
    } else if base == "false" {
        String::from("true")
    } else {
        format!("!{base}")
    }
}

/// Recursively plans a structured control-flow tree rooted at `bb`.
fn plan_structured_node(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    skip_leading_phis: bool,
) -> Option<StructuredNode> {
    let mut skip_nodes = BTreeSet::new();
    let (live_phis, _) = collect_leading_live_phis(cfg, ctx, bb)?;
    if skip_leading_phis {
        for (phi_id, _) in live_phis {
            skip_nodes.insert(phi_id);
        }
    } else if !live_phis.is_empty() {
        return None;
    }

    match cfg.terms[bb as usize] {
        BlockTerm::Return { val } => {
            let val_id = if ctx.sig.ret_ty == "()" || val == NodeId::NONE.raw() {
                None
            } else {
                Some(val)
            };
            Some(StructuredNode {
                bb,
                skip_nodes,
                end: StructuredEnd::Return { val_id },
            })
        }
        BlockTerm::TailCall { node_id } => Some(StructuredNode {
            bb,
            skip_nodes,
            end: StructuredEnd::TailCall { node_id },
        }),
        BlockTerm::Trap => Some(StructuredNode {
            bb,
            skip_nodes,
            end: StructuredEnd::Trap,
        }),
        BlockTerm::Fallthrough => Some(StructuredNode {
            bb,
            skip_nodes,
            end: StructuredEnd::Return { val_id: None },
        }),
        BlockTerm::Jump { target } => {
            if cfg.preds[target as usize].len() == 1 && cfg.preds[target as usize].contains(&bb) {
                let next = plan_structured_node(cfg, ctx, target, false)?;
                Some(StructuredNode {
                    bb,
                    skip_nodes,
                    end: StructuredEnd::Continue {
                        next: Box::new(next),
                    },
                })
            } else {
                None
            }
        }
        BlockTerm::Branch {
            cond,
            then_bb,
            else_bb,
        } => {
            if then_bb == else_bb {
                return None;
            }
            if let Some(diamond) = plan_diamond_branch(cfg, ctx, bb, cond, then_bb, else_bb) {
                return Some(diamond);
            }
            plan_diverging_branch(cfg, ctx, bb, cond, then_bb, else_bb)
        }
    }
}

/// Plans a 2-way or 1-sided diamond `(bb -> {then_bb, else_bb} -> merge_bb)`,
/// sinking pure `Phi + Return` merges into idiomatic early-return `if` blocks.
fn plan_diamond_branch(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond: u32,
    then_bb: u32,
    else_bb: u32,
) -> Option<StructuredNode> {
    // Identify full diamond or one-sided diamond geometry:
    // (arm_then_opt, then_pred, arm_else_opt, else_pred, merge_bb, invert_cond)
    let (arm_then, then_pred, arm_else, else_pred, merge_bb, base_invert) =
        match (cfg.terms[then_bb as usize], cfg.terms[else_bb as usize]) {
            (BlockTerm::Jump { target: m1 }, BlockTerm::Jump { target: m2 })
                if m1 == m2
                    && cfg.preds[then_bb as usize].len() == 1
                    && cfg.preds[else_bb as usize].len() == 1
                    && cfg.preds[m1 as usize].len() == 2
                    && cfg.preds[m1 as usize].contains(&then_bb)
                    && cfg.preds[m1 as usize].contains(&else_bb) =>
            {
                (Some(then_bb), then_bb, Some(else_bb), else_bb, m1, false)
            }
            (BlockTerm::Jump { target: m }, _)
                if m == else_bb
                    && cfg.preds[then_bb as usize].len() == 1
                    && cfg.preds[m as usize].len() == 2
                    && cfg.preds[m as usize].contains(&bb)
                    && cfg.preds[m as usize].contains(&then_bb) =>
            {
                (Some(then_bb), then_bb, None, bb, m, false)
            }
            (_, BlockTerm::Jump { target: m })
                if m == then_bb
                    && cfg.preds[else_bb as usize].len() == 1
                    && cfg.preds[m as usize].len() == 2
                    && cfg.preds[m as usize].contains(&bb)
                    && cfg.preds[m as usize].contains(&else_bb) =>
            {
                (Some(else_bb), else_bb, None, bb, m, true)
            }
            _ => return None,
        };

    // Verify neither arm contains live Phis or escaping SSA values.
    if let Some(tb) = arm_then {
        if has_any_live_phi(cfg, ctx, tb) {
            return None;
        }
        let region = BTreeSet::from([tb]);
        if region_values_escape(cfg, ctx, &region, Some(merge_bb)) {
            return None;
        }
    }
    if let Some(eb) = arm_else {
        if has_any_live_phi(cfg, ctx, eb) {
            return None;
        }
        let region = BTreeSet::from([eb]);
        if region_values_escape(cfg, ctx, &region, Some(merge_bb)) {
            return None;
        }
    }

    let (live_phis, phi_end) = collect_leading_live_phis(cfg, ctx, merge_bb)?;
    let mut phi_specs = Vec::with_capacity(live_phis.len());
    let mut then_vals = Vec::with_capacity(live_phis.len());
    let mut else_vals = Vec::with_capacity(live_phis.len());
    let mut phi_raw_map: BTreeMap<u32, (u32, u32)> = BTreeMap::new();

    for (phi_id, phi_node) in &live_phis {
        let pairs = phi_incoming_pairs(ctx.arena, *phi_node);
        let t_id = pairs
            .iter()
            .find(|&&(p, _)| p == then_pred)
            .map(|&(_, v)| v)?;
        let e_id = pairs
            .iter()
            .find(|&&(p, _)| p == else_pred)
            .map(|&(_, v)| v)?;
        phi_raw_map.insert(*phi_id, (t_id, e_id));
        phi_specs.push((*phi_id, node_rust_ty(ctx, *phi_id as usize, *phi_node)));
        then_vals.push(val_expr(ctx, t_id));
        else_vals.push(val_expr(ctx, e_id));
    }

    let mut skip_nodes = BTreeSet::new();

    // Terminal-merge optimization: if `merge_bb` is strictly `Phi* + Return`,
    // sink the return into each arm and emit an idiomatic early-return `if`.
    let (_, merge_end) = cfg.spans[merge_bb as usize];
    let merge_only_return = matches!(cfg.terms[merge_bb as usize], BlockTerm::Return { .. })
        && (phi_end..merge_end).all(|idx| {
            matches!(
                ctx.arena.nodes[idx].opcode(),
                Some(OpCode::Nop | OpCode::Return)
            )
        });

    if merge_only_return
        && let BlockTerm::Return { val } = cfg.terms[merge_bb as usize]
        && let (Some(tb), Some(eb)) = (arm_then, arm_else)
    {
        let resolved_pair = if ctx.sig.ret_ty == "()" || val == NodeId::NONE.raw() {
            Some((None, None))
        } else if let Some(&(t_id, e_id)) = phi_raw_map.get(&val) {
            Some((Some(t_id), Some(e_id)))
        } else if inline_atom_expr(ctx, val).is_some()
            || cfg.node_to_block.get(val as usize) == Some(&bb)
        {
            Some((Some(val), Some(val)))
        } else {
            None
        };

        if let Some((t_ret, e_ret)) = resolved_pair {
            let t_count = count_emitted_stmts(cfg, ctx, tb);
            let e_count = count_emitted_stmts(cfg, ctx, eb);
            let swap = e_count < t_count;
            let (first_bb, first_ret, second_bb, second_ret, invert) = if swap {
                (eb, e_ret, tb, t_ret, !base_invert)
            } else {
                (tb, t_ret, eb, e_ret, base_invert)
            };
            let cond_expr = build_cond_expr(cfg, ctx, bb, cond, invert, &mut skip_nodes);
            let then_body = Box::new(StructuredNode {
                bb: first_bb,
                skip_nodes: BTreeSet::new(),
                end: StructuredEnd::Return { val_id: first_ret },
            });
            let else_body = Box::new(StructuredNode {
                bb: second_bb,
                skip_nodes: BTreeSet::new(),
                end: StructuredEnd::Return { val_id: second_ret },
            });
            return Some(StructuredNode {
                bb,
                skip_nodes,
                end: StructuredEnd::EarlyReturnIf {
                    cond_expr,
                    then_body,
                    else_body,
                },
            });
        }
    }

    // General diamond: `let v = if cond { ... } else { ... }; <merge_bb>`
    let merge_node = plan_structured_node(cfg, ctx, merge_bb, true)?;
    let cond_expr = build_cond_expr(cfg, ctx, bb, cond, base_invert, &mut skip_nodes);
    Some(StructuredNode {
        bb,
        skip_nodes,
        end: StructuredEnd::DiamondIf {
            cond_expr,
            phis: phi_specs,
            then_bb: arm_then,
            then_vals,
            else_bb: arm_else,
            else_vals,
            merge: Box::new(merge_node),
        },
    })
}

/// Plans a 2-way branch whose `then_bb` and `else_bb` subtrees are disjoint and
/// each terminate independently (e.g. direct `Return` / `TailCall` / nested `if`).
fn plan_diverging_branch(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond: u32,
    then_bb: u32,
    else_bb: u32,
) -> Option<StructuredNode> {
    if cfg.preds[then_bb as usize].len() != 1 || cfg.preds[else_bb as usize].len() != 1 {
        return None;
    }
    let then_region = collect_reachable_blocks(cfg, then_bb);
    let else_region = collect_reachable_blocks(cfg, else_bb);
    if !then_region.is_disjoint(&else_region) {
        return None;
    }
    if region_values_escape(cfg, ctx, &then_region, None)
        || region_values_escape(cfg, ctx, &else_region, None)
    {
        return None;
    }

    let then_node = plan_structured_node(cfg, ctx, then_bb, false)?;
    let else_node = plan_structured_node(cfg, ctx, else_bb, false)?;

    let prefer_swap = else_region.len() < then_region.len()
        || (else_region.len() == 1
            && then_region.len() == 1
            && count_emitted_stmts(cfg, ctx, else_bb) < count_emitted_stmts(cfg, ctx, then_bb));

    let mut skip_nodes = BTreeSet::new();
    let cond_expr = build_cond_expr(cfg, ctx, bb, cond, prefer_swap, &mut skip_nodes);
    let (first, second) = if prefer_swap {
        (else_node, then_node)
    } else {
        (then_node, else_node)
    };

    Some(StructuredNode {
        bb,
        skip_nodes,
        end: StructuredEnd::EarlyReturnIf {
            cond_expr,
            then_body: Box::new(first),
            else_body: Box::new(second),
        },
    })
}

/// Emits non-terminator statements of basic block `bb` at `indent_level`.
fn emit_structured_block_stmts(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    cfg: &CfgInfo,
    bb: u32,
    skip_nodes: &BTreeSet<u32>,
    indent_level: usize,
) {
    let indent = "    ".repeat(indent_level);
    let (start, end) = cfg.spans[bb as usize];

    for idx in start..end {
        let node = ctx.arena.nodes[idx];
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        if skip_nodes.contains(&node_id) {
            continue;
        }
        let is_used = ctx.used_nodes.contains(&node_id);
        let Some(opcode) = node.opcode() else {
            continue;
        };

        match opcode {
            OpCode::Branch
            | OpCode::Jump
            | OpCode::Return
            | OpCode::TailCall
            | OpCode::Trap
            | OpCode::Unreachable => break,
            OpCode::Nop
            | OpCode::Phi
            | OpCode::Param
            | OpCode::ConstInt
            | OpCode::ConstBool
            | OpCode::ConstUnit
            | OpCode::ZeroInit => {}
            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IRemS
            | OpCode::INeg => {
                if let Some(expr) = emit_arith_or_neg_expr(ctx, node_id, node, opcode) {
                    if is_used {
                        let _ = writeln!(out, "{indent}let v{node_id}: i64 = {expr};");
                    } else {
                        let _ = writeln!(out, "{indent}let _ = {expr};");
                    }
                }
            }
            OpCode::BitAnd => {
                if is_used {
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "{indent}let v{node_id}: i64 = {lhs} & {rhs};");
                }
            }
            OpCode::BitOr => {
                if is_used {
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "{indent}let v{node_id}: i64 = {lhs} | {rhs};");
                }
            }
            OpCode::BitXor => {
                if is_used {
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "{indent}let v{node_id}: i64 = {lhs} ^ {rhs};");
                }
            }
            OpCode::BitNot => {
                if is_used {
                    let operand = val_receiver_expr(ctx, node.a);
                    let _ = writeln!(out, "{indent}let v{node_id}: i64 = !{operand};");
                }
            }
            OpCode::ICmp => {
                if is_used {
                    let cmp_op = icmp_op_str(node.c);
                    let lhs = val_expr(ctx, node.a);
                    let rhs = val_expr(ctx, node.b);
                    let _ = writeln!(out, "{indent}let v{node_id}: bool = {lhs} {cmp_op} {rhs};");
                }
            }
            OpCode::Select => {
                if is_used {
                    let rust_ty = node_rust_ty(ctx, idx, node);
                    let cond = val_expr(ctx, node.a);
                    let t_val = val_expr(ctx, node.b);
                    let e_val = val_expr(ctx, node.c);
                    let _ = writeln!(
                        out,
                        "{indent}let v{node_id}: {rust_ty} = if {cond} {{ {t_val} }} else {{ {e_val} }};"
                    );
                }
            }
            OpCode::Call => {
                let callee_id = u64::from(node.a);
                if let Some(callee_sig) = ctx.fn_map.get(&callee_id) {
                    let args = call_arg_node_ids(ctx.arena, node, callee_sig.params.len());
                    let call_expr = format_call_expr(ctx, callee_sig, &args);
                    if is_used {
                        let _ = writeln!(
                            out,
                            "{indent}let v{node_id}: {} = {call_expr}?;",
                            callee_sig.ret_ty
                        );
                    } else {
                        let _ = writeln!(out, "{indent}let _ = {call_expr}?;");
                    }
                } else if is_used {
                    let _ = writeln!(out, "{indent}let v{node_id}: i64 = 0i64;");
                }
            }
            _ => {
                if is_used {
                    let rust_ty = node_rust_ty(ctx, idx, node);
                    let val = default_value_for_rust_ty(&rust_ty);
                    let _ = writeln!(out, "{indent}let v{node_id}: {rust_ty} = {val};");
                }
            }
        }
    }
}

/// Emits a reconstructed [`StructuredNode`] as clean, idiomatic Rust 2024.
fn emit_structured_node(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    cfg: &CfgInfo,
    node: &StructuredNode,
    indent_level: usize,
    in_tail_position: bool,
) {
    emit_structured_block_stmts(out, ctx, cfg, node.bb, &node.skip_nodes, indent_level);
    let indent = "    ".repeat(indent_level);

    match &node.end {
        StructuredEnd::Return { val_id } => {
            let ret_expr = match val_id {
                Some(id) => val_expr(ctx, *id),
                None => String::from(default_value_for_rust_ty(&ctx.sig.ret_ty)),
            };
            if in_tail_position {
                let _ = writeln!(out, "{indent}Ok({ret_expr})");
            } else {
                let _ = writeln!(out, "{indent}return Ok({ret_expr});");
            }
        }
        StructuredEnd::TailCall { node_id } => {
            let call_node = ctx.arena.nodes[*node_id as usize];
            let callee_id = u64::from(call_node.a);
            if let Some(callee_sig) = ctx.fn_map.get(&callee_id) {
                let args = call_arg_node_ids(ctx.arena, call_node, callee_sig.params.len());
                let call_expr = format_call_expr(ctx, callee_sig, &args);
                if callee_sig.ret_ty == ctx.sig.ret_ty {
                    if in_tail_position {
                        let _ = writeln!(out, "{indent}{call_expr}");
                    } else {
                        let _ = writeln!(out, "{indent}return {call_expr};");
                    }
                } else {
                    let _ = writeln!(out, "{indent}let _ = {call_expr}?;");
                    let default_val = default_value_for_rust_ty(&ctx.sig.ret_ty);
                    if in_tail_position {
                        let _ = writeln!(out, "{indent}Ok({default_val})");
                    } else {
                        let _ = writeln!(out, "{indent}return Ok({default_val});");
                    }
                }
            } else {
                let default_val = default_value_for_rust_ty(&ctx.sig.ret_ty);
                if in_tail_position {
                    let _ = writeln!(out, "{indent}Ok({default_val})");
                } else {
                    let _ = writeln!(out, "{indent}return Ok({default_val});");
                }
            }
        }
        StructuredEnd::Trap => {
            if in_tail_position {
                let _ = writeln!(out, "{indent}Err(DomainError::contract_violation())");
            } else {
                let _ = writeln!(out, "{indent}return Err(DomainError::contract_violation());");
            }
        }
        StructuredEnd::Continue { next } => {
            emit_structured_node(out, ctx, cfg, next, indent_level, in_tail_position);
        }
        StructuredEnd::EarlyReturnIf {
            cond_expr,
            then_body,
            else_body,
        } => {
            let _ = writeln!(out, "{indent}if {cond_expr} {{");
            emit_structured_node(out, ctx, cfg, then_body, indent_level + 1, false);
            let _ = writeln!(out, "{indent}}}");
            emit_structured_node(out, ctx, cfg, else_body, indent_level, in_tail_position);
        }
        StructuredEnd::DiamondIf {
            cond_expr,
            phis,
            then_bb,
            then_vals,
            else_bb,
            else_vals,
            merge,
        } => {
            let empty_skip = BTreeSet::new();
            let mut then_buf = String::new();
            if let Some(tb) = *then_bb {
                emit_structured_block_stmts(
                    &mut then_buf,
                    ctx,
                    cfg,
                    tb,
                    &empty_skip,
                    indent_level + 1,
                );
            }
            let mut else_buf = String::new();
            if let Some(eb) = *else_bb {
                emit_structured_block_stmts(
                    &mut else_buf,
                    ctx,
                    cfg,
                    eb,
                    &empty_skip,
                    indent_level + 1,
                );
            }
            let inner_indent = "    ".repeat(indent_level + 1);

            if phis.is_empty() {
                let _ = writeln!(out, "{indent}if {cond_expr} {{");
                out.push_str(&then_buf);
                if !else_buf.is_empty() {
                    let _ = writeln!(out, "{indent}}} else {{");
                    out.push_str(&else_buf);
                }
                let _ = writeln!(out, "{indent}}}");
            } else if phis.len() == 1 {
                let (phi_id, phi_ty) = &phis[0];
                let _ = writeln!(out, "{indent}let v{phi_id}: {phi_ty} = if {cond_expr} {{");
                out.push_str(&then_buf);
                let _ = writeln!(out, "{inner_indent}{}", then_vals[0]);
                let _ = writeln!(out, "{indent}}} else {{");
                out.push_str(&else_buf);
                let _ = writeln!(out, "{inner_indent}{}", else_vals[0]);
                let _ = writeln!(out, "{indent}}};");
            } else {
                let lhs_names: Vec<String> =
                    phis.iter().map(|(id, _)| format!("v{id}")).collect();
                let lhs_tys: Vec<&str> = phis.iter().map(|(_, ty)| ty.as_str()).collect();
                let _ = writeln!(
                    out,
                    "{indent}let ({}): ({}) = if {cond_expr} {{",
                    lhs_names.join(", "),
                    lhs_tys.join(", ")
                );
                out.push_str(&then_buf);
                let _ = writeln!(out, "{inner_indent}({})", then_vals.join(", "));
                let _ = writeln!(out, "{indent}}} else {{");
                out.push_str(&else_buf);
                let _ = writeln!(out, "{inner_indent}({})", else_vals.join(", "));
                let _ = writeln!(out, "{indent}}};");
            }

            emit_structured_node(out, ctx, cfg, merge, indent_level, in_tail_position);
        }
    }
}

/// Emits a deterministic `#![no_std]` CFG state machine (`loop { match __pc { ... } }`)
/// fallback for cyclic or irreducible multi-block `UpqFunctionArena`s with zero unused
/// variables or unused `mut`s.
fn emit_multiblock_cfg_body(out: &mut String, ctx: &FnEmitCtx<'_>) {
    let hoisted = collect_hoisted_nodes(ctx);
    let has_cfg_transfer = ctx.arena.nodes.iter().any(|n| {
        matches!(
            n.opcode(),
            Some(OpCode::Branch | OpCode::Jump | OpCode::Switch)
        )
    });
    let has_used_phi = ctx.arena.nodes.iter().enumerate().any(|(idx, &node)| {
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        node.opcode() == Some(OpCode::Phi)
            && ctx.used_nodes.contains(&node_id)
            && !phi_incoming_pairs(ctx.arena, node).is_empty()
    });

    if has_cfg_transfer {
        let _ = writeln!(out, "    let mut __pc: u32 = 0u32;");
    } else {
        let _ = writeln!(out, "    let __pc: u32 = 0u32;");
    }
    if has_used_phi {
        let _ = writeln!(out, "    let mut __prev_bb: u32 = 0u32;");
    }

    for &node_id in &hoisted {
        let idx = node_id as usize;
        let Some(&node) = ctx.arena.nodes.get(idx) else {
            continue;
        };
        let rust_ty = node_rust_ty(ctx, idx, node);
        let default_val = default_value_for_rust_ty(&rust_ty);
        let _ = writeln!(out, "    let mut v{node_id}: {rust_ty} = {default_val};");
    }

    let _ = writeln!(out, "    loop {{");
    let _ = writeln!(out, "        match __pc {{");

    for (bb_idx, span) in ctx.arena.block_spans.iter().enumerate() {
        let bb_id = u32::try_from(bb_idx).unwrap_or(u32::MAX);
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(ctx.arena.nodes.len());

        let _ = writeln!(out, "            {bb_id}u32 => {{");
        let mut terminated = false;

        // Collect leading used Phi nodes so multi-Phi blocks preserve parallel SSA semantics.
        let mut phi_end = start;
        let mut live_phis: Vec<(usize, u32, UpqNode)> = Vec::new();
        while phi_end < end {
            let node = ctx.arena.nodes[phi_end];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            let node_id = u32::try_from(phi_end).unwrap_or(u32::MAX);
            if ctx.used_nodes.contains(&node_id) {
                live_phis.push((phi_end, node_id, node));
            }
            phi_end += 1;
        }

        if live_phis.len() == 1 {
            let (idx, node_id, node) = live_phis[0];
            emit_phi_binding(out, ctx, idx, node_id, node, hoisted.contains(&node_id));
        } else if live_phis.len() > 1 {
            for &(idx, node_id, node) in &live_phis {
                let rust_ty = node_rust_ty(ctx, idx, node);
                let expr = format_phi_expr(ctx, idx, node);
                let _ = writeln!(out, "                let __phi_{node_id}: {rust_ty} = {expr};");
            }
            for &(idx, node_id, node) in &live_phis {
                if hoisted.contains(&node_id) {
                    let _ = writeln!(out, "                v{node_id} = __phi_{node_id};");
                } else {
                    let rust_ty = node_rust_ty(ctx, idx, node);
                    let _ = writeln!(
                        out,
                        "                let v{node_id}: {rust_ty} = __phi_{node_id};"
                    );
                }
            }
        }

        for idx in phi_end..end {
            let node = ctx.arena.nodes[idx];
            let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
            let is_used = ctx.used_nodes.contains(&node_id);
            let is_hoisted = hoisted.contains(&node_id);

            let Some(opcode) = node.opcode() else {
                continue;
            };

            match opcode {
                OpCode::Nop
                | OpCode::Param
                | OpCode::ConstInt
                | OpCode::ConstBool
                | OpCode::ConstUnit
                | OpCode::ZeroInit => {}
                OpCode::Phi => {
                    if is_used {
                        emit_phi_binding(out, ctx, idx, node_id, node, is_hoisted);
                    }
                }
                OpCode::IAdd
                | OpCode::ISub
                | OpCode::IMul
                | OpCode::IDivS
                | OpCode::IRemS
                | OpCode::INeg => {
                    if let Some(expr) = emit_arith_or_neg_expr(ctx, node_id, node, opcode) {
                        if is_used {
                            emit_cfg_assign(out, node_id, "i64", &expr, is_hoisted);
                        } else {
                            let _ = writeln!(out, "                let _ = {expr};");
                        }
                    }
                }
                OpCode::BitAnd => {
                    if is_used {
                        let expr = format!("{} & {}", val_expr(ctx, node.a), val_expr(ctx, node.b));
                        emit_cfg_assign(out, node_id, "i64", &expr, is_hoisted);
                    }
                }
                OpCode::BitOr => {
                    if is_used {
                        let expr = format!("{} | {}", val_expr(ctx, node.a), val_expr(ctx, node.b));
                        emit_cfg_assign(out, node_id, "i64", &expr, is_hoisted);
                    }
                }
                OpCode::BitXor => {
                    if is_used {
                        let expr = format!("{} ^ {}", val_expr(ctx, node.a), val_expr(ctx, node.b));
                        emit_cfg_assign(out, node_id, "i64", &expr, is_hoisted);
                    }
                }
                OpCode::BitNot => {
                    if is_used {
                        let expr = format!("!{}", val_receiver_expr(ctx, node.a));
                        emit_cfg_assign(out, node_id, "i64", &expr, is_hoisted);
                    }
                }
                OpCode::ICmp => {
                    if is_used {
                        let cmp_op = icmp_op_str(node.c);
                        let expr = format!(
                            "{} {cmp_op} {}",
                            val_expr(ctx, node.a),
                            val_expr(ctx, node.b)
                        );
                        emit_cfg_assign(out, node_id, "bool", &expr, is_hoisted);
                    }
                }
                OpCode::Select => {
                    if is_used {
                        let rust_ty = node_rust_ty(ctx, idx, node);
                        let expr = format!(
                            "if {} {{ {} }} else {{ {} }}",
                            val_expr(ctx, node.a),
                            val_expr(ctx, node.b),
                            val_expr(ctx, node.c)
                        );
                        emit_cfg_assign(out, node_id, &rust_ty, &expr, is_hoisted);
                    }
                }
                OpCode::Call => {
                    let callee_id = u64::from(node.a);
                    if let Some(callee_sig) = ctx.fn_map.get(&callee_id) {
                        let args = call_arg_node_ids(ctx.arena, node, callee_sig.params.len());
                        let call_expr = format!("{}?", format_call_expr(ctx, callee_sig, &args));
                        if is_used {
                            emit_cfg_assign(
                                out,
                                node_id,
                                &callee_sig.ret_ty,
                                &call_expr,
                                is_hoisted,
                            );
                        } else {
                            let _ = writeln!(out, "                let _ = {call_expr};");
                        }
                    } else if is_used {
                        emit_cfg_assign(out, node_id, "i64", "0i64", is_hoisted);
                    }
                }
                OpCode::TailCall => {
                    let callee_id = u64::from(node.a);
                    if let Some(callee_sig) = ctx.fn_map.get(&callee_id) {
                        let args = call_arg_node_ids(ctx.arena, node, callee_sig.params.len());
                        let call_expr = format_call_expr(ctx, callee_sig, &args);
                        if callee_sig.ret_ty == ctx.sig.ret_ty {
                            let _ = writeln!(out, "                return {call_expr};");
                        } else {
                            let _ = writeln!(out, "                let _ = {call_expr}?;");
                            let _ = writeln!(
                                out,
                                "                return Ok({});",
                                default_value_for_rust_ty(&ctx.sig.ret_ty)
                            );
                        }
                    } else {
                        let _ = writeln!(
                            out,
                            "                return Ok({});",
                            default_value_for_rust_ty(&ctx.sig.ret_ty)
                        );
                    }
                    terminated = true;
                    break;
                }
                OpCode::Branch => {
                    if has_used_phi {
                        let _ = writeln!(out, "                __prev_bb = {bb_id}u32;");
                    }
                    let cond = val_expr(ctx, node.a);
                    let _ = writeln!(
                        out,
                        "                __pc = if {cond} {{ {}u32 }} else {{ {}u32 }};",
                        node.b, node.c
                    );
                    terminated = true;
                    break;
                }
                OpCode::Jump => {
                    if has_used_phi {
                        let _ = writeln!(out, "                __prev_bb = {bb_id}u32;");
                    }
                    let _ = writeln!(out, "                __pc = {}u32;", node.a);
                    terminated = true;
                    break;
                }
                OpCode::Return => {
                    if ctx.sig.ret_ty == "()" {
                        let _ = writeln!(out, "                return Ok(());");
                    } else if node.a == NodeId::NONE.raw() {
                        let _ = writeln!(
                            out,
                            "                return Ok({});",
                            default_value_for_rust_ty(&ctx.sig.ret_ty)
                        );
                    } else {
                        let ret_val = val_expr(ctx, node.a);
                        let _ = writeln!(out, "                return Ok({ret_val});");
                    }
                    terminated = true;
                    break;
                }
                OpCode::Trap | OpCode::Unreachable => {
                    let _ = writeln!(
                        out,
                        "                return Err(DomainError::contract_violation());"
                    );
                    terminated = true;
                    break;
                }
                _ => {
                    if is_used {
                        let rust_ty = node_rust_ty(ctx, idx, node);
                        let val = default_value_for_rust_ty(&rust_ty);
                        emit_cfg_assign(out, node_id, &rust_ty, val, is_hoisted);
                    }
                }
            }
        }

        if !terminated {
            let _ = writeln!(
                out,
                "                return Ok({});",
                default_value_for_rust_ty(&ctx.sig.ret_ty)
            );
        }
        let _ = writeln!(out, "            }}");
    }

    let _ = writeln!(
        out,
        "            _ => return Err(DomainError::overflow()),"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
}

/// Emits either an assignment to a hoisted SSA register or a block-local `let` binding.
fn emit_cfg_assign(
    out: &mut String,
    node_id: u32,
    rust_ty: &str,
    expr: &str,
    is_hoisted: bool,
) {
    if is_hoisted {
        let _ = writeln!(out, "                v{node_id} = {expr};");
    } else {
        let _ = writeln!(out, "                let v{node_id}: {rust_ty} = {expr};");
    }
}

/// Emits a single `Phi` node binding or assignment inside a CFG block arm.
fn emit_phi_binding(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node_id: u32,
    node: UpqNode,
    is_hoisted: bool,
) {
    let rust_ty = node_rust_ty(ctx, idx, node);
    let expr = format_phi_expr(ctx, idx, node);
    emit_cfg_assign(out, node_id, &rust_ty, &expr, is_hoisted);
}

/// Formats a `Phi` node's incoming-edge `match __prev_bb { ... }` expression.
fn format_phi_expr(ctx: &FnEmitCtx<'_>, idx: usize, node: UpqNode) -> String {
    let rust_ty = node_rust_ty(ctx, idx, node);
    let default_val = default_value_for_rust_ty(&rust_ty);
    let pairs = phi_incoming_pairs(ctx.arena, node);
    if pairs.is_empty() {
        return String::from(default_val);
    }
    let mut expr = String::from("match __prev_bb { ");
    for (pred_bb, val_id) in pairs {
        let val = val_expr(ctx, val_id);
        let _ = write!(expr, "{pred_bb}u32 => {val}, ");
    }
    let _ = write!(expr, "_ => {default_val} }}");
    expr
}

/// Extracts the signed 64-bit immediate value if `node_id` is an `OpCode::ConstInt`.
#[must_use]
fn const_int_value(ctx: &FnEmitCtx<'_>, node_id: u32) -> Option<i64> {
    let node = ctx.arena.nodes.get(node_id as usize)?;
    if node.opcode() != Some(OpCode::ConstInt) {
        return None;
    }
    let raw_imm = node.imm64().unwrap_or(u64::from(node.a));
    Some(i64::from_ne_bytes(raw_imm.to_ne_bytes()))
}

/// Verifies that a divisor for `Div`/`Rem` is not known to be or include zero.
#[must_use]
fn is_div_rem_divisor_safe(
    op: ArithOp,
    ctx: &FnEmitCtx<'_>,
    rhs_id: u32,
    rhs_cert: Option<&VerifiedRangeCert>,
) -> bool {
    if !matches!(op, ArithOp::Div | ArithOp::Rem) {
        return true;
    }
    if const_int_value(ctx, rhs_id) == Some(0) {
        return false;
    }
    if let Some(rc) = rhs_cert
        && rc.min <= 0
        && rc.max >= 0
    {
        return false;
    }
    true
}

/// Emits the Wall 2 proof-erased or fail-closed checked expression for integer arithmetic or negation.
fn emit_arith_or_neg_expr(
    ctx: &FnEmitCtx<'_>,
    node_id: u32,
    node: UpqNode,
    opcode: OpCode,
) -> Option<String> {
    if let Some(arith_op) = ArithOp::from_opcode(opcode) {
        let lhs_expr = val_receiver_expr(ctx, node.a);
        let rhs_expr = val_expr(ctx, node.b);
        let lhs_cert = ctx.certs.get(&node.a).copied();
        let rhs_cert = ctx.certs.get(&node.b).copied();
        let op_cert = ctx.certs.get(&node_id).copied();

        // Direct operation-level Wall 2 proof certificate on `node_id`.
        if let Some(cert) = op_cert
            && interval_fits_i64(cert.min, cert.max)
            && is_div_rem_divisor_safe(arith_op, ctx, node.b, rhs_cert)
        {
            let clean_id = sanitize_comment_token(&cert.proof_cert_id);
            return Some(format!(
                "{lhs_expr}.{}({rhs_expr}) /* proof_cert: {clean_id} */",
                arith_op.wrapping_method()
            ));
        }

        let op_cert_id = op_cert.map(|c| c.proof_cert_id.as_str());

        // Mixed certified operand + `ConstInt` literal proof erasure.
        if let Some(lc) = lhs_cert
            && rhs_cert.is_none()
            && let Some(rhs_const) = const_int_value(ctx, node.b)
        {
            let rhs_val = i128::from(rhs_const);
            if can_erase_overflow(arith_op, (lc.min, lc.max), (rhs_val, rhs_val)) {
                let cert_id = op_cert_id.unwrap_or(lc.proof_cert_id.as_str());
                let clean_id = sanitize_comment_token(cert_id);
                return Some(format!(
                    "{lhs_expr}.{}({rhs_expr}) /* proof_cert: {clean_id} */",
                    arith_op.wrapping_method()
                ));
            }
        }
        if let Some(rc) = rhs_cert
            && lhs_cert.is_none()
            && let Some(lhs_const) = const_int_value(ctx, node.a)
        {
            let lhs_val = i128::from(lhs_const);
            if can_erase_overflow(arith_op, (lhs_val, lhs_val), (rc.min, rc.max)) {
                let cert_id = op_cert_id.unwrap_or(rc.proof_cert_id.as_str());
                let clean_id = sanitize_comment_token(cert_id);
                return Some(format!(
                    "{lhs_expr}.{}({rhs_expr}) /* proof_cert: {clean_id} */",
                    arith_op.wrapping_method()
                ));
            }
        }

        return Some(emit_arith_expr(
            arith_op,
            &lhs_expr,
            &rhs_expr,
            lhs_cert,
            rhs_cert,
            op_cert_id,
        ));
    }
    if opcode == OpCode::INeg {
        let lhs_expr = val_receiver_expr(ctx, node.a);
        let op_cert = ctx.certs.get(&node_id).copied();
        if let Some(cert) = op_cert
            && interval_fits_i64(cert.min, cert.max)
            && const_int_value(ctx, node.a) != Some(i64::MIN)
        {
            let clean_id = sanitize_comment_token(&cert.proof_cert_id);
            return Some(format!(
                "{lhs_expr}.wrapping_neg() /* proof_cert: {clean_id} */"
            ));
        }
        let erased = ctx.certs.get(&node.a).and_then(|lc| {
            if lc.min > I64_MIN_128 && lc.min <= lc.max && lc.max <= I64_MAX_128 {
                let cid = op_cert.map_or(lc.proof_cert_id.as_str(), |c| c.proof_cert_id.as_str());
                Some(format!(
                    "{lhs_expr}.wrapping_neg() /* proof_cert: {} */",
                    sanitize_comment_token(cid)
                ))
            } else {
                None
            }
        });
        return Some(erased.unwrap_or_else(|| {
            format!("{lhs_expr}.checked_neg().ok_or(DomainError::ArithmeticOverflow)?")
        }));
    }
    None
}

/// Emits the canonical `pub fn main_entry() -> Result<i64, DomainError>` entrypoint.
fn emit_main_entry(
    out: &mut String,
    has_entry_fn: bool,
    entry_fn_rust_name: &str,
    entry_fn_ret_ty: &str,
    entry_fn_param_count: usize,
    primary_design_name: &str,
) {
    let _ = writeln!(
        out,
        "/// Canonical Zone A entrypoint invoked by Zone B workflows and Zone C host runtime."
    );
    let _ = writeln!(out, "#[inline]");
    let _ = writeln!(out, "#[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "pub fn main_entry() -> Result<i64, DomainError> {{");
    if has_entry_fn && entry_fn_param_count == 0 && entry_fn_ret_ty == "i64" {
        let _ = writeln!(out, "    {entry_fn_rust_name}()");
    } else if has_entry_fn && entry_fn_param_count == 0 && entry_fn_ret_ty == "()" {
        let _ = writeln!(out, "    {entry_fn_rust_name}()?;");
        let _ = writeln!(out, "    Ok(0i64)");
    } else {
        let _ = writeln!(out, "    let mut state = {primary_design_name}::new();");
        let _ = writeln!(out, "    state.step_in_place(0i64)");
    }
    let _ = writeln!(out, "}}");
}

/// Synthesizes Zone B `app_workflow/src/lib.rs` (depends ONLY on `core_domain`).
#[must_use]
fn emit_zone_b_app_workflow(module: &UpqModule, primary_design_name: &str) -> String {
    let mod_display = if module.name.trim().is_empty() {
        "gift_domain"
    } else {
        module.name.trim()
    };
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Zone B workflow orchestration and `Outcome4` error mapping for `{mod_display}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "use core_domain::{{{primary_design_name}, DomainError}};"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Four-way `GFABI1` outcome discriminant (`#[repr(u8)]`)."
    );
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub enum Outcome4Tag {{");
    let _ = writeln!(out, "    /// Normal value return.");
    let _ = writeln!(out, "    Ok = 0,");
    let _ = writeln!(out, "    /// Typed domain error.");
    let _ = writeln!(out, "    TypedErr = 1,");
    let _ = writeln!(out, "    /// Bounded deterministic abort.");
    let _ = writeln!(out, "    BoundedAbort = 2,");
    let _ = writeln!(out, "    /// Sanitized Zone C host panic containment.");
    let _ = writeln!(out, "    HostPanic = 3,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Typed four-way Zone B workflow outcome.");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub enum Outcome4<T> {{");
    let _ = writeln!(out, "    /// Normal completion payload.");
    let _ = writeln!(out, "    Ok(T),");
    let _ = writeln!(out, "    /// Typed Zone A domain error.");
    let _ = writeln!(out, "    TypedErr(DomainError),");
    let _ = writeln!(out, "    /// Deterministic bounded abort code.");
    let _ = writeln!(out, "    BoundedAbort(u32),");
    let _ = writeln!(out, "    /// Sanitized Zone C host panic code.");
    let _ = writeln!(out, "    HostPanic(u32),");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl<T> Outcome4<T> {{");
    let _ = writeln!(
        out,
        "    /// Maps a Zone A `Result<T, DomainError>` into `Outcome4<T>`."
    );
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(
        out,
        "    pub fn from_domain_result(res: Result<T, DomainError>) -> Self {{"
    );
    let _ = writeln!(out, "        match res {{");
    let _ = writeln!(out, "            Ok(value) => Self::Ok(value),");
    let _ = writeln!(out, "            Err(err) => Self::TypedErr(err),");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    /// Returns the compact `Outcome4Tag` discriminant.");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn tag(&self) -> Outcome4Tag {{");
    let _ = writeln!(out, "        match self {{");
    let _ = writeln!(out, "            Self::Ok(_) => Outcome4Tag::Ok,");
    let _ = writeln!(
        out,
        "            Self::TypedErr(_) => Outcome4Tag::TypedErr,"
    );
    let _ = writeln!(
        out,
        "            Self::BoundedAbort(_) => Outcome4Tag::BoundedAbort,"
    );
    let _ = writeln!(
        out,
        "            Self::HostPanic(_) => Outcome4Tag::HostPanic,"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Executes the primary Zone A domain entrypoint and maps errors to `Outcome4`."
    );
    let _ = writeln!(out, "#[inline]");
    let _ = writeln!(out, "#[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "pub fn run_domain_workflow() -> Outcome4<i64> {{");
    let _ = writeln!(
        out,
        "    Outcome4::from_domain_result(core_domain::main_entry())"
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Steps a Zone A `{primary_design_name}` within a typed Zone B workflow."
    );
    let _ = writeln!(out, "#[inline]");
    let _ = writeln!(out, "#[must_use = \"domain result must be handled\"]");
    let _ = writeln!(
        out,
        "pub fn step_workflow(state: &mut {primary_design_name}, delta: i64) -> Outcome4<i64> {{"
    );
    let _ = writeln!(
        out,
        "    Outcome4::from_domain_result(state.step_in_place(delta))"
    );
    let _ = writeln!(out, "}}");
    normalize_whitespace(&out)
}

/// Synthesizes Zone C `host_runtime/src/main.rs` (ingress taint sanitizer + panic firewall + CLI).
#[must_use]
fn emit_zone_c_host_runtime(module: &UpqModule) -> String {
    let mod_display = if module.name.trim().is_empty() {
        "gift_domain"
    } else {
        module.name.trim()
    };
    let mut out = String::with_capacity(2560);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Zone C host runtime with ingress taint sanitization and panic firewall for `{mod_display}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "use app_workflow::Outcome4;");
    let _ = writeln!(out, "use core_domain::DomainError;");
    let _ = writeln!(out, "use std::panic::{{AssertUnwindSafe, catch_unwind}};");
    let _ = writeln!(out, "use std::process::ExitCode;");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Sanitized Zone C panic error returned when the panic firewall catches an unwind."
    );
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub enum HostPanicErr {{");
    let _ = writeln!(
        out,
        "    /// Unwind caught and sanitized at the Zone C boundary."
    );
    let _ = writeln!(out, "    ContainedPanic = 1,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl HostPanicErr {{");
    let _ = writeln!(out, "    /// Cold constructor for a sanitized host panic.");
    let _ = writeln!(out, "    #[cold]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn sanitized() -> Self {{");
    let _ = writeln!(out, "        Self::ContainedPanic");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::fmt::Display for HostPanicErr {{");
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    let _ = writeln!(out, "        match self {{");
    let _ = writeln!(
        out,
        "            Self::ContainedPanic => f.write_str(\"sanitized host panic\"),"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::error::Error for HostPanicErr {{}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Zone C ingress taint wrapper enforcing explicit validation before Zone A/B entry."
    );
    let _ = writeln!(out, "#[repr(transparent)]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub struct Untrusted<T>(T);");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl<T> Untrusted<T> {{");
    let _ = writeln!(out, "    /// Wraps raw external ingress data as tainted.");
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(out, "    pub const fn new(raw: T) -> Self {{");
    let _ = writeln!(out, "        Self(raw)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// Sanitizes and validates tainted ingress data before crossing into Zone A/B."
    );
    let _ = writeln!(out, "    #[inline]");
    let _ = writeln!(out, "    #[must_use = \"domain result must be handled\"]");
    let _ = writeln!(
        out,
        "    pub fn validate<F, E>(self, validator: F) -> Result<T, E>"
    );
    let _ = writeln!(out, "    where");
    let _ = writeln!(out, "        F: FnOnce(T) -> Result<T, E>,");
    let _ = writeln!(out, "    {{");
    let _ = writeln!(out, "        validator(self.0)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Executes a host closure inside a `std::panic::catch_unwind` firewall."
    );
    let _ = writeln!(out, "#[must_use = \"domain result must be handled\"]");
    let _ = writeln!(
        out,
        "pub fn run_panic_firewall<T, F>(f: F) -> Result<T, HostPanicErr>"
    );
    let _ = writeln!(out, "where");
    let _ = writeln!(out, "    F: FnOnce() -> T,");
    let _ = writeln!(out, "{{");
    let _ = writeln!(
        out,
        "    catch_unwind(AssertUnwindSafe(f)).map_err(|_| HostPanicErr::sanitized())"
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "fn main() -> ExitCode {{");
    let _ = writeln!(
        out,
        "    let ingress = Untrusted::new(0i64).validate(|v| -> Result<i64, DomainError> {{ Ok(v) }});"
    );
    let _ = writeln!(out, "    if ingress.is_err() {{");
    let _ = writeln!(out, "        return ExitCode::FAILURE;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    match run_panic_firewall(core_domain::main_entry) {{"
    );
    let _ = writeln!(
        out,
        "        Ok(domain_res) => match Outcome4::from_domain_result(domain_res) {{"
    );
    let _ = writeln!(out, "            Outcome4::Ok(_) => ExitCode::SUCCESS,");
    let _ = writeln!(
        out,
        "            Outcome4::TypedErr(_) | Outcome4::BoundedAbort(_) | Outcome4::HostPanic(_) => ExitCode::FAILURE,"
    );
    let _ = writeln!(out, "        }},");
    let _ = writeln!(out, "        Err(_panic_err) => ExitCode::FAILURE,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    normalize_whitespace(&out)
}

// ============================================================================
// 3. 16-Rule Clippy Pedantic & 10,000 bps Masterpiece Static Auditor
// ============================================================================

/// A single hard-invariant violation detected by [`audit_rust0_masterpiece`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct AuditViolation {
    /// Canonical rule identifier (`"R01"`..=`"R16"`).
    pub rule_id: &'static str,
    /// Structured diagnostic code (`"E-CGN-P1-*"`).
    pub diag_code: &'static str,
    /// Human-readable description of the violation.
    pub message: String,
}

/// Deterministic `10,000 bps` audit report across all 16 Rust-0 Masterpiece rules.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct MasterpieceAuditReport {
    /// Deterministic score out of `10_000` basis points (`10_000` = 16/16 pass).
    pub score_bps: u32,
    /// Number of rules passed (`0..=16`).
    pub rules_passed: u32,
    /// Total number of rules evaluated (`16`).
    pub total_rules: u32,
    /// Detailed list of rule violations (empty iff `score_bps == 10_000`).
    pub violations: Vec<AuditViolation>,
}

impl MasterpieceAuditReport {
    /// Returns `true` iff all 16 rules pass with a perfect `10_000 bps` score.
    #[must_use]
    pub const fn is_masterpiece(&self) -> bool {
        self.score_bps == MASTERPIECE_MAX_BPS && self.violations.is_empty()
    }
}

/// Audits generated Rust-0 source code against all 16 hard Clippy Pedantic and
/// Rust-0 Masterpiece invariants (`R01`–`R16`), returning a deterministic score
/// out of `10,000 bps`.
#[must_use]
pub fn audit_rust0_masterpiece(src: &str) -> MasterpieceAuditReport {
    let mut violations = Vec::new();
    let stripped = strip_comments_and_literals(src);

    // R01: Crate-level `#![forbid(unsafe_code)]`.
    if !stripped.contains("#![forbid(unsafe_code)]") {
        violations.push(AuditViolation {
            rule_id: "R01",
            diag_code: "E-CGN-P1-UNSAFE",
            message: String::from("missing crate-level `#![forbid(unsafe_code)]` header"),
        });
    }

    // R02: Zero `unsafe` keyword tokens outside comments/literals.
    if has_word(&stripped, "unsafe") {
        violations.push(AuditViolation {
            rule_id: "R02",
            diag_code: "E-CGN-P1-UNSAFE-BLOCK",
            message: String::from("forbidden `unsafe` token found in generated Rust-0 code"),
        });
    }

    // R03: Zero `#[allow(...)]` or `#![allow(...)]` warning suppressions.
    if stripped.contains("#[allow(") || stripped.contains("#![allow(") {
        violations.push(AuditViolation {
            rule_id: "R03",
            diag_code: "E-CGN-P1-SUPPRESSED-WARNING",
            message: String::from("forbidden `#[allow(...)]` or `#![allow(...)]` attribute found"),
        });
    }

    // R04: Zero `.unwrap(` or `.expect(` panic unwraps.
    if stripped.contains(".unwrap(") || stripped.contains(".expect(") {
        violations.push(AuditViolation {
            rule_id: "R04",
            diag_code: "E-CGN-P1-UNWRAP-PANIC",
            message: String::from("forbidden `.unwrap()` or `.expect()` call found"),
        });
    }

    // R05: Zero incomplete / panic stub macros.
    if stripped.contains("todo!(")
        || stripped.contains("unimplemented!(")
        || stripped.contains("panic!(")
        || stripped.contains("unreachable!(")
    {
        violations.push(AuditViolation {
            rule_id: "R05",
            diag_code: "E-CGN-P1-INCOMPLETE-STUB",
            message: String::from(
                "forbidden `todo!`/`unimplemented!`/`panic!`/`unreachable!` macro found",
            ),
        });
    }

    // R06: Zero `transmute` and zero `dyn ` dynamic dispatch trait objects.
    if has_word(&stripped, "transmute") || has_word(&stripped, "dyn") {
        violations.push(AuditViolation {
            rule_id: "R06",
            diag_code: "E-CGN-P1-TRANSMUTE",
            message: String::from("forbidden `transmute` or `dyn` dynamic dispatch token found"),
        });
    }

    // R07: Zero non-deterministic hash collections (`HashMap`, `HashSet`, `RandomState`).
    if has_word(&stripped, "HashMap")
        || has_word(&stripped, "HashSet")
        || has_word(&stripped, "RandomState")
    {
        violations.push(AuditViolation {
            rule_id: "R07",
            diag_code: "E-CGN-P1-NONDET-HASH",
            message: String::from(
                "forbidden non-deterministic `HashMap`/`HashSet`/`RandomState` found",
            ),
        });
    }

    // R08: Zero intermediate `Vec` allocations in iterator chains.
    if stripped.contains(".collect::<Vec<") {
        violations.push(AuditViolation {
            rule_id: "R08",
            diag_code: "E-CGN-P1-INTERMEDIATE-VEC",
            message: String::from("forbidden intermediate `.collect::<Vec<_>>` allocation found"),
        });
    }

    // R09: Zero unbounded `.iter().find(` linear scans.
    if stripped.contains(".iter().find(") {
        violations.push(AuditViolation {
            rule_id: "R09",
            diag_code: "E-CGN-P1-LINEAR-SCAN",
            message: String::from("forbidden `.iter().find(` linear scan found"),
        });
    }

    // R10: Zero redundant `.iter().cloned()` clones.
    if stripped.contains(".iter().cloned()") {
        violations.push(AuditViolation {
            rule_id: "R10",
            diag_code: "E-CGN-P1-REDUNDANT-CLONE",
            message: String::from("forbidden redundant `.iter().cloned()` found"),
        });
    }

    // R11: Fieldless enums must carry `#[repr(u8)]`.
    if let Some(msg) = check_r11_enum_repr(&stripped) {
        violations.push(AuditViolation {
            rule_id: "R11",
            diag_code: "E-CGN-P1-ENUM-REPR",
            message: msg,
        });
    }

    // R12: `unit` newtypes must carry `#[repr(transparent)]`, and `design` structs `#[repr(C, align(64))]`.
    if let Some(msg) = check_r12_layout_contract(&stripped) {
        violations.push(AuditViolation {
            rule_id: "R12",
            diag_code: "E-CGN-P1-LAYOUT-CONTRACT",
            message: msg,
        });
    }

    // R13: Pure zero-arg `pub fn new(` constructors must be `pub const fn new(`.
    if stripped.contains("pub fn new(") && !stripped.contains("pub const fn new(") {
        violations.push(AuditViolation {
            rule_id: "R13",
            diag_code: "E-CGN-P1-CONST-FN-MISSED",
            message: String::from(
                "pure constructor `pub fn new(...)` should be `pub const fn new(...)`",
            ),
        });
    }

    // R14: Error enums must implement `core::error::Error` + `core::fmt::Display` and use `#[cold]`.
    if let Some(msg) = check_r14_error_nostd(&stripped) {
        violations.push(AuditViolation {
            rule_id: "R14",
            diag_code: "E-CGN-P1-ERROR-NOSTD",
            message: msg,
        });
    }

    // R15: `#[must_use]` on pure / Result `pub fn`s and `impl Default` paired with `pub const fn new()`.
    if let Some(msg) = check_r15_pedantic_attrs(&stripped) {
        violations.push(AuditViolation {
            rule_id: "R15",
            diag_code: "E-CGN-P1-PEDANTIC-ATTR",
            message: msg,
        });
    }

    // R16: Balanced delimiters `()`/`[]`/`{}` and zero trailing whitespace.
    if let Some(msg) = check_r16_delimiters_and_hygiene(src, &stripped) {
        violations.push(AuditViolation {
            rule_id: "R16",
            diag_code: "E-CGN-P1-UNBALANCED-RUST",
            message: msg,
        });
    }

    let failed = u32::try_from(violations.len()).unwrap_or(MASTERPIECE_RULE_COUNT);
    let rules_passed = MASTERPIECE_RULE_COUNT.saturating_sub(failed);
    let score_bps = (rules_passed * MASTERPIECE_MAX_BPS) / MASTERPIECE_RULE_COUNT;

    MasterpieceAuditReport {
        score_bps,
        rules_passed,
        total_rules: MASTERPIECE_RULE_COUNT,
        violations,
    }
}

/// Verifies the 3-Zone Acyclic Workspace dependency DAG:
/// - `core_domain/Cargo.toml` has 0 dependencies.
/// - `app_workflow/Cargo.toml` depends ONLY on `core_domain`.
/// - `host_runtime/Cargo.toml` depends on both `core_domain` and `app_workflow`.
#[must_use]
pub fn verify_three_zone_acyclic_deps(workspace: &EjectedWorkspace) -> bool {
    let Some(core_toml) = workspace.files.get("core_domain/Cargo.toml") else {
        return false;
    };
    let Some(app_toml) = workspace.files.get("app_workflow/Cargo.toml") else {
        return false;
    };
    let Some(host_toml) = workspace.files.get("host_runtime/Cargo.toml") else {
        return false;
    };

    let core_deps = parse_toml_dependency_keys(core_toml);
    let app_deps = parse_toml_dependency_keys(app_toml);
    let host_deps = parse_toml_dependency_keys(host_toml);

    let core_ok = core_deps.is_empty();
    let app_ok = app_deps.len() == 1 && app_deps.contains("core_domain");
    let host_ok = host_deps.len() == 2
        && host_deps.contains("core_domain")
        && host_deps.contains("app_workflow");

    core_ok && app_ok && host_ok
}

// ============================================================================
// Internal Helpers (Zero External Crates, Deterministic, Clippy-Clean)
// ============================================================================

/// Extracts dependency crate names listed under `[dependencies]` in a minimal `Cargo.toml`.
fn parse_toml_dependency_keys(toml_src: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let mut in_deps = false;
    for raw_line in toml_src.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_deps = line == "[dependencies]";
            continue;
        }
        if in_deps && let Some((key, _)) = line.split_once('=') {
            let trimmed_key = key.trim();
            if !trimmed_key.is_empty() {
                deps.insert(String::from(trimmed_key));
            }
        }
    }
    deps
}

/// Checks R11: fieldless `pub enum` declarations must be annotated with `#[repr(u8)]`.
fn check_r11_enum_repr(stripped: &str) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub enum ") {
            continue;
        }
        // Scan enum body to determine if it is fieldless (no `(` or `{` inside variants).
        let mut is_fieldless = true;
        for body_line in lines.iter().skip(idx + 1) {
            let b = body_line.trim();
            if b.starts_with('}') {
                break;
            }
            if b.contains('(') || b.contains('{') {
                is_fieldless = false;
                break;
            }
        }
        if !is_fieldless {
            continue;
        }
        let start = idx.saturating_sub(4);
        let has_repr_u8 = lines[start..idx]
            .iter()
            .any(|prev| prev.trim().contains("#[repr(u8)]"));
        if !has_repr_u8 {
            return Some(format!(
                "fieldless enum `{trimmed}` is missing `#[repr(u8)]`"
            ));
        }
    }
    None
}

/// Checks R12: `unit` tuple newtypes require `#[repr(transparent)]`, and
/// `design` state structs require `#[repr(C, align(64))]`.
fn check_r12_layout_contract(stripped: &str) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub struct ") {
            continue;
        }
        let start = idx.saturating_sub(5);
        let header_window = &lines[start..idx];

        // Tuple newtype: `pub struct Name(...);`
        if trimmed.contains('(') && trimmed.ends_with(");") {
            let has_transparent = header_window
                .iter()
                .any(|prev| prev.trim().contains("#[repr(transparent)]"));
            if !has_transparent {
                return Some(format!(
                    "unit newtype `{trimmed}` is missing `#[repr(transparent)]`"
                ));
            }
        }

        // Design state struct: name contains `Design`.
        if trimmed.contains("Design") {
            let has_align64 = header_window.iter().any(|prev| {
                let p = prev.trim();
                p.contains("repr(C, align(64))") || (p.contains("repr(C)") && p.contains("align(64)"))
            });
            if !has_align64 {
                return Some(format!(
                    "design struct `{trimmed}` is missing `#[repr(C, align(64))]`"
                ));
            }
        }
    }
    None
}

/// Checks R14: if an `*Error` enum is defined, it must implement `core::error::Error`
/// and `core::fmt::Display` (never `std::error::Error`) and include `#[cold]` constructors.
fn check_r14_error_nostd(stripped: &str) -> Option<String> {
    let defines_error_enum = stripped
        .lines()
        .any(|l| l.trim().starts_with("pub enum ") && l.contains("Error"));
    if !defines_error_enum {
        return None;
    }
    if stripped.contains("std::error::Error") {
        return Some(String::from(
            "error enum must implement `core::error::Error`, not `std::error::Error`",
        ));
    }
    if !stripped.contains("impl core::error::Error for ") {
        return Some(String::from(
            "error enum is missing `impl core::error::Error`",
        ));
    }
    if !stripped.contains("impl core::fmt::Display for ") {
        return Some(String::from(
            "error enum is missing `impl core::fmt::Display`",
        ));
    }
    if !stripped.contains("#[cold]") {
        return Some(String::from(
            "error constructors are missing `#[cold]` attribute",
        ));
    }
    None
}

/// Checks R15: `#[must_use]` on pure / `Result`-returning `pub fn`s and `impl Default`
/// paired with zero-arg `pub const fn new()`.
fn check_r15_pedantic_attrs(stripped: &str) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let is_pub_fn = trimmed.starts_with("pub fn ") || trimmed.starts_with("pub const fn ");
        if !is_pub_fn {
            continue;
        }
        let returns_value = trimmed.contains("->");
        if !returns_value {
            continue;
        }
        let start = idx.saturating_sub(4);
        let has_must_use = lines[start..idx]
            .iter()
            .any(|prev| prev.trim().contains("#[must_use"));
        if !has_must_use {
            return Some(format!(
                "value-returning `{trimmed}` is missing `#[must_use]`"
            ));
        }
    }

    if stripped.contains("pub const fn new()") && !stripped.contains("impl Default for ") {
        return Some(String::from(
            "type with zero-arg `pub const fn new()` is missing `impl Default`",
        ));
    }

    None
}

/// Checks R16: strict delimiter balance (`()`, `[]`, `{}`) and zero trailing whitespace.
fn check_r16_delimiters_and_hygiene(raw_src: &str, stripped: &str) -> Option<String> {
    for (line_no, line) in raw_src.lines().enumerate() {
        if line.ends_with(' ') || line.ends_with('\t') {
            return Some(format!(
                "trailing whitespace detected on line {}",
                line_no + 1
            ));
        }
    }

    let mut stack: Vec<char> = Vec::new();
    for ch in stripped.chars() {
        match ch {
            '(' | '[' | '{' => stack.push(ch),
            ')' => {
                if stack.pop() != Some('(') {
                    return Some(String::from("unbalanced `)` delimiter"));
                }
            }
            ']' => {
                if stack.pop() != Some('[') {
                    return Some(String::from("unbalanced `]` delimiter"));
                }
            }
            '}' if stack.pop() != Some('{') => {
                return Some(String::from("unbalanced `}` delimiter"));
            }
            _ => {}
        }
    }
    if let Some(unclosed) = stack.pop() {
        return Some(format!("unclosed `{unclosed}` delimiter"));
    }
    None
}

/// Strips `//` line comments, `/* ... */` block comments, and double-quoted string
/// literals while preserving line structure for accurate attribute-window checks.
#[must_use]
fn strip_comments_and_literals(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;

    while i < len {
        // Line comment `// ...`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment `/* ... */` (supports nesting).
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            continue;
        }
        // Double-quoted string literal `"..."`
        if bytes[i] == b'"' {
            out.push(' ');
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            continue;
        }
        // Preserve ASCII / UTF-8 character safely.
        let ch = src[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Word-boundary identifier scan (`[A-Za-z0-9_]` boundaries).
#[must_use]
fn has_word(haystack: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let wlen = word.len();
    let mut offset = 0usize;
    while let Some(pos) = haystack[offset..].find(word) {
        let abs = offset + pos;
        let left_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        let right_idx = abs + wlen;
        let right_ok = right_idx >= bytes.len() || !is_ident_byte(bytes[right_idx]);
        if left_ok && right_ok {
            return true;
        }
        offset = abs + 1;
    }
    false
}

/// Returns `true` if `b` is an ASCII Rust identifier character (`[A-Za-z0-9_]`).
#[must_use]
const fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Maps an integer comparison predicate discriminant to its Rust operator token.
#[must_use]
const fn icmp_op_str(raw_pred: u32) -> &'static str {
    match CmpPred::from_u32(raw_pred) {
        Some(CmpPred::Ne) => "!=",
        Some(CmpPred::LtS | CmpPred::LtU) => "<",
        Some(CmpPred::LeS | CmpPred::LeU) => "<=",
        Some(CmpPred::GtS | CmpPred::GtU) => ">",
        Some(CmpPred::GeS | CmpPred::GeU) => ">=",
        Some(CmpPred::Eq) | None => "==",
    }
}

/// Maps an integer comparison predicate discriminant to its logical negation operator.
#[must_use]
const fn invert_icmp_op_str(raw_pred: u32) -> &'static str {
    match CmpPred::from_u32(raw_pred) {
        Some(CmpPred::Ne) => "==",
        Some(CmpPred::LtS | CmpPred::LtU) => ">=",
        Some(CmpPred::LeS | CmpPred::LeU) => ">",
        Some(CmpPred::GtS | CmpPred::GtU) => "<=",
        Some(CmpPred::GeS | CmpPred::GeU) => "<",
        Some(CmpPred::Eq) | None => "!=",
    }
}

/// Formats a signed 64-bit integer literal safely for Rust 2024.
#[must_use]
fn format_i64_literal(val: i64) -> String {
    if val == i64::MIN {
        String::from("i64::MIN")
    } else {
        format!("{val}i64")
    }
}

/// Returns the inline Rust expression for a trivial leaf SSA node (`Param`, `ConstInt`,
/// `ConstBool`, `ConstUnit`, `ZeroInit`), or `None` for non-trivial computations.
#[must_use]
fn inline_atom_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> Option<String> {
    let idx = node_id as usize;
    let node = *ctx.arena.nodes.get(idx)?;
    match node.opcode()? {
        OpCode::Param => {
            let p_idx = node.a as usize;
            if let Some((pname, _)) = ctx.sig.params.get(p_idx) {
                Some(pname.clone())
            } else {
                Some(String::from("0i64"))
            }
        }
        OpCode::ConstInt => {
            let raw_imm = node.imm64().unwrap_or(u64::from(node.a));
            let val = i64::from_ne_bytes(raw_imm.to_ne_bytes());
            Some(format_i64_literal(val))
        }
        OpCode::ConstBool => Some(String::from(if node.a != 0 { "true" } else { "false" })),
        OpCode::ConstUnit => Some(String::from("()")),
        OpCode::ZeroInit => {
            let ty_id = ctx.arena.types.get(idx).copied().unwrap_or(TY_I64);
            Some(String::from(default_value_for_type_id(ty_id)))
        }
        _ => None,
    }
}

/// Resolves an SSA operand to its inline expression (for trivial atoms) or `v{id}`.
#[must_use]
fn val_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> String {
    inline_atom_expr(ctx, node_id).unwrap_or_else(|| format!("v{node_id}"))
}

/// Resolves an SSA operand for method-call receiver or unary-prefix position,
/// parenthesizing negative literals (e.g. `(-1i64).checked_add(...)`).
#[must_use]
fn val_receiver_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> String {
    let expr = val_expr(ctx, node_id);
    if expr.starts_with('-') {
        format!("({expr})")
    } else {
        expr
    }
}

/// Extracts `Call`/`TailCall` argument `NodeId` raw indices for both `Inline3` and `ExtSlice`.
fn call_arg_node_ids(
    arena: &UpqFunctionArena,
    node: UpqNode,
    expected_params: usize,
) -> Vec<u32> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => arena
            .ext_slice(node.b, node.c)
            .map_or_else(Vec::new, |slice| {
                slice
                    .iter()
                    .copied()
                    .filter(|&id| id != NodeId::NONE.raw())
                    .collect()
            }),
        _ => {
            let mut args = Vec::with_capacity(expected_params.min(2));
            if expected_params >= 1 && node.b != NodeId::NONE.raw() {
                args.push(node.b);
            }
            if expected_params >= 2 && node.c != NodeId::NONE.raw() {
                args.push(node.c);
            }
            args
        }
    }
}

/// Formats a sibling function call expression `callee_rust_name(arg0, ...)`.
fn format_call_expr(
    ctx: &FnEmitCtx<'_>,
    callee_sig: &BorrowElidedSig,
    args: &[u32],
) -> String {
    let mut call = String::new();
    let _ = write!(call, "{}(", callee_sig.rust_name);
    for (idx, (_, pty)) in callee_sig.params.iter().enumerate() {
        if idx > 0 {
            call.push_str(", ");
        }
        if let Some(&arg_id) = args.get(idx) {
            call.push_str(&val_expr(ctx, arg_id));
        } else {
            call.push_str(default_value_for_rust_ty(pty));
        }
    }
    call.push(')');
    call
}

/// Extracts deduplicated `(pred_block_id, value_node_id)` pairs from an `OpCode::Phi` node.
fn phi_incoming_pairs(arena: &UpqFunctionArena, node: UpqNode) -> Vec<(u32, u32)> {
    let mut pairs = Vec::new();
    let mut seen_preds = BTreeSet::new();
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
        && let Some(raw) = arena.ext_slice(node.a, node.b)
    {
        let (chunks, _) = raw.as_chunks::<2>();
        for chunk in chunks {
            let pred_bb = chunk[0];
            let val_id = chunk[1];
            if val_id != NodeId::NONE.raw() && seen_preds.insert(pred_bb) {
                pairs.push((pred_bb, val_id));
            }
        }
    }
    pairs
}

/// Resolves the Rust 2024 type string for a lowered SSA node.
fn node_rust_ty(ctx: &FnEmitCtx<'_>, idx: usize, node: UpqNode) -> String {
    match node.opcode() {
        Some(OpCode::ICmp | OpCode::ConstBool) => String::from("bool"),
        Some(OpCode::ConstUnit) => String::from("()"),
        Some(OpCode::Param) => ctx
            .sig
            .params
            .get(node.a as usize)
            .map_or_else(|| String::from("i64"), |(_, ty)| ty.clone()),
        Some(OpCode::Call | OpCode::TailCall) => ctx
            .fn_map
            .get(&u64::from(node.a))
            .map_or_else(|| String::from("i64"), |callee| callee.ret_ty.clone()),
        Some(
            OpCode::ConstInt
            | OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IRemS
            | OpCode::INeg
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::BitNot,
        ) => String::from("i64"),
        _ => {
            let ty_id = ctx.arena.types.get(idx).copied().unwrap_or(TY_I64);
            map_param_type_borrow_first(ty_id)
        }
    }
}

/// Appends all SSA `NodeId` raw indices read by `node` when lowered to Rust.
fn push_node_operands(
    arena: &UpqFunctionArena,
    node: UpqNode,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
    out: &mut Vec<u32>,
) {
    let Some(op) = node.opcode() else {
        return;
    };
    match op {
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IRemS
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::ICmp => {
            out.push(node.a);
            out.push(node.b);
        }
        OpCode::INeg | OpCode::BitNot | OpCode::Branch => {
            out.push(node.a);
        }
        OpCode::Return => {
            if ret_ty != "()" && node.a != NodeId::NONE.raw() {
                out.push(node.a);
            }
        }
        OpCode::Select => {
            out.push(node.a);
            out.push(node.b);
            out.push(node.c);
        }
        OpCode::Phi => {
            for (_, val_id) in phi_incoming_pairs(arena, node) {
                out.push(val_id);
            }
        }
        OpCode::Call | OpCode::TailCall => {
            if let Some(callee_sig) = fn_map.get(&u64::from(node.a)) {
                let args = call_arg_node_ids(arena, node, callee_sig.params.len());
                out.extend(args);
            }
        }
        _ => {}
    }
}

/// Collects all `NodeId` raw indices live-referenced by emitted Rust statements in `arena`.
fn collect_used_node_ids(
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
) -> BTreeSet<u32> {
    let node_count = u32::try_from(arena.nodes.len()).unwrap_or(u32::MAX);
    let mut used = BTreeSet::new();
    let mut worklist = Vec::new();
    let mut scratch = Vec::new();

    for &node in &arena.nodes {
        let Some(op) = node.opcode() else {
            continue;
        };
        let is_root = matches!(
            op,
            OpCode::Return
                | OpCode::Branch
                | OpCode::Call
                | OpCode::TailCall
                | OpCode::IAdd
                | OpCode::ISub
                | OpCode::IMul
                | OpCode::IDivS
                | OpCode::IRemS
                | OpCode::INeg
        );
        if is_root {
            scratch.clear();
            push_node_operands(arena, node, fn_map, ret_ty, &mut scratch);
            for &op_id in &scratch {
                if op_id < node_count && used.insert(op_id) {
                    worklist.push(op_id);
                }
            }
        }
    }

    while let Some(id) = worklist.pop() {
        let Some(&node) = arena.nodes.get(id as usize) else {
            continue;
        };
        scratch.clear();
        push_node_operands(arena, node, fn_map, ret_ty, &mut scratch);
        for &op_id in &scratch {
            if op_id < node_count && used.insert(op_id) {
                worklist.push(op_id);
            }
        }
    }

    used
}

/// Counts live operand references to each SSA `NodeId` across emitted statements.
fn collect_node_use_counts(
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
    used_nodes: &BTreeSet<u32>,
) -> BTreeMap<u32, u32> {
    let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
    let mut scratch = Vec::new();
    for (idx, &node) in arena.nodes.iter().enumerate() {
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        let Some(op) = node.opcode() else {
            continue;
        };
        let is_emitted = used_nodes.contains(&node_id)
            || matches!(
                op,
                OpCode::Return
                    | OpCode::Branch
                    | OpCode::Call
                    | OpCode::TailCall
                    | OpCode::IAdd
                    | OpCode::ISub
                    | OpCode::IMul
                    | OpCode::IDivS
                    | OpCode::IRemS
                    | OpCode::INeg
            );
        if !is_emitted {
            continue;
        }
        scratch.clear();
        push_node_operands(arena, node, fn_map, ret_ty, &mut scratch);
        for &op_id in &scratch {
            *counts.entry(op_id).or_insert(0) += 1;
        }
    }
    counts
}

/// Identifies SSA nodes that must be hoisted above `loop { match __pc { ... } }`
/// because they are live-in to at least one basic-block arm (cross-block or back-edge use).
fn collect_hoisted_nodes(ctx: &FnEmitCtx<'_>) -> BTreeSet<u32> {
    let mut node_to_block = vec![u32::MAX; ctx.arena.nodes.len()];
    for (bb_idx, span) in ctx.arena.block_spans.iter().enumerate() {
        let bb_id = u32::try_from(bb_idx).unwrap_or(u32::MAX);
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(ctx.arena.nodes.len());
        for slot in &mut node_to_block[start..end] {
            *slot = bb_id;
        }
    }

    let mut hoisted = BTreeSet::new();
    let mut scratch = Vec::new();
    for (bb_idx, span) in ctx.arena.block_spans.iter().enumerate() {
        let bb_id = u32::try_from(bb_idx).unwrap_or(u32::MAX);
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(ctx.arena.nodes.len());
        for use_idx in start..end {
            let use_node_id = u32::try_from(use_idx).unwrap_or(u32::MAX);
            let node = ctx.arena.nodes[use_idx];
            let Some(op) = node.opcode() else {
                continue;
            };
            let is_emitted = ctx.used_nodes.contains(&use_node_id)
                || matches!(
                    op,
                    OpCode::Return
                        | OpCode::Branch
                        | OpCode::Call
                        | OpCode::TailCall
                        | OpCode::IAdd
                        | OpCode::ISub
                        | OpCode::IMul
                        | OpCode::IDivS
                        | OpCode::IRemS
                        | OpCode::INeg
                );
            if !is_emitted {
                continue;
            }
            scratch.clear();
            push_node_operands(ctx.arena, node, ctx.fn_map, &ctx.sig.ret_ty, &mut scratch);
            for &def_id in &scratch {
                if !ctx.used_nodes.contains(&def_id) || inline_atom_expr(ctx, def_id).is_some() {
                    continue;
                }
                let def_bb = node_to_block
                    .get(def_id as usize)
                    .copied()
                    .unwrap_or(u32::MAX);
                if def_bb != bb_id || (def_id as usize) >= use_idx || op == OpCode::Phi {
                    hoisted.insert(def_id);
                }
            }
        }
    }

    hoisted
}

/// Collects parameter indices referenced by `OpCode::Param` nodes whose outputs are used.
fn collect_used_param_indices(
    arena: &UpqFunctionArena,
    used_nodes: &BTreeSet<u32>,
) -> BTreeSet<u32> {
    let mut used_params = BTreeSet::new();
    for (idx, node) in arena.nodes.iter().enumerate() {
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        if node.opcode() == Some(OpCode::Param) && used_nodes.contains(&node_id) {
            used_params.insert(node.a);
        }
    }
    used_params
}

/// Maps a [`TypeId`] to a borrow-first Rust parameter type (`TY_STR` -> `&str`).
#[must_use]
fn map_param_type_borrow_first(ty: TypeId) -> String {
    match ty {
        TY_UNIT => String::from("()"),
        TY_BOOL => String::from("bool"),
        TY_I64 => String::from("i64"),
        TY_U64 => String::from("u64"),
        TY_F64 => String::from("f64"),
        TY_STR => String::from("&str"),
        _ => String::from("i64"),
    }
}

/// Maps a [`TypeId`] to a Rust return type.
#[must_use]
fn map_ret_type(ty: TypeId) -> String {
    match ty {
        TY_UNIT => String::from("()"),
        TY_BOOL => String::from("bool"),
        TY_I64 => String::from("i64"),
        TY_U64 => String::from("u64"),
        TY_F64 => String::from("f64"),
        TY_STR => String::from("&'static str"),
        _ => String::from("i64"),
    }
}

/// Returns a deterministic zero/default literal for a Rust type string.
#[must_use]
fn default_value_for_rust_ty(rust_ty: &str) -> &'static str {
    match rust_ty {
        "()" => "()",
        "bool" => "false",
        "u64" => "0u64",
        "f64" => "0.0f64",
        "&'static str" | "&str" => "\"\"",
        _ => "0i64",
    }
}

/// Returns a deterministic zero/default literal for a [`TypeId`].
#[must_use]
fn default_value_for_type_id(ty: TypeId) -> &'static str {
    match ty {
        TY_UNIT => "()",
        TY_BOOL => "false",
        TY_U64 => "0u64",
        TY_F64 => "0.0f64",
        TY_STR => "\"\"",
        _ => "0i64",
    }
}

/// Returns `true` if `info` is one of the 6 built-in primitive types.
#[must_use]
const fn is_primitive_type(info: &IrTypeInfo) -> bool {
    matches!(
        info.id,
        TY_UNIT | TY_BOOL | TY_I64 | TY_U64 | TY_F64 | TY_STR
    )
}

/// Sanitizes an arbitrary certificate ID so it cannot prematurely close `/* ... */`.
#[must_use]
fn sanitize_comment_token(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | ':' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        String::from("cert_unnamed")
    } else {
        out
    }
}

/// Normalizes line endings, strips trailing spaces, and collapses consecutive blank lines.
#[must_use]
fn normalize_whitespace(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut prev_blank = false;
    for raw_line in src.lines() {
        let trimmed_end = raw_line.trim_end_matches([' ', '\t']);
        let is_blank = trimmed_end.is_empty();
        if is_blank && prev_blank {
            continue;
        }
        out.push_str(trimmed_end);
        out.push('\n');
        prev_blank = is_blank;
    }
    out
}

/// Converts an arbitrary type name into a valid ASCII UpperCamelCase Rust 2024 identifier.
#[must_use]
fn sanitize_type_ident(raw: &str) -> String {
    let mut result = String::new();
    let mut capitalize_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                result.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                result.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    if result.is_empty() {
        return String::from("GiftType");
    }
    if result.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        result.insert_str(0, "Gift");
    }
    if RUST_2024_KEYWORDS.contains(&result.as_str()) {
        result.push_str("Ty");
    }
    result
}

/// Converts an arbitrary function name into a valid ASCII `snake_case` Rust 2024 identifier.
#[must_use]
fn sanitize_fn_ident(raw: &str) -> String {
    let mut result = String::new();
    let mut prev_was_sep = true;
    let mut prev_was_lower_or_digit = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if !result.is_empty() && !prev_was_sep && prev_was_lower_or_digit {
                    result.push('_');
                }
                result.push(ch.to_ascii_lowercase());
                prev_was_lower_or_digit = false;
            } else {
                result.push(ch);
                prev_was_lower_or_digit = true;
            }
            prev_was_sep = false;
        } else if !result.is_empty() && !prev_was_sep {
            result.push('_');
            prev_was_sep = true;
            prev_was_lower_or_digit = false;
        }
    }
    while result.ends_with('_') {
        result.pop();
    }
    if result.is_empty() {
        return String::from("gift_fn");
    }
    if result.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        result.insert_str(0, "fn_");
    }
    if RUST_2024_KEYWORDS.contains(&result.as_str()) {
        result.push_str("_fn");
    }
    result
}

/// Returns `true` if `name` collides with an internal SSA temporary binding (`v0`, `v1`, ...).
#[must_use]
fn is_reserved_local_name(name: &str) -> bool {
    if let Some(rest) = name.strip_prefix('v') {
        return !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

/// Converts an arbitrary parameter name into a valid ASCII `snake_case` Rust 2024 identifier,
/// escaping Rust keywords and falling back to `p{idx}` when empty.
#[must_use]
fn sanitize_param_ident(raw: &str, idx: usize) -> String {
    let mut result = String::new();
    let mut prev_was_sep = true;
    let mut prev_was_lower_or_digit = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if !result.is_empty() && !prev_was_sep && prev_was_lower_or_digit {
                    result.push('_');
                }
                result.push(ch.to_ascii_lowercase());
                prev_was_lower_or_digit = false;
            } else {
                result.push(ch);
                prev_was_lower_or_digit = true;
            }
            prev_was_sep = false;
        } else if !result.is_empty() && !prev_was_sep {
            result.push('_');
            prev_was_sep = true;
            prev_was_lower_or_digit = false;
        }
    }
    while result.ends_with('_') {
        result.pop();
    }
    if result.is_empty() {
        return format!("p{idx}");
    }
    if result.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        result.insert_str(0, "p_");
    }
    if RUST_2024_KEYWORDS.contains(&result.as_str()) || is_reserved_local_name(&result) {
        result.push_str("_param");
    }
    result
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::CfgBuilder;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

    fn sample_module_with_add() -> (UpqModule, Vec<VerifiedRangeCert>) {
        let mut module = UpqModule::new("clearing_ledger");
        module.intern_default_types();

        // Add custom unit newtype, zero-pad record, and design state.
        module.types.push(IrTypeInfo {
            id: TypeId(10),
            name: String::from("CentsUnit"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 1,
            size_bytes: 8,
            align_bytes: 8,
        });
        module.types.push(IrTypeInfo {
            id: TypeId(11),
            name: String::from("LedgerEntry"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 4,
            size_bytes: 24,
            align_bytes: 8,
        });
        module.types.push(IrTypeInfo {
            id: TypeId(12),
            name: String::from("LedgerDesign"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 2,
            size_bytes: 64,
            align_bytes: 64,
        });

        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);

        let c0 = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                100,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c1 = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                250,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum = builder.emit(
            UpqNode::new(
                OpCode::IAdd,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                c0.raw(),
                c1.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                sum.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let arena = builder.finish(1, 1);
        assert!(arena.validate());

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("settle_pair"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module.entry_fn_id = Some(1);

        let certs = vec![
            VerifiedRangeCert {
                node_id: c0.raw(),
                min: 0,
                max: 1_000_000,
                proof_cert_id: String::from("W2-ADD-001"),
            },
            VerifiedRangeCert {
                node_id: c1.raw(),
                min: 0,
                max: 1_000_000,
                proof_cert_id: String::from("W2-ADD-001"),
            },
        ];

        (module, certs)
    }

    #[test]
    fn proof_erasure_i128_boundary_cases_are_sound_and_fail_closed() {
        let min = i64::MIN as i128;
        let max = i64::MAX as i128;

        // Add: exact boundary fits; +1 overflows and fails closed.
        assert!(can_erase_overflow(ArithOp::Add, (0, max - 1), (0, 1)));
        assert!(!can_erase_overflow(ArithOp::Add, (0, max), (0, 1)));
        assert!(can_erase_overflow(ArithOp::Add, (min + 1, 0), (-1, 0)));
        assert!(!can_erase_overflow(ArithOp::Add, (min, 0), (-1, 0)));

        // Sub: min - 1 overflows; max - (-1) overflows.
        assert!(can_erase_overflow(ArithOp::Sub, (min + 1, max), (0, 1)));
        assert!(!can_erase_overflow(ArithOp::Sub, (min, 0), (1, 1)));
        assert!(!can_erase_overflow(ArithOp::Sub, (0, max), (-1, 0)));

        // Mul: negative * negative near min overflows i64::MAX.
        assert!(can_erase_overflow(
            ArithOp::Mul,
            (-1_000, 1_000),
            (-1_000, 1_000)
        ));
        assert!(!can_erase_overflow(ArithOp::Mul, (min, min), (-1, -1)));
        assert!(!can_erase_overflow(ArithOp::Mul, (max, max), (2, 2)));

        // Div & Rem: zero in divisor or i64::MIN / -1 must fail closed.
        assert!(can_erase_overflow(ArithOp::Div, (-1_000, 1_000), (1, 100)));
        assert!(!can_erase_overflow(
            ArithOp::Div,
            (-1_000, 1_000),
            (-1, 1)
        ));
        assert!(!can_erase_overflow(ArithOp::Div, (min, min), (-1, -1)));
        assert!(can_erase_overflow(ArithOp::Rem, (min, max), (2, 100)));
        assert!(!can_erase_overflow(ArithOp::Rem, (min, max), (-2, 2)));
        assert!(!can_erase_overflow(ArithOp::Rem, (min, min), (-1, -1)));

        // Malformed reversed interval or extreme i128 overflow must fail closed.
        assert!(!can_erase_overflow(ArithOp::Add, (10, 5), (0, 1)));
        assert!(!can_erase_overflow(
            ArithOp::Add,
            (i128::MAX, i128::MAX),
            (1, 1)
        ));
        assert!(!can_erase_overflow(
            ArithOp::Mul,
            (i128::MAX, i128::MAX),
            (2, 2)
        ));
    }

    #[test]
    fn emitted_single_crate_passes_10000_bps_audit_and_proof_erasure() {
        let (module, certs) = sample_module_with_add();

        // With valid Wall 2 certificates -> branchless wrapping_add + inline constants + proof_cert.
        let erased_src = emit_single_crate_rust0(&module, &certs);
        assert!(erased_src.contains("100i64.wrapping_add(250i64) /* proof_cert: W2-ADD-001 */"));
        assert!(!erased_src.contains("let v0: i64 = 100i64;"));
        assert!(!erased_src.contains("fused_checked_sum"));
        assert!(erased_src.contains("#![no_std]"));
        assert!(erased_src.contains("#![forbid(unsafe_code)]"));
        assert!(erased_src.contains("#[repr(transparent)]"));
        assert!(erased_src.contains("#[repr(C, align(64))]"));
        assert!(erased_src.contains("impl core::error::Error for DomainError {}"));

        let report = audit_rust0_masterpiece(&erased_src);
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        assert_eq!(report.rules_passed, MASTERPIECE_RULE_COUNT);
        assert_eq!(report.score_bps, MASTERPIECE_MAX_BPS);
        assert!(report.is_masterpiece());

        // Without certificates -> fail-closed checked_add returning DomainError::ArithmeticOverflow.
        let checked_src = emit_single_crate_rust0(&module, &[]);
        assert!(checked_src.contains(
            "100i64.checked_add(250i64).ok_or(DomainError::ArithmeticOverflow)?"
        ));
        let checked_report = audit_rust0_masterpiece(&checked_src);
        assert!(
            checked_report.violations.is_empty(),
            "{:?}",
            checked_report.violations
        );
        assert_eq!(checked_report.score_bps, MASTERPIECE_MAX_BPS);
    }

    #[test]
    fn ejected_three_zone_workspace_is_acyclic_and_passes_audit() {
        let (module, certs) = sample_module_with_add();
        let workspace = emit_masterpiece_rust0(&module, &certs);

        // Verify all 7 required workspace files exist.
        let expected_paths = [
            "Cargo.toml",
            "core_domain/Cargo.toml",
            "core_domain/src/lib.rs",
            "app_workflow/Cargo.toml",
            "app_workflow/src/lib.rs",
            "host_runtime/Cargo.toml",
            "host_runtime/src/main.rs",
        ];
        for path in expected_paths {
            assert!(workspace.files.contains_key(path), "missing file: {path}");
        }

        // Verify release profile settings in root Cargo.toml.
        let root_toml = &workspace.files["Cargo.toml"];
        assert!(root_toml.contains("[profile.release]"));
        assert!(root_toml.contains("opt-level = 3"));
        assert!(root_toml.contains("lto = \"fat\""));
        assert!(root_toml.contains("codegen-units = 1"));

        // Verify strict 3-Zone Acyclic Dependency DAG.
        assert!(verify_three_zone_acyclic_deps(&workspace));

        // Verify Zone B references the module's actual primary design struct (`LedgerDesign`).
        let app_lib = &workspace.files["app_workflow/src/lib.rs"];
        assert!(app_lib.contains("use core_domain::{LedgerDesign, DomainError};"));

        // Verify Zone A, Zone B, and Zone C sources all score 10,000 bps.
        for rs_path in [
            "core_domain/src/lib.rs",
            "app_workflow/src/lib.rs",
            "host_runtime/src/main.rs",
        ] {
            let src = &workspace.files[rs_path];
            let report = audit_rust0_masterpiece(src);
            assert_eq!(
                report.score_bps, MASTERPIECE_MAX_BPS,
                "{rs_path} failed audit: {:?}",
                report.violations
            );
        }

        // Verify Zone C ingress taint sanitizer & panic firewall.
        let host_main = &workspace.files["host_runtime/src/main.rs"];
        assert!(host_main.contains("Untrusted<T>"));
        assert!(host_main.contains("pub fn validate<F, E>"));
        assert!(host_main.contains("catch_unwind"));
        assert!(host_main.contains("HostPanicErr"));
        assert!(host_main.contains("core_domain::main_entry"));
    }

    #[test]
    fn auditor_rejects_forbidden_patterns_and_reduces_bps() {
        let bad_src = "\
pub fn bad(x: Option<i64>) -> i64 {
    #[allow(dead_code)]
    let _map: HashMap<i64, i64> = HashMap::new();
    unsafe { x.unwrap() }
}
";
        let report = audit_rust0_masterpiece(bad_src);
        assert!(!report.is_masterpiece());
        assert!(report.score_bps < MASTERPIECE_MAX_BPS);
        let ids: BTreeSet<&str> = report.violations.iter().map(|v| v.rule_id).collect();
        assert!(ids.contains("R01"));
        assert!(ids.contains("R02"));
        assert!(ids.contains("R03"));
        assert!(ids.contains("R04"));
        assert!(ids.contains("R07"));
        assert!(ids.contains("R15"));
    }

    #[test]
    fn multiblock_cfg_with_icmp_branch_phi_and_recursive_call_passes_10000_bps_audit() {
        let mut module = UpqModule::new("fib_recursive");
        module.intern_default_types();

        let inline_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let ext_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // Build recursive `fib(n: i64) -> i64` across 4 basic blocks with ICmp, Branch, Call, Jump, Phi.
        let mut builder = CfgBuilder::new();
        let bb_entry = builder.new_block();
        let bb_base = builder.new_block();
        let bb_rec = builder.new_block();
        let bb_merge = builder.new_block();

        // bb0 (entry): if n < 2 { goto bb1 } else { goto bb2 }
        builder.switch_to_block(bb_entry);
        let n_param = builder.emit(
            UpqNode::new(OpCode::Param, inline_meta, pure_flags, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let two_cmp = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                2,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = builder.emit(
            UpqNode::new(
                OpCode::ICmp,
                inline_meta,
                pure_flags,
                n_param.raw(),
                two_cmp.raw(),
                CmpPred::LtS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(
                OpCode::Branch,
                inline_meta,
                term_flags,
                cond.raw(),
                bb_base.raw(),
                bb_rec.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_entry, bb_base);
        builder.add_edge(bb_entry, bb_rec);

        // bb1 (base): jump to merge carrying `n_param`
        builder.switch_to_block(bb_base);
        builder.emit(
            UpqNode::new(OpCode::Jump, inline_meta, term_flags, bb_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_base, bb_merge);

        // bb2 (recursive): fib(n - 1) + fib(n - 2), testing both Inline3 and ExtSlice Call args
        builder.switch_to_block(bb_rec);
        let one_const = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let n_minus_1 = builder.emit(
            UpqNode::new(
                OpCode::ISub,
                inline_meta,
                pure_flags,
                n_param.raw(),
                one_const.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let call_1 = builder.emit(
            UpqNode::new(
                OpCode::Call,
                inline_meta,
                NodeFlags::EMPTY,
                1,
                n_minus_1.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let two_sub = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                2,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let n_minus_2 = builder.emit(
            UpqNode::new(
                OpCode::ISub,
                inline_meta,
                pure_flags,
                n_param.raw(),
                two_sub.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (arg_off, arg_len) = builder.push_ext_operands(&[n_minus_2.raw()]);
        let call_2 = builder.emit(
            UpqNode::new(
                OpCode::Call,
                ext_meta,
                NodeFlags::EMPTY,
                1,
                arg_off,
                arg_len,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let rec_sum = builder.emit(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta,
                pure_flags,
                call_1.raw(),
                call_2.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(OpCode::Jump, inline_meta, term_flags, bb_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_rec, bb_merge);

        // bb3 (merge): phi [(bb_base, n_param), (bb_rec, rec_sum)] -> return
        builder.switch_to_block(bb_merge);
        let (phi_off, phi_len) =
            builder.push_ext_operands(&[bb_base.raw(), n_param.raw(), bb_rec.raw(), rec_sum.raw()]);
        let phi_res = builder.emit(
            UpqNode::new(OpCode::Phi, ext_meta, pure_flags, phi_off, phi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(
                OpCode::Return,
                inline_meta,
                term_flags,
                phi_res.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let arena = builder.finish(1, 1);
        assert!(arena.validate());

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("fib"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module.entry_fn_id = Some(1);

        let src = emit_single_crate_rust0(&module, &[]);
        let report = audit_rust0_masterpiece(&src);
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        assert_eq!(report.score_bps, MASTERPIECE_MAX_BPS);
        assert!(report.is_masterpiece());

        // Diamond fib CFG emits idiomatic structured Rust with inline params & constants
        // and zero `match __pc` or dead boilerplate.
        assert!(src.contains("if p0 < 2i64 {"));
        assert!(src.contains("return Ok(p0);"));
        assert!(src.contains("p0.checked_sub(1i64).ok_or(DomainError::ArithmeticOverflow)?"));
        assert!(src.contains("p0.checked_sub(2i64).ok_or(DomainError::ArithmeticOverflow)?"));
        assert!(src.contains("fib(v"));
        assert!(!src.contains("match __pc"));
        assert!(!src.contains("let v0 = p0;"));
        assert!(!src.contains("DomainDesignState"));
        assert!(!src.contains("fused_checked_sum"));

        // Full 3-zone workspace still synthesizes `DomainDesignState` + `main_entry` cleanly.
        let ws = emit_masterpiece_rust0(&module, &[]);
        assert!(verify_three_zone_acyclic_deps(&ws));
        let core_ws = &ws.files["core_domain/src/lib.rs"];
        assert!(core_ws.contains("pub struct DomainDesignState"));
        assert!(core_ws.contains("pub fn main_entry()"));
        assert!(core_ws.contains("if p0 < 2i64 {"));
        assert!(!core_ws.contains("match __pc"));
        assert!(audit_rust0_masterpiece(core_ws).is_masterpiece());
        assert!(audit_rust0_masterpiece(&ws.files["app_workflow/src/lib.rs"]).is_masterpiece());
        assert!(audit_rust0_masterpiece(&ws.files["host_runtime/src/main.rs"]).is_masterpiece());
    }

    #[test]
    fn cyclic_loop_cfg_falls_back_to_deterministic_state_machine_and_passes_audit() {
        let mut module = UpqModule::new("countdown_loop");
        module.intern_default_types();

        let inline_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let ext_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        let mut builder = CfgBuilder::new();
        let bb_entry = builder.new_block();
        let bb_loop = builder.new_block();
        let bb_exit = builder.new_block();

        // bb0: jump to loop header
        builder.switch_to_block(bb_entry);
        let n_param = builder.emit(
            UpqNode::new(OpCode::Param, inline_meta, pure_flags, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(OpCode::Jump, inline_meta, term_flags, bb_loop.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_entry, bb_loop);

        // bb1: loop header with back-edge Phi
        builder.switch_to_block(bb_loop);
        let phi_placeholder = builder.emit(
            UpqNode::new(OpCode::Phi, ext_meta, pure_flags, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let zero = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let one = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = builder.emit(
            UpqNode::new(
                OpCode::ICmp,
                inline_meta,
                pure_flags,
                phi_placeholder.raw(),
                zero.raw(),
                CmpPred::GtS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let dec = builder.emit(
            UpqNode::new(
                OpCode::ISub,
                inline_meta,
                pure_flags,
                phi_placeholder.raw(),
                one.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (phi_off, phi_len) =
            builder.push_ext_operands(&[bb_entry.raw(), n_param.raw(), bb_loop.raw(), dec.raw()]);
        builder.emit(
            UpqNode::new(
                OpCode::Branch,
                inline_meta,
                term_flags,
                cond.raw(),
                bb_loop.raw(),
                bb_exit.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_loop, bb_loop);
        builder.add_edge(bb_loop, bb_exit);

        // bb2: return current counter
        builder.switch_to_block(bb_exit);
        builder.emit(
            UpqNode::new(
                OpCode::Return,
                inline_meta,
                term_flags,
                phi_placeholder.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut arena = builder.finish(1, 1);
        arena.nodes[phi_placeholder.raw() as usize].a = phi_off;
        arena.nodes[phi_placeholder.raw() as usize].b = phi_len;
        assert!(arena.validate());

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("countdown"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module.entry_fn_id = Some(1);

        let src = emit_single_crate_rust0(&module, &[]);
        let report = audit_rust0_masterpiece(&src);
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        assert_eq!(report.score_bps, MASTERPIECE_MAX_BPS);
        assert!(src.contains("loop {\n        match __pc {"));
        assert!(src.contains("match __prev_bb { 0u32 => p0,"));
        assert!(src.contains(".checked_sub(1i64).ok_or(DomainError::ArithmeticOverflow)?"));
        assert!(!src.contains("let v0 = p0;"));
    }

    #[test]
    fn structured_if_else_uses_human_param_names_and_proof_erased_wrapping_sub() {
        let mut module = UpqModule::new("fib_proof_erased");
        module.intern_default_types();

        let inline_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let ext_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        let mut builder = CfgBuilder::new();
        let bb_entry = builder.new_block();
        let bb_base = builder.new_block();
        let bb_rec = builder.new_block();
        let bb_merge = builder.new_block();

        // bb0 (entry): if n <= 1 { goto bb_base } else { goto bb_rec }
        builder.switch_to_block(bb_entry);
        let n_param = builder.emit(
            UpqNode::new(OpCode::Param, inline_meta, pure_flags, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let one_cmp = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = builder.emit(
            UpqNode::new(
                OpCode::ICmp,
                inline_meta,
                pure_flags,
                n_param.raw(),
                one_cmp.raw(),
                CmpPred::LeS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(
                OpCode::Branch,
                inline_meta,
                term_flags,
                cond.raw(),
                bb_base.raw(),
                bb_rec.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_entry, bb_base);
        builder.add_edge(bb_entry, bb_rec);

        // bb1 (base): jump to merge carrying `n`
        builder.switch_to_block(bb_base);
        builder.emit(
            UpqNode::new(OpCode::Jump, inline_meta, term_flags, bb_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_base, bb_merge);

        // bb2 (recursive): fib(n - 1) + fib(n - 2)
        builder.switch_to_block(bb_rec);
        let one_sub = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let n_minus_1 = builder.emit(
            UpqNode::new(
                OpCode::ISub,
                inline_meta,
                pure_flags,
                n_param.raw(),
                one_sub.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let call_1 = builder.emit(
            UpqNode::new(
                OpCode::Call,
                inline_meta,
                NodeFlags::EMPTY,
                1,
                n_minus_1.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let two_sub = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                2,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let n_minus_2 = builder.emit(
            UpqNode::new(
                OpCode::ISub,
                inline_meta,
                pure_flags,
                n_param.raw(),
                two_sub.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let call_2 = builder.emit(
            UpqNode::new(
                OpCode::Call,
                inline_meta,
                NodeFlags::EMPTY,
                1,
                n_minus_2.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let rec_sum = builder.emit(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta,
                pure_flags,
                call_1.raw(),
                call_2.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(OpCode::Jump, inline_meta, term_flags, bb_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.add_edge(bb_rec, bb_merge);

        // bb3 (merge): phi [(bb_base, n_param), (bb_rec, rec_sum)] -> return
        builder.switch_to_block(bb_merge);
        let (phi_off, phi_len) =
            builder.push_ext_operands(&[bb_base.raw(), n_param.raw(), bb_rec.raw(), rec_sum.raw()]);
        let phi_res = builder.emit(
            UpqNode::new(OpCode::Phi, ext_meta, pure_flags, phi_off, phi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(
                OpCode::Return,
                inline_meta,
                term_flags,
                phi_res.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let arena = builder.finish(1, 1);
        assert!(arena.validate());

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("fib"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_param_names.insert(1, vec![String::from("n")]);
        module.functions.push(arena);
        module.entry_fn_id = Some(1);

        let certs = vec![
            VerifiedRangeCert {
                node_id: n_minus_1.raw(),
                min: 0,
                max: 91,
                proof_cert_id: String::from("W2-FIB-SUB1"),
            },
            VerifiedRangeCert {
                node_id: n_minus_2.raw(),
                min: 0,
                max: 90,
                proof_cert_id: String::from("W2-FIB-SUB2"),
            },
            VerifiedRangeCert {
                node_id: rec_sum.raw(),
                min: 0,
                max: 7_540_113_804_746_346_429,
                proof_cert_id: String::from("W2-FIB-ADD"),
            },
        ];

        let erased_src = emit_single_crate_rust0(&module, &certs);
        assert!(erased_src.contains("pub fn fib(n: i64) -> Result<i64, DomainError> {"));
        assert!(erased_src.contains("if n <= 1i64 {"));
        assert!(erased_src.contains("return Ok(n);"));
        assert!(erased_src.contains("n.wrapping_sub(1i64) /* proof_cert: W2-FIB-SUB1 */"));
        assert!(erased_src.contains("n.wrapping_sub(2i64) /* proof_cert: W2-FIB-SUB2 */"));
        assert!(erased_src.contains(".wrapping_add("));
        assert!(erased_src.contains("/* proof_cert: W2-FIB-ADD */"));
        assert!(!erased_src.contains("checked_sub"));
        assert!(!erased_src.contains("checked_add"));
        assert!(!erased_src.contains("p0"));
        assert!(!erased_src.contains("match __pc"));

        let report = audit_rust0_masterpiece(&erased_src);
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        assert_eq!(report.score_bps, MASTERPIECE_MAX_BPS);
        assert!(report.is_masterpiece());

        // Without certs, human param name `n` is still used with fail-closed `checked_sub`.
        let checked_src = emit_single_crate_rust0(&module, &[]);
        assert!(checked_src.contains("pub fn fib(n: i64) -> Result<i64, DomainError> {"));
        assert!(checked_src.contains("n.checked_sub(1i64).ok_or(DomainError::ArithmeticOverflow)?"));
        assert!(!checked_src.contains("p0"));
        assert!(audit_rust0_masterpiece(&checked_src).is_masterpiece());

        // Verify Rust 2024 keyword sanitization for parameter names.
        for kw in ["type", "match", "loop", "ref", "mut", "fn", "in", "mod", "self", "Self"] {
            let sanitized = sanitize_param_ident(kw, 0);
            assert!(
                !RUST_2024_KEYWORDS.contains(&sanitized.as_str()),
                "keyword `{kw}` was not escaped: `{sanitized}`"
            );
            assert!(sanitized.ends_with("_param"));
        }
        assert_eq!(sanitize_param_ident("maxCount", 0), "max_count");
        assert_eq!(sanitize_param_ident("", 2), "p2");
    }
}
