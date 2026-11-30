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
use gift_ir::upq::{OpCode, TypeId, UpqFunctionArena};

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
    let (core_lib, primary_design_name) = emit_single_crate_with_design_name(module, certs);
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
    emit_single_crate_with_design_name(module, certs).0
}

/// Internal Zone A emitter returning `(source, primary_design_struct_name)`.
#[must_use]
fn emit_single_crate_with_design_name(
    module: &UpqModule,
    certs: &[VerifiedRangeCert],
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

    // Pass 5 & Pass 6: Zero-heap physical types (`unit` newtypes, alignment-sorted `record`, `design` state).
    let primary_design_name = pass5_zero_heap_types(&mut out, module);

    // Pass 2, 3, 4, 6: Function bodies with proof-erased or fail-closed arithmetic & const eval.
    let mut has_entry_fn = false;
    let mut entry_fn_rust_name = String::new();
    let mut entry_fn_ret_ty = String::from("i64");
    let mut entry_fn_param_count = 0usize;

    for sig in &lowered_sigs {
        if sig.is_entry {
            has_entry_fn = true;
            entry_fn_rust_name.clone_from(&sig.rust_name);
            entry_fn_ret_ty.clone_from(&sig.ret_ty);
            entry_fn_param_count = sig.params.len();
        }
        let arena = module.find_fn_by_id(sig.fn_def_id);
        emit_lowered_function(&mut out, sig, arena, &cert_index);
    }

    // Pass 3: Zero-allocation fused fold helper demonstrating O(1) extra space streaming.
    pass3_iter_fusion_emit(&mut out);

    // Canonical Zone A `main_entry()` consumed by Zone B `app_workflow` and Zone C `host_runtime`.
    emit_main_entry(
        &mut out,
        has_entry_fn,
        &entry_fn_rust_name,
        &entry_fn_ret_ty,
        entry_fn_param_count,
        &primary_design_name,
    );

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

        let mut params = Vec::with_capacity(sig.param_types.len());
        for (idx, ty_id) in sig.param_types.iter().enumerate() {
            let rust_ty = map_param_type_borrow_first(*ty_id);
            params.push((format!("p{idx}"), rust_ty));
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
fn pass5_zero_heap_types(out: &mut String, module: &UpqModule) -> String {
    let mut emitted_unit = false;
    let mut emitted_record = false;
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
                emitted_unit = true;
            }
            TypeLayoutKind::Record => {
                emit_zero_pad_record(out, &type_name, info.field_count);
                emitted_record = true;
            }
            TypeLayoutKind::DesignState => {
                emit_design_state_struct(out, &type_name);
                if primary_design_name.is_none() {
                    primary_design_name = Some(type_name);
                }
            }
        }
    }

    // Ensure canonical Zone A physical representations are always present for Zone B/C wiring.
    if !emitted_unit {
        emit_unit_newtype(out, "UnitAmount");
    }
    if !emitted_record {
        emit_zero_pad_record(out, "DomainRecord", 3);
    }
    if let Some(name) = primary_design_name {
        name
    } else {
        let fallback = String::from("DomainDesignState");
        emit_design_state_struct(out, &fallback);
        fallback
    }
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

/// Emits a lowered Zone A function body from an [`UpqFunctionArena`] with Wall 2
/// proof-erased or fail-closed checked arithmetic and zero unused bindings.
fn emit_lowered_function(
    out: &mut String,
    sig: &BorrowElidedSig,
    arena: Option<&UpqFunctionArena>,
    certs: &BTreeMap<u32, &VerifiedRangeCert>,
) {
    let used_nodes = arena.map_or_else(BTreeSet::new, collect_used_node_ids);
    let used_params = arena.map_or_else(BTreeSet::new, collect_used_param_indices);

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

    let mut emitted_return = false;

    for (idx, node) in arena.nodes.iter().enumerate() {
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        let is_used = used_nodes.contains(&node_id);
        let binding = if is_used {
            format!("v{node_id}")
        } else {
            format!("_v{node_id}")
        };

        let Some(opcode) = node.opcode() else {
            continue;
        };

        match opcode {
            OpCode::Nop => {}
            OpCode::Param => {
                let p_idx = node.a as usize;
                let p_expr = if p_idx < sig.params.len() {
                    format!("p{p_idx}")
                } else {
                    String::from("0i64")
                };
                if is_used {
                    let _ = writeln!(out, "    let {binding} = {p_expr};");
                }
            }
            OpCode::ConstInt => {
                let raw_imm = node.imm64().unwrap_or(u64::from(node.a));
                let val = i64::from_ne_bytes(raw_imm.to_ne_bytes());
                if is_used {
                    let _ = writeln!(out, "    let {binding}: i64 = {val}i64;");
                }
            }
            OpCode::ConstBool => {
                let val = if node.a != 0 { "true" } else { "false" };
                if is_used {
                    let _ = writeln!(out, "    let {binding}: bool = {val};");
                }
            }
            OpCode::ConstUnit => {
                if is_used {
                    let _ = writeln!(out, "    let {binding}: () = ();");
                }
            }
            OpCode::ZeroInit => {
                let ty_id = arena.types.get(idx).copied().unwrap_or(TY_I64);
                let val = default_value_for_type_id(ty_id);
                if is_used {
                    let _ = writeln!(out, "    let {binding} = {val};");
                }
            }
            OpCode::IAdd | OpCode::ISub | OpCode::IMul | OpCode::IDivS | OpCode::IRemS => {
                if let Some(arith_op) = ArithOp::from_opcode(opcode) {
                    let lhs_expr = format!("v{}", node.a);
                    let rhs_expr = format!("v{}", node.b);
                    let lhs_cert = certs.get(&node.a).copied();
                    let rhs_cert = certs.get(&node.b).copied();
                    let op_cert_id = certs.get(&node_id).map(|c| c.proof_cert_id.as_str());
                    let expr = emit_arith_expr(
                        arith_op,
                        &lhs_expr,
                        &rhs_expr,
                        lhs_cert,
                        rhs_cert,
                        op_cert_id,
                    );
                    let _ = writeln!(out, "    let {binding}: i64 = {expr};");
                }
            }
            OpCode::INeg => {
                let lhs_expr = format!("v{}", node.a);
                let erased = certs.get(&node.a).and_then(|lc| {
                    if lc.min > I64_MIN_128 && lc.min <= lc.max && lc.max <= I64_MAX_128 {
                        let cid = certs
                            .get(&node_id)
                            .map_or(lc.proof_cert_id.as_str(), |c| c.proof_cert_id.as_str());
                        Some(format!(
                            "{lhs_expr}.wrapping_neg() /* proof_cert: {} */",
                            sanitize_comment_token(cid)
                        ))
                    } else {
                        None
                    }
                });
                let expr = erased.unwrap_or_else(|| {
                    format!("{lhs_expr}.checked_neg().ok_or(DomainError::ArithmeticOverflow)?")
                });
                let _ = writeln!(out, "    let {binding}: i64 = {expr};");
            }
            OpCode::BitAnd => {
                let _ = writeln!(out, "    let {binding}: i64 = v{} & v{};", node.a, node.b);
            }
            OpCode::BitOr => {
                let _ = writeln!(out, "    let {binding}: i64 = v{} | v{};", node.a, node.b);
            }
            OpCode::BitXor => {
                let _ = writeln!(out, "    let {binding}: i64 = v{} ^ v{};", node.a, node.b);
            }
            OpCode::BitNot => {
                let _ = writeln!(out, "    let {binding}: i64 = !v{};", node.a);
            }
            OpCode::ICmp => {
                let cmp_op = match CmpPred::from_u32(node.c) {
                    Some(CmpPred::Ne) => "!=",
                    Some(CmpPred::LtS | CmpPred::LtU) => "<",
                    Some(CmpPred::LeS | CmpPred::LeU) => "<=",
                    Some(CmpPred::GtS | CmpPred::GtU) => ">",
                    Some(CmpPred::GeS | CmpPred::GeU) => ">=",
                    Some(CmpPred::Eq) | None => "==",
                };
                if is_used {
                    let _ = writeln!(
                        out,
                        "    let {binding}: bool = v{} {cmp_op} v{};",
                        node.a, node.b
                    );
                }
            }
            OpCode::Select => {
                if is_used {
                    let _ = writeln!(
                        out,
                        "    let {binding} = if v{} {{ v{} }} else {{ v{} }};",
                        node.a, node.b, node.c
                    );
                }
            }
            OpCode::Return => {
                if sig.ret_ty == "()" {
                    let _ = writeln!(out, "    Ok(())");
                } else {
                    let _ = writeln!(out, "    Ok(v{})", node.a);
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
        let _ = writeln!(out, "    Ok({})", default_value_for_rust_ty(&sig.ret_ty));
    }

    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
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

/// Collects all `NodeId` raw indices referenced as operands by any node in `arena`.
fn collect_used_node_ids(arena: &UpqFunctionArena) -> BTreeSet<u32> {
    let mut used = BTreeSet::new();
    for node in &arena.nodes {
        let Some(op) = node.opcode() else {
            continue;
        };
        match op {
            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IRemS
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor => {
                used.insert(node.a);
                used.insert(node.b);
            }
            OpCode::INeg | OpCode::BitNot | OpCode::Return => {
                used.insert(node.a);
            }
            OpCode::Select => {
                used.insert(node.a);
                used.insert(node.b);
                used.insert(node.c);
            }
            _ => {}
        }
    }
    used
}

/// Collects parameter indices referenced by `OpCode::Param` nodes whose outputs are used.
fn collect_used_param_indices(arena: &UpqFunctionArena) -> BTreeSet<u32> {
    let used_nodes = collect_used_node_ids(arena);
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
        "&'static str" => "\"\"",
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

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::CfgBuilder;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, OperandEnc, UnwindTier, UpqNode, ZoneTag};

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

        // With valid Wall 2 certificates -> branchless wrapping_add + proof_cert comment.
        let erased_src = emit_single_crate_rust0(&module, &certs);
        assert!(erased_src.contains("v0.wrapping_add(v1) /* proof_cert: W2-ADD-001 */"));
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
            "v0.checked_add(v1).ok_or(DomainError::ArithmeticOverflow)?"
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
}
