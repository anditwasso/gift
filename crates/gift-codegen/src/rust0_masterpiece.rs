//! Ejectable Rust-0 code generation, compiler-derived range analysis,
//! and 16-rule (`R01`–`R16`) `10,000 bps` Static Quality Auditor.
//!
//! Strictly adheres to `docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`:
//! - `#![forbid(unsafe_code)]` across all generated crates and this module.
//! - Zero external crate dependencies (`std` + `gift_ir` only).
//! - Deterministic `BTreeMap` / `BTreeSet` symbol & file ordering (zero `HashMap`).
//! - Zero `#[allow(...)]` or `#![allow(...)]` suppression attributes.
//! - Checked `i128` interval arithmetic for overflow-check erasure.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::{
    BuiltinIntrinsic, CmpPred, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64,
    TY_UNIT, UpqModule,
};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode};

const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];
const I64_MIN_128: i128 = i64::MIN as i128;
const I64_MAX_128: i128 = i64::MAX as i128;
const MUST_USE_ATTR: &str = "#[must_use = \"domain result must be handled\"]";
const DERIVE_COPY_EQ: &str = "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]";

/// Maximum deterministic quality score in basis points (`100.00%`).
pub const MASTERPIECE_MAX_BPS: u32 = 10_000;
/// Total number of hard Clippy Pedantic & Rust-0 contract rules (`R01`–`R16`).
pub const MASTERPIECE_RULE_COUNT: u32 = 16;

// ============================================================================
// 1. Compiler-derived range records and checked i128 interval arithmetic
// ============================================================================

/// Compiler-supplied closed integer interval metadata attached to a GPQ-SSA node.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct VerifiedRangeCert {
    pub node_id: u32,
    pub min: i128,
    pub max: i128,
    pub proof_cert_id: String,
}

/// Signed 64-bit integer arithmetic operations eligible for check erasure.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ArithOp {
    Add = 0,
    Sub = 1,
    Mul = 2,
    Div = 3,
    Rem = 4,
}

const ARITH_METHODS: [(&str, &str); 5] = [
    ("wrapping_add", "checked_add"),
    ("wrapping_sub", "checked_sub"),
    ("wrapping_mul", "checked_mul"),
    ("wrapping_div", "checked_div"),
    ("wrapping_rem", "checked_rem"),
];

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
        ARITH_METHODS[self as usize].0
    }

    /// Returns the fail-closed `checked_*` method name used when proof is absent.
    #[must_use]
    pub const fn checked_method(self) -> &'static str {
        ARITH_METHODS[self as usize].1
    }
}

#[must_use]
const fn interval_fits_i64(lo: i128, hi: i128) -> bool {
    lo <= hi && lo >= I64_MIN_128 && hi <= I64_MAX_128
}

/// Fail-closed `i128` interval arithmetic check for overflow-check erasure.
#[must_use]
pub fn can_erase_overflow(op: ArithOp, lhs: (i128, i128), rhs: (i128, i128)) -> bool {
    if lhs.0 > lhs.1 || rhs.0 > rhs.1 {
        return false;
    }
    let corners = |f: fn(i128, i128) -> Option<i128>| {
        let v = [
            f(lhs.0, rhs.0)?,
            f(lhs.0, rhs.1)?,
            f(lhs.1, rhs.0)?,
            f(lhs.1, rhs.1)?,
        ];
        Some((*v.iter().min()?, *v.iter().max()?))
    };
    let div_hazard =
        (rhs.0 <= 0 && rhs.1 >= 0) || (lhs.0 <= I64_MIN_128 && rhs.0 <= -1 && rhs.1 >= -1);
    let bounds = || -> Option<(i128, i128)> {
        match op {
            ArithOp::Add => Some((lhs.0.checked_add(rhs.0)?, lhs.1.checked_add(rhs.1)?)),
            ArithOp::Sub => Some((lhs.0.checked_sub(rhs.1)?, lhs.1.checked_sub(rhs.0)?)),
            ArithOp::Mul => corners(i128::checked_mul),
            ArithOp::Div => (!div_hazard).then(|| corners(i128::checked_div)).flatten(),
            ArithOp::Rem if !div_hazard => {
                let bound = rhs
                    .0
                    .checked_abs()?
                    .max(rhs.1.checked_abs()?)
                    .checked_sub(1)?;
                Some((bound.checked_neg()?, bound))
            }
            ArithOp::Rem => None,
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
            op_cert_id.unwrap_or(&lc.proof_cert_id),
        );
    }
    format!(
        "{lhs_expr}.{}({rhs_expr}).ok_or(DomainError::ArithmeticOverflow)?",
        op.checked_method()
    )
}

#[must_use]
fn format_wrapping_arith(op: ArithOp, lhs: &str, rhs: &str, cert_id: &str) -> String {
    format!(
        "{lhs}.{}({rhs}) /* proof_cert: {} */",
        op.wrapping_method(),
        sanitize_comment_token(cert_id)
    )
}

// ============================================================================
// 2. Full 9-Pass Ejectable Masterpiece Rust-0 & 3-Zone Workspace Emitter
// ============================================================================

/// Deterministic 3-Zone Acyclic Rust 2024 Workspace produced by [`emit_masterpiece_rust0`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EjectedWorkspace {
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum TypeLayoutKind {
    UnitNewtype,
    Record,
    DesignState,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct BorrowElidedSig {
    fn_def_id: u64,
    rust_name: String,
    params: Vec<(String, String)>,
    ret_ty: String,
    is_entry: bool,
    is_const_candidate: bool,
}

/// Executes the full 9-pass Rust-0 Masterpiece pipeline and emits a complete,
/// compilable 3-Zone Acyclic Rust 2024 Workspace.
#[must_use]
pub fn emit_masterpiece_rust0(module: &UpqModule, certs: &[VerifiedRangeCert]) -> EjectedWorkspace {
    let (core_lib, primary_design) = emit_single_crate_with_design_name(module, certs, true);
    let _core_audit = audit_rust0_masterpiece(&core_lib);
    pass9_crate_emitter(
        core_lib,
        emit_zone_b_app_workflow(module, &primary_design),
        emit_zone_c_host_runtime(module),
    )
}

/// Emits a standalone, `#![no_std]` + `#![forbid(unsafe_code)]` Rust 2024 Zone A
/// library crate source passing all 16 rules (`10,000 bps`) of [`audit_rust0_masterpiece`].
#[must_use]
pub fn emit_single_crate_rust0(module: &UpqModule, certs: &[VerifiedRangeCert]) -> String {
    emit_single_crate_with_design_name(module, certs, false).0
}

#[must_use]
fn module_display_name(module: &UpqModule) -> &str {
    match module.name.trim() {
        "" => "gift_domain",
        t => t,
    }
}

#[must_use]
fn alloc_unique_name(
    used: &mut BTreeSet<String>,
    base: String,
    mut alt: impl FnMut(&str, usize) -> String,
) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    for n in 0usize.. {
        let cand = alt(&base, n);
        if used.insert(cand.clone()) {
            return cand;
        }
    }
    unreachable!()
}

#[must_use]
fn emit_single_crate_with_design_name(
    module: &UpqModule,
    certs: &[VerifiedRangeCert],
    for_workspace: bool,
) -> (String, String) {
    let mut out = String::with_capacity(8192);
    let (mod_display, emit_fused_sum) = (
        module_display_name(module),
        module_uses_slice_or_array_sum(module),
    );
    let cert_index: BTreeMap<u32, &VerifiedRangeCert> =
        certs.iter().map(|c| (c.node_id, c)).collect();

    let _ = writeln!(
        out,
        "#![no_std]\n#![forbid(unsafe_code)]\n//! Zone A Rust-0 Masterpiece domain core generated for `{mod_display}`.\n"
    );
    pass7_error_ergonomics(&mut out);
    let (primary_design_opt, type_names) = pass5_zero_heap_types(&mut out, module, for_workspace);
    let lowered_sigs = pass1_borrow_elision(module, &type_names, emit_fused_sum);
    let fn_map: BTreeMap<u64, &BorrowElidedSig> =
        lowered_sigs.iter().map(|s| (s.fn_def_id, s)).collect();
    let mut entry_sig = None;
    for sig in &lowered_sigs {
        if sig.is_entry {
            entry_sig = Some(sig);
        }
        emit_lowered_function(
            &mut out,
            module,
            &type_names,
            sig,
            module.find_fn_by_id(sig.fn_def_id),
            &cert_index,
            &fn_map,
        );
    }
    if emit_fused_sum {
        let _ = writeln!(
            out,
            "/// Single-pass zero-allocation streaming accumulator over a borrowed slice.\n#[inline]\n{MUST_USE_ATTR}\npub fn fused_checked_sum(values: &[i64]) -> Result<i64, DomainError> {{\n    values.iter().copied().try_fold(0i64, |acc, item| {{\n        acc.checked_add(item).ok_or(DomainError::ArithmeticOverflow)\n    }})\n}}\n"
        );
    }
    let primary_design = primary_design_opt.unwrap_or_else(|| String::from("DomainDesignState"));
    if for_workspace
        || entry_sig.is_some_and(|s| s.params.is_empty() && (s.ret_ty == "i64" || s.ret_ty == "()"))
    {
        emit_main_entry(&mut out, entry_sig, &primary_design);
    }
    (normalize_whitespace(&out), primary_design)
}

fn pass1_borrow_elision(
    module: &UpqModule,
    type_names: &BTreeMap<u32, String>,
    emit_fused_sum: bool,
) -> Vec<BorrowElidedSig> {
    let mut used_names = BTreeSet::from([String::from("main_entry")]);
    if emit_fused_sum {
        used_names.insert(String::from("fused_checked_sum"));
    }
    let mut result = Vec::with_capacity(module.fn_sigs.len());
    for sig in &module.fn_sigs {
        if BuiltinIntrinsic::from_name(&sig.name).is_some() {
            continue;
        }
        let rust_name = alloc_unique_name(&mut used_names, sanitize_fn_ident(&sig.name), |b, n| {
            if n == 0 {
                format!("{b}_{}", sig.fn_def_id)
            } else {
                format!("{b}_{}_{n}", sig.fn_def_id)
            }
        });
        let mut used_params = BTreeSet::from([rust_name.clone()]);
        let params = sig
            .param_types
            .iter()
            .enumerate()
            .map(|(idx, &ty_id)| {
                let base = module
                    .param_name(sig.fn_def_id, idx)
                    .map_or_else(|| format!("p{idx}"), |r| sanitize_param_ident(r, idx));
                let pname = alloc_unique_name(&mut used_params, base, |b, n| {
                    if n == 0 {
                        format!("{b}_{idx}")
                    } else {
                        format!("{b}_{idx}_{n}")
                    }
                });
                (pname, map_rust_type_named(type_names, ty_id, false))
            })
            .collect();
        result.push(BorrowElidedSig {
            fn_def_id: sig.fn_def_id,
            rust_name,
            params,
            ret_ty: map_rust_type_named(type_names, sig.ret_type, true),
            is_entry: module.entry_fn_id == Some(sig.fn_def_id) || sig.name == "main",
            is_const_candidate: pass6_is_const_fn_candidate(
                sig,
                module.find_fn_by_id(sig.fn_def_id),
            ),
        });
    }
    result
}

fn pass5_zero_heap_types(
    out: &mut String,
    module: &UpqModule,
    require_design: bool,
) -> (Option<String>, BTreeMap<u32, String>) {
    let (mut primary_design, mut used_types, mut type_names) = (
        None,
        BTreeSet::from([String::from("DomainError")]),
        BTreeMap::new(),
    );
    for info in &module.types {
        if is_primitive_type(info) || module.is_port_type(info.id) {
            continue;
        }
        let name = alloc_unique_name(&mut used_types, sanitize_type_ident(&info.name), |b, n| {
            if n == 0 {
                format!("{b}{}", info.id.raw())
            } else {
                format!("{b}{}_{n}", info.id.raw())
            }
        });
        type_names.insert(info.id.raw(), name);
    }
    for info in &module.types {
        let Some(name) = type_names.get(&info.id.raw()).cloned() else {
            continue;
        };
        match classify_type_layout(info) {
            TypeLayoutKind::UnitNewtype => emit_unit_newtype(out, &name),
            TypeLayoutKind::Record => match module.fields_of(info.id) {
                Some(fields) if !fields.is_empty() => {
                    let spec: Vec<_> = fields
                        .iter()
                        .enumerate()
                        .map(|(i, (raw, fty))| {
                            let (fname, rty) = (
                                sanitize_field_ident(raw, i),
                                map_rust_type_named(&type_names, *fty, false),
                            );
                            let (init, fdoc) = (
                                default_value_for_rust_ty(&rty),
                                format!("Record field `{fname}`."),
                            );
                            (fname, rty, fdoc, init)
                        })
                        .collect();
                    emit_repr_c_record(
                        out,
                        &format!("Source-faithful `#[repr(C)]` value record `{name}`."),
                        &name,
                        &spec,
                    );
                }
                _ => emit_zero_pad_record(out, &name, info.field_count),
            },
            TypeLayoutKind::DesignState => {
                emit_design_state_struct(out, &name);
                primary_design.get_or_insert(name);
            }
        }
    }
    if primary_design.is_none() && require_design {
        let fallback = String::from("DomainDesignState");
        emit_design_state_struct(out, &fallback);
        primary_design = Some(fallback);
    }
    (primary_design, type_names)
}

fn emit_repr_c_record(
    out: &mut String,
    doc: &str,
    name: &str,
    fields: &[(String, String, String, String)],
) {
    let _ = writeln!(
        out,
        "/// {doc}\n#[repr(C)]\n{DERIVE_COPY_EQ}\npub struct {name} {{"
    );
    for (fname, fty, fdoc, _) in fields {
        let _ = writeln!(out, "    /// {fdoc}\n    pub {fname}: {fty},");
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl {name} {{\n    /// Constructs a zero-initialized `{name}`.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new() -> Self {{\n        Self {{"
    );
    for (fname, _, _, init) in fields {
        let _ = writeln!(out, "            {fname}: {init},");
    }
    out.push_str("        }\n    }\n}\n\n");
    emit_default_impl(out, name, "Self::new()");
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

fn emit_default_impl(out: &mut String, name: &str, init_expr: &str) {
    let _ = write!(
        out,
        "impl Default for {name} {{\n    #[inline]\n    fn default() -> Self {{ {init_expr} }}\n}}\n\n"
    );
}

fn emit_unit_newtype(out: &mut String, name: &str) {
    let _ = write!(
        out,
        "/// Zero-overhead `#[repr(transparent)]` dimensional unit newtype.\n#[repr(transparent)]\n#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]\npub struct {name}(pub i64);\n\nimpl {name} {{\n    /// Constructs a new `{name}` in constant time.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new(raw: i64) -> Self {{ Self(raw) }}\n\n    /// Returns the underlying `i64` scalar.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn raw(self) -> i64 {{ self.0 }}\n}}\n\n"
    );
    emit_default_impl(out, name, "Self::new(0)");
}

fn emit_zero_pad_record(out: &mut String, name: &str, field_count: u32) {
    const SPECS: [(&str, &str, u32); 4] = [
        ("field_i64", "i64", 8),
        ("field_u32", "u32", 4),
        ("field_u16", "u16", 2),
        ("field_u8", "u8", 1),
    ];
    let mut raw: Vec<_> = (0..field_count.clamp(2, 6))
        .map(|i| {
            let (p, ty, al) = SPECS[(i % 4) as usize];
            (format!("{p}_{i}"), ty, al)
        })
        .collect();
    raw.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    let fields: Vec<_> = raw
        .into_iter()
        .map(|(f, ty, al)| {
            (
                f,
                String::from(ty),
                format!("Alignment: {al} bytes."),
                String::from("0"),
            )
        })
        .collect();
    emit_repr_c_record(
        out,
        "Zero-padding `#[repr(C)]` value record with natural-alignment descending fields.",
        name,
        &fields,
    );
}

fn emit_design_state_struct(out: &mut String, name: &str) {
    let _ = write!(
        out,
        "/// Cache-line-aligned `#[repr(C, align(64))]` Zone A `design` state root.\n#[repr(C, align(64))]\n{DERIVE_COPY_EQ}\npub struct {name} {{\n    /// Monotonic state epoch counter.\n    pub epoch: u64,\n    /// Primary signed accumulator.\n    pub accumulator: i64,\n}}\n\nimpl {name} {{\n    /// Creates a fresh zero-initialized `{name}`.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new() -> Self {{ Self {{ epoch: 0, accumulator: 0 }} }}\n\n    /// Advances the state in place without heap allocation.\n    #[inline(always)]\n    {MUST_USE_ATTR}\n    pub fn step_in_place(&mut self, delta: i64) -> Result<i64, DomainError> {{\n        let next = self.accumulator.checked_add(delta).ok_or(DomainError::ArithmeticOverflow)?;\n        self.accumulator = next;\n        self.epoch = self.epoch.wrapping_add(1);\n        Ok(next)\n    }}\n}}\n\n"
    );
    emit_default_impl(out, name, "Self::new()");
}

fn pass6_is_const_fn_candidate(sig: &IrFnSig, arena: Option<&UpqFunctionArena>) -> bool {
    sig.declared_effects.is_empty()
        && arena.is_some_and(|a| {
            a.block_spans.len() <= 1
                && a.nodes.iter().all(|n| {
                    matches!(
                        n.opcode(),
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
        })
}

/// Shared `#![no_std]` `#[repr(u8)]` error enum template used by Zone A and Zone C.
fn emit_repr_u8_error_enum(
    out: &mut String,
    doc: &str,
    name: &str,
    variants: &[(&str, u8, &str, &str, &str)],
) {
    let _ = writeln!(
        out,
        "/// {doc}\n#[repr(u8)]\n{DERIVE_COPY_EQ}\npub enum {name} {{"
    );
    for &(v, d, _, vdoc, _) in variants {
        let _ = writeln!(out, "    /// {vdoc}\n    {v} = {d},");
    }
    let _ = writeln!(out, "}}\n\nimpl {name} {{");
    for &(v, _, ctor, _, msg) in variants {
        let _ = writeln!(
            out,
            "    /// Cold constructor for {msg}.\n    #[cold]\n    {MUST_USE_ATTR}\n    pub const fn {ctor}() -> Self {{ Self::{v} }}"
        );
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl core::fmt::Display for {name} {{\n    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{\n        match self {{"
    );
    for &(v, _, _, _, msg) in variants {
        let _ = writeln!(out, "            Self::{v} => f.write_str(\"{msg}\"),");
    }
    let _ = writeln!(
        out,
        "        }}\n    }}\n}}\n\nimpl core::error::Error for {name} {{}}\n"
    );
}

fn pass7_error_ergonomics(out: &mut String) {
    const VARIANTS: &[(&str, u8, &str, &str, &str)] = &[
        (
            "ArithmeticOverflow",
            0,
            "overflow",
            "Checked signed integer arithmetic overflow.",
            "arithmetic overflow",
        ),
        (
            "DivisionByZero",
            1,
            "division_by_zero",
            "Checked integer division or remainder by zero.",
            "division by zero",
        ),
        (
            "InvalidInput",
            2,
            "invalid_input",
            "Ingress validation or domain precondition failure.",
            "invalid domain input",
        ),
        (
            "ContractViolation",
            3,
            "contract_violation",
            "Runtime contract or trap boundary violation.",
            "contract violation",
        ),
    ];
    emit_repr_u8_error_enum(
        out,
        "Compact `#![no_std]` domain error enum (`#[repr(u8)]`).",
        "DomainError",
        VARIANTS,
    );
}

#[must_use]
fn pass9_crate_emitter(core_lib: String, app_lib: String, host_main: String) -> EjectedWorkspace {
    let pkg = |name: &str, deps: &[&str]| {
        let mut s = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n"
        );
        for dep in deps {
            let _ = writeln!(s, "{dep} = {{ path = \"../{dep}\" }}");
        }
        s
    };
    let root = "[workspace]\nresolver = \"3\"\nmembers = [\"core_domain\", \"app_workflow\", \"host_runtime\"]\n\n[profile.release]\nopt-level = 3\nlto = \"fat\"\ncodegen-units = 1\n";
    EjectedWorkspace {
        files: BTreeMap::from([
            (String::from("Cargo.toml"), String::from(root)),
            (
                String::from("core_domain/Cargo.toml"),
                pkg("core_domain", &[]),
            ),
            (String::from("core_domain/src/lib.rs"), core_lib),
            (
                String::from("app_workflow/Cargo.toml"),
                pkg("app_workflow", &["core_domain"]),
            ),
            (String::from("app_workflow/src/lib.rs"), app_lib),
            (
                String::from("host_runtime/Cargo.toml"),
                pkg("host_runtime", &["core_domain", "app_workflow"]),
            ),
            (String::from("host_runtime/src/main.rs"), host_main),
        ]),
    }
}

#[must_use]
fn emit_zone_b_app_workflow(module: &UpqModule, design: &str) -> String {
    let mod_display = module_display_name(module);
    normalize_whitespace(&format!(
        "#![forbid(unsafe_code)]\n//! Zone B workflow orchestration and `Outcome4` error mapping for `{mod_display}`.\n\n\
         use core_domain::{{{design}, DomainError}};\n\n\
         /// Four-way `GFABI1` outcome discriminant (`#[repr(u8)]`).\n#[repr(u8)]\n{DERIVE_COPY_EQ}\npub enum Outcome4Tag {{\n    Ok = 0,\n    TypedErr = 1,\n    BoundedAbort = 2,\n    HostPanic = 3,\n}}\n\n\
         /// Typed four-way Zone B workflow outcome.\n{DERIVE_COPY_EQ}\npub enum Outcome4<T> {{\n    Ok(T),\n    TypedErr(DomainError),\n    BoundedAbort(u32),\n    HostPanic(u32),\n}}\n\n\
         impl<T> Outcome4<T> {{\n    #[inline]\n    {MUST_USE_ATTR}\n    pub fn from_domain_result(res: Result<T, DomainError>) -> Self {{\n        match res {{ Ok(value) => Self::Ok(value), Err(err) => Self::TypedErr(err) }}\n    }}\n\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn tag(&self) -> Outcome4Tag {{\n        match self {{\n            Self::Ok(_) => Outcome4Tag::Ok,\n            Self::TypedErr(_) => Outcome4Tag::TypedErr,\n            Self::BoundedAbort(_) => Outcome4Tag::BoundedAbort,\n            Self::HostPanic(_) => Outcome4Tag::HostPanic,\n        }}\n    }}\n}}\n\n\
         #[inline]\n{MUST_USE_ATTR}\npub fn run_domain_workflow() -> Outcome4<i64> {{\n    Outcome4::from_domain_result(core_domain::main_entry())\n}}\n\n\
         #[inline]\n{MUST_USE_ATTR}\npub fn step_workflow(state: &mut {design}, delta: i64) -> Outcome4<i64> {{\n    Outcome4::from_domain_result(state.step_in_place(delta))\n}}\n"
    ))
}

#[must_use]
fn emit_zone_c_host_runtime(module: &UpqModule) -> String {
    const VARIANTS: &[(&str, u8, &str, &str, &str)] = &[(
        "ContainedPanic",
        1,
        "sanitized",
        "Unwind caught and sanitized at the Zone C boundary.",
        "sanitized host panic",
    )];
    let mod_display = module_display_name(module);
    let mut src = format!(
        "#![forbid(unsafe_code)]\n//! Zone C host runtime with ingress taint sanitization and panic firewall for `{mod_display}`.\n\n\
         use app_workflow::Outcome4;\nuse core_domain::DomainError;\nuse std::panic::{{AssertUnwindSafe, catch_unwind}};\nuse std::process::ExitCode;\n\n"
    );
    emit_repr_u8_error_enum(
        &mut src,
        "Sanitized Zone C panic error returned when the panic firewall catches an unwind.",
        "HostPanicErr",
        VARIANTS,
    );
    let _ = write!(
        src,
        "/// Zone C ingress taint wrapper enforcing explicit validation before Zone A/B entry.\n#[repr(transparent)]\n{DERIVE_COPY_EQ}\npub struct Untrusted<T>(T);\n\n\
         impl<T> Untrusted<T> {{\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new(raw: T) -> Self {{ Self(raw) }}\n\n    #[inline]\n    {MUST_USE_ATTR}\n    pub fn validate<F, E>(self, validator: F) -> Result<T, E>\n    where F: FnOnce(T) -> Result<T, E> {{ validator(self.0) }}\n}}\n\n\
         {MUST_USE_ATTR}\npub fn run_panic_firewall<T, F>(f: F) -> Result<T, HostPanicErr>\nwhere F: FnOnce() -> T {{\n    catch_unwind(AssertUnwindSafe(f)).map_err(|_| HostPanicErr::sanitized())\n}}\n\n\
         fn main() -> ExitCode {{\n    if Untrusted::new(0i64).validate(|v| -> Result<i64, DomainError> {{ Ok(v) }}).is_err() {{ return ExitCode::FAILURE; }}\n    match run_panic_firewall(core_domain::main_entry) {{\n        Ok(res) => match Outcome4::from_domain_result(res) {{\n            Outcome4::Ok(_) => ExitCode::SUCCESS,\n            Outcome4::TypedErr(_) | Outcome4::BoundedAbort(_) | Outcome4::HostPanic(_) => ExitCode::FAILURE,\n        }},\n        Err(_panic_err) => ExitCode::FAILURE,\n    }}\n}}\n"
    );
    normalize_whitespace(&src)
}

// ============================================================================
// 3. Shared IR-to-Rust Expression & Statement Lowering
// ============================================================================

const INFIX_BITOPS: &[(OpCode, &str)] = &[
    (OpCode::BitAnd, "&"),
    (OpCode::BitOr, "|"),
    (OpCode::BitXor, "^"),
    (OpCode::ShrS, ">>"),
];

#[derive(Debug, Clone)]
struct InlinedExpr {
    expr: String,
    depth: u8,
    clear_ty: bool,
    fallible: bool,
    direct_result_qmark: bool,
    needs_infix_parens: bool,
}

impl InlinedExpr {
    const fn pure(expr: String, depth: u8, needs_infix_parens: bool) -> Self {
        Self {
            expr,
            depth,
            clear_ty: true,
            fallible: false,
            direct_result_qmark: false,
            needs_infix_parens,
        }
    }
}

struct FnEmitCtx<'a> {
    module: &'a UpqModule,
    type_names: &'a BTreeMap<u32, String>,
    sig: &'a BorrowElidedSig,
    arena: &'a UpqFunctionArena,
    certs: &'a BTreeMap<u32, &'a VerifiedRangeCert>,
    fn_map: &'a BTreeMap<u64, &'a BorrowElidedSig>,
    used_nodes: &'a BTreeSet<u32>,
    use_counts: BTreeMap<u32, u32>,
    node_names: BTreeMap<u32, String>,
    inlined_exprs: BTreeMap<u32, InlinedExpr>,
}

impl FnEmitCtx<'_> {
    fn is_live(&self, id: u32, op: OpCode) -> bool {
        self.used_nodes.contains(&id) || is_root_op(op)
    }

    fn push_operands(&self, node: UpqNode, out: &mut Vec<u32>) {
        out.clear();
        push_node_operands(self.arena, node, self.fn_map, &self.sig.ret_ty, out);
    }

    fn node_var(&self, id: u32) -> String {
        self.node_names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("val_{id}"))
    }

    fn const_i64(&self, id: u32) -> Option<i64> {
        self.arena
            .nodes
            .get(id as usize)
            .filter(|n| n.opcode() == Some(OpCode::ConstInt))
            .map(|&n| node_imm_i64(n))
    }

    fn inlined_str(&self, id: u32, wrap: bool) -> Option<String> {
        let e = self.inlined_exprs.get(&id)?;
        Some(if wrap && e.needs_infix_parens {
            format!("({})", e.expr)
        } else {
            e.expr.clone()
        })
    }

    fn val_expr(&self, id: u32) -> String {
        inline_atom_expr_with_mode(self, id, false)
            .or_else(|| self.inlined_str(id, false))
            .unwrap_or_else(|| self.node_var(id))
    }

    fn val_operand(&self, id: u32) -> String {
        self.inlined_str(id, true)
            .unwrap_or_else(|| self.val_expr(id))
    }

    fn val_receiver(&self, id: u32) -> String {
        if let Some(atom) = inline_atom_expr_with_mode(self, id, true) {
            return if atom.starts_with('-') {
                format!("({atom})")
            } else {
                atom
            };
        }
        self.inlined_str(id, true)
            .unwrap_or_else(|| self.node_var(id))
    }
    fn node_ty(&self, idx: usize, node: UpqNode) -> String {
        match node.opcode() {
            Some(OpCode::ICmp | OpCode::ConstBool) => String::from("bool"),
            Some(OpCode::ConstUnit) => String::from("()"),
            Some(OpCode::Param) => self
                .sig
                .params
                .get(node.a as usize)
                .map_or_else(|| String::from("i64"), |(_, ty)| ty.clone()),
            Some(OpCode::Call | OpCode::TailCall) => self
                .fn_map
                .get(&u64::from(node.a))
                .map_or_else(|| String::from("i64"), |c| c.ret_ty.clone()),
            Some(op) if op == OpCode::ConstInt || is_int_arith_op(op) || is_bitwise_op(op) => {
                String::from("i64")
            }
            _ => map_rust_type_named(
                self.type_names,
                self.arena.types.get(idx).copied().unwrap_or(TY_I64),
                false,
            ),
        }
    }
}

fn emit_lowered_function(
    out: &mut String,
    module: &UpqModule,
    type_names: &BTreeMap<u32, String>,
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
    let params_str = sig
        .params
        .iter()
        .enumerate()
        .map(|(i, (p, ty))| {
            format!(
                "{}{p}: {ty}",
                if used_params.contains(&idx_u32(i)) {
                    ""
                } else {
                    "_"
                }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let const_kw = if sig.is_const_candidate { "const " } else { "" };
    let _ = writeln!(
        out,
        "/// Lowered Zone A function `{}`.\n#[inline]\n{MUST_USE_ATTR}\npub {const_kw}fn {}({params_str}) -> Result<{}, DomainError> {{",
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
    let mut ctx = FnEmitCtx {
        module,
        type_names,
        sig,
        arena,
        certs,
        fn_map,
        used_nodes: &used_nodes,
        use_counts: collect_node_use_counts(arena, fn_map, &sig.ret_ty, &used_nodes),
        node_names: build_semantic_node_names(module, type_names, sig, arena, fn_map, &used_nodes),
        inlined_exprs: BTreeMap::new(),
    };
    ctx.inlined_exprs = collect_inlined_exprs(&ctx, &BTreeSet::new(), true);
    for (s_idx, &s_node) in arena.nodes.iter().enumerate() {
        let sid = idx_u32(s_idx);
        if s_node.opcode() == Some(OpCode::StackSlot)
            && arena
                .nodes
                .iter()
                .any(|n| matches!(n.opcode(), Some(OpCode::Load | OpCode::Store)) && n.a == sid)
        {
            let _ = writeln!(out, "    let mut __slot_{sid}: i64 = 0;");
        }
    }
    let multi = arena.block_spans.len() > 1
        || (!arena.block_spans.is_empty()
            && arena.nodes.iter().any(|n| {
                matches!(
                    n.opcode(),
                    Some(OpCode::Branch | OpCode::Jump | OpCode::Phi)
                )
            }));
    if multi {
        if !try_emit_structured_cfg_body(out, &ctx) {
            emit_multiblock_cfg_body(out, &mut ctx);
        }
    } else {
        emit_straight_line_body(out, &ctx);
    }
    out.push_str("}\n\n");
}

fn emit_binop_expr(
    ctx: &FnEmitCtx<'_>,
    node_id: u32,
    node: UpqNode,
    opcode: OpCode,
) -> Option<String> {
    if let Some(arith_op) = ArithOp::from_opcode(opcode) {
        let (lhs, rhs) = (ctx.val_receiver(node.a), ctx.val_expr(node.b));
        let (lc, rc, oc) = (
            ctx.certs.get(&node.a).copied(),
            ctx.certs.get(&node.b).copied(),
            ctx.certs.get(&node_id).copied(),
        );
        if let Some(c) = oc
            && interval_fits_i64(c.min, c.max)
            && is_div_rem_divisor_safe(arith_op, ctx, node.b, rc)
        {
            return Some(format_wrapping_arith(
                arith_op,
                &lhs,
                &rhs,
                &c.proof_cert_id,
            ));
        }
        let oc_id = oc.map(|c| c.proof_cert_id.as_str());
        let iv = |id, cert: Option<&VerifiedRangeCert>| {
            cert.map(|c| (c.min, c.max))
                .or_else(|| ctx.const_i64(id).map(|v| (i128::from(v), i128::from(v))))
        };
        if (lc.is_some() || rc.is_some())
            && let (Some(li), Some(ri)) = (iv(node.a, lc), iv(node.b, rc))
            && can_erase_overflow(arith_op, li, ri)
        {
            let cid = oc_id
                .or_else(|| lc.map(|c| c.proof_cert_id.as_str()))
                .or_else(|| rc.map(|c| c.proof_cert_id.as_str()))
                .unwrap_or("cert_unnamed");
            return Some(format_wrapping_arith(arith_op, &lhs, &rhs, cid));
        }
        return Some(emit_arith_expr(arith_op, &lhs, &rhs, lc, rc, oc_id));
    }
    if let Some(&(_, sym)) = INFIX_BITOPS.iter().find(|&&(op, _)| op == opcode) {
        return Some(format!(
            "{} {sym} {}",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        ));
    }
    match opcode {
        OpCode::INeg => {
            let (lhs, oc) = (ctx.val_receiver(node.a), ctx.certs.get(&node_id).copied());
            let cid = oc
                .filter(|c| {
                    interval_fits_i64(c.min, c.max) && ctx.const_i64(node.a) != Some(i64::MIN)
                })
                .map(|c| c.proof_cert_id.as_str())
                .or_else(|| {
                    ctx.certs
                        .get(&node.a)
                        .copied()
                        .filter(|lc| {
                            lc.min > I64_MIN_128 && lc.min <= lc.max && lc.max <= I64_MAX_128
                        })
                        .map(|lc| {
                            oc.map_or(lc.proof_cert_id.as_str(), |c| c.proof_cert_id.as_str())
                        })
                });
            Some(cid.map_or_else(
                || format!("{lhs}.checked_neg().ok_or(DomainError::ArithmeticOverflow)?"),
                |id| {
                    format!(
                        "{lhs}.wrapping_neg() /* proof_cert: {} */",
                        sanitize_comment_token(id)
                    )
                },
            ))
        }
        OpCode::BitNot => Some(format!("!{}", ctx.val_operand(node.a))),
        OpCode::Shl => Some(format!(
            "{}.wrapping_shl(({} & 63) as u32)",
            ctx.val_receiver(node.a),
            ctx.val_operand(node.b)
        )),
        OpCode::ShrU => Some(format!(
            "(({} as u64) >> {}) as i64",
            ctx.val_operand(node.a),
            ctx.val_operand(node.b)
        )),
        _ => None,
    }
}

#[must_use]
fn emit_cmp_expr(ctx: &FnEmitCtx<'_>, node: UpqNode, invert: bool) -> String {
    format!(
        "{} {} {}",
        ctx.val_operand(node.a),
        icmp_op_str(node.c, invert),
        ctx.val_operand(node.b)
    )
}

fn emit_call_expr<'a>(ctx: &FnEmitCtx<'a>, node: UpqNode) -> Option<(String, &'a str)> {
    let &callee = ctx.fn_map.get(&u64::from(node.a))?;
    let args = call_arg_node_ids(ctx.arena, node, callee.params.len());
    let arg_list = callee
        .params
        .iter()
        .enumerate()
        .map(|(i, (_, pty))| {
            args.get(i)
                .map_or_else(|| default_value_for_rust_ty(pty), |&id| ctx.val_expr(id))
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some((
        format!("{}({arg_list})", callee.rust_name),
        callee.ret_ty.as_str(),
    ))
}

fn emit_binding_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    indent: &str,
    id: u32,
    ty: &str,
    expr: &str,
    hoisted: bool,
    clear_ty: bool,
) {
    let vname = ctx.node_var(id);
    let _ = match (hoisted, clear_ty) {
        (true, _) => writeln!(out, "{indent}{vname} = {expr};"),
        (false, true) => writeln!(out, "{indent}let {vname} = {expr};"),
        (false, false) => writeln!(out, "{indent}let {vname}: {ty} = {expr};"),
    };
}

fn emit_tail_or_ret(out: &mut String, indent: &str, expr: &str, in_tail: bool) {
    let (pre, suf) = if in_tail { ("", "") } else { ("return ", ";") };
    let _ = writeln!(out, "{indent}{pre}{expr}{suf}");
}

fn emit_return_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    val_id: Option<u32>,
    indent: &str,
    in_tail: bool,
) {
    if let Some(id) = val_id
        && ctx.sig.ret_ty == "i64"
        && let Some(inlined) = ctx.inlined_exprs.get(&id)
        && inlined.direct_result_qmark
        && let Some(stripped) = inlined.expr.strip_suffix('?')
    {
        emit_tail_or_ret(out, indent, stripped, in_tail);
        return;
    }
    let expr = val_id.map_or_else(
        || default_value_for_rust_ty(&ctx.sig.ret_ty),
        |id| ctx.val_expr(id),
    );
    emit_tail_or_ret(out, indent, &format!("Ok({expr})"), in_tail);
}

fn emit_tail_call_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    node: UpqNode,
    indent: &str,
    in_tail: bool,
) {
    if let Some((call_expr, ret_ty)) = emit_call_expr(ctx, node) {
        if ret_ty == ctx.sig.ret_ty {
            emit_tail_or_ret(out, indent, &call_expr, in_tail);
            return;
        }
        let _ = writeln!(out, "{indent}let _ = {call_expr}?;");
    }
    emit_return_stmt(out, ctx, None, indent, in_tail);
}

fn try_emit_common_term(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    node: UpqNode,
    op: OpCode,
    indent: &str,
    in_tail: bool,
) -> bool {
    match op {
        OpCode::TailCall => emit_tail_call_stmt(out, ctx, node, indent, in_tail),
        OpCode::Return => emit_return_stmt(
            out,
            ctx,
            (ctx.sig.ret_ty != "()" && node.a != NodeId::NONE.raw()).then_some(node.a),
            indent,
            in_tail,
        ),
        OpCode::Trap | OpCode::Unreachable => emit_tail_or_ret(
            out,
            indent,
            "Err(DomainError::contract_violation())",
            in_tail,
        ),
        _ => return false,
    }
    true
}

fn emit_non_term_stmt(
    out: &mut String,
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
    indent: &str,
    hoisted: Option<&BTreeSet<u32>>,
) {
    let Some(opcode) = node.opcode() else { return };
    let node_id = idx_u32(idx);
    if is_leaf_atom_op(opcode) || ctx.inlined_exprs.contains_key(&node_id) {
        return;
    }
    let (is_used, is_hoisted) = (
        ctx.used_nodes.contains(&node_id),
        hoisted.is_some_and(|h| h.contains(&node_id)),
    );

    let emitted: Option<(String, String, bool, bool)> = match opcode {
        OpCode::Phi if is_used => Some((
            ctx.node_ty(idx, node),
            format_phi_expr(ctx, idx, node),
            false,
            phi_has_clear_ty(ctx, node),
        )),
        op if is_int_arith_op(op) => {
            emit_binop_expr(ctx, node_id, node, op).map(|e| (String::from("i64"), e, true, true))
        }
        op if is_bitwise_op(op) && is_used => emit_binop_expr(ctx, node_id, node, op).map(|e| {
            (
                String::from("i64"),
                e,
                false,
                expr_has_clear_ty(ctx, node.a)
                    || (op != OpCode::BitNot && expr_has_clear_ty(ctx, node.b)),
            )
        }),
        OpCode::ICmp if is_used => Some((
            String::from("bool"),
            emit_cmp_expr(ctx, node, false),
            false,
            true,
        )),
        OpCode::Select if is_used => Some((
            ctx.node_ty(idx, node),
            format!(
                "if {} {{ {} }} else {{ {} }}",
                ctx.val_expr(node.a),
                ctx.val_expr(node.b),
                ctx.val_expr(node.c)
            ),
            false,
            expr_has_clear_ty(ctx, node.b) || expr_has_clear_ty(ctx, node.c),
        )),
        OpCode::StructNew | OpCode::StructProj if is_used => {
            let pair = if opcode == OpCode::StructNew {
                emit_struct_new_expr(ctx, idx, node)
            } else {
                emit_struct_proj_expr(ctx, idx, node)
            };
            pair.map(|(ty, e)| (ty, e, false, true))
        }
        OpCode::StackSlot => None,
        OpCode::Store => {
            let _ = writeln!(out, "{indent}__slot_{} = {};", node.a, ctx.val_expr(node.b));
            None
        }
        OpCode::Load if is_used => Some((
            ctx.node_ty(idx, node),
            format!("__slot_{}", node.a),
            false,
            true,
        )),
        OpCode::Assert => {
            let cond = ctx.val_expr(node.a);
            if cond != "true" {
                let _ = writeln!(
                    out,
                    "{indent}if !({cond}) {{ return Err(DomainError::contract_violation()); }}"
                );
            }
            None
        }
        OpCode::Call => match emit_call_expr(ctx, node) {
            Some((call, ret_ty)) => Some((String::from(ret_ty), format!("{call}?"), true, true)),
            None if is_used => Some((String::from("i64"), String::from("0i64"), false, false)),
            None => None,
        },
        _ if is_used => {
            let ty = ctx.node_ty(idx, node);
            Some((ty.clone(), default_value_for_rust_ty(&ty), false, false))
        }
        _ => None,
    };
    if let Some((ty, expr, keep_unused, clear_ty)) = emitted {
        if is_used {
            emit_binding_stmt(out, ctx, indent, node_id, &ty, &expr, is_hoisted, clear_ty);
        } else if keep_unused {
            let _ = writeln!(out, "{indent}let _ = {expr};");
        }
    }
}

fn emit_straight_line_body(out: &mut String, ctx: &FnEmitCtx<'_>) {
    for (idx, &node) in ctx.arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else { continue };
        if try_emit_common_term(out, ctx, node, op, "    ", true) {
            return;
        }
        emit_non_term_stmt(out, ctx, idx, node, "    ", None);
    }
    emit_return_stmt(out, ctx, None, "    ", true);
}

// ============================================================================
// 4. Structured Control-Flow Reconstruction & Fallback CFG State Machine
// ============================================================================

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum BlockTerm {
    Branch {
        cond: u32,
        then_bb: u32,
        else_bb: u32,
    },
    Jump {
        target: u32,
    },
    Return {
        val: u32,
    },
    TailCall {
        node_id: u32,
    },
    Trap,
    Fallthrough,
}

impl BlockTerm {
    const fn succs(self) -> [Option<u32>; 2] {
        match self {
            Self::Branch {
                then_bb, else_bb, ..
            } => [Some(then_bb), Some(else_bb)],
            Self::Jump { target } => [Some(target), None],
            _ => [None, None],
        }
    }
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
        phis: Vec<(u32, String, bool)>,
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
    let (mut spans, mut node_to_block) = (
        Vec::with_capacity(arena.block_spans.len()),
        vec![u32::MAX; arena.nodes.len()],
    );
    for (bb_idx, span) in arena.block_spans.iter().enumerate() {
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(arena.nodes.len());
        node_to_block[start..end].fill(idx_u32(bb_idx));
        spans.push((start, end));
    }
    (spans, node_to_block)
}

fn build_cfg_info(ctx: &FnEmitCtx<'_>) -> Option<CfgInfo> {
    let n_blocks = ctx.arena.block_spans.len();
    if n_blocks == 0 {
        return None;
    }
    let (spans, node_to_block) = build_node_to_block(ctx.arena);
    let mut terms = Vec::with_capacity(n_blocks);
    for &(start, end) in &spans {
        let mut term = BlockTerm::Fallthrough;
        for (off, &node) in ctx.arena.nodes[start..end].iter().enumerate() {
            term = match node.opcode() {
                Some(OpCode::Switch) => return None,
                Some(OpCode::Branch)
                    if (node.b as usize) < n_blocks && (node.c as usize) < n_blocks =>
                {
                    BlockTerm::Branch {
                        cond: node.a,
                        then_bb: node.b,
                        else_bb: node.c,
                    }
                }
                Some(OpCode::Branch | OpCode::Jump)
                    if (node.a as usize) >= n_blocks || node.opcode() == Some(OpCode::Branch) =>
                {
                    return None;
                }
                Some(OpCode::Jump) => BlockTerm::Jump { target: node.a },
                Some(OpCode::Return) => BlockTerm::Return { val: node.a },
                Some(OpCode::TailCall) => BlockTerm::TailCall {
                    node_id: u32::try_from(start + off).ok()?,
                },
                Some(OpCode::Trap | OpCode::Unreachable) => BlockTerm::Trap,
                _ => continue,
            };
            break;
        }
        terms.push(term);
    }

    let (mut color, mut preds) = (vec![0u8; n_blocks], vec![BTreeSet::new(); n_blocks]);
    if !dfs_check_acyclic(0, &terms, &mut color, &mut preds) {
        return None;
    }

    let (mut direct_use_blocks, mut phi_use_edges, mut scratch) = (
        vec![BTreeSet::new(); ctx.arena.nodes.len()],
        vec![Vec::new(); ctx.arena.nodes.len()],
        Vec::new(),
    );
    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        if color[bb_idx] != 2 {
            continue;
        }
        let bb_id = u32::try_from(bb_idx).ok()?;
        for idx in start..end {
            let (node, node_id) = (ctx.arena.nodes[idx], u32::try_from(idx).ok()?);
            let Some(op) = node.opcode() else { continue };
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
            if !ctx.is_live(node_id, op) {
                continue;
            }
            ctx.push_operands(node, &mut scratch);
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
    if color[idx] != 0 {
        return color[idx] == 2;
    }
    color[idx] = 1;
    for succ in terms[idx].succs().into_iter().flatten() {
        preds[succ as usize].insert(bb);
        if !dfs_check_acyclic(succ, terms, color, preds) {
            return false;
        }
    }
    color[idx] = 2;
    true
}

fn collect_reachable_blocks(cfg: &CfgInfo, start: u32) -> BTreeSet<u32> {
    let (mut visited, mut stack) = (BTreeSet::new(), vec![start]);
    while let Some(bb) = stack.pop() {
        if visited.insert(bb) {
            stack.extend(cfg.terms[bb as usize].succs().into_iter().flatten());
        }
    }
    visited
}

fn region_values_escape(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    region: &BTreeSet<u32>,
    allowed_merge: Option<u32>,
) -> bool {
    region.iter().any(|&bb| {
        let (start, end) = cfg.spans[bb as usize];
        (start..end).any(|idx| {
            let id = idx_u32(idx);
            ctx.used_nodes.contains(&id)
                && inline_atom_expr(ctx, id).is_none()
                && (cfg.direct_use_blocks[idx]
                    .iter()
                    .any(|b| !region.contains(b))
                    || cfg.phi_use_edges[idx].iter().any(|&(pbb, pred)| {
                        !(region.contains(&pbb)
                            || (allowed_merge == Some(pbb) && region.contains(&pred)))
                    }))
        })
    })
}

fn leading_live_phis(
    arena: &UpqFunctionArena,
    used: &BTreeSet<u32>,
    start: usize,
    end: usize,
) -> (Vec<(u32, UpqNode)>, usize) {
    let (mut phi_end, mut live) = (start, Vec::new());
    while phi_end < end && arena.nodes[phi_end].opcode() == Some(OpCode::Phi) {
        let id = idx_u32(phi_end);
        if used.contains(&id) {
            live.push((id, arena.nodes[phi_end]));
        }
        phi_end += 1;
    }
    (live, phi_end)
}

fn collect_leading_live_phis(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
) -> Option<(Vec<(u32, UpqNode)>, usize)> {
    let (start, end) = cfg.spans[bb as usize];
    let (live, phi_end) = leading_live_phis(ctx.arena, ctx.used_nodes, start, end);
    let has_trailing = (phi_end..end).any(|i| {
        ctx.arena.nodes[i].opcode() == Some(OpCode::Phi) && ctx.used_nodes.contains(&idx_u32(i))
    });
    (!has_trailing).then_some((live, phi_end))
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
        let id = idx_u32(idx);
        if !is_leaf_atom_op(op)
            && op != OpCode::Phi
            && !ctx.inlined_exprs.contains_key(&id)
            && ctx.is_live(id, op)
        {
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
    skip: &mut BTreeSet<u32>,
) -> String {
    if cfg.node_to_block.get(cond_id as usize) == Some(&bb)
        && let Some(&cond_node) = ctx.arena.nodes.get(cond_id as usize)
        && cond_node.opcode() == Some(OpCode::ICmp)
        && ctx.use_counts.get(&cond_id).copied().unwrap_or(0) == 1
    {
        skip.insert(cond_id);
        return emit_cmp_expr(ctx, cond_node, invert);
    }
    let base = ctx.val_expr(cond_id);
    match (invert, base.as_str()) {
        (false, _) => base,
        (true, "true") => String::from("false"),
        (true, "false") => String::from("true"),
        (true, _) => format!("!{base}"),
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
        skip_nodes.extend(live_phis.into_iter().map(|(id, _)| id));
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
        BlockTerm::Jump { target }
            if cfg.preds[target as usize].len() == 1
                && cfg.preds[target as usize].contains(&bb) =>
        {
            StructuredEnd::Continue {
                next: Box::new(plan_structured_node(cfg, ctx, target, false)?),
            }
        }
        BlockTerm::Branch {
            cond,
            then_bb,
            else_bb,
        } if then_bb != else_bb => {
            return plan_diamond_branch(cfg, ctx, bb, cond, then_bb, else_bb)
                .or_else(|| plan_diverging_branch(cfg, ctx, bb, cond, then_bb, else_bb));
        }
        _ => return None,
    };
    Some(StructuredNode {
        bb,
        skip_nodes,
        end,
    })
}

fn plan_diamond_branch(
    cfg: &CfgInfo,
    ctx: &FnEmitCtx<'_>,
    bb: u32,
    cond: u32,
    then_bb: u32,
    else_bb: u32,
) -> Option<StructuredNode> {
    let two_preds = |m: u32, p1: u32, p2: u32| {
        cfg.preds[m as usize].len() == 2
            && cfg.preds[m as usize].contains(&p1)
            && cfg.preds[m as usize].contains(&p2)
    };
    let (arm_t, pred_t, arm_e, pred_e, merge_bb, base_inv) =
        match (cfg.terms[then_bb as usize], cfg.terms[else_bb as usize]) {
            (BlockTerm::Jump { target: m1 }, BlockTerm::Jump { target: m2 })
                if m1 == m2
                    && cfg.preds[then_bb as usize].len() == 1
                    && cfg.preds[else_bb as usize].len() == 1
                    && two_preds(m1, then_bb, else_bb) =>
            {
                (Some(then_bb), then_bb, Some(else_bb), else_bb, m1, false)
            }
            (BlockTerm::Jump { target: m }, _)
                if m == else_bb
                    && cfg.preds[then_bb as usize].len() == 1
                    && two_preds(m, bb, then_bb) =>
            {
                (Some(then_bb), then_bb, None, bb, m, false)
            }
            (_, BlockTerm::Jump { target: m })
                if m == then_bb
                    && cfg.preds[else_bb as usize].len() == 1
                    && two_preds(m, bb, else_bb) =>
            {
                (Some(else_bb), else_bb, None, bb, m, true)
            }
            _ => return None,
        };
    for arm in [arm_t, arm_e].into_iter().flatten() {
        let (s, e) = cfg.spans[arm as usize];
        let any_phi = (s..e).any(|i| {
            ctx.arena.nodes[i].opcode() == Some(OpCode::Phi) && ctx.used_nodes.contains(&idx_u32(i))
        });
        if any_phi || region_values_escape(cfg, ctx, &BTreeSet::from([arm]), Some(merge_bb)) {
            return None;
        }
    }

    let (live_phis, phi_end) = collect_leading_live_phis(cfg, ctx, merge_bb)?;
    let (mut phis, mut then_vals, mut else_vals, mut phi_raw) =
        (Vec::new(), Vec::new(), Vec::new(), BTreeMap::new());
    for &(phi_id, phi_node) in &live_phis {
        let pairs = phi_incoming_pairs(ctx.arena, phi_node);
        let (t_id, e_id) = (
            pairs.iter().find(|&&(p, _)| p == pred_t)?.1,
            pairs.iter().find(|&&(p, _)| p == pred_e)?.1,
        );
        phi_raw.insert(phi_id, (t_id, e_id));
        phis.push((
            phi_id,
            ctx.node_ty(phi_id as usize, phi_node),
            expr_has_clear_ty(ctx, t_id) || expr_has_clear_ty(ctx, e_id),
        ));
        then_vals.push(ctx.val_expr(t_id));
        else_vals.push(ctx.val_expr(e_id));
    }

    let mut skip_nodes = BTreeSet::new();
    let (_, merge_end) = cfg.spans[merge_bb as usize];
    let merge_only_ret = matches!(cfg.terms[merge_bb as usize], BlockTerm::Return { .. })
        && (phi_end..merge_end).all(|i| {
            matches!(
                ctx.arena.nodes[i].opcode(),
                Some(OpCode::Nop | OpCode::Return)
            )
        });

    if merge_only_ret
        && let BlockTerm::Return { val } = cfg.terms[merge_bb as usize]
        && let (Some(tb), Some(eb)) = (arm_t, arm_e)
    {
        let pair = if ctx.sig.ret_ty == "()" || val == NodeId::NONE.raw() {
            Some((None, None))
        } else if let Some(&(t, e)) = phi_raw.get(&val) {
            Some((Some(t), Some(e)))
        } else if inline_atom_expr(ctx, val).is_some()
            || cfg.node_to_block.get(val as usize) == Some(&bb)
        {
            Some((Some(val), Some(val)))
        } else {
            None
        };
        if let Some((t_ret, e_ret)) = pair {
            let swap = count_emitted_stmts(cfg, ctx, eb) < count_emitted_stmts(cfg, ctx, tb);
            let (b1, r1, b2, r2, inv) = if swap {
                (eb, e_ret, tb, t_ret, !base_inv)
            } else {
                (tb, t_ret, eb, e_ret, base_inv)
            };
            let cond_expr = build_cond_expr(cfg, ctx, bb, cond, inv, &mut skip_nodes);
            let leaf = |b_id, val_id| {
                Box::new(StructuredNode {
                    bb: b_id,
                    skip_nodes: BTreeSet::new(),
                    end: StructuredEnd::Return { val_id },
                })
            };
            return Some(StructuredNode {
                bb,
                skip_nodes,
                end: StructuredEnd::EarlyReturnIf {
                    cond_expr,
                    then_body: leaf(b1, r1),
                    else_body: leaf(b2, r2),
                },
            });
        }
    }

    let merge = Box::new(plan_structured_node(cfg, ctx, merge_bb, true)?);
    let cond_expr = build_cond_expr(cfg, ctx, bb, cond, base_inv, &mut skip_nodes);
    Some(StructuredNode {
        bb,
        skip_nodes,
        end: StructuredEnd::DiamondIf {
            cond_expr,
            phis,
            then_bb: arm_t,
            then_vals,
            else_bb: arm_e,
            else_vals,
            merge,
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
    let (then_r, else_r) = (
        collect_reachable_blocks(cfg, then_bb),
        collect_reachable_blocks(cfg, else_bb),
    );
    if !then_r.is_disjoint(&else_r)
        || region_values_escape(cfg, ctx, &then_r, None)
        || region_values_escape(cfg, ctx, &else_r, None)
    {
        return None;
    }
    let (then_n, else_n) = (
        plan_structured_node(cfg, ctx, then_bb, false)?,
        plan_structured_node(cfg, ctx, else_bb, false)?,
    );
    let swap = else_r.len() < then_r.len()
        || (else_r.len() == 1
            && then_r.len() == 1
            && count_emitted_stmts(cfg, ctx, else_bb) < count_emitted_stmts(cfg, ctx, then_bb));
    let mut skip_nodes = BTreeSet::new();
    let cond_expr = build_cond_expr(cfg, ctx, bb, cond, swap, &mut skip_nodes);
    let (first, second) = if swap {
        (else_n, then_n)
    } else {
        (then_n, else_n)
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
    skip: &BTreeSet<u32>,
    level: usize,
) {
    let indent = "    ".repeat(level);
    let (start, end) = cfg.spans[bb as usize];
    for idx in start..end {
        if skip.contains(&idx_u32(idx)) {
            continue;
        }
        let node = ctx.arena.nodes[idx];
        let Some(op) = node.opcode() else { continue };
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
    level: usize,
    in_tail: bool,
) {
    emit_structured_block_stmts(out, ctx, cfg, node.bb, &node.skip_nodes, level);
    let indent = "    ".repeat(level);
    match &node.end {
        StructuredEnd::Return { val_id } => emit_return_stmt(out, ctx, *val_id, &indent, in_tail),
        StructuredEnd::TailCall { node_id } => emit_tail_call_stmt(
            out,
            ctx,
            ctx.arena.nodes[*node_id as usize],
            &indent,
            in_tail,
        ),
        StructuredEnd::Trap => emit_tail_or_ret(
            out,
            &indent,
            "Err(DomainError::contract_violation())",
            in_tail,
        ),
        StructuredEnd::Continue { next } => {
            emit_structured_node(out, ctx, cfg, next, level, in_tail)
        }
        StructuredEnd::EarlyReturnIf {
            cond_expr,
            then_body,
            else_body,
        } => {
            let _ = writeln!(out, "{indent}if {cond_expr} {{");
            emit_structured_node(out, ctx, cfg, then_body, level + 1, false);
            let _ = writeln!(out, "{indent}}}");
            emit_structured_node(out, ctx, cfg, else_body, level, in_tail);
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
            let arm_buf = |bb_opt: Option<u32>| {
                let mut buf = String::new();
                if let Some(arm) = bb_opt {
                    emit_structured_block_stmts(
                        &mut buf,
                        ctx,
                        cfg,
                        arm,
                        &BTreeSet::new(),
                        level + 1,
                    );
                }
                buf
            };
            let (then_buf, else_buf, inner) = (
                arm_buf(*then_bb),
                arm_buf(*else_bb),
                "    ".repeat(level + 1),
            );
            if phis.is_empty() {
                let _ = write!(out, "{indent}if {cond_expr} {{\n{then_buf}");
                if !else_buf.is_empty() {
                    let _ = write!(out, "{indent}}} else {{\n{else_buf}");
                }
                let _ = writeln!(out, "{indent}}}");
            } else {
                let (lhs, tv, ev) = if let [(id, ty, clear)] = phis.as_slice() {
                    let vn = ctx.node_var(*id);
                    (
                        if *clear { vn } else { format!("{vn}: {ty}") },
                        then_vals[0].clone(),
                        else_vals[0].clone(),
                    )
                } else {
                    let ns = phis
                        .iter()
                        .map(|(id, _, _)| ctx.node_var(*id))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let lhs = if phis.iter().all(|(_, _, c)| *c) {
                        format!("({ns})")
                    } else {
                        format!(
                            "({ns}): ({})",
                            phis.iter()
                                .map(|(_, ty, _)| ty.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    };
                    (
                        lhs,
                        format!("({})", then_vals.join(", ")),
                        format!("({})", else_vals.join(", ")),
                    )
                };
                let _ = writeln!(
                    out,
                    "{indent}let {lhs} = if {cond_expr} {{\n{then_buf}{inner}{tv}\n{indent}}} else {{\n{else_buf}{inner}{ev}\n{indent}}};"
                );
            }
            emit_structured_node(out, ctx, cfg, merge, level, in_tail);
        }
    }
}

fn emit_multiblock_cfg_body(out: &mut String, ctx: &mut FnEmitCtx<'_>) {
    let hoisted = collect_hoisted_nodes(ctx);
    ctx.inlined_exprs = collect_inlined_exprs(ctx, &hoisted, false);
    let (spans, _) = build_node_to_block(ctx.arena);
    let has_xfer = ctx.arena.nodes.iter().any(|n| {
        matches!(
            n.opcode(),
            Some(OpCode::Branch | OpCode::Jump | OpCode::Switch)
        )
    });
    let has_phi = ctx.arena.nodes.iter().enumerate().any(|(i, &n)| {
        n.opcode() == Some(OpCode::Phi)
            && ctx.used_nodes.contains(&idx_u32(i))
            && !phi_incoming_pairs(ctx.arena, n).is_empty()
    });
    let _ = writeln!(
        out,
        "    let {}__pc = 0u32;",
        if has_xfer { "mut " } else { "" }
    );
    if has_phi {
        out.push_str("    let mut __prev_bb = 0u32;\n");
    }
    for &id in &hoisted {
        if let Some(&node) = ctx.arena.nodes.get(id as usize) {
            let ty = ctx.node_ty(id as usize, node);
            let _ = writeln!(
                out,
                "    let mut {}: {ty} = {};",
                ctx.node_var(id),
                default_value_for_rust_ty(&ty)
            );
        }
    }
    out.push_str("    loop {\n        match __pc {\n");
    let indent = "                ";

    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        let bb_id = idx_u32(bb_idx);
        let _ = writeln!(out, "            {bb_id}u32 => {{");
        let mut terminated = false;
        let (live_phis, phi_end) = leading_live_phis(ctx.arena, ctx.used_nodes, start, end);
        if let &[(id, n)] = live_phis.as_slice() {
            emit_binding_stmt(
                out,
                ctx,
                indent,
                id,
                &ctx.node_ty(id as usize, n),
                &format_phi_expr(ctx, id as usize, n),
                hoisted.contains(&id),
                phi_has_clear_ty(ctx, n),
            );
        } else if live_phis.len() > 1 {
            for &(id, n) in &live_phis {
                let _ = writeln!(
                    out,
                    "{indent}let __phi_{id}: {} = {};",
                    ctx.node_ty(id as usize, n),
                    format_phi_expr(ctx, id as usize, n)
                );
            }
            for &(id, n) in &live_phis {
                emit_binding_stmt(
                    out,
                    ctx,
                    indent,
                    id,
                    &ctx.node_ty(id as usize, n),
                    &format!("__phi_{id}"),
                    hoisted.contains(&id),
                    true,
                );
            }
        }
        for idx in phi_end..end {
            let node = ctx.arena.nodes[idx];
            let Some(op) = node.opcode() else { continue };
            if try_emit_common_term(out, ctx, node, op, indent, false) {
                terminated = true;
                break;
            }
            if matches!(op, OpCode::Branch | OpCode::Jump) {
                if has_phi {
                    let _ = writeln!(out, "{indent}__prev_bb = {bb_id}u32;");
                }
                let _ = if op == OpCode::Branch {
                    writeln!(
                        out,
                        "{indent}__pc = if {} {{ {}u32 }} else {{ {}u32 }};",
                        ctx.val_expr(node.a),
                        node.b,
                        node.c
                    )
                } else {
                    writeln!(out, "{indent}__pc = {}u32;", node.a)
                };
                terminated = true;
                break;
            }
            emit_non_term_stmt(out, ctx, idx, node, indent, Some(&hoisted));
        }
        if !terminated {
            emit_return_stmt(out, ctx, None, indent, false);
        }
        out.push_str("            }\n");
    }
    out.push_str("            _ => return Err(DomainError::overflow()),\n        }\n    }\n");
}

fn format_phi_expr(ctx: &FnEmitCtx<'_>, idx: usize, node: UpqNode) -> String {
    let (default_val, pairs) = (
        default_value_for_rust_ty(&ctx.node_ty(idx, node)),
        phi_incoming_pairs(ctx.arena, node),
    );
    if pairs.is_empty() {
        return default_val;
    }
    let mut expr = String::from("match __prev_bb { ");
    for (pred, val) in pairs {
        let _ = write!(expr, "{pred}u32 => {}, ", ctx.val_expr(val));
    }
    let _ = write!(expr, "_ => {default_val} }}");
    expr
}

#[must_use]
fn is_div_rem_divisor_safe(
    op: ArithOp,
    ctx: &FnEmitCtx<'_>,
    rhs_id: u32,
    rhs_cert: Option<&VerifiedRangeCert>,
) -> bool {
    !matches!(op, ArithOp::Div | ArithOp::Rem)
        || (ctx.const_i64(rhs_id) != Some(0)
            && !rhs_cert.is_some_and(|rc| rc.min <= 0 && rc.max >= 0))
}

fn emit_main_entry(out: &mut String, entry_sig: Option<&BorrowElidedSig>, design: &str) {
    let body = match entry_sig.filter(|s| s.params.is_empty()) {
        Some(sig) if sig.ret_ty == "i64" => format!("    {}()", sig.rust_name),
        Some(sig) if sig.ret_ty == "()" => format!("    {}()?;\n    Ok(0)", sig.rust_name),
        _ => format!("    let mut state = {design}::new();\n    state.step_in_place(0)"),
    };
    let _ = writeln!(
        out,
        "/// Canonical Zone A entrypoint invoked by Zone B workflows and Zone C host runtime.\n#[inline]\n{MUST_USE_ATTR}\npub fn main_entry() -> Result<i64, DomainError> {{\n{body}\n}}"
    );
}

// ============================================================================
// 5. Table-Driven 16-Rule (R01-R16) 10,000 bps Masterpiece Static Auditor
// ============================================================================

/// A single hard-invariant violation detected by [`audit_rust0_masterpiece`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct AuditViolation {
    pub rule_id: &'static str,
    pub diag_code: &'static str,
    pub message: String,
}

/// Deterministic `10,000 bps` audit report across all 16 Rust-0 Masterpiece rules.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct MasterpieceAuditReport {
    pub score_bps: u32,
    pub rules_passed: u32,
    pub total_rules: u32,
    pub violations: Vec<AuditViolation>,
}

impl MasterpieceAuditReport {
    /// Returns `true` iff all 16 rules pass with a perfect `10_000 bps` score.
    #[must_use]
    pub const fn is_masterpiece(&self) -> bool {
        self.score_bps == MASTERPIECE_MAX_BPS && self.violations.is_empty()
    }
}

enum AuditCheck {
    Missing(&'static str),
    AnySubstr(&'static [&'static str]),
    AnyWord(&'static [&'static str]),
    Custom(fn(&str, &str) -> Option<String>),
}
struct AuditRule {
    id: &'static str,
    diag: &'static str,
    msg: &'static str,
    check: AuditCheck,
}

const AUDIT_RULES: &[AuditRule] = &[
    AuditRule {
        id: "R01",
        diag: "E-CGN-P1-UNSAFE",
        msg: "missing crate-level `#![forbid(unsafe_code)]` header",
        check: AuditCheck::Missing("#![forbid(unsafe_code)]"),
    },
    AuditRule {
        id: "R02",
        diag: "E-CGN-P1-UNSAFE-BLOCK",
        msg: "forbidden `unsafe` token found in generated Rust-0 code",
        check: AuditCheck::AnyWord(&["unsafe"]),
    },
    AuditRule {
        id: "R03",
        diag: "E-CGN-P1-SUPPRESSED-WARNING",
        msg: "forbidden `#[allow(...)]` or `#![allow(...)]` attribute found",
        check: AuditCheck::AnySubstr(&["#[allow(", "#![allow("]),
    },
    AuditRule {
        id: "R04",
        diag: "E-CGN-P1-UNWRAP-PANIC",
        msg: "forbidden `.unwrap()` or `.expect()` call found",
        check: AuditCheck::AnySubstr(&[".unwrap(", ".expect("]),
    },
    AuditRule {
        id: "R05",
        diag: "E-CGN-P1-INCOMPLETE-STUB",
        msg: "forbidden `todo!`/`unimplemented!`/`panic!`/`unreachable!` macro found",
        check: AuditCheck::AnySubstr(&["todo!(", "unimplemented!(", "panic!(", "unreachable!("]),
    },
    AuditRule {
        id: "R06",
        diag: "E-CGN-P1-TRANSMUTE",
        msg: "forbidden `transmute` or `dyn` dynamic dispatch token found",
        check: AuditCheck::AnyWord(&["transmute", "dyn"]),
    },
    AuditRule {
        id: "R07",
        diag: "E-CGN-P1-NONDET-HASH",
        msg: "forbidden non-deterministic `HashMap`/`HashSet`/`RandomState` found",
        check: AuditCheck::AnyWord(&["HashMap", "HashSet", "RandomState"]),
    },
    AuditRule {
        id: "R08",
        diag: "E-CGN-P1-INTERMEDIATE-VEC",
        msg: "forbidden intermediate `.collect::<Vec<_>>` allocation found",
        check: AuditCheck::AnySubstr(&[".collect::<Vec<"]),
    },
    AuditRule {
        id: "R09",
        diag: "E-CGN-P1-LINEAR-SCAN",
        msg: "forbidden `.iter().find(` linear scan found",
        check: AuditCheck::AnySubstr(&[".iter().find("]),
    },
    AuditRule {
        id: "R10",
        diag: "E-CGN-P1-REDUNDANT-CLONE",
        msg: "forbidden redundant `.iter().cloned()` found",
        check: AuditCheck::AnySubstr(&[".iter().cloned()"]),
    },
    AuditRule {
        id: "R11",
        diag: "E-CGN-P1-ENUM-REPR",
        msg: "",
        check: AuditCheck::Custom(check_r11_enum_repr),
    },
    AuditRule {
        id: "R12",
        diag: "E-CGN-P1-LAYOUT-CONTRACT",
        msg: "",
        check: AuditCheck::Custom(check_r12_layout_contract),
    },
    AuditRule {
        id: "R13",
        diag: "E-CGN-P1-CONST-FN-MISSED",
        msg: "",
        check: AuditCheck::Custom(check_r13_const_new),
    },
    AuditRule {
        id: "R14",
        diag: "E-CGN-P1-ERROR-NOSTD",
        msg: "",
        check: AuditCheck::Custom(check_r14_error_nostd),
    },
    AuditRule {
        id: "R15",
        diag: "E-CGN-P1-PEDANTIC-ATTR",
        msg: "",
        check: AuditCheck::Custom(check_r15_pedantic_attrs),
    },
    AuditRule {
        id: "R16",
        diag: "E-CGN-P1-UNBALANCED-RUST",
        msg: "",
        check: AuditCheck::Custom(check_r16_delimiters_and_hygiene),
    },
];

/// Audits generated Rust-0 source code against all 16 hard Clippy Pedantic and
/// Rust-0 Masterpiece invariants (`R01`–`R16`), returning a deterministic score
/// out of `10,000 bps`.
#[must_use]
pub fn audit_rust0_masterpiece(src: &str) -> MasterpieceAuditReport {
    let stripped = strip_comments_and_literals(src);
    let violations: Vec<AuditViolation> = AUDIT_RULES
        .iter()
        .filter_map(|rule| {
            let message = match rule.check {
                AuditCheck::Missing(n) => (!stripped.contains(n)).then(|| String::from(rule.msg)),
                AuditCheck::AnySubstr(ns) => ns
                    .iter()
                    .any(|n| stripped.contains(n))
                    .then(|| String::from(rule.msg)),
                AuditCheck::AnyWord(ws) => ws
                    .iter()
                    .any(|w| has_word(&stripped, w))
                    .then(|| String::from(rule.msg)),
                AuditCheck::Custom(f) => f(src, &stripped),
            }?;
            Some(AuditViolation {
                rule_id: rule.id,
                diag_code: rule.diag,
                message,
            })
        })
        .collect();
    let passed = MASTERPIECE_RULE_COUNT
        .saturating_sub(u32::try_from(violations.len()).unwrap_or(MASTERPIECE_RULE_COUNT));
    MasterpieceAuditReport {
        score_bps: (passed * MASTERPIECE_MAX_BPS) / MASTERPIECE_RULE_COUNT,
        rules_passed: passed,
        total_rules: MASTERPIECE_RULE_COUNT,
        violations,
    }
}

/// Verifies the 3-Zone Acyclic Workspace dependency DAG.
#[must_use]
pub fn verify_three_zone_acyclic_deps(workspace: &EjectedWorkspace) -> bool {
    let (Some(c), Some(a), Some(h)) = (
        workspace.files.get("core_domain/Cargo.toml"),
        workspace.files.get("app_workflow/Cargo.toml"),
        workspace.files.get("host_runtime/Cargo.toml"),
    ) else {
        return false;
    };
    let (core, app, host) = (
        parse_toml_dependency_keys(c),
        parse_toml_dependency_keys(a),
        parse_toml_dependency_keys(h),
    );
    core.is_empty()
        && app.len() == 1
        && app.contains("core_domain")
        && host.len() == 2
        && host.contains("core_domain")
        && host.contains("app_workflow")
}

// ============================================================================
// 6. Internal Helpers (Zero External Crates, Deterministic, Clippy-Clean)
// ============================================================================

#[must_use]
fn idx_u32(idx: usize) -> u32 {
    u32::try_from(idx).unwrap_or(u32::MAX)
}

#[must_use]
fn node_imm_i64(node: UpqNode) -> i64 {
    i64::from_ne_bytes(node.imm64().unwrap_or(u64::from(node.a)).to_ne_bytes())
}

fn parse_toml_dependency_keys(toml_src: &str) -> BTreeSet<String> {
    let (mut deps, mut in_deps) = (BTreeSet::new(), false);
    for line in toml_src
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if line.starts_with('[') {
            in_deps = line == "[dependencies]";
        } else if in_deps
            && let Some((k, _)) = line.split_once('=')
            && !k.trim().is_empty()
        {
            deps.insert(String::from(k.trim()));
        }
    }
    deps
}

fn has_prev_attr(lines: &[&str], idx: usize, lookback: usize, pred: impl Fn(&str) -> bool) -> bool {
    lines[idx.saturating_sub(lookback)..idx]
        .iter()
        .any(|p| pred(p.trim()))
}

fn find_line_violation(
    stripped: &str,
    check: impl Fn(&[&str], usize, &str) -> Option<String>,
) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| check(&lines, i, l.trim()))
}

fn check_r11_enum_repr(_raw: &str, stripped: &str) -> Option<String> {
    find_line_violation(stripped, |lines, idx, t| {
        if !t.starts_with("pub enum ") {
            return None;
        }
        let fieldless = lines[idx + 1..]
            .iter()
            .map(|l| l.trim())
            .take_while(|b| !b.starts_with('}'))
            .all(|b| !b.contains('(') && !b.contains('{'));
        (fieldless && !has_prev_attr(lines, idx, 4, |p| p.contains("#[repr(u8)]")))
            .then(|| format!("fieldless enum `{t}` is missing `#[repr(u8)]`"))
    })
}

fn check_r12_layout_contract(_raw: &str, stripped: &str) -> Option<String> {
    find_line_violation(stripped, |lines, idx, t| {
        if !t.starts_with("pub struct ") {
            return None;
        }
        if t.contains('(')
            && t.ends_with(");")
            && !has_prev_attr(lines, idx, 5, |p| p.contains("#[repr(transparent)]"))
        {
            return Some(format!(
                "unit newtype `{t}` is missing `#[repr(transparent)]`"
            ));
        }
        (t.contains("Design")
            && !has_prev_attr(lines, idx, 5, |p| {
                p.contains("repr(C, align(64))")
                    || (p.contains("repr(C)") && p.contains("align(64)"))
            }))
        .then(|| format!("design struct `{t}` is missing `#[repr(C, align(64))]`"))
    })
}

fn check_r13_const_new(_raw: &str, stripped: &str) -> Option<String> {
    (stripped.contains("pub fn new(") && !stripped.contains("pub const fn new(")).then(|| {
        String::from("pure constructor `pub fn new(...)` should be `pub const fn new(...)`")
    })
}

fn check_r14_error_nostd(_raw: &str, stripped: &str) -> Option<String> {
    const CHECKS: &[(&str, bool, &str)] = &[
        (
            "std::error::Error",
            true,
            "error enum must implement `core::error::Error`, not `std::error::Error`",
        ),
        (
            "impl core::error::Error for ",
            false,
            "error enum is missing `impl core::error::Error`",
        ),
        (
            "impl core::fmt::Display for ",
            false,
            "error enum is missing `impl core::fmt::Display`",
        ),
        (
            "#[cold]",
            false,
            "error constructors are missing `#[cold]` attribute",
        ),
    ];
    if !stripped
        .lines()
        .any(|l| l.trim().starts_with("pub enum ") && l.contains("Error"))
    {
        return None;
    }
    CHECKS
        .iter()
        .find(|&&(n, forbid, _)| stripped.contains(n) == forbid)
        .map(|&(_, _, m)| String::from(m))
}

fn check_r15_pedantic_attrs(_raw: &str, stripped: &str) -> Option<String> {
    if let Some(v) = find_line_violation(stripped, |lines, idx, t| {
        ((t.starts_with("pub fn ") || t.starts_with("pub const fn "))
            && t.contains("->")
            && !has_prev_attr(lines, idx, 4, |p| p.contains("#[must_use")))
        .then(|| format!("value-returning `{t}` is missing `#[must_use]`"))
    }) {
        return Some(v);
    }
    (stripped.contains("pub const fn new()") && !stripped.contains("impl Default for "))
        .then(|| String::from("type with zero-arg `pub const fn new()` is missing `impl Default`"))
}

fn check_r16_delimiters_and_hygiene(raw: &str, stripped: &str) -> Option<String> {
    const PAIRS: [(char, char); 3] = [(')', '('), (']', '['), ('}', '{')];
    if let Some((no, _)) = raw
        .lines()
        .enumerate()
        .find(|(_, l)| l.ends_with(' ') || l.ends_with('\t'))
    {
        return Some(format!("trailing whitespace detected on line {}", no + 1));
    }
    let mut stack = Vec::new();
    for ch in stripped.chars() {
        if matches!(ch, '(' | '[' | '{') {
            stack.push(ch);
        } else if let Some(&(_, open)) = PAIRS.iter().find(|&&(c, _)| c == ch)
            && stack.pop() != Some(open)
        {
            return Some(format!("unbalanced `{ch}` delimiter"));
        }
    }
    stack.pop().map(|u| format!("unclosed `{u}` delimiter"))
}

#[must_use]
fn strip_comments_and_literals(src: &str) -> String {
    let (bytes, len, mut out, mut i) = (
        src.as_bytes(),
        src.len(),
        String::with_capacity(src.len()),
        0usize,
    );
    while i < len {
        match (bytes[i], bytes.get(i + 1).copied()) {
            (b'/', Some(b'/')) => {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            (b'/', Some(b'*')) => {
                let (mut depth, mut p) = (1usize, i + 2);
                while p < len && depth > 0 {
                    match (bytes[p], bytes.get(p + 1).copied()) {
                        (b'/', Some(b'*')) => {
                            depth += 1;
                            p += 2;
                        }
                        (b'*', Some(b'/')) => {
                            depth -= 1;
                            p += 2;
                        }
                        (b'\n', _) => {
                            out.push('\n');
                            p += 1;
                        }
                        _ => p += 1,
                    }
                }
                i = p;
            }
            (b'"', _) => {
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
            }
            _ => {
                let ch = src[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

#[must_use]
fn has_word(haystack: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let (bytes, is_id) = (haystack.as_bytes(), |b: u8| {
        b.is_ascii_alphanumeric() || b == b'_'
    });
    let mut off = 0usize;
    while let Some(pos) = haystack[off..].find(word) {
        let (abs, right) = (off + pos, off + pos + word.len());
        if (abs == 0 || !is_id(bytes[abs - 1])) && (right >= bytes.len() || !is_id(bytes[right])) {
            return true;
        }
        off = abs + 1;
    }
    false
}

#[must_use]
const fn is_int_arith_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::IAdd | OpCode::ISub | OpCode::IMul | OpCode::IDivS | OpCode::IRemS | OpCode::INeg
    )
}
#[must_use]
const fn is_bitwise_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::BitNot
            | OpCode::Shl
            | OpCode::ShrS
            | OpCode::ShrU
    )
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
    is_int_arith_op(op)
        || matches!(
            op,
            OpCode::Return
                | OpCode::Branch
                | OpCode::Call
                | OpCode::TailCall
                | OpCode::Assert
                | OpCode::Store
        )
}

#[must_use]
const fn icmp_op_str(raw_pred: u32, invert: bool) -> &'static str {
    let (n, inv) = match CmpPred::from_u32(raw_pred) {
        Some(CmpPred::Ne) => ("!=", "=="),
        Some(CmpPred::LtS | CmpPred::LtU) => ("<", ">="),
        Some(CmpPred::LeS | CmpPred::LeU) => ("<=", ">"),
        Some(CmpPred::GtS | CmpPred::GtU) => (">", "<="),
        Some(CmpPred::GeS | CmpPred::GeU) => (">=", "<"),
        Some(CmpPred::Eq) | None => ("==", "!="),
    };
    if invert { inv } else { n }
}

#[must_use]
fn format_i64_literal(v: i64, force_suffix: bool) -> String {
    if v == i64::MIN {
        String::from("i64::MIN")
    } else if !force_suffix && i32::try_from(v).is_ok() {
        format!("{v}")
    } else {
        format!("{v}i64")
    }
}

fn inline_atom_expr_with_mode(
    ctx: &FnEmitCtx<'_>,
    node_id: u32,
    force_i64_suffix: bool,
) -> Option<String> {
    let idx = node_id as usize;
    let node = *ctx.arena.nodes.get(idx)?;
    match node.opcode()? {
        OpCode::Param => Some(ctx.sig.params.get(node.a as usize).map_or_else(
            || String::from(if force_i64_suffix { "0i64" } else { "0" }),
            |(p, _)| p.clone(),
        )),
        OpCode::ConstInt => Some(format_i64_literal(node_imm_i64(node), force_i64_suffix)),
        OpCode::ConstBool => Some(String::from(if node.a != 0 { "true" } else { "false" })),
        OpCode::ConstUnit => Some(String::from("()")),
        OpCode::ZeroInit => {
            let ty = map_rust_type_named(
                ctx.type_names,
                ctx.arena.types.get(idx).copied().unwrap_or(TY_I64),
                false,
            );
            Some(if force_i64_suffix && ty == "i64" {
                String::from("0i64")
            } else {
                default_value_for_rust_ty(&ty)
            })
        }
        _ => None,
    }
}

fn inline_atom_expr(ctx: &FnEmitCtx<'_>, node_id: u32) -> Option<String> {
    inline_atom_expr_with_mode(ctx, node_id, false)
}

#[must_use]
fn expr_has_clear_ty(ctx: &FnEmitCtx<'_>, id: u32) -> bool {
    if let Some(inlined) = ctx.inlined_exprs.get(&id) {
        return inlined.clear_ty;
    }
    let Some(&node) = ctx.arena.nodes.get(id as usize) else {
        return false;
    };
    match node.opcode() {
        Some(OpCode::ConstInt) => {
            let v = node_imm_i64(node);
            v == i64::MIN || i32::try_from(v).is_err()
        }
        Some(OpCode::ZeroInit) => {
            map_rust_type(
                ctx.arena.types.get(id as usize).copied().unwrap_or(TY_I64),
                false,
            ) != "i64"
        }
        Some(_) => true,
        None => false,
    }
}

#[must_use]
fn phi_has_clear_ty(ctx: &FnEmitCtx<'_>, node: UpqNode) -> bool {
    phi_incoming_pairs(ctx.arena, node)
        .iter()
        .any(|&(_, v)| expr_has_clear_ty(ctx, v))
}

#[must_use]
fn module_uses_slice_or_array_sum(module: &UpqModule) -> bool {
    module.functions.iter().any(|arena| {
        let (mut has_slice_or_array, mut has_add) = (false, false);
        for node in &arena.nodes {
            match node.opcode() {
                Some(OpCode::VecReduce) => return true,
                Some(
                    OpCode::ArrayNew
                    | OpCode::SliceNew
                    | OpCode::SliceLen
                    | OpCode::SliceGet
                    | OpCode::SliceSet,
                ) => has_slice_or_array = true,
                Some(OpCode::IAdd) => has_add = true,
                _ => {}
            }
        }
        has_slice_or_array && has_add
    })
}

type SingleUseConsumer = (u32, OpCode, u32, usize, bool);

fn collect_single_use_consumers(
    base_ctx: &FnEmitCtx<'_>,
    spans: &[(usize, usize)],
    node_to_block: &[u32],
    allow_phi_edge_inline: bool,
) -> BTreeMap<u32, SingleUseConsumer> {
    let (mut consumers, mut scratch) = (BTreeMap::new(), Vec::new());
    for (idx, &node) in base_ctx.arena.nodes.iter().enumerate() {
        let use_id = idx_u32(idx);
        let Some(op) = node.opcode() else { continue };
        if !base_ctx.is_live(use_id, op) {
            continue;
        }
        if op == OpCode::Phi {
            if !allow_phi_edge_inline {
                continue;
            }
            for (pred_bb, val_id) in phi_incoming_pairs(base_ctx.arena, node) {
                if base_ctx.use_counts.get(&val_id).copied().unwrap_or(0) == 1
                    && let Some(&(_, pred_end)) = spans.get(pred_bb as usize)
                {
                    consumers.insert(val_id, (use_id, op, pred_bb, pred_end, false));
                }
            }
            continue;
        }
        let use_bb = node_to_block.get(idx).copied().unwrap_or(u32::MAX);
        base_ctx.push_operands(node, &mut scratch);
        for &op_id in &scratch {
            if base_ctx.use_counts.get(&op_id).copied().unwrap_or(0) == 1 {
                consumers.insert(
                    op_id,
                    (
                        use_id,
                        op,
                        use_bb,
                        idx,
                        is_int_arith_op(op) && node.a == op_id,
                    ),
                );
            }
        }
    }
    consumers
}

fn collect_inlined_exprs(
    base_ctx: &FnEmitCtx<'_>,
    hoisted: &BTreeSet<u32>,
    allow_phi_edge_inline: bool,
) -> BTreeMap<u32, InlinedExpr> {
    const MAX_INLINE_DEPTH: u8 = 2;
    const MAX_INLINE_LEN: usize = 96;

    let (spans, node_to_block) = if base_ctx.arena.block_spans.is_empty() {
        (
            vec![(0usize, base_ctx.arena.nodes.len())],
            vec![0u32; base_ctx.arena.nodes.len()],
        )
    } else {
        build_node_to_block(base_ctx.arena)
    };
    let consumers =
        collect_single_use_consumers(base_ctx, &spans, &node_to_block, allow_phi_edge_inline);
    let mut scratch = Vec::new();
    let mut ctx = FnEmitCtx {
        use_counts: base_ctx.use_counts.clone(),
        node_names: base_ctx.node_names.clone(),
        inlined_exprs: BTreeMap::new(),
        ..*base_ctx
    };

    for (idx, &node) in base_ctx.arena.nodes.iter().enumerate() {
        let id = idx_u32(idx);
        if !ctx.used_nodes.contains(&id) || hoisted.contains(&id) {
            continue;
        }
        let Some(op) = node.opcode() else { continue };
        let has_local_name = ctx.module.local_name(ctx.sig.fn_def_id, id).is_some();
        // Always inline pure field projections `base.field` unless explicitly bound by a user `bind` name.
        if op == OpCode::StructProj && !has_local_name {
            if let Some((_, expr)) = emit_struct_proj_expr(&ctx, idx, node) {
                ctx.inlined_exprs
                    .insert(id, InlinedExpr::pure(expr, 0, false));
            }
            continue;
        }
        // Preserve explicit user `bind` names unless it is a single-use tail return.
        if has_local_name
            && !consumers
                .get(&id)
                .is_some_and(|&(_, cop, _, _, _)| cop == OpCode::Return)
        {
            continue;
        }
        if op == OpCode::ICmp {
            if let Some(&(_, cop, cbb, cpos, _)) = consumers.get(&id)
                && matches!(cop, OpCode::Assert | OpCode::Branch)
                && node_to_block.get(idx).copied() == Some(cbb)
                && idx < cpos
            {
                let expr = emit_cmp_expr(&ctx, node, false);
                if expr.len() <= MAX_INLINE_LEN {
                    ctx.inlined_exprs
                        .insert(id, InlinedExpr::pure(expr, 1, true));
                }
            }
            continue;
        }
        let (is_arith, is_bit) = (is_int_arith_op(op), is_bitwise_op(op));
        if !is_arith && !is_bit {
            continue;
        }
        let Some(&(consumer_id, consumer_op, consumer_bb, consumer_pos, is_recv)) =
            consumers.get(&id)
        else {
            continue;
        };
        let def_bb = node_to_block.get(idx).copied().unwrap_or(u32::MAX);
        if def_bb == u32::MAX || def_bb != consumer_bb || idx >= consumer_pos {
            continue;
        }
        let Some(expr) = emit_binop_expr(&ctx, id, node, op) else {
            continue;
        };
        if expr.len() > MAX_INLINE_LEN {
            continue;
        }

        let op_info = |op_id: u32| {
            ctx.inlined_exprs
                .get(&op_id)
                .map_or((0, false), |e| (e.depth, e.fallible))
        };
        let (d1, f1) = op_info(node.a);
        let (sub_depth, sub_fallible) = if matches!(op, OpCode::INeg | OpCode::BitNot) {
            (d1, f1)
        } else {
            let (d2, f2) = op_info(node.b);
            (d1.max(d2), f1 || f2)
        };
        let depth = sub_depth.saturating_add(1);
        let direct_result_qmark =
            is_arith && expr.ends_with(".ok_or(DomainError::ArithmeticOverflow)?");
        let fallible = sub_fallible || direct_result_qmark || expr.contains('?');
        let clear_ty = is_arith
            || expr_has_clear_ty(&ctx, node.a)
            || (op != OpCode::BitNot && expr_has_clear_ty(&ctx, node.b));
        if depth > MAX_INLINE_DEPTH || (fallible && depth > 1) || (is_recv && !clear_ty) {
            continue;
        }

        if fallible {
            let intervening_ok = (idx + 1..consumer_pos).all(|mid| {
                let mid_id = idx_u32(mid);
                ctx.arena.nodes[mid].opcode().is_none_or(|mid_op| {
                    is_leaf_atom_op(mid_op)
                        || is_terminator_op(mid_op)
                        || !ctx.is_live(mid_id, mid_op)
                        || ctx.inlined_exprs.get(&mid_id).is_some_and(|e| !e.fallible)
                })
            });
            if !intervening_ok {
                continue;
            }
            if consumer_op != OpCode::Phi
                && let Some(&cnode) = ctx.arena.nodes.get(consumer_id as usize)
            {
                ctx.push_operands(cnode, &mut scratch);
                let my_pos = scratch.iter().position(|&x| x == id).unwrap_or(0);
                if scratch[..my_pos].iter().any(|&prev| {
                    prev > id && ctx.inlined_exprs.get(&prev).is_some_and(|e| e.fallible)
                }) {
                    continue;
                }
            }
        }
        ctx.inlined_exprs.insert(
            id,
            InlinedExpr {
                expr,
                depth,
                clear_ty,
                fallible,
                direct_result_qmark,
                needs_infix_parens: is_bit,
            },
        );
    }
    ctx.inlined_exprs
}

fn call_arg_node_ids(arena: &UpqFunctionArena, node: UpqNode, expected: usize) -> Vec<u32> {
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
        return arena.ext_slice(node.b, node.c).map_or_else(Vec::new, |s| {
            s.iter()
                .copied()
                .filter(|&id| id != NodeId::NONE.raw())
                .collect()
        });
    }
    [node.b, node.c]
        .into_iter()
        .take(expected)
        .filter(|&id| id != NodeId::NONE.raw())
        .collect()
}

fn phi_incoming_pairs(arena: &UpqFunctionArena, node: UpqNode) -> Vec<(u32, u32)> {
    let (mut pairs, mut seen) = (Vec::new(), BTreeSet::new());
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
        && let Some(raw) = arena.ext_slice(node.a, node.b)
    {
        for &[pred, val] in raw.as_chunks::<2>().0 {
            if val != NodeId::NONE.raw() && seen.insert(pred) {
                pairs.push((pred, val));
            }
        }
    }
    pairs
}

fn push_node_operands(
    arena: &UpqFunctionArena,
    node: UpqNode,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
    out: &mut Vec<u32>,
) {
    let Some(op) = node.opcode() else { return };
    match op {
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IRemS
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrS
        | OpCode::ShrU
        | OpCode::ICmp => out.extend([node.a, node.b]),
        OpCode::INeg | OpCode::BitNot | OpCode::Branch | OpCode::StructProj | OpCode::Assert => {
            out.push(node.a)
        }
        OpCode::Store => out.push(node.b),
        OpCode::StructNew => {
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(raw) = arena.ext_slice(node.a, node.b)
            {
                out.extend(raw.iter().copied().filter(|&id| id != NodeId::NONE.raw()));
            }
        }
        OpCode::Return if ret_ty != "()" && node.a != NodeId::NONE.raw() => out.push(node.a),
        OpCode::Select => out.extend([node.a, node.b, node.c]),
        OpCode::Phi => out.extend(phi_incoming_pairs(arena, node).into_iter().map(|(_, v)| v)),
        OpCode::Call | OpCode::TailCall => {
            if let Some(c) = fn_map.get(&u64::from(node.a)) {
                out.extend(call_arg_node_ids(arena, node, c.params.len()));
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
    let (limit, mut used, mut wl, mut scratch) = (
        idx_u32(arena.nodes.len()),
        BTreeSet::new(),
        Vec::new(),
        Vec::new(),
    );
    let mut enq = |n: UpqNode, used: &mut BTreeSet<u32>, wl: &mut Vec<u32>| {
        scratch.clear();
        push_node_operands(arena, n, fn_map, ret_ty, &mut scratch);
        for &id in &scratch {
            if id < limit && used.insert(id) {
                wl.push(id);
            }
        }
    };
    for &n in &arena.nodes {
        if n.opcode().is_some_and(is_root_op) {
            enq(n, &mut used, &mut wl);
        }
    }
    while let Some(id) = wl.pop() {
        if let Some(&n) = arena.nodes.get(id as usize) {
            enq(n, &mut used, &mut wl);
        }
    }
    used
}

fn collect_node_use_counts(
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    ret_ty: &str,
    used: &BTreeSet<u32>,
) -> BTreeMap<u32, u32> {
    let (mut counts, mut scratch) = (BTreeMap::new(), Vec::new());
    for (idx, &n) in arena.nodes.iter().enumerate() {
        if !used.contains(&idx_u32(idx)) && !n.opcode().is_some_and(is_root_op) {
            continue;
        }
        scratch.clear();
        push_node_operands(arena, n, fn_map, ret_ty, &mut scratch);
        for &id in &scratch {
            *counts.entry(id).or_insert(0) += 1;
        }
    }
    counts
}

fn collect_hoisted_nodes(ctx: &FnEmitCtx<'_>) -> BTreeSet<u32> {
    let (spans, node_to_block) = build_node_to_block(ctx.arena);
    let (mut hoisted, mut scratch) = (BTreeSet::new(), Vec::new());
    for (bb_idx, &(start, end)) in spans.iter().enumerate() {
        let bb_id = idx_u32(bb_idx);
        for use_idx in start..end {
            let n = ctx.arena.nodes[use_idx];
            let Some(op) = n.opcode() else { continue };
            if !ctx.is_live(idx_u32(use_idx), op) {
                continue;
            }
            ctx.push_operands(n, &mut scratch);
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

fn collect_used_param_indices(arena: &UpqFunctionArena, used: &BTreeSet<u32>) -> BTreeSet<u32> {
    arena
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            (n.opcode() == Some(OpCode::Param) && used.contains(&idx_u32(i))).then_some(n.a)
        })
        .collect()
}

#[must_use]
const fn map_rust_type(ty: TypeId, is_ret: bool) -> &'static str {
    match ty {
        TY_UNIT => "()",
        TY_BOOL => "bool",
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
fn map_rust_type_named(type_names: &BTreeMap<u32, String>, ty: TypeId, is_ret: bool) -> String {
    type_names
        .get(&ty.raw())
        .cloned()
        .unwrap_or_else(|| String::from(map_rust_type(ty, is_ret)))
}

#[must_use]
fn default_value_for_rust_ty(rust_ty: &str) -> String {
    const DEFAULTS: &[(&str, &str)] = &[
        ("()", "()"),
        ("bool", "false"),
        ("i64", "0"),
        ("u64", "0u64"),
        ("f64", "0.0f64"),
        ("&'static str", "\"\""),
        ("&str", "\"\""),
    ];
    DEFAULTS
        .iter()
        .find(|&&(k, _)| k == rust_ty)
        .map_or_else(|| format!("{rust_ty}::new()"), |&(_, v)| String::from(v))
}

const OP_SEMANTIC_HINTS: &[(OpCode, &str)] = &[
    (OpCode::StructProj, "field_val"),
    (OpCode::IAdd, "sum"),
    (OpCode::ISub, "diff"),
    (OpCode::IMul, "prod"),
    (OpCode::IDivS, "quot"),
    (OpCode::IRemS, "rem"),
    (OpCode::INeg, "neg"),
    (OpCode::BitAnd, "bits"),
    (OpCode::BitOr, "bits"),
    (OpCode::BitXor, "bits"),
    (OpCode::BitNot, "bits"),
    (OpCode::Shl, "shifted"),
    (OpCode::ShrS, "shifted"),
    (OpCode::ShrU, "shifted"),
    (OpCode::ICmp, "cond"),
    (OpCode::Select, "selected"),
    (OpCode::Phi, "merged"),
];

fn build_semantic_node_names(
    module: &UpqModule,
    type_names: &BTreeMap<u32, String>,
    sig: &BorrowElidedSig,
    arena: &UpqFunctionArena,
    fn_map: &BTreeMap<u64, &BorrowElidedSig>,
    used_nodes: &BTreeSet<u32>,
) -> BTreeMap<u32, String> {
    let mut reserved: BTreeSet<String> = sig.params.iter().map(|(p, _)| p.clone()).collect();
    reserved.insert(sig.rust_name.clone());
    let mut names = BTreeMap::new();
    let mut alloc =
        |base: String| alloc_unique_name(&mut reserved, base, |b, n| format!("{b}_{}", n + 2));

    // Pass 1: explicit user `bind` source names always win their exact names.
    for idx in 0..arena.nodes.len() {
        let id = idx_u32(idx);
        if used_nodes.contains(&id)
            && let Some(raw) = module.local_name(sig.fn_def_id, id)
        {
            names.insert(id, alloc(sanitize_local_ident(raw)));
        }
    }
    // Pass 2: clean semantic names for compiler temporaries (zero `v0`/`v7` noise).
    for (idx, &node) in arena.nodes.iter().enumerate() {
        let id = idx_u32(idx);
        if !used_nodes.contains(&id) || names.contains_key(&id) {
            continue;
        }
        let Some(op) = node.opcode() else { continue };
        if is_leaf_atom_op(op) || is_terminator_op(op) {
            continue;
        }
        let hint = match op {
            OpCode::Call => fn_map.get(&u64::from(node.a)).map_or_else(
                || String::from("call_res"),
                |c| format!("{}_val", c.rust_name),
            ),
            OpCode::StructNew => arena
                .types
                .get(idx)
                .and_then(|t| type_names.get(&t.raw()))
                .map_or_else(|| String::from("record"), |t| to_snake_case_ascii(t)),
            _ => String::from(
                OP_SEMANTIC_HINTS
                    .iter()
                    .find(|&&(k, _)| k == op)
                    .map_or("val", |&(_, h)| h),
            ),
        };
        names.insert(id, alloc(sanitize_local_ident(&hint)));
    }
    names
}

fn emit_struct_new_expr(
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
) -> Option<(String, String)> {
    let ty_id = ctx.arena.types.get(idx).copied().unwrap_or(TY_UNIT);
    let (ty_name, fields) = (
        ctx.type_names.get(&ty_id.raw())?,
        ctx.module.fields_of(ty_id)?,
    );
    let vals = if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
        ctx.arena.ext_slice(node.a, node.b).unwrap_or(&[])
    } else {
        &[]
    };
    let init_parts: Vec<String> = fields
        .iter()
        .enumerate()
        .map(|(i, (raw, fty))| {
            let expr = vals
                .get(i)
                .filter(|&&vid| vid != NodeId::NONE.raw())
                .map_or_else(
                    || default_value_for_rust_ty(&map_rust_type_named(ctx.type_names, *fty, false)),
                    |&vid| ctx.val_expr(vid),
                );
            format!("{}: {expr}", sanitize_field_ident(raw, i))
        })
        .collect();
    Some((
        ty_name.clone(),
        format!("{ty_name} {{ {} }}", init_parts.join(", ")),
    ))
}

fn emit_struct_proj_expr(
    ctx: &FnEmitCtx<'_>,
    idx: usize,
    node: UpqNode,
) -> Option<(String, String)> {
    let base_ty = ctx
        .arena
        .types
        .get(node.a as usize)
        .copied()
        .unwrap_or(TY_UNIT);
    let (raw_fname, fty) = ctx.module.fields_of(base_ty)?.get(node.b as usize)?;
    let rty = map_rust_type_named(
        ctx.type_names,
        ctx.arena.types.get(idx).copied().unwrap_or(*fty),
        false,
    );
    Some((
        rty,
        format!(
            "{}.{}",
            ctx.val_receiver(node.a),
            sanitize_field_ident(raw_fname, node.b as usize)
        ),
    ))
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
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.') {
                c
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
    let (mut out, mut prev_blank) = (String::with_capacity(src.len()), false);
    for raw in src.lines() {
        let t = raw.trim_end_matches([' ', '\t']);
        if t.is_empty() && prev_blank {
            continue;
        }
        out.push_str(t);
        out.push('\n');
        prev_blank = t.is_empty();
    }
    out
}

#[must_use]
fn sanitize_type_ident(raw: &str) -> String {
    let (mut res, mut cap) = (String::new(), true);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            res.push(if cap { ch.to_ascii_uppercase() } else { ch });
            cap = false;
        } else {
            cap = true;
        }
    }
    if res.is_empty() {
        return String::from("GiftType");
    }
    if res.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        res.insert_str(0, "Gift");
    }
    if RUST_2024_KEYWORDS.contains(&res.as_str()) {
        res.push_str("Ty");
    }
    res
}

#[must_use]
fn to_snake_case_ascii(raw: &str) -> String {
    let (mut res, mut prev_sep, mut prev_ld) = (String::new(), true, false);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if !res.is_empty() && !prev_sep && prev_ld {
                    res.push('_');
                }
                res.push(ch.to_ascii_lowercase());
                prev_ld = false;
            } else {
                res.push(ch);
                prev_ld = true;
            }
            prev_sep = false;
        } else if !res.is_empty() && !prev_sep {
            res.push('_');
            prev_sep = true;
            prev_ld = false;
        }
    }
    while res.ends_with('_') {
        res.pop();
    }
    res
}

#[must_use]
fn sanitize_snake_ident(
    raw: &str,
    empty: String,
    digit_pre: &str,
    kw_suf: &str,
    check_local: bool,
) -> String {
    let mut res = to_snake_case_ascii(raw);
    if res.is_empty() {
        return empty;
    }
    if res.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        res.insert_str(0, digit_pre);
    }
    let local = check_local
        && res
            .strip_prefix('v')
            .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
    if RUST_2024_KEYWORDS.contains(&res.as_str()) || local {
        res.push_str(kw_suf);
    }
    res
}

#[must_use]
fn sanitize_fn_ident(raw: &str) -> String {
    sanitize_snake_ident(raw, String::from("gift_fn"), "fn_", "_fn", false)
}
#[must_use]
fn sanitize_param_ident(raw: &str, idx: usize) -> String {
    sanitize_snake_ident(raw, format!("p{idx}"), "p_", "_param", true)
}
#[must_use]
fn sanitize_field_ident(raw: &str, idx: usize) -> String {
    sanitize_snake_ident(raw, format!("field_{idx}"), "f_", "_field", false)
}
#[must_use]
fn sanitize_local_ident(raw: &str) -> String {
    sanitize_snake_ident(raw, String::from("val"), "v_", "_val", false)
}

// ============================================================================
// 7. Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::CfgBuilder;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

    const PURE: NodeFlags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    const TERM: NodeFlags =
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

    fn new_module(name: &str) -> UpqModule {
        let mut m = UpqModule::new(name);
        m.intern_default_types();
        m
    }
    fn meta(enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            enc,
        )
    }
    fn emit_i64(b: &mut CfgBuilder, v: u64) -> NodeId {
        b.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                PURE,
                v,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }
    fn emit_inline(
        b: &mut CfgBuilder,
        op: OpCode,
        flags: NodeFlags,
        a: u32,
        x: u32,
        c: u32,
        ty: TypeId,
    ) -> NodeId {
        b.emit(
            UpqNode::new(op, meta(OperandEnc::Inline3), flags, a, x, c),
            ty,
            DebugSpan::DUMMY,
        )
    }
    fn emit_ext(
        b: &mut CfgBuilder,
        op: OpCode,
        flags: NodeFlags,
        a: u32,
        elems: &[u32],
        ty: TypeId,
    ) -> NodeId {
        let (off, len) = b.push_ext_operands(elems);
        b.emit(
            UpqNode::new(op, meta(OperandEnc::ExtSlice), flags, a, off, len),
            ty,
            DebugSpan::DUMMY,
        )
    }
    fn cert(id: NodeId, min: i128, max: i128, tag: &str) -> VerifiedRangeCert {
        VerifiedRangeCert {
            node_id: id.raw(),
            min,
            max,
            proof_cert_id: String::from(tag),
        }
    }
    fn assert_has(src: &str, needles: &[&str]) {
        for n in needles {
            assert!(src.contains(n), "missing: {n}");
        }
    }
    fn assert_lacks(src: &str, needles: &[&str]) {
        for n in needles {
            assert!(!src.contains(n), "unexpected: {n}");
        }
    }

    fn assert_masterpiece(src: &str) {
        let r = audit_rust0_masterpiece(src);
        assert!(r.violations.is_empty(), "{:?}", r.violations);
        assert_eq!(
            (r.rules_passed, r.score_bps),
            (MASTERPIECE_RULE_COUNT, MASTERPIECE_MAX_BPS)
        );
        assert!(r.is_masterpiece());
    }

    fn assert_ws_masterpiece(ws: &EjectedWorkspace) {
        assert!(verify_three_zone_acyclic_deps(ws));
        for rs in [
            "core_domain/src/lib.rs",
            "app_workflow/src/lib.rs",
            "host_runtime/src/main.rs",
        ] {
            assert_masterpiece(&ws.files[rs]);
        }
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
        let mut module = new_module("clearing_ledger");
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
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let (c0, c1) = (emit_i64(&mut b, 100), emit_i64(&mut b, 250));
        let sum = emit_inline(&mut b, OpCode::IAdd, PURE, c0.raw(), c1.raw(), 0, TY_I64);
        b.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                TERM,
                sum.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        push_i64_fn(&mut module, "settle_pair", 0, b.finish(1, 1));
        (
            module,
            vec![
                cert(c0, 0, 1_000_000, "W2-ADD-001"),
                cert(c1, 0, 1_000_000, "W2-ADD-001"),
            ],
        )
    }

    fn build_fib_module(
        mod_name: &str,
        cmp_pred: CmpPred,
        cmp_imm: u64,
        ext_second_call: bool,
        param_name: Option<&str>,
    ) -> (UpqModule, [NodeId; 3]) {
        let (mut module, mut b) = (new_module(mod_name), CfgBuilder::new());
        let (bb_entry, bb_base, bb_rec, bb_merge) =
            (b.new_block(), b.new_block(), b.new_block(), b.new_block());

        b.switch_to_block(bb_entry);
        let (n_param, cmp_c) = (
            emit_inline(&mut b, OpCode::Param, PURE, 0, 0, 0, TY_I64),
            emit_i64(&mut b, cmp_imm),
        );
        let cond = emit_inline(
            &mut b,
            OpCode::ICmp,
            PURE,
            n_param.raw(),
            cmp_c.raw(),
            cmp_pred.as_u32(),
            TY_BOOL,
        );
        emit_inline(
            &mut b,
            OpCode::Branch,
            TERM,
            cond.raw(),
            bb_base.raw(),
            bb_rec.raw(),
            TY_UNIT,
        );
        b.add_edge(bb_entry, bb_base);
        b.add_edge(bb_entry, bb_rec);

        b.switch_to_block(bb_base);
        emit_inline(&mut b, OpCode::Jump, TERM, bb_merge.raw(), 0, 0, TY_UNIT);
        b.add_edge(bb_base, bb_merge);

        b.switch_to_block(bb_rec);
        let (one, two) = (emit_i64(&mut b, 1), emit_i64(&mut b, 2));
        let n_minus_1 = emit_inline(
            &mut b,
            OpCode::ISub,
            PURE,
            n_param.raw(),
            one.raw(),
            0,
            TY_I64,
        );
        let call_1 = emit_inline(
            &mut b,
            OpCode::Call,
            NodeFlags::EMPTY,
            1,
            n_minus_1.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        );
        let n_minus_2 = emit_inline(
            &mut b,
            OpCode::ISub,
            PURE,
            n_param.raw(),
            two.raw(),
            0,
            TY_I64,
        );
        let call_2 = if ext_second_call {
            emit_ext(
                &mut b,
                OpCode::Call,
                NodeFlags::EMPTY,
                1,
                &[n_minus_2.raw()],
                TY_I64,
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
        let rec_sum = emit_inline(
            &mut b,
            OpCode::IAdd,
            PURE,
            call_1.raw(),
            call_2.raw(),
            0,
            TY_I64,
        );
        emit_inline(&mut b, OpCode::Jump, TERM, bb_merge.raw(), 0, 0, TY_UNIT);
        b.add_edge(bb_rec, bb_merge);

        b.switch_to_block(bb_merge);
        let (off, len) =
            b.push_ext_operands(&[bb_base.raw(), n_param.raw(), bb_rec.raw(), rec_sum.raw()]);
        let phi_res = b.emit(
            UpqNode::new(OpCode::Phi, meta(OperandEnc::ExtSlice), PURE, off, len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_inline(&mut b, OpCode::Return, TERM, phi_res.raw(), 0, 0, TY_UNIT);

        push_i64_fn(&mut module, "fib", 1, b.finish(1, 1));
        if let Some(p) = param_name {
            module.fn_param_names.insert(1, vec![String::from(p)]);
        }
        (module, [n_minus_1, n_minus_2, rec_sum])
    }

    #[test]
    fn proof_erasure_i128_boundary_cases_are_sound_and_fail_closed() {
        let (min, max) = (I64_MIN_128, I64_MAX_128);
        for (op, lhs, rhs, expected) in [
            (ArithOp::Add, (0, max - 1), (0, 1), true),
            (ArithOp::Add, (0, max), (0, 1), false),
            (ArithOp::Add, (min + 1, 0), (-1, 0), true),
            (ArithOp::Add, (min, 0), (-1, 0), false),
            (ArithOp::Sub, (min + 1, max), (0, 1), true),
            (ArithOp::Sub, (min, 0), (1, 1), false),
            (ArithOp::Sub, (0, max), (-1, 0), false),
            (ArithOp::Mul, (-1_000, 1_000), (-1_000, 1_000), true),
            (ArithOp::Mul, (min, min), (-1, -1), false),
            (ArithOp::Mul, (max, max), (2, 2), false),
            (ArithOp::Div, (-1_000, 1_000), (1, 100), true),
            (ArithOp::Div, (-1_000, 1_000), (-1, 1), false),
            (ArithOp::Div, (min, min), (-1, -1), false),
            (ArithOp::Rem, (min, max), (2, 100), true),
            (ArithOp::Rem, (min, max), (-2, 2), false),
            (ArithOp::Rem, (min, min), (-1, -1), false),
            (ArithOp::Add, (10, 5), (0, 1), false),
            (ArithOp::Add, (i128::MAX, i128::MAX), (1, 1), false),
            (ArithOp::Mul, (i128::MAX, i128::MAX), (2, 2), false),
        ] {
            assert_eq!(can_erase_overflow(op, lhs, rhs), expected);
        }
    }

    #[test]
    fn emitted_single_crate_passes_10000_bps_audit_and_proof_erasure() {
        let (module, certs) = sample_module_with_add();
        let erased = emit_single_crate_rust0(&module, &certs);
        assert_has(
            &erased,
            &[
                "Ok(100i64.wrapping_add(250) /* proof_cert: W2-ADD-001 */)",
                "#![no_std]",
                "#![forbid(unsafe_code)]",
                "#[repr(transparent)]",
                "#[repr(C, align(64))]",
                "impl core::error::Error for DomainError {}",
            ],
        );
        assert_lacks(
            &erased,
            &[
                "let v0: i64 = 100i64;",
                "let v2: i64 =",
                "fused_checked_sum",
            ],
        );
        assert_masterpiece(&erased);

        let checked = emit_single_crate_rust0(&module, &[]);
        assert_has(
            &checked,
            &["100i64.checked_add(250).ok_or(DomainError::ArithmeticOverflow)"],
        );
        assert_lacks(&checked, &["Ok(100i64.checked_add", "let v2: i64 ="]);
        assert_masterpiece(&checked);
    }

    #[test]
    fn ejected_three_zone_workspace_is_acyclic_and_passes_audit() {
        let (module, certs) = sample_module_with_add();
        let ws = emit_masterpiece_rust0(&module, &certs);
        for path in [
            "Cargo.toml",
            "core_domain/Cargo.toml",
            "core_domain/src/lib.rs",
            "app_workflow/Cargo.toml",
            "app_workflow/src/lib.rs",
            "host_runtime/Cargo.toml",
            "host_runtime/src/main.rs",
        ] {
            assert!(ws.files.contains_key(path), "missing file: {path}");
        }
        assert_has(
            &ws.files["Cargo.toml"],
            &[
                "[profile.release]",
                "opt-level = 3",
                "lto = \"fat\"",
                "codegen-units = 1",
            ],
        );
        assert_has(
            &ws.files["app_workflow/src/lib.rs"],
            &["use core_domain::{LedgerDesign, DomainError};"],
        );
        assert_has(
            &ws.files["host_runtime/src/main.rs"],
            &[
                "Untrusted<T>",
                "pub fn validate<F, E>",
                "catch_unwind",
                "HostPanicErr",
                "core_domain::main_entry",
            ],
        );
        assert_ws_masterpiece(&ws);
    }

    #[test]
    fn auditor_rejects_forbidden_patterns_and_reduces_bps() {
        let bad = "pub fn bad(x: Option<i64>) -> i64 {\n    #[allow(dead_code)]\n    let _map: HashMap<i64, i64> = HashMap::new();\n    unsafe { x.unwrap() }\n}\n";
        let report = audit_rust0_masterpiece(bad);
        assert!(!report.is_masterpiece() && report.score_bps < MASTERPIECE_MAX_BPS);
        let ids: BTreeSet<&str> = report.violations.iter().map(|v| v.rule_id).collect();
        for rule in ["R01", "R02", "R03", "R04", "R07", "R15"] {
            assert!(ids.contains(rule));
        }
    }

    #[test]
    fn multiblock_cfg_with_icmp_branch_phi_and_recursive_call_passes_10000_bps_audit() {
        let (module, _) = build_fib_module("fib_recursive", CmpPred::LtS, 2, true, None);
        let src = emit_single_crate_rust0(&module, &[]);
        assert_masterpiece(&src);
        assert_has(
            &src,
            &[
                "if p0 < 2 {",
                "return Ok(p0);",
                "fib(p0.checked_sub(1).ok_or(DomainError::ArithmeticOverflow)?)?",
                "fib(p0.checked_sub(2).ok_or(DomainError::ArithmeticOverflow)?)?",
                ".checked_add(",
            ],
        );
        assert_lacks(
            &src,
            &[
                "match __pc",
                "let v0 = p0;",
                ": i64 =",
                "DomainDesignState",
                "fused_checked_sum",
            ],
        );

        let ws = emit_masterpiece_rust0(&module, &[]);
        assert_ws_masterpiece(&ws);
        assert_has(
            &ws.files["core_domain/src/lib.rs"],
            &[
                "pub struct DomainDesignState",
                "pub fn main_entry()",
                "if p0 < 2 {",
            ],
        );
        assert_lacks(
            &ws.files["core_domain/src/lib.rs"],
            &["match __pc", "fused_checked_sum"],
        );
    }

    #[test]
    fn cyclic_loop_cfg_falls_back_to_deterministic_state_machine_and_passes_audit() {
        let (mut module, mut b) = (new_module("countdown_loop"), CfgBuilder::new());
        let (bb_entry, bb_loop, bb_exit) = (b.new_block(), b.new_block(), b.new_block());

        b.switch_to_block(bb_entry);
        let n_param = emit_inline(&mut b, OpCode::Param, PURE, 0, 0, 0, TY_I64);
        emit_inline(&mut b, OpCode::Jump, TERM, bb_loop.raw(), 0, 0, TY_UNIT);
        b.add_edge(bb_entry, bb_loop);

        b.switch_to_block(bb_loop);
        let phi_ph = b.emit(
            UpqNode::new(OpCode::Phi, meta(OperandEnc::ExtSlice), PURE, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (zero, one) = (emit_i64(&mut b, 0), emit_i64(&mut b, 1));
        let cond = emit_inline(
            &mut b,
            OpCode::ICmp,
            PURE,
            phi_ph.raw(),
            zero.raw(),
            CmpPred::GtS.as_u32(),
            TY_BOOL,
        );
        let dec = emit_inline(
            &mut b,
            OpCode::ISub,
            PURE,
            phi_ph.raw(),
            one.raw(),
            0,
            TY_I64,
        );
        let (off, len) =
            b.push_ext_operands(&[bb_entry.raw(), n_param.raw(), bb_loop.raw(), dec.raw()]);
        emit_inline(
            &mut b,
            OpCode::Branch,
            TERM,
            cond.raw(),
            bb_loop.raw(),
            bb_exit.raw(),
            TY_UNIT,
        );
        b.add_edge(bb_loop, bb_loop);
        b.add_edge(bb_loop, bb_exit);

        b.switch_to_block(bb_exit);
        emit_inline(&mut b, OpCode::Return, TERM, phi_ph.raw(), 0, 0, TY_UNIT);

        let mut arena = b.finish(1, 1);
        (
            arena.nodes[phi_ph.raw() as usize].a,
            arena.nodes[phi_ph.raw() as usize].b,
        ) = (off, len);
        push_i64_fn(&mut module, "countdown", 1, arena);

        let src = emit_single_crate_rust0(&module, &[]);
        assert_masterpiece(&src);
        assert_has(
            &src,
            &[
                "loop {\n        match __pc {",
                "match __prev_bb { 0u32 => p0,",
                ".checked_sub(1).ok_or(DomainError::ArithmeticOverflow)?",
            ],
        );
        assert_lacks(&src, &["let v0 = p0;"]);
    }

    #[test]
    fn structured_if_else_uses_human_param_names_and_proof_erased_wrapping_sub() {
        let (module, [n_minus_1, n_minus_2, rec_sum]) =
            build_fib_module("fib_proof_erased", CmpPred::LeS, 1, false, Some("n"));
        let certs = vec![
            cert(n_minus_1, 0, 91, "W2-FIB-SUB1"),
            cert(n_minus_2, 0, 90, "W2-FIB-SUB2"),
            cert(rec_sum, 0, 7_540_113_804_746_346_429, "W2-FIB-ADD"),
        ];

        let erased = emit_single_crate_rust0(&module, &certs);
        assert_has(
            &erased,
            &[
                "pub fn fib(n: i64) -> Result<i64, DomainError> {",
                "if n <= 1 {",
                "return Ok(n);",
                "fib(n.wrapping_sub(1) /* proof_cert: W2-FIB-SUB1 */)?",
                "fib(n.wrapping_sub(2) /* proof_cert: W2-FIB-SUB2 */)?",
                "fib_val",
                ".wrapping_add(",
                "/* proof_cert: W2-FIB-ADD */)",
            ],
        );
        assert_lacks(
            &erased,
            &[
                "checked_sub",
                "checked_add",
                "p0",
                "match __pc",
                ": i64 =",
                "1i64",
                "2i64",
            ],
        );
        assert_masterpiece(&erased);

        let checked = emit_single_crate_rust0(&module, &[]);
        assert_has(
            &checked,
            &[
                "pub fn fib(n: i64) -> Result<i64, DomainError> {",
                "fib(n.checked_sub(1).ok_or(DomainError::ArithmeticOverflow)?)?",
                "fib(n.checked_sub(2).ok_or(DomainError::ArithmeticOverflow)?)?",
            ],
        );
        assert_lacks(&checked, &["p0", ": i64 =", "1i64", "2i64"]);
        assert_masterpiece(&checked);

        for kw in [
            "type", "match", "loop", "ref", "mut", "fn", "in", "mod", "self", "Self",
        ] {
            let s = sanitize_param_ident(kw, 0);
            assert!(!RUST_2024_KEYWORDS.contains(&s.as_str()) && s.ends_with("_param"));
        }
        assert_eq!(
            (
                sanitize_param_ident("maxCount", 0).as_str(),
                sanitize_param_ident("", 2).as_str()
            ),
            ("max_count", "p2")
        );
    }

    #[test]
    fn demand_driven_fused_checked_sum_emitted_only_for_slice_array_summation() {
        let (mut module, mut b) = (new_module("slice_sum_mod"), CfgBuilder::new());
        let entry = b.new_block();
        b.switch_to_block(entry);
        let arr = emit_inline(&mut b, OpCode::ArrayNew, PURE, 0, 0, 0, TY_I64);
        let elem = emit_inline(
            &mut b,
            OpCode::SliceGet,
            NodeFlags::EMPTY,
            arr.raw(),
            0,
            0,
            TY_I64,
        );
        let one = emit_i64(&mut b, 1);
        let sum = emit_inline(&mut b, OpCode::IAdd, PURE, elem.raw(), one.raw(), 0, TY_I64);
        emit_inline(&mut b, OpCode::Return, TERM, sum.raw(), 0, 0, TY_UNIT);
        push_i64_fn(&mut module, "sum_head", 0, b.finish(1, 1));

        let single = emit_single_crate_rust0(&module, &[]);
        assert_has(
            &single,
            &["pub fn fused_checked_sum(values: &[i64])", "try_fold(0i64,"],
        );
        assert_masterpiece(&single);

        let ws = emit_masterpiece_rust0(&module, &[]);
        assert_has(
            &ws.files["core_domain/src/lib.rs"],
            &["pub fn fused_checked_sum(values: &[i64])"],
        );
        assert_ws_masterpiece(&ws);
    }

    #[test]
    fn domain_design_state_omitted_in_standalone_and_struct_assert_passes_audit() {
        let (mut module, mut b) = (new_module("payment_ledger"), CfgBuilder::new());
        let ledger_ty = TypeId(20);
        module.types.push(IrTypeInfo {
            id: ledger_ty,
            name: String::from("Ledger"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 2,
            size_bytes: 16,
            align_bytes: 8,
        });
        module.type_fields.insert(
            ledger_ty.raw(),
            vec![
                (String::from("from_bal"), TY_I64),
                (String::from("to_bal"), TY_I64),
            ],
        );

        let entry = b.new_block();
        b.switch_to_block(entry);
        let (c100, c25, zero) = (
            emit_i64(&mut b, 100),
            emit_i64(&mut b, 25),
            emit_i64(&mut b, 0),
        );
        let ok_cond = emit_inline(
            &mut b,
            OpCode::ICmp,
            PURE,
            c25.raw(),
            zero.raw(),
            CmpPred::GeS.as_u32(),
            TY_BOOL,
        );
        emit_inline(
            &mut b,
            OpCode::Assert,
            NodeFlags::EMPTY,
            ok_cond.raw(),
            0,
            0,
            TY_UNIT,
        );
        let (off, len) = b.push_ext_operands(&[c100.raw(), c25.raw()]);
        let rec = b.emit(
            UpqNode::new(
                OpCode::StructNew,
                meta(OperandEnc::ExtSlice),
                PURE,
                off,
                len,
                0,
            ),
            ledger_ty,
            DebugSpan::DUMMY,
        );
        let proj = emit_inline(&mut b, OpCode::StructProj, PURE, rec.raw(), 1, 0, TY_I64);
        emit_inline(&mut b, OpCode::Return, TERM, proj.raw(), 0, 0, TY_UNIT);
        push_i64_fn(&mut module, "main", 0, b.finish(1, 1));
        module
            .fn_local_names
            .insert(1, BTreeMap::from([(rec.raw(), String::from("initial"))]));

        let single = emit_single_crate_rust0(&module, &[]);
        assert_masterpiece(&single);
        assert_has(
            &single,
            &[
                "pub struct Ledger {",
                "let initial = Ledger { from_bal: 100, to_bal: 25 };",
                "Ok(initial.to_bal)",
            ],
        );
        assert_lacks(&single, &["DomainDesignState"]);

        let ws = emit_masterpiece_rust0(&module, &[]);
        assert_has(
            &ws.files["core_domain/src/lib.rs"],
            &["pub struct DomainDesignState"],
        );
        assert_ws_masterpiece(&ws);
    }
}
