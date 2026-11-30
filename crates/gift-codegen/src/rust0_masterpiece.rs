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

/// Checks whether a closed `i128` interval `[lo, hi]` lies wholly within `[i64::MIN, i64::MAX]`.
#[must_use]
const fn interval_fits_i64(lo: i128, hi: i128) -> bool {
    lo <= hi && lo >= I64_MIN_128 && hi <= I64_MAX_128
}

/// Sound, fail-closed `i128` interval arithmetic check for Wall 2 overflow erasure.
#[must_use]
pub fn can_erase_overflow(op: ArithOp, lhs: (i128, i128), rhs: (i128, i128)) -> bool {
    if lhs.0 > lhs.1 || rhs.0 > rhs.1 {
        return false;
    }
    let bounds = || -> Option<(i128, i128)> {
        match op {
            ArithOp::Add => Some((lhs.0.checked_add(rhs.0)?, lhs.1.checked_add(rhs.1)?)),
            ArithOp::Sub => Some((lhs.0.checked_sub(rhs.1)?, lhs.1.checked_sub(rhs.0)?)),
            ArithOp::Mul => {
                let p = [
                    lhs.0.checked_mul(rhs.0)?,
                    lhs.0.checked_mul(rhs.1)?,
                    lhs.1.checked_mul(rhs.0)?,
                    lhs.1.checked_mul(rhs.1)?,
                ];
                Some((*p.iter().min()?, *p.iter().max()?))
            }
            ArithOp::Div => {
                if (rhs.0 <= 0 && rhs.1 >= 0)
                    || (lhs.0 <= I64_MIN_128 && rhs.0 <= -1 && rhs.1 >= -1)
                {
                    return None;
                }
                let q = [
                    lhs.0.checked_div(rhs.0)?,
                    lhs.0.checked_div(rhs.1)?,
                    lhs.1.checked_div(rhs.0)?,
                    lhs.1.checked_div(rhs.1)?,
                ];
                Some((*q.iter().min()?, *q.iter().max()?))
            }
            ArithOp::Rem => {
                if (rhs.0 <= 0 && rhs.1 >= 0)
                    || (lhs.0 <= I64_MIN_128 && rhs.0 <= -1 && rhs.1 >= -1)
                {
                    return None;
                }
                let bound = rhs
                    .0
                    .checked_abs()?
                    .max(rhs.1.checked_abs()?)
                    .checked_sub(1)?;
                Some((bound.checked_neg()?, bound))
            }
        }
    };
    bounds().is_some_and(|(lo, hi)| interval_fits_i64(lo, hi))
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
        return format_wrapping_arith(
            op,
            lhs_expr,
            rhs_expr,
            op_cert_id.unwrap_or(lc.proof_cert_id.as_str()),
        );
    }
    format!(
        "{lhs_expr}.{}({rhs_expr}).ok_or(DomainError::ArithmeticOverflow)?",
        op.checked_method()
    )
}

#[must_use]
fn format_wrapping_arith(op: ArithOp, lhs_expr: &str, rhs_expr: &str, cert_id: &str) -> String {
    let clean_id = sanitize_comment_token(cert_id);
    format!(
        "{lhs_expr}.{}({rhs_expr}) /* proof_cert: {clean_id} */",
        op.wrapping_method()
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
    UnitNewtype,
    Record,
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
/// compilable 3-Zone Acyclic Rust 2024 Workspace.
#[must_use]
pub fn emit_masterpiece_rust0(
    module: &UpqModule,
    certs: &[VerifiedRangeCert],
) -> EjectedWorkspace {
    let (core_lib, primary_design_name) = emit_single_crate_with_design_name(module, certs, true);
    let _core_audit = audit_rust0_masterpiece(&core_lib);
    let app_lib = emit_zone_b_app_workflow(module, &primary_design_name);
    let host_main = emit_zone_c_host_runtime(module);
    pass9_crate_emitter(core_lib, app_lib, host_main)
}

/// Emits a standalone, `#![no_std]` + `#![forbid(unsafe_code)]` Rust 2024 Zone A
/// library crate source passing all 16 rules (`10,000 bps`) of [`audit_rust0_masterpiece`].
#[must_use]
pub fn emit_single_crate_rust0(module: &UpqModule, certs: &[VerifiedRangeCert]) -> String {
    emit_single_crate_with_design_name(module, certs, false).0
}

#[must_use]
fn module_display_name(module: &UpqModule) -> &str {
    let trimmed = module.name.trim();
    if trimmed.is_empty() {
        "gift_domain"
    } else {
        trimmed
    }
}

/// Internal Zone A emitter returning `(source, primary_design_struct_name)`.
#[must_use]
fn emit_single_crate_with_design_name(
    module: &UpqModule,
    certs: &[VerifiedRangeCert],
    for_workspace: bool,
) -> (String, String) {
    let mut out = String::with_capacity(8192);
    let mod_display = module_display_name(module);
    let lowered_sigs = pass1_borrow_elision(module);
    let cert_index: BTreeMap<u32, &VerifiedRangeCert> =
        certs.iter().map(|c| (c.node_id, c)).collect();

    let _ = writeln!(
        out,
        "#![no_std]\n#![forbid(unsafe_code)]\n//! Zone A Rust-0 Masterpiece domain core generated for `{mod_display}`.\n"
    );

    pass7_error_ergonomics(&mut out);
    let primary_design_opt = pass5_zero_heap_types(&mut out, module, for_workspace);

    let mut has_entry_fn = false;
    let mut entry_fn_rust_name = String::new();
    let mut entry_fn_ret_ty = String::from("i64");
    let mut entry_fn_param_count = 0usize;

    let fn_map: BTreeMap<u64, &BorrowElidedSig> =
        lowered_sigs.iter().map(|s| (s.fn_def_id, s)).collect();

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

    if for_workspace {
        pass3_iter_fusion_emit(&mut out);
    }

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
/// Rust 2024 signatures (`TY_STR` -> `&str`, real human parameter names).
fn pass1_borrow_elision(module: &UpqModule) -> Vec<BorrowElidedSig> {
    let mut used_names: BTreeSet<String> =
        BTreeSet::from([String::from("main_entry"), String::from("fused_checked_sum")]);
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

        let mut used_param_names = BTreeSet::from([rust_name.clone()]);
        let mut params = Vec::with_capacity(sig.param_types.len());
        for (idx, ty_id) in sig.param_types.iter().enumerate() {
            let rust_ty = String::from(map_rust_type(*ty_id, false));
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

        result.push(BorrowElidedSig {
            fn_def_id: sig.fn_def_id,
            rust_name,
            params,
            ret_ty: String::from(map_rust_type(sig.ret_type, true)),
            is_entry: module.entry_fn_id == Some(sig.fn_def_id) || sig.name == "main",
            is_const_candidate: pass6_is_const_fn_candidate(
                sig,
                module.find_fn_by_id(sig.fn_def_id),
            ),
        });
    }
    result
}

/// Pass 3 (`p1_rust0_iter_fusion_emit`): emits a zero-heap, single-pass streaming fold helper.
fn pass3_iter_fusion_emit(out: &mut String) {
    out.push_str(
        r#"/// Single-pass zero-allocation streaming accumulator over a borrowed slice.
#[inline]
#[must_use = "domain result must be handled"]
pub fn fused_checked_sum(values: &[i64]) -> Result<i64, DomainError> {
    values.iter().copied().try_fold(0i64, |acc, item| {
        acc.checked_add(item).ok_or(DomainError::ArithmeticOverflow)
    })
}

"#,
    );
}

/// Pass 5 (`p1_rust0_zero_heap_types`): emits zero-heap physical types (`unit`, `record`, `design`).
fn pass5_zero_heap_types(
    out: &mut String,
    module: &UpqModule,
    require_design_state: bool,
) -> Option<String> {
    let mut primary_design_name: Option<String> = None;
    let mut used_type_names = BTreeSet::from([String::from("DomainError")]);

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
            TypeLayoutKind::UnitNewtype => emit_unit_newtype(out, &type_name),
            TypeLayoutKind::Record => emit_zero_pad_record(out, &type_name, info.field_count),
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

#[must_use]
fn classify_type_layout(info: &IrTypeInfo) -> TypeLayoutKind {
    let lower = info.name.to_ascii_lowercase();
    if lower.contains("design") || lower.contains("state") || info.align_bytes >= 64 {
        TypeLayoutKind::DesignState
    } else if info.field_count <= 1 && info.size_bytes <= 8 {
        TypeLayoutKind::UnitNewtype
    } else {
        TypeLayoutKind::Record
    }
}

fn emit_unit_newtype(out: &mut String, name: &str) {
    let _ = write!(
        out,
        r#"/// Zero-overhead `#[repr(transparent)]` dimensional unit newtype.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct {name}(pub i64);

impl {name} {{
    /// Constructs a new `{name}` in constant time.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub const fn new(raw: i64) -> Self {{
        Self(raw)
    }}

    /// Returns the underlying `i64` scalar.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub const fn raw(self) -> i64 {{
        self.0
    }}
}}

impl Default for {name} {{
    #[inline]
    fn default() -> Self {{
        Self::new(0)
    }}
}}

"#
    );
}

fn emit_zero_pad_record(out: &mut String, name: &str, field_count: u32) {
    let count = field_count.clamp(2, 6);
    let mut fields: Vec<PlannedField> = (0..count)
        .map(|idx| {
            let (prefix, rust_ty, align) = match idx % 4 {
                0 => ("field_i64", "i64", 8),
                1 => ("field_u32", "u32", 4),
                2 => ("field_u16", "u16", 2),
                _ => ("field_u8", "u8", 1),
            };
            PlannedField {
                name: format!("{prefix}_{idx}"),
                rust_ty,
                align,
                default_expr: "0",
            }
        })
        .collect();
    fields.sort_by(|a, b| b.align.cmp(&a.align).then_with(|| a.name.cmp(&b.name)));

    let _ = writeln!(
        out,
        r#"/// Zero-padding `#[repr(C)]` value record with natural-alignment descending fields.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct {name} {{"#
    );
    for f in &fields {
        let _ = writeln!(
            out,
            "    /// Alignment: {} bytes.\n    pub {}: {},",
            f.align, f.name, f.rust_ty
        );
    }
    let _ = writeln!(
        out,
        r#"}}

impl {name} {{
    /// Constructs a zero-initialized `{name}`.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub const fn new() -> Self {{
        Self {{"#
    );
    for f in &fields {
        let _ = writeln!(out, "            {}: {},", f.name, f.default_expr);
    }
    let _ = write!(
        out,
        r#"        }}
    }}
}}

impl Default for {name} {{
    #[inline]
    fn default() -> Self {{
        Self::new()
    }}
}}

"#
    );
}

fn emit_design_state_struct(out: &mut String, name: &str) {
    let _ = write!(
        out,
        r#"/// Cache-line-aligned `#[repr(C, align(64))]` Zone A `design` state root.
#[repr(C, align(64))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct {name} {{
    /// Monotonic state epoch counter.
    pub epoch: u64,
    /// Primary signed accumulator.
    pub accumulator: i64,
}}

impl {name} {{
    /// Creates a fresh zero-initialized `{name}`.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub const fn new() -> Self {{
        Self {{
            epoch: 0,
            accumulator: 0,
        }}
    }}

    /// Advances the state in place without heap allocation.
    #[inline(always)]
    #[must_use = "domain result must be handled"]
    pub fn step_in_place(&mut self, delta: i64) -> Result<i64, DomainError> {{
        let next = self.accumulator.checked_add(delta).ok_or(DomainError::ArithmeticOverflow)?;
        self.accumulator = next;
        self.epoch = self.epoch.wrapping_add(1);
        Ok(next)
    }}
}}

impl Default for {name} {{
    #[inline]
    fn default() -> Self {{
        Self::new()
    }}
}}

"#
    );
}

/// Pass 6 (`p1_rust0_const_eval_emit`): conservatively checks whether a function can be `const fn`.
fn pass6_is_const_fn_candidate(sig: &IrFnSig, arena: Option<&UpqFunctionArena>) -> bool {
    if !sig.declared_effects.is_empty() {
        return false;
    }
    let Some(arena) = arena else {
        return false;
    };
    arena.block_spans.len() <= 1
        && arena.nodes.iter().all(|node| {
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

/// Pass 7 (`p1_rust0_error_ergonomics`): emits `#![no_std]` `#[repr(u8)]` `DomainError`.
fn pass7_error_ergonomics(out: &mut String) {
    out.push_str(
        r#"/// Compact `#![no_std]` domain error enum (`#[repr(u8)]`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum DomainError {
    /// Checked signed integer arithmetic overflow.
    ArithmeticOverflow = 0,
    /// Checked integer division or remainder by zero.
    DivisionByZero = 1,
    /// Ingress validation or domain precondition failure.
    InvalidInput = 2,
    /// Runtime contract or trap boundary violation.
    ContractViolation = 3,
}

impl DomainError {
"#,
    );
    let ctors = [
        ("arithmetic overflow", "overflow", "ArithmeticOverflow"),
        ("division by zero", "division_by_zero", "DivisionByZero"),
        ("invalid input", "invalid_input", "InvalidInput"),
        ("contract violation", "contract_violation", "ContractViolation"),
    ];
    for (idx, (doc, fn_name, variant)) in ctors.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let _ = write!(
            out,
            r#"    /// Cold constructor for {doc}.
    #[cold]
    #[must_use = "domain result must be handled"]
    pub const fn {fn_name}() -> Self {{
        Self::{variant}
    }}
"#
        );
    }
    out.push_str(
        r#"}

impl core::fmt::Display for DomainError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ArithmeticOverflow => f.write_str("arithmetic overflow"),
            Self::DivisionByZero => f.write_str("division by zero"),
            Self::InvalidInput => f.write_str("invalid domain input"),
            Self::ContractViolation => f.write_str("contract violation"),
        }
    }
}

impl core::error::Error for DomainError {}

"#,
    );
}

/// Pass 9 (`p1_rust0_crate_emitter`): packages the deterministic 3-Zone Acyclic Workspace.
#[must_use]
fn pass9_crate_emitter(core_lib: String, app_lib: String, host_main: String) -> EjectedWorkspace {
    let pkg = |name: &str, deps: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{deps}"
        )
    };
    let mut files = BTreeMap::new();
    files.insert(
        String::from("Cargo.toml"),
        String::from(
            r#"[workspace]
resolver = "3"
members = ["core_domain", "app_workflow", "host_runtime"]

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
"#,
        ),
    );
    files.insert(String::from("core_domain/Cargo.toml"), pkg("core_domain", ""));
    files.insert(String::from("core_domain/src/lib.rs"), core_lib);
    files.insert(
        String::from("app_workflow/Cargo.toml"),
        pkg("app_workflow", "core_domain = { path = \"../core_domain\" }\n"),
    );
    files.insert(String::from("app_workflow/src/lib.rs"), app_lib);
    files.insert(
        String::from("host_runtime/Cargo.toml"),
        pkg(
            "host_runtime",
            "core_domain = { path = \"../core_domain\" }\napp_workflow = { path = \"../app_workflow\" }\n",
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

/// Emits a lowered Zone A function body with Wall 2 proof-erased or fail-closed arithmetic,
/// structured control-flow reconstruction, and deterministic CFG state-machine fallback.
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
        let prefix = if used_params.contains(&u32::try_from(idx).unwrap_or(u32::MAX)) {
            ""
        } else {
            "_"
        };
        let _ = write!(params_str, "{prefix}{pname}: {pty}");
    }

    let const_kw = if sig.is_const_candidate { "const " } else { "" };
    let _ = writeln!(
        out,
        "/// Lowered Zone A function `{}`.\n#[inline]\n#[must_use = \"domain result must be handled\"]\npub {const_kw}fn {}({params_str}) -> Result<{}, DomainError> {{",
        sig.rust_name, sig.rust_name, sig.ret_ty
    );

    let Some(arena) = arena else {
        let _ = writeln!(
            out,
            "    Ok({})\n}}\n",
            default_value_for_rust_ty(&sig.ret_ty)
        );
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
    out.push_str("}\n\n");
}

// ============================================================================
// Canonical Shared Expression & Statement Lowering Helpers
// ============================================================================

/// Canonical binary/unary expression emitter shared across straight-line,
/// structured `if/else`, and fallback CFG state-machine lowering.
#[must_use]
fn emit_binop_expr(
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

        if let Some(cert) = op_cert
            && interval_fits_i64(cert.min, cert.max)
            && is_div_rem_divisor_safe(arith_op, ctx, node.b, rhs_cert)
        {
            return Some(format_wrapping_arith(
                arith_op,
                &lhs_expr,
                &rhs_expr,
                &cert.proof_cert_id,
            ));
        }

        let op_cert_id = op_cert.map(|c| c.proof_cert_id.as_str());
        let operand_interval = |id: u32, cert: Option<&VerifiedRangeCert>| {
            cert.map(|c| (c.min, c.max)).or_else(|| {
                const_int_value(ctx, id).map(|v| {
                    let v128 = i128::from(v);
                    (v128, v128)
                })
            })
        };
        if (lhs_cert.is_some() || rhs_cert.is_some())
            && let (Some(li), Some(ri)) = (
                operand_interval(node.a, lhs_cert),
                operand_interval(node.b, rhs_cert),
            )
            && can_erase_overflow(arith_op, li, ri)
        {
            let cid = op_cert_id
                .or_else(|| lhs_cert.map(|c| c.proof_cert_id.as_str()))
                .or_else(|| rhs_cert.map(|c| c.proof_cert_id.as_str()))
                .unwrap_or("cert_unnamed");
            return Some(format_wrapping_arith(arith_op, &lhs_expr, &rhs_expr, cid));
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

    match opcode {
        OpCode::INeg => {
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
            if let Some(lc) = ctx.certs.get(&node.a).copied()
                && lc.min > I64_MIN_128
                && lc.min <= lc.max
                && lc.max <= I64_MAX_128
            {
                let cid = op_cert.map_or(lc.proof_cert_id.as_str(), |c| c.proof_cert_id.as_str());
                return Some(format!(
                    "{lhs_expr}.wrapping_neg() /* proof_cert: {} */",
                    sanitize_comment_token(cid)
                ));
            }
            Some(format!(
                "{lhs_expr}.checked_neg().ok_or(DomainError::ArithmeticOverflow)?"
            ))
        }
        OpCode::BitAnd => Some(format!("{} & {}", val_expr(ctx, node.a), val_expr(ctx, node.b))),
        OpCode::BitOr => Some(format!("{} | {}", val_expr(ctx, node.a), val_expr(ctx, node.b))),
        OpCode::BitXor => Some(format!("{} ^ {}", val_expr(ctx, node.a), val_expr(ctx, node.b))),
        OpCode::BitNot => Some(format!("!{}", val_receiver_expr(ctx, node.a))),
        _ => None,
    }
}

/// Canonical integer comparison expression emitter shared across all lowering modes.
#[must_use]
fn emit_cmp_expr(ctx: &FnEmitCtx<'_>, node: UpqNode, invert: bool) -> String {
    let op_str = if invert {
        invert_icmp_op_str(node.c)
    } else {
        icmp_op_str(node.c)
    };
    format!("{} {op_str} {}", val_expr(ctx, node.a), val_expr(ctx, node.b))
}

/// Canonical sibling call expression emitter returning `(call_expr, callee_ret_ty)`.
#[must_use]
fn emit_call_expr<'a>(ctx: &FnEmitCtx<'a>, node: UpqNode) -> Option<(String, &'a str)> {
    let &callee_sig = ctx.fn_map.get(&u64::from(node.a))?;
    let args = call_arg_node_ids(ctx.arena, node, callee_sig.params.len());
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
    Some((call, callee_sig.ret_ty.as_str()))
}

fn emit_binding_stmt(
    out: &mut String,
    indent: &str,
    node_id: u32,
    rust_ty: &str,
    expr: &str,
    is_hoisted: bool,
) {
    if is_hoisted {
        let _ = writeln!(out, "{indent}v{node_id} = {expr};");
    } else {
        let _ = writeln!(out, "{indent}let v{node_id}: {rust_ty} = {expr};");
    }
}

fn emit_return_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    val_id: Option<u32>,
    indent: &str,
    in_tail_position: bool,
) {
    let ret_expr = val_id.map_or_else(
        || String::from(default_value_for_rust_ty(&ctx.sig.ret_ty)),
        |id| val_expr(ctx, id),
    );
    if in_tail_position {
        let _ = writeln!(out, "{indent}Ok({ret_expr})");
    } else {
        let _ = writeln!(out, "{indent}return Ok({ret_expr});");
    }
}

fn emit_tail_call_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    node: UpqNode,
    indent: &str,
    in_tail_position: bool,
) {
    if let Some((call_expr, ret_ty)) = emit_call_expr(ctx, node) {
        if ret_ty == ctx.sig.ret_ty {
            if in_tail_position {
                let _ = writeln!(out, "{indent}{call_expr}");
            } else {
                let _ = writeln!(out, "{indent}return {call_expr};");
            }
            return;
        }
        let _ = writeln!(out, "{indent}let _ = {call_expr}?;");
    }
    emit_return_stmt(out, ctx, None, indent, in_tail_position);
}

fn emit_trap_stmt(out: &mut String, indent: &str, in_tail_position: bool) {
    if in_tail_position {
        let _ = writeln!(out, "{indent}Err(DomainError::contract_violation())");
    } else {
        let _ = writeln!(out, "{indent}return Err(DomainError::contract_violation());");
    }
}

/// Unified non-terminator instruction emitter shared across straight-line,
/// structured `if/else`, and fallback CFG state-machine lowering.
fn emit_non_term_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
    indent: &str,
    hoisted: Option<&BTreeSet<u32>>,
) {
    let Some(opcode) = node.opcode() else {
        return;
    };
    if is_leaf_atom_op(opcode) {
        return;
    }
    let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
    let is_used = ctx.used_nodes.contains(&node_id);
    let is_hoisted = hoisted.is_some_and(|h| h.contains(&node_id));

    match opcode {
        OpCode::Phi => {
            if is_used {
                let rust_ty = node_rust_ty(ctx, idx, node);
                let expr = format_phi_expr(ctx, idx, node);
                emit_binding_stmt(out, indent, node_id, &rust_ty, &expr, is_hoisted);
            }
        }
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IRemS
        | OpCode::INeg => {
            if let Some(expr) = emit_binop_expr(ctx, node_id, node, opcode) {
                if is_used {
                    emit_binding_stmt(out, indent, node_id, "i64", &expr, is_hoisted);
                } else {
                    let _ = writeln!(out, "{indent}let _ = {expr};");
                }
            }
        }
        OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor | OpCode::BitNot => {
            if is_used
                && let Some(expr) = emit_binop_expr(ctx, node_id, node, opcode)
            {
                emit_binding_stmt(out, indent, node_id, "i64", &expr, is_hoisted);
            }
        }
        OpCode::ICmp => {
            if is_used {
                let expr = emit_cmp_expr(ctx, node, false);
                emit_binding_stmt(out, indent, node_id, "bool", &expr, is_hoisted);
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
                emit_binding_stmt(out, indent, node_id, &rust_ty, &expr, is_hoisted);
            }
        }
        OpCode::Call => {
            if let Some((call_expr, ret_ty)) = emit_call_expr(ctx, node) {
                let expr = format!("{call_expr}?");
                if is_used {
                    emit_binding_stmt(out, indent, node_id, ret_ty, &expr, is_hoisted);
                } else {
                    let _ = writeln!(out, "{indent}let _ = {expr};");
                }
            } else if is_used {
                emit_binding_stmt(out, indent, node_id, "i64", "0i64", is_hoisted);
            }
        }
        _ => {
            if is_used {
                let rust_ty = node_rust_ty(ctx, idx, node);
                let val = default_value_for_rust_ty(&rust_ty);
                emit_binding_stmt(out, indent, node_id, &rust_ty, val, is_hoisted);
            }
        }
    }
}

/// Emits a straight-line single-block Zone A function body with trivial atom inlining.
fn emit_straight_line_body(out: &mut String, ctx: &FnEmitCtx<'_>) {
    let mut emitted_return = false;
    for (idx, &node) in ctx.arena.nodes.iter().enumerate() {
        let Some(opcode) = node.opcode() else {
            continue;
        };
        match opcode {
            OpCode::TailCall => {
                emit_tail_call_stmt(out, ctx, node, "    ", true);
                emitted_return = true;
                break;
            }
            OpCode::Return => {
                let val_id = (ctx.sig.ret_ty != "()" && node.a != NodeId::NONE.raw())
                    .then_some(node.a);
                emit_return_stmt(out, ctx, val_id, "    ", true);
                emitted_return = true;
                break;
            }
            OpCode::Trap | OpCode::Unreachable => {
                emit_trap_stmt(out, "    ", true);
                emitted_return = true;
                break;
            }
            _ => emit_non_term_stmt(out, ctx, idx, node, "    ", None),
        }
    }
    if !emitted_return {
        emit_return_stmt(out, ctx, None, "    ", true);
    }
}

// ============================================================================
// Structured Control-Flow Reconstruction & Fallback CFG State Machine
// ============================================================================

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum BlockTerm {
    Branch { cond: u32, then_bb: u32, else_bb: u32 },
    Jump { target: u32 },
    Return { val: u32 },
    TailCall { node_id: u32 },
    Trap,
    Fallthrough,
}

struct CfgInfo {
    spans: Vec<(usize, usize)>,
    terms: Vec<BlockTerm>,
    preds: Vec<BTreeSet<u32>>,
    node_to_block: Vec<u32>,
    direct_use_blocks: Vec<BTreeSet<u32>>,
    phi_use_edges: Vec<Vec<(u32, u32)>>,
}

struct StructuredNode {
    bb: u32,
    skip_nodes: BTreeSet<u32>,
    end: StructuredEnd,
}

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

fn build_node_to_block(arena: &UpqFunctionArena) -> (Vec<(usize, usize)>, Vec<u32>) {
    let mut spans = Vec::with_capacity(arena.block_spans.len());
    let mut node_to_block = vec![u32::MAX; arena.nodes.len()];
    for (bb_idx, span) in arena.block_spans.iter().enumerate() {
        let bb_id = u32::try_from(bb_idx).unwrap_or(u32::MAX);
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(arena.nodes.len());
        for slot in &mut node_to_block[start..end] {
            *slot = bb_id;
        }
        spans.push((start, end));
    }
    (spans, node_to_block)
}

fn build_cfg_info(ctx: &FnEmitCtx<'_>) -> Option<CfgInfo> {
    let block_count = ctx.arena.block_spans.len();
    if block_count == 0 {
        return None;
    }
    let (spans, node_to_block) = build_node_to_block(ctx.arena);
    let mut terms = Vec::with_capacity(block_count);

    for &(start, end) in &spans {
        let mut term = BlockTerm::Fallthrough;
        for (offset, &node) in ctx.arena.nodes[start..end].iter().enumerate() {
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
                        node_id: u32::try_from(start + offset).ok()?,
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
            if !ctx.used_nodes.contains(&node_id) && !is_root_op(op) {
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
    let succs: &[u32] = match terms[idx] {
        BlockTerm::Branch {
            then_bb, else_bb, ..
        } => &[then_bb, else_bb],
        BlockTerm::Jump { target } => &[target],
        BlockTerm::Return { .. }
        | BlockTerm::TailCall { .. }
        | BlockTerm::Trap
        | BlockTerm::Fallthrough => &[],
    };
    for &succ in succs {
        preds[succ as usize].insert(bb);
        if !dfs_check_acyclic(succ, terms, color, preds) {
            return false;
        }
    }
    color[idx] = 2;
    true
}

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
            BlockTerm::Jump { target } => stack.push(target),
            BlockTerm::Return { .. }
            | BlockTerm::TailCall { .. }
            | BlockTerm::Trap
            | BlockTerm::Fallthrough => {}
        }
    }
    visited
}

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
                let inside = region_blocks.contains(&phi_bb);
                let allowed = allowed_phi_merge == Some(phi_bb) && region_blocks.contains(&pred_bb);
                if !inside && !allowed {
                    return true;
                }
            }
        }
    }
    false
}

fn collect_leading_live_phis(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
) -> Option<(Vec<(u32, UpqNode)>, usize)> {
    let (start, end) = cfg.spans[bb as usize];
    let mut phi_end = start;
    let mut live_phis = Vec::new();
    while phi_end < end && ctx.arena.nodes[phi_end].opcode() == Some(OpCode::Phi) {
        let node_id = u32::try_from(phi_end).ok()?;
        if ctx.used_nodes.contains(&node_id) {
            live_phis.push((node_id, ctx.arena.nodes[phi_end]));
        }
        phi_end += 1;
    }
    for idx in phi_end..end {
        let node_id = u32::try_from(idx).ok()?;
        if ctx.arena.nodes[idx].opcode() == Some(OpCode::Phi) && ctx.used_nodes.contains(&node_id) {
            return None;
        }
    }
    Some((live_phis, phi_end))
}

fn has_any_live_phi(cfg: &CfgInfo, ctx: &FnEmitCtx<'_>, bb: u32) -> bool {
    let (start, end) = cfg.spans[bb as usize];
    (start..end).any(|idx| {
        ctx.arena.nodes[idx].opcode() == Some(OpCode::Phi)
            && ctx
                .used_nodes
                .contains(&u32::try_from(idx).unwrap_or(u32::MAX))
    })
}

fn count_emitted_stmts(cfg: &CfgInfo, ctx: &FnEmitCtx<'_>, bb: u32) -> usize {
    let (start, end) = cfg.spans[bb as usize];
    let mut count = 0usize;
    for idx in start..end {
        let Some(op) = ctx.arena.nodes[idx].opcode() else {
            continue;
        };
        if is_terminator_op(op) {
            break;
        }
        if is_leaf_atom_op(op) || op == OpCode::Phi {
            continue;
        }
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        if ctx.used_nodes.contains(&node_id) || is_root_op(op) {
            count += 1;
        }
    }
    count
}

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
        return emit_cmp_expr(ctx, cond_node, invert);
    }

    let base = val_expr(ctx, cond_id);
    if !invert {
        base
    } else if base == "true" {
        String::from("false")
    } else if base == "false" {
        String::from("true")
    } else {
        format!("!{base}")
    }
}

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

    let end = match cfg.terms[bb as usize] {
        BlockTerm::Return { val } => StructuredEnd::Return {
            val_id: (ctx.sig.ret_ty != "()" && val != NodeId::NONE.raw()).then_some(val),
        },
        BlockTerm::TailCall { node_id } => StructuredEnd::TailCall { node_id },
        BlockTerm::Trap => StructuredEnd::Trap,
        BlockTerm::Fallthrough => StructuredEnd::Return { val_id: None },
        BlockTerm::Jump { target } => {
            if cfg.preds[target as usize].len() == 1 && cfg.preds[target as usize].contains(&bb) {
                StructuredEnd::Continue {
                    next: Box::new(plan_structured_node(cfg, ctx, target, false)?),
                }
            } else {
                return None;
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
            return plan_diamond_branch(cfg, ctx, bb, cond, then_bb, else_bb)
                .or_else(|| plan_diverging_branch(cfg, ctx, bb, cond, then_bb, else_bb));
        }
    };
    Some(StructuredNode { bb, skip_nodes, end })
}

fn plan_diamond_branch(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond: u32,
    then_bb: u32,
    else_bb: u32,
) -> Option<StructuredNode> {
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

    for arm in [arm_then, arm_else].into_iter().flatten() {
        if has_any_live_phi(cfg, ctx, arm)
            || region_values_escape(cfg, ctx, &BTreeSet::from([arm]), Some(merge_bb))
        {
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
        let t_id = pairs.iter().find(|&&(p, _)| p == then_pred)?.1;
        let e_id = pairs.iter().find(|&&(p, _)| p == else_pred)?.1;
        phi_raw_map.insert(*phi_id, (t_id, e_id));
        phi_specs.push((*phi_id, node_rust_ty(ctx, *phi_id as usize, *phi_node)));
        then_vals.push(val_expr(ctx, t_id));
        else_vals.push(val_expr(ctx, e_id));
    }

    let mut skip_nodes = BTreeSet::new();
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
            let swap = count_emitted_stmts(cfg, ctx, eb) < count_emitted_stmts(cfg, ctx, tb);
            let (first_bb, first_ret, second_bb, second_ret, invert) = if swap {
                (eb, e_ret, tb, t_ret, !base_invert)
            } else {
                (tb, t_ret, eb, e_ret, base_invert)
            };
            let cond_expr = build_cond_expr(cfg, ctx, bb, cond, invert, &mut skip_nodes);
            return Some(StructuredNode {
                bb,
                skip_nodes,
                end: StructuredEnd::EarlyReturnIf {
                    cond_expr,
                    then_body: Box::new(StructuredNode {
                        bb: first_bb,
                        skip_nodes: BTreeSet::new(),
                        end: StructuredEnd::Return { val_id: first_ret },
                    }),
                    else_body: Box::new(StructuredNode {
                        bb: second_bb,
                        skip_nodes: BTreeSet::new(),
                        end: StructuredEnd::Return { val_id: second_ret },
                    }),
                },
            });
        }
    }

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
    if !then_region.is_disjoint(&else_region)
        || region_values_escape(cfg, ctx, &then_region, None)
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
        let Some(op) = node.opcode() else {
            continue;
        };
        if is_terminator_op(op) {
            break;
        }
        if op != OpCode::Phi {
            emit_non_term_stmt(out, ctx, idx, node, &indent, None);
        }
    }
}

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
            emit_return_stmt(out, ctx, *val_id, &indent, in_tail_position);
        }
        StructuredEnd::TailCall { node_id } => {
            emit_tail_call_stmt(
                out,
                ctx,
                ctx.arena.nodes[*node_id as usize],
                &indent,
                in_tail_position,
            );
        }
        StructuredEnd::Trap => emit_trap_stmt(out, &indent, in_tail_position),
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
            let inner = "    ".repeat(indent_level + 1);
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
                let _ = writeln!(out, "{inner}{}\n{indent}}} else {{", then_vals[0]);
                out.push_str(&else_buf);
                let _ = writeln!(out, "{inner}{}\n{indent}}};", else_vals[0]);
            } else {
                let names: Vec<String> = phis.iter().map(|(id, _)| format!("v{id}")).collect();
                let tys: Vec<&str> = phis.iter().map(|(_, ty)| ty.as_str()).collect();
                let _ = writeln!(
                    out,
                    "{indent}let ({}): ({}) = if {cond_expr} {{",
                    names.join(", "),
                    tys.join(", ")
                );
                out.push_str(&then_buf);
                let _ = writeln!(out, "{inner}({})\n{indent}}} else {{", then_vals.join(", "));
                out.push_str(&else_buf);
                let _ = writeln!(out, "{inner}({})\n{indent}}};", else_vals.join(", "));
            }
            emit_structured_node(out, ctx, cfg, merge, indent_level, in_tail_position);
        }
    }
}

/// Emits a deterministic `#![no_std]` CFG state machine (`loop { match __pc { ... } }`)
/// fallback for cyclic or irreducible multi-block `UpqFunctionArena`s.
fn emit_multiblock_cfg_body(out: &mut String, ctx: &FnEmitCtx<'_>) {
    let hoisted = collect_hoisted_nodes(ctx);
    let has_cfg_transfer = ctx.arena.nodes.iter().any(|n| {
        matches!(
            n.opcode(),
            Some(OpCode::Branch | OpCode::Jump | OpCode::Switch)
        )
    });
    let has_used_phi = ctx.arena.nodes.iter().enumerate().any(|(idx, &node)| {
        node.opcode() == Some(OpCode::Phi)
            && ctx
                .used_nodes
                .contains(&u32::try_from(idx).unwrap_or(u32::MAX))
            && !phi_incoming_pairs(ctx.arena, node).is_empty()
    });

    let pc_mut = if has_cfg_transfer { "mut " } else { "" };
    let _ = writeln!(out, "    let {pc_mut}__pc: u32 = 0u32;");
    if has_used_phi {
        let _ = writeln!(out, "    let mut __prev_bb: u32 = 0u32;");
    }
    for &node_id in &hoisted {
        let idx = node_id as usize;
        if let Some(&node) = ctx.arena.nodes.get(idx) {
            let rust_ty = node_rust_ty(ctx, idx, node);
            let default_val = default_value_for_rust_ty(&rust_ty);
            let _ = writeln!(out, "    let mut v{node_id}: {rust_ty} = {default_val};");
        }
    }

    out.push_str("    loop {\n        match __pc {\n");
    let indent = "                ";

    for (bb_idx, span) in ctx.arena.block_spans.iter().enumerate() {
        let bb_id = u32::try_from(bb_idx).unwrap_or(u32::MAX);
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(ctx.arena.nodes.len());
        let _ = writeln!(out, "            {bb_id}u32 => {{");
        let mut terminated = false;

        // Collect leading live Phis to preserve parallel SSA semantics.
        let mut phi_end = start;
        let mut live_phis: Vec<(usize, u32, UpqNode)> = Vec::new();
        while phi_end < end && ctx.arena.nodes[phi_end].opcode() == Some(OpCode::Phi) {
            let node_id = u32::try_from(phi_end).unwrap_or(u32::MAX);
            if ctx.used_nodes.contains(&node_id) {
                live_phis.push((phi_end, node_id, ctx.arena.nodes[phi_end]));
            }
            phi_end += 1;
        }
        if live_phis.len() == 1 {
            let (idx, node_id, node) = live_phis[0];
            let rust_ty = node_rust_ty(ctx, idx, node);
            let expr = format_phi_expr(ctx, idx, node);
            emit_binding_stmt(out, indent, node_id, &rust_ty, &expr, hoisted.contains(&node_id));
        } else if live_phis.len() > 1 {
            for &(idx, node_id, node) in &live_phis {
                let rust_ty = node_rust_ty(ctx, idx, node);
                let expr = format_phi_expr(ctx, idx, node);
                let _ = writeln!(out, "{indent}let __phi_{node_id}: {rust_ty} = {expr};");
            }
            for &(idx, node_id, node) in &live_phis {
                let rust_ty = node_rust_ty(ctx, idx, node);
                let expr = format!("__phi_{node_id}");
                emit_binding_stmt(out, indent, node_id, &rust_ty, &expr, hoisted.contains(&node_id));
            }
        }

        for idx in phi_end..end {
            let node = ctx.arena.nodes[idx];
            let Some(opcode) = node.opcode() else {
                continue;
            };
            match opcode {
                OpCode::TailCall => {
                    emit_tail_call_stmt(out, ctx, node, indent, false);
                    terminated = true;
                    break;
                }
                OpCode::Branch => {
                    if has_used_phi {
                        let _ = writeln!(out, "{indent}__prev_bb = {bb_id}u32;");
                    }
                    let cond = val_expr(ctx, node.a);
                    let _ = writeln!(
                        out,
                        "{indent}__pc = if {cond} {{ {}u32 }} else {{ {}u32 }};",
                        node.b, node.c
                    );
                    terminated = true;
                    break;
                }
                OpCode::Jump => {
                    if has_used_phi {
                        let _ = writeln!(out, "{indent}__prev_bb = {bb_id}u32;");
                    }
                    let _ = writeln!(out, "{indent}__pc = {}u32;", node.a);
                    terminated = true;
                    break;
                }
                OpCode::Return => {
                    let val_id = (ctx.sig.ret_ty != "()" && node.a != NodeId::NONE.raw())
                        .then_some(node.a);
                    emit_return_stmt(out, ctx, val_id, indent, false);
                    terminated = true;
                    break;
                }
                OpCode::Trap | OpCode::Unreachable => {
                    emit_trap_stmt(out, indent, false);
                    terminated = true;
                    break;
                }
                _ => emit_non_term_stmt(out, ctx, idx, node, indent, Some(&hoisted)),
            }
        }

        if !terminated {
            emit_return_stmt(out, ctx, None, indent, false);
        }
        out.push_str("            }\n");
    }

    out.push_str("            _ => return Err(DomainError::overflow()),\n        }\n    }\n");
}

fn format_phi_expr(ctx: &FnEmitCtx<'_>, idx: usize, node: UpqNode) -> String {
    let rust_ty = node_rust_ty(ctx, idx, node);
    let default_val = default_value_for_rust_ty(&rust_ty);
    let pairs = phi_incoming_pairs(ctx.arena, node);
    if pairs.is_empty() {
        return String::from(default_val);
    }
    let mut expr = String::from("match __prev_bb { ");
    for (pred_bb, val_id) in pairs {
        let _ = write!(expr, "{pred_bb}u32 => {}, ", val_expr(ctx, val_id));
    }
    let _ = write!(expr, "_ => {default_val} }}");
    expr
}

#[must_use]
fn const_int_value(ctx: &FnEmitCtx<'_>, node_id: u32) -> Option<i64> {
    let node = ctx.arena.nodes.get(node_id as usize)?;
    if node.opcode() != Some(OpCode::ConstInt) {
        return None;
    }
    let raw_imm = node.imm64().unwrap_or(u64::from(node.a));
    Some(i64::from_ne_bytes(raw_imm.to_ne_bytes()))
}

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
    !rhs_cert.is_some_and(|rc| rc.min <= 0 && rc.max >= 0)
}

fn emit_main_entry(
    out: &mut String,
    has_entry_fn: bool,
    entry_fn_rust_name: &str,
    entry_fn_ret_ty: &str,
    entry_fn_param_count: usize,
    primary_design_name: &str,
) {
    out.push_str(
        r#"/// Canonical Zone A entrypoint invoked by Zone B workflows and Zone C host runtime.
#[inline]
#[must_use = "domain result must be handled"]
pub fn main_entry() -> Result<i64, DomainError> {
"#,
    );
    if has_entry_fn && entry_fn_param_count == 0 && entry_fn_ret_ty == "i64" {
        let _ = writeln!(out, "    {entry_fn_rust_name}()");
    } else if has_entry_fn && entry_fn_param_count == 0 && entry_fn_ret_ty == "()" {
        let _ = writeln!(out, "    {entry_fn_rust_name}()?;\n    Ok(0i64)");
    } else {
        let _ = writeln!(
            out,
            "    let mut state = {primary_design_name}::new();\n    state.step_in_place(0i64)"
        );
    }
    out.push_str("}\n");
}

/// Synthesizes Zone B `app_workflow/src/lib.rs` (depends ONLY on `core_domain`).
#[must_use]
fn emit_zone_b_app_workflow(module: &UpqModule, primary_design_name: &str) -> String {
    let mod_display = module_display_name(module);
    let src = format!(
        r#"#![forbid(unsafe_code)]
//! Zone B workflow orchestration and `Outcome4` error mapping for `{mod_display}`.

use core_domain::{{{primary_design_name}, DomainError}};

/// Four-way `GFABI1` outcome discriminant (`#[repr(u8)]`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Outcome4Tag {{
    /// Normal value return.
    Ok = 0,
    /// Typed domain error.
    TypedErr = 1,
    /// Bounded deterministic abort.
    BoundedAbort = 2,
    /// Sanitized Zone C host panic containment.
    HostPanic = 3,
}}

/// Typed four-way Zone B workflow outcome.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Outcome4<T> {{
    /// Normal completion payload.
    Ok(T),
    /// Typed Zone A domain error.
    TypedErr(DomainError),
    /// Deterministic bounded abort code.
    BoundedAbort(u32),
    /// Sanitized Zone C host panic code.
    HostPanic(u32),
}}

impl<T> Outcome4<T> {{
    /// Maps a Zone A `Result<T, DomainError>` into `Outcome4<T>`.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub fn from_domain_result(res: Result<T, DomainError>) -> Self {{
        match res {{
            Ok(value) => Self::Ok(value),
            Err(err) => Self::TypedErr(err),
        }}
    }}

    /// Returns the compact `Outcome4Tag` discriminant.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub const fn tag(&self) -> Outcome4Tag {{
        match self {{
            Self::Ok(_) => Outcome4Tag::Ok,
            Self::TypedErr(_) => Outcome4Tag::TypedErr,
            Self::BoundedAbort(_) => Outcome4Tag::BoundedAbort,
            Self::HostPanic(_) => Outcome4Tag::HostPanic,
        }}
    }}
}}

/// Executes the primary Zone A domain entrypoint and maps errors to `Outcome4`.
#[inline]
#[must_use = "domain result must be handled"]
pub fn run_domain_workflow() -> Outcome4<i64> {{
    Outcome4::from_domain_result(core_domain::main_entry())
}}

/// Steps a Zone A `{primary_design_name}` within a typed Zone B workflow.
#[inline]
#[must_use = "domain result must be handled"]
pub fn step_workflow(state: &mut {primary_design_name}, delta: i64) -> Outcome4<i64> {{
    Outcome4::from_domain_result(state.step_in_place(delta))
}}
"#
    );
    normalize_whitespace(&src)
}

/// Synthesizes Zone C `host_runtime/src/main.rs` (ingress taint sanitizer + panic firewall + CLI).
#[must_use]
fn emit_zone_c_host_runtime(module: &UpqModule) -> String {
    let mod_display = module_display_name(module);
    let src = format!(
        r#"#![forbid(unsafe_code)]
//! Zone C host runtime with ingress taint sanitization and panic firewall for `{mod_display}`.

use app_workflow::Outcome4;
use core_domain::DomainError;
use std::panic::{{AssertUnwindSafe, catch_unwind}};
use std::process::ExitCode;

/// Sanitized Zone C panic error returned when the panic firewall catches an unwind.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum HostPanicErr {{
    /// Unwind caught and sanitized at the Zone C boundary.
    ContainedPanic = 1,
}}

impl HostPanicErr {{
    /// Cold constructor for a sanitized host panic.
    #[cold]
    #[must_use = "domain result must be handled"]
    pub const fn sanitized() -> Self {{
        Self::ContainedPanic
    }}
}}

impl core::fmt::Display for HostPanicErr {{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{
        match self {{
            Self::ContainedPanic => f.write_str("sanitized host panic"),
        }}
    }}
}}

impl core::error::Error for HostPanicErr {{}}

/// Zone C ingress taint wrapper enforcing explicit validation before Zone A/B entry.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Untrusted<T>(T);

impl<T> Untrusted<T> {{
    /// Wraps raw external ingress data as tainted.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub const fn new(raw: T) -> Self {{
        Self(raw)
    }}

    /// Sanitizes and validates tainted ingress data before crossing into Zone A/B.
    #[inline]
    #[must_use = "domain result must be handled"]
    pub fn validate<F, E>(self, validator: F) -> Result<T, E>
    where
        F: FnOnce(T) -> Result<T, E>,
    {{
        validator(self.0)
    }}
}}

/// Executes a host closure inside a `std::panic::catch_unwind` firewall.
#[must_use = "domain result must be handled"]
pub fn run_panic_firewall<T, F>(f: F) -> Result<T, HostPanicErr>
where
    F: FnOnce() -> T,
{{
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| HostPanicErr::sanitized())
}}

fn main() -> ExitCode {{
    let ingress = Untrusted::new(0i64).validate(|v| -> Result<i64, DomainError> {{ Ok(v) }});
    if ingress.is_err() {{
        return ExitCode::FAILURE;
    }}

    match run_panic_firewall(core_domain::main_entry) {{
        Ok(domain_res) => match Outcome4::from_domain_result(domain_res) {{
            Outcome4::Ok(_) => ExitCode::SUCCESS,
            Outcome4::TypedErr(_) | Outcome4::BoundedAbort(_) | Outcome4::HostPanic(_) => ExitCode::FAILURE,
        }},
        Err(_panic_err) => ExitCode::FAILURE,
    }}
}}
"#
    );
    normalize_whitespace(&src)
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

    let simple_rules: [(&str, &str, &str, bool); 11] = [
        (
            "R01",
            "E-CGN-P1-UNSAFE",
            "missing crate-level `#![forbid(unsafe_code)]` header",
            !stripped.contains("#![forbid(unsafe_code)]"),
        ),
        (
            "R02",
            "E-CGN-P1-UNSAFE-BLOCK",
            "forbidden `unsafe` token found in generated Rust-0 code",
            has_word(&stripped, "unsafe"),
        ),
        (
            "R03",
            "E-CGN-P1-SUPPRESSED-WARNING",
            "forbidden `#[allow(...)]` or `#![allow(...)]` attribute found",
            stripped.contains("#[allow(") || stripped.contains("#![allow("),
        ),
        (
            "R04",
            "E-CGN-P1-UNWRAP-PANIC",
            "forbidden `.unwrap()` or `.expect()` call found",
            stripped.contains(".unwrap(") || stripped.contains(".expect("),
        ),
        (
            "R05",
            "E-CGN-P1-INCOMPLETE-STUB",
            "forbidden `todo!`/`unimplemented!`/`panic!`/`unreachable!` macro found",
            stripped.contains("todo!(")
                || stripped.contains("unimplemented!(")
                || stripped.contains("panic!(")
                || stripped.contains("unreachable!("),
        ),
        (
            "R06",
            "E-CGN-P1-TRANSMUTE",
            "forbidden `transmute` or `dyn` dynamic dispatch token found",
            has_word(&stripped, "transmute") || has_word(&stripped, "dyn"),
        ),
        (
            "R07",
            "E-CGN-P1-NONDET-HASH",
            "forbidden non-deterministic `HashMap`/`HashSet`/`RandomState` found",
            has_word(&stripped, "HashMap")
                || has_word(&stripped, "HashSet")
                || has_word(&stripped, "RandomState"),
        ),
        (
            "R08",
            "E-CGN-P1-INTERMEDIATE-VEC",
            "forbidden intermediate `.collect::<Vec<_>>` allocation found",
            stripped.contains(".collect::<Vec<"),
        ),
        (
            "R09",
            "E-CGN-P1-LINEAR-SCAN",
            "forbidden `.iter().find(` linear scan found",
            stripped.contains(".iter().find("),
        ),
        (
            "R10",
            "E-CGN-P1-REDUNDANT-CLONE",
            "forbidden redundant `.iter().cloned()` found",
            stripped.contains(".iter().cloned()"),
        ),
        (
            "R13",
            "E-CGN-P1-CONST-FN-MISSED",
            "pure constructor `pub fn new(...)` should be `pub const fn new(...)`",
            stripped.contains("pub fn new(") && !stripped.contains("pub const fn new("),
        ),
    ];

    for (rule_id, diag_code, msg, failed) in simple_rules {
        if failed {
            violations.push(AuditViolation {
                rule_id,
                diag_code,
                message: String::from(msg),
            });
        }
    }

    let structural_rules: [(&str, &str, Option<String>); 5] = [
        ("R11", "E-CGN-P1-ENUM-REPR", check_r11_enum_repr(&stripped)),
        (
            "R12",
            "E-CGN-P1-LAYOUT-CONTRACT",
            check_r12_layout_contract(&stripped),
        ),
        (
            "R14",
            "E-CGN-P1-ERROR-NOSTD",
            check_r14_error_nostd(&stripped),
        ),
        (
            "R15",
            "E-CGN-P1-PEDANTIC-ATTR",
            check_r15_pedantic_attrs(&stripped),
        ),
        (
            "R16",
            "E-CGN-P1-UNBALANCED-RUST",
            check_r16_delimiters_and_hygiene(src, &stripped),
        ),
    ];
    for (rule_id, diag_code, msg_opt) in structural_rules {
        if let Some(message) = msg_opt {
            violations.push(AuditViolation {
                rule_id,
                diag_code,
                message,
            });
        }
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

/// Verifies the 3-Zone Acyclic Workspace dependency DAG.
#[must_use]
pub fn verify_three_zone_acyclic_deps(workspace: &EjectedWorkspace) -> bool {
    let (Some(core_toml), Some(app_toml), Some(host_toml)) = (
        workspace.files.get("core_domain/Cargo.toml"),
        workspace.files.get("app_workflow/Cargo.toml"),
        workspace.files.get("host_runtime/Cargo.toml"),
    ) else {
        return false;
    };
    let core_deps = parse_toml_dependency_keys(core_toml);
    let app_deps = parse_toml_dependency_keys(app_toml);
    let host_deps = parse_toml_dependency_keys(host_toml);
    core_deps.is_empty()
        && app_deps.len() == 1
        && app_deps.contains("core_domain")
        && host_deps.len() == 2
        && host_deps.contains("core_domain")
        && host_deps.contains("app_workflow")
}

// ============================================================================
// Internal Helpers (Zero External Crates, Deterministic, Clippy-Clean)
// ============================================================================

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
        if in_deps
            && let Some((key, _)) = line.split_once('=')
            && !key.trim().is_empty()
        {
            deps.insert(String::from(key.trim()));
        }
    }
    deps
}

fn check_r11_enum_repr(stripped: &str) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub enum ") {
            continue;
        }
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
        if is_fieldless
            && !lines[idx.saturating_sub(4)..idx]
                .iter()
                .any(|prev| prev.trim().contains("#[repr(u8)]"))
        {
            return Some(format!(
                "fieldless enum `{trimmed}` is missing `#[repr(u8)]`"
            ));
        }
    }
    None
}

fn check_r12_layout_contract(stripped: &str) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub struct ") {
            continue;
        }
        let header_window = &lines[idx.saturating_sub(5)..idx];
        if trimmed.contains('(')
            && trimmed.ends_with(");")
            && !header_window
                .iter()
                .any(|prev| prev.trim().contains("#[repr(transparent)]"))
        {
            return Some(format!(
                "unit newtype `{trimmed}` is missing `#[repr(transparent)]`"
            ));
        }
        if trimmed.contains("Design")
            && !header_window.iter().any(|prev| {
                let p = prev.trim();
                p.contains("repr(C, align(64))") || (p.contains("repr(C)") && p.contains("align(64)"))
            })
        {
            return Some(format!(
                "design struct `{trimmed}` is missing `#[repr(C, align(64))]`"
            ));
        }
    }
    None
}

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

fn check_r15_pedantic_attrs(stripped: &str) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if (trimmed.starts_with("pub fn ") || trimmed.starts_with("pub const fn "))
            && trimmed.contains("->")
            && !lines[idx.saturating_sub(4)..idx]
                .iter()
                .any(|prev| prev.trim().contains("#[must_use"))
        {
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
            ')' if stack.pop() != Some('(') => return Some(String::from("unbalanced `)` delimiter")),
            ']' if stack.pop() != Some('[') => return Some(String::from("unbalanced `]` delimiter")),
            '}' if stack.pop() != Some('{') => return Some(String::from("unbalanced `}` delimiter")),
            _ => {}
        }
    }
    stack
        .pop()
        .map(|unclosed| format!("unclosed `{unclosed}` delimiter"))
}

#[must_use]
fn strip_comments_and_literals(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;

    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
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
        let ch = src[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[must_use]
fn has_word(haystack: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let mut offset = 0usize;
    while let Some(pos) = haystack[offset..].find(word) {
        let abs = offset + pos;
        let left_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        let right_idx = abs + word.len();
        let right_ok = right_idx >= bytes.len() || !is_ident_byte(bytes[right_idx]);
        if left_ok && right_ok {
            return true;
        }
        offset = abs + 1;
    }
    false
}

#[must_use]
const fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[must_use]
const fn is_leaf_atom_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::Nop
            | OpCode::Param
            | OpCode::ConstInt
            | OpCode::ConstBool
            | OpCode::ConstUnit
            | OpCode::ZeroInit
    )
}

#[must_use]
const fn is_terminator_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::Branch
            | OpCode::Jump
            | OpCode::Return
            | OpCode::TailCall
            | OpCode::Trap
            | OpCode::Unreachable
    )
}

#[must_use]
const fn is_root_op(op: OpCode) -> bool {
    matches!(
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
    )
}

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

#[must_use]
fn format_i64_literal(val: i64) -> String {
    if val == i64::MIN {
        String::from("i64::MIN")
    } else {
        format!("{val}i64")
    }
}

#[must_use]
fn inline_atom_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> Option<String> {
    let idx = node_id as usize;
    let node = *ctx.arena.nodes.get(idx)?;
    match node.opcode()? {
        OpCode::Param => Some(
            ctx.sig
                .params
                .get(node.a as usize)
                .map_or_else(|| String::from("0i64"), |(pname, _)| pname.clone()),
        ),
        OpCode::ConstInt => {
            let raw_imm = node.imm64().unwrap_or(u64::from(node.a));
            Some(format_i64_literal(i64::from_ne_bytes(raw_imm.to_ne_bytes())))
        }
        OpCode::ConstBool => Some(String::from(if node.a != 0 { "true" } else { "false" })),
        OpCode::ConstUnit => Some(String::from("()")),
        OpCode::ZeroInit => {
            let ty_id = ctx.arena.types.get(idx).copied().unwrap_or(TY_I64);
            Some(String::from(default_value_for_rust_ty(map_rust_type(
                ty_id, false,
            ))))
        }
        _ => None,
    }
}

#[must_use]
fn val_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> String {
    inline_atom_expr(ctx, node_id).unwrap_or_else(|| format!("v{node_id}"))
}

#[must_use]
fn val_receiver_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> String {
    let expr = val_expr(ctx, node_id);
    if expr.starts_with('-') {
        format!("({expr})")
    } else {
        expr
    }
}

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

fn phi_incoming_pairs(arena: &UpqFunctionArena, node: UpqNode) -> Vec<(u32, u32)> {
    let mut pairs = Vec::new();
    let mut seen_preds = BTreeSet::new();
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
        && let Some(raw) = arena.ext_slice(node.a, node.b)
    {
        let (chunks, _) = raw.as_chunks::<2>();
        for &[pred_bb, val_id] in chunks {
            if val_id != NodeId::NONE.raw() && seen_preds.insert(pred_bb) {
                pairs.push((pred_bb, val_id));
            }
        }
    }
    pairs
}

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
        _ => String::from(map_rust_type(
            ctx.arena.types.get(idx).copied().unwrap_or(TY_I64),
            false,
        )),
    }
}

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
        | OpCode::ICmp => out.extend([node.a, node.b]),
        OpCode::INeg | OpCode::BitNot | OpCode::Branch => out.push(node.a),
        OpCode::Return => {
            if ret_ty != "()" && node.a != NodeId::NONE.raw() {
                out.push(node.a);
            }
        }
        OpCode::Select => out.extend([node.a, node.b, node.c]),
        OpCode::Phi => out.extend(phi_incoming_pairs(arena, node).into_iter().map(|(_, v)| v)),
        OpCode::Call | OpCode::TailCall => {
            if let Some(callee_sig) = fn_map.get(&u64::from(node.a)) {
                out.extend(call_arg_node_ids(arena, node, callee_sig.params.len()));
            }
        }
        _ => {}
    }
}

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
        if node.opcode().is_some_and(is_root_op) {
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
        if let Some(&node) = arena.nodes.get(id as usize) {
            scratch.clear();
            push_node_operands(arena, node, fn_map, ret_ty, &mut scratch);
            for &op_id in &scratch {
                if op_id < node_count && used.insert(op_id) {
                    worklist.push(op_id);
                }
            }
        }
    }
    used
}

fn collect_node_use_counts(
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
    used_nodes: &BTreeSet<u32>,
) -> BTreeMap<u32, u32> {
    let mut counts = BTreeMap::new();
    let mut scratch = Vec::new();
    for (idx, &node) in arena.nodes.iter().enumerate() {
        let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
        if !used_nodes.contains(&node_id) && !node.opcode().is_some_and(is_root_op) {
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

fn collect_hoisted_nodes(ctx: &FnEmitCtx<'_>) -> BTreeSet<u32> {
    let (spans, node_to_block) = build_node_to_block(ctx.arena);
    let mut hoisted = BTreeSet::new();
    let mut scratch = Vec::new();
    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        let bb_id = u32::try_from(bb_idx).unwrap_or(u32::MAX);
        for use_idx in start..end {
            let use_node_id = u32::try_from(use_idx).unwrap_or(u32::MAX);
            let node = ctx.arena.nodes[use_idx];
            let Some(op) = node.opcode() else {
                continue;
            };
            if !ctx.used_nodes.contains(&use_node_id) && !is_root_op(op) {
                continue;
            }
            scratch.clear();
            push_node_operands(ctx.arena, node, ctx.fn_map, &ctx.sig.ret_ty, &mut scratch);
            for &def_id in &scratch {
                if !ctx.used_nodes.contains(&def_id) || inline_atom_expr(ctx, def_id).is_some() {
                    continue;
                }
                let def_bb = node_to_block.get(def_id as usize).copied().unwrap_or(u32::MAX);
                if def_bb != bb_id || (def_id as usize) >= use_idx || op == OpCode::Phi {
                    hoisted.insert(def_id);
                }
            }
        }
    }
    hoisted
}

fn collect_used_param_indices(
    arena: &UpqFunctionArena,
    used_nodes: &BTreeSet<u32>,
) -> BTreeSet<u32> {
    arena
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| {
            let node_id = u32::try_from(idx).unwrap_or(u32::MAX);
            (node.opcode() == Some(OpCode::Param) && used_nodes.contains(&node_id))
                .then_some(node.a)
        })
        .collect()
}

#[must_use]
const fn map_rust_type(ty: TypeId, is_ret: bool) -> &'static str {
    match ty {
        TY_UNIT => "()",
        TY_BOOL => "bool",
        TY_I64 => "i64",
        TY_U64 => "u64",
        TY_F64 => "f64",
        TY_STR => {
            if is_ret {
                "&'static str"
            } else {
                "&str"
            }
        }
        _ => "i64",
    }
}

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

#[must_use]
const fn is_primitive_type(info: &IrTypeInfo) -> bool {
    matches!(
        info.id,
        TY_UNIT | TY_BOOL | TY_I64 | TY_U64 | TY_F64 | TY_STR
    )
}

#[must_use]
fn sanitize_comment_token(raw: &str) -> String {
    let out: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | ':' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        String::from("cert_unnamed")
    } else {
        out
    }
}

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

#[must_use]
fn to_snake_case_ascii(raw: &str) -> String {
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
    result
}

#[must_use]
fn sanitize_fn_ident(raw: &str) -> String {
    let mut result = to_snake_case_ascii(raw);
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

#[must_use]
fn is_reserved_local_name(name: &str) -> bool {
    name.strip_prefix('v')
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

#[must_use]
fn sanitize_param_ident(raw: &str, idx: usize) -> String {
    let mut result = to_snake_case_ascii(raw);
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

    fn meta(enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, enc)
    }

    fn emit_i64(b: &mut CfgBuilder, val: u64) -> NodeId {
        b.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                val,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_inline(b: &mut CfgBuilder, op: OpCode, flags: NodeFlags, a: u32, x: u32, c: u32, ty: TypeId) -> NodeId {
        b.emit(
            UpqNode::new(op, meta(OperandEnc::Inline3), flags, a, x, c),
            ty,
            DebugSpan::DUMMY,
        )
    }

    fn push_i64_fn(module: &mut UpqModule, name: &str, param_count: u16, arena: UpqFunctionArena) {
        assert!(arena.validate());
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from(name),
            param_count: u32::from(param_count),
            param_types: vec![TY_I64; usize::from(param_count)],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module.entry_fn_id = Some(1);
    }

    fn sample_module_with_add() -> (UpqModule, Vec<VerifiedRangeCert>) {
        let mut module = UpqModule::new("clearing_ledger");
        module.intern_default_types();
        for (id, name, field_count, size_bytes, align_bytes) in [
            (10, "CentsUnit", 1, 8, 8),
            (11, "LedgerEntry", 4, 24, 8),
            (12, "LedgerDesign", 2, 64, 64),
        ] {
            module.types.push(IrTypeInfo {
                id: TypeId(id),
                name: String::from(name),
                is_copy: true,
                is_linear: false,
                is_secret: false,
                field_count,
                size_bytes,
                align_bytes,
            });
        }

        let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let c0 = emit_i64(&mut b, 100);
        let c1 = emit_i64(&mut b, 250);
        let sum = emit_inline(&mut b, OpCode::IAdd, pure, c0.raw(), c1.raw(), 0, TY_I64);
        b.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Zero, OperandEnc::Inline3),
                term,
                sum.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        push_i64_fn(&mut module, "settle_pair", 0, b.finish(1, 1));

        let certs = [c0, c1]
            .into_iter()
            .map(|id| VerifiedRangeCert {
                node_id: id.raw(),
                min: 0,
                max: 1_000_000,
                proof_cert_id: String::from("W2-ADD-001"),
            })
            .collect();
        (module, certs)
    }

    fn build_fib_module(
        mod_name: &str,
        cmp_pred: CmpPred,
        cmp_imm: u64,
        ext_second_call: bool,
        param_name: Option<&str>,
    ) -> (UpqModule, [NodeId; 3]) {
        let mut module = UpqModule::new(mod_name);
        module.intern_default_types();
        let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        let ext_meta = meta(OperandEnc::ExtSlice);

        let mut b = CfgBuilder::new();
        let (bb_entry, bb_base, bb_rec, bb_merge) =
            (b.new_block(), b.new_block(), b.new_block(), b.new_block());

        b.switch_to_block(bb_entry);
        let n_param = emit_inline(&mut b, OpCode::Param, pure, 0, 0, 0, TY_I64);
        let cmp_c = emit_i64(&mut b, cmp_imm);
        let cond = emit_inline(
            &mut b,
            OpCode::ICmp,
            pure,
            n_param.raw(),
            cmp_c.raw(),
            cmp_pred.as_u32(),
            TY_BOOL,
        );
        emit_inline(&mut b, OpCode::Branch, term, cond.raw(), bb_base.raw(), bb_rec.raw(), TY_UNIT);
        b.add_edge(bb_entry, bb_base);
        b.add_edge(bb_entry, bb_rec);

        b.switch_to_block(bb_base);
        emit_inline(&mut b, OpCode::Jump, term, bb_merge.raw(), 0, 0, TY_UNIT);
        b.add_edge(bb_base, bb_merge);

        b.switch_to_block(bb_rec);
        let one = emit_i64(&mut b, 1);
        let n_minus_1 = emit_inline(&mut b, OpCode::ISub, pure, n_param.raw(), one.raw(), 0, TY_I64);
        let call_1 = emit_inline(
            &mut b,
            OpCode::Call,
            NodeFlags::EMPTY,
            1,
            n_minus_1.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        );
        let two = emit_i64(&mut b, 2);
        let n_minus_2 = emit_inline(&mut b, OpCode::ISub, pure, n_param.raw(), two.raw(), 0, TY_I64);
        let call_2 = if ext_second_call {
            let (arg_off, arg_len) = b.push_ext_operands(&[n_minus_2.raw()]);
            b.emit(
                UpqNode::new(OpCode::Call, ext_meta, NodeFlags::EMPTY, 1, arg_off, arg_len),
                TY_I64,
                DebugSpan::DUMMY,
            )
        } else {
            emit_inline(
                &mut b,
                OpCode::Call,
                NodeFlags::EMPTY,
                1,
                n_minus_2.raw(),
                NodeId::NONE.raw(),
                TY_I64,
            )
        };
        let rec_sum = emit_inline(&mut b, OpCode::IAdd, pure, call_1.raw(), call_2.raw(), 0, TY_I64);
        emit_inline(&mut b, OpCode::Jump, term, bb_merge.raw(), 0, 0, TY_UNIT);
        b.add_edge(bb_rec, bb_merge);

        b.switch_to_block(bb_merge);
        let (phi_off, phi_len) =
            b.push_ext_operands(&[bb_base.raw(), n_param.raw(), bb_rec.raw(), rec_sum.raw()]);
        let phi_res = b.emit(
            UpqNode::new(OpCode::Phi, ext_meta, pure, phi_off, phi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_inline(&mut b, OpCode::Return, term, phi_res.raw(), 0, 0, TY_UNIT);

        push_i64_fn(&mut module, "fib", 1, b.finish(1, 1));
        if let Some(pname) = param_name {
            module.fn_param_names.insert(1, vec![String::from(pname)]);
        }
        (module, [n_minus_1, n_minus_2, rec_sum])
    }

    #[test]
    fn proof_erasure_i128_boundary_cases_are_sound_and_fail_closed() {
        let (min, max) = (i64::MIN as i128, i64::MAX as i128);
        assert!(can_erase_overflow(ArithOp::Add, (0, max - 1), (0, 1)));
        assert!(!can_erase_overflow(ArithOp::Add, (0, max), (0, 1)));
        assert!(can_erase_overflow(ArithOp::Add, (min + 1, 0), (-1, 0)));
        assert!(!can_erase_overflow(ArithOp::Add, (min, 0), (-1, 0)));
        assert!(can_erase_overflow(ArithOp::Sub, (min + 1, max), (0, 1)));
        assert!(!can_erase_overflow(ArithOp::Sub, (min, 0), (1, 1)));
        assert!(!can_erase_overflow(ArithOp::Sub, (0, max), (-1, 0)));
        assert!(can_erase_overflow(ArithOp::Mul, (-1_000, 1_000), (-1_000, 1_000)));
        assert!(!can_erase_overflow(ArithOp::Mul, (min, min), (-1, -1)));
        assert!(!can_erase_overflow(ArithOp::Mul, (max, max), (2, 2)));
        assert!(can_erase_overflow(ArithOp::Div, (-1_000, 1_000), (1, 100)));
        assert!(!can_erase_overflow(ArithOp::Div, (-1_000, 1_000), (-1, 1)));
        assert!(!can_erase_overflow(ArithOp::Div, (min, min), (-1, -1)));
        assert!(can_erase_overflow(ArithOp::Rem, (min, max), (2, 100)));
        assert!(!can_erase_overflow(ArithOp::Rem, (min, max), (-2, 2)));
        assert!(!can_erase_overflow(ArithOp::Rem, (min, min), (-1, -1)));
        assert!(!can_erase_overflow(ArithOp::Add, (10, 5), (0, 1)));
        assert!(!can_erase_overflow(ArithOp::Add, (i128::MAX, i128::MAX), (1, 1)));
        assert!(!can_erase_overflow(ArithOp::Mul, (i128::MAX, i128::MAX), (2, 2)));
    }

    #[test]
    fn emitted_single_crate_passes_10000_bps_audit_and_proof_erasure() {
        let (module, certs) = sample_module_with_add();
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

        let checked_src = emit_single_crate_rust0(&module, &[]);
        assert!(checked_src.contains(
            "100i64.checked_add(250i64).ok_or(DomainError::ArithmeticOverflow)?"
        ));
        let checked_report = audit_rust0_masterpiece(&checked_src);
        assert!(checked_report.violations.is_empty(), "{:?}", checked_report.violations);
        assert_eq!(checked_report.score_bps, MASTERPIECE_MAX_BPS);
    }

    #[test]
    fn ejected_three_zone_workspace_is_acyclic_and_passes_audit() {
        let (module, certs) = sample_module_with_add();
        let workspace = emit_masterpiece_rust0(&module, &certs);

        for path in [
            "Cargo.toml",
            "core_domain/Cargo.toml",
            "core_domain/src/lib.rs",
            "app_workflow/Cargo.toml",
            "app_workflow/src/lib.rs",
            "host_runtime/Cargo.toml",
            "host_runtime/src/main.rs",
        ] {
            assert!(workspace.files.contains_key(path), "missing file: {path}");
        }

        let root_toml = &workspace.files["Cargo.toml"];
        assert!(root_toml.contains("[profile.release]"));
        assert!(root_toml.contains("opt-level = 3"));
        assert!(root_toml.contains("lto = \"fat\""));
        assert!(root_toml.contains("codegen-units = 1"));
        assert!(verify_three_zone_acyclic_deps(&workspace));
        assert!(
            workspace.files["app_workflow/src/lib.rs"]
                .contains("use core_domain::{LedgerDesign, DomainError};")
        );

        for rs_path in [
            "core_domain/src/lib.rs",
            "app_workflow/src/lib.rs",
            "host_runtime/src/main.rs",
        ] {
            let report = audit_rust0_masterpiece(&workspace.files[rs_path]);
            assert_eq!(
                report.score_bps, MASTERPIECE_MAX_BPS,
                "{rs_path} failed audit: {:?}",
                report.violations
            );
        }

        let host_main = &workspace.files["host_runtime/src/main.rs"];
        for needle in [
            "Untrusted<T>",
            "pub fn validate<F, E>",
            "catch_unwind",
            "HostPanicErr",
            "core_domain::main_entry",
        ] {
            assert!(host_main.contains(needle));
        }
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
        for rule in ["R01", "R02", "R03", "R04", "R07", "R15"] {
            assert!(ids.contains(rule));
        }
    }

    #[test]
    fn multiblock_cfg_with_icmp_branch_phi_and_recursive_call_passes_10000_bps_audit() {
        let (module, _) = build_fib_module("fib_recursive", CmpPred::LtS, 2, true, None);
        let src = emit_single_crate_rust0(&module, &[]);
        let report = audit_rust0_masterpiece(&src);
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        assert_eq!(report.score_bps, MASTERPIECE_MAX_BPS);
        assert!(report.is_masterpiece());

        assert!(src.contains("if p0 < 2i64 {"));
        assert!(src.contains("return Ok(p0);"));
        assert!(src.contains("p0.checked_sub(1i64).ok_or(DomainError::ArithmeticOverflow)?"));
        assert!(src.contains("p0.checked_sub(2i64).ok_or(DomainError::ArithmeticOverflow)?"));
        assert!(src.contains("fib(v"));
        assert!(!src.contains("match __pc"));
        assert!(!src.contains("let v0 = p0;"));
        assert!(!src.contains("DomainDesignState"));
        assert!(!src.contains("fused_checked_sum"));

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
        let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        let mut b = CfgBuilder::new();
        let (bb_entry, bb_loop, bb_exit) = (b.new_block(), b.new_block(), b.new_block());

        b.switch_to_block(bb_entry);
        let n_param = emit_inline(&mut b, OpCode::Param, pure, 0, 0, 0, TY_I64);
        emit_inline(&mut b, OpCode::Jump, term, bb_loop.raw(), 0, 0, TY_UNIT);
        b.add_edge(bb_entry, bb_loop);

        b.switch_to_block(bb_loop);
        let phi_placeholder = b.emit(
            UpqNode::new(OpCode::Phi, meta(OperandEnc::ExtSlice), pure, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let zero = emit_i64(&mut b, 0);
        let one = emit_i64(&mut b, 1);
        let cond = emit_inline(
            &mut b,
            OpCode::ICmp,
            pure,
            phi_placeholder.raw(),
            zero.raw(),
            CmpPred::GtS.as_u32(),
            TY_BOOL,
        );
        let dec = emit_inline(&mut b, OpCode::ISub, pure, phi_placeholder.raw(), one.raw(), 0, TY_I64);
        let (phi_off, phi_len) =
            b.push_ext_operands(&[bb_entry.raw(), n_param.raw(), bb_loop.raw(), dec.raw()]);
        emit_inline(&mut b, OpCode::Branch, term, cond.raw(), bb_loop.raw(), bb_exit.raw(), TY_UNIT);
        b.add_edge(bb_loop, bb_loop);
        b.add_edge(bb_loop, bb_exit);

        b.switch_to_block(bb_exit);
        emit_inline(&mut b, OpCode::Return, term, phi_placeholder.raw(), 0, 0, TY_UNIT);

        let mut arena = b.finish(1, 1);
        arena.nodes[phi_placeholder.raw() as usize].a = phi_off;
        arena.nodes[phi_placeholder.raw() as usize].b = phi_len;
        push_i64_fn(&mut module, "countdown", 1, arena);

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
        let (module, [n_minus_1, n_minus_2, rec_sum]) =
            build_fib_module("fib_proof_erased", CmpPred::LeS, 1, false, Some("n"));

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

        let checked_src = emit_single_crate_rust0(&module, &[]);
        assert!(checked_src.contains("pub fn fib(n: i64) -> Result<i64, DomainError> {"));
        assert!(checked_src.contains("n.checked_sub(1i64).ok_or(DomainError::ArithmeticOverflow)?"));
        assert!(!checked_src.contains("p0"));
        assert!(audit_rust0_masterpiece(&checked_src).is_masterpiece());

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
