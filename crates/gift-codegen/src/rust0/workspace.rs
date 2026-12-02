// SPDX-License-Identifier: MPL-2.0
//! Rust-0 three-zone (`core_domain` / `app_workflow` / `host_runtime`) workspace and Zone C emitter.

use core::fmt::Write as _;
use std::collections::BTreeMap;

use gift_ir::module::{BuiltinIntrinsic, UpqModule};
use gift_ir::upq::OpCode;

use super::types::emit_repr_u8_error_enum;
use super::{
    DERIVE_COPY_EQ, EjectedWorkspace, MUST_USE_ATTR, module_display_name, normalize_whitespace,
};

#[must_use]
pub(super) fn pass9_crate_emitter(
    core_lib: String,
    app_lib: String,
    host_main: String,
) -> EjectedWorkspace {
    let pkg = |name: &str, deps: &[&str]| {
        let mut s = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n"
        );
        for dep in deps {
            let _ = writeln!(s, "{dep} = {{ path = \"../{dep}\" }}");
        }
        s
    };
    let root = "[workspace]\nresolver = \"3\"\nmembers = [\"core_domain\", \"app_workflow\", \"host_runtime\"]\n\n[profile.release]\nopt-level = 3\nlto = \"fat\"\ncodegen-units = 1\npanic = \"unwind\"\n";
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
pub(super) fn emit_zone_b_app_workflow(module: &UpqModule, design: &str) -> String {
    let mod_display = module_display_name(module);
    normalize_whitespace(&format!(
        "// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception\n#![forbid(unsafe_code)]\n//! Zone B workflow orchestration and `Outcome4` error mapping for `{mod_display}`.\n\n\
         use core_domain::{{{design}, DomainError}};\n\n\
         /// Four-way `GFABI1` outcome discriminant (`#[repr(u8)]`).\n#[repr(u8)]\n{DERIVE_COPY_EQ}\npub enum Outcome4Tag {{\n    Ok = 0,\n    TypedErr = 1,\n    BoundedAbort = 2,\n    HostPanic = 3,\n}}\n\n\
         /// Typed four-way Zone B workflow outcome.\n{DERIVE_COPY_EQ}\npub enum Outcome4<T> {{\n    Ok(T),\n    TypedErr(DomainError),\n    BoundedAbort(u32),\n    HostPanic(u32),\n}}\n\n\
         impl<T> Outcome4<T> {{\n    #[inline]\n    {MUST_USE_ATTR}\n    pub fn from_domain_result(res: Result<T, DomainError>) -> Self {{\n        match res {{ Ok(value) => Self::Ok(value), Err(err) => Self::TypedErr(err) }}\n    }}\n\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn tag(&self) -> Outcome4Tag {{\n        match self {{\n            Self::Ok(_) => Outcome4Tag::Ok,\n            Self::TypedErr(_) => Outcome4Tag::TypedErr,\n            Self::BoundedAbort(_) => Outcome4Tag::BoundedAbort,\n            Self::HostPanic(_) => Outcome4Tag::HostPanic,\n        }}\n    }}\n}}\n\n\
         #[inline]\n{MUST_USE_ATTR}\npub fn run_domain_workflow() -> Outcome4<i64> {{\n    Outcome4::from_domain_result(core_domain::main_entry())\n}}\n\n\
         #[inline]\n{MUST_USE_ATTR}\npub fn step_workflow(state: &mut {design}, delta: i64) -> Outcome4<i64> {{\n    Outcome4::from_domain_result(state.step_in_place(delta))\n}}\n"
    ))
}

/// Emits a clean Zone C / executable harness statement for a [`BuiltinIntrinsic`] call.
#[must_use]
pub fn emit_zone_c_builtin_stmt(intrinsic: BuiltinIntrinsic, arg_expr: &str) -> String {
    match intrinsic {
        BuiltinIntrinsic::PrintI64 => format!("println!(\"{{}}\", {arg_expr});"),
        BuiltinIntrinsic::WriteStdout => format!("print!(\"{{}}\", {arg_expr});"),
        BuiltinIntrinsic::Trap => String::from("return Err(DomainError::contract_violation());"),
    }
}

#[must_use]
pub(super) fn emit_zone_c_host_runtime(module: &UpqModule) -> String {
    const VARIANTS: &[(&str, u8, &str, &str, &str)] = &[(
        "ContainedPanic",
        1,
        "sanitized",
        "Unwind caught and sanitized at the Zone C boundary.",
        "sanitized host panic",
    )];
    let mod_display = module_display_name(module);
    let header = emit_zone_c_header(
        mod_display,
        ZoneCSafetyClass::Safe,
        PanicIsolationMode::InProcessUnwindFirewall,
    );
    let mut src = format!(
        "{header}\n\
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
         /// Zone C unwind firewall (`InProcessUnwindFirewall`: requires `panic = \"unwind\"`; forbidden under `panic = \"abort\"`).\n{MUST_USE_ATTR}\npub fn run_panic_firewall<T, F>(f: F) -> Result<T, HostPanicErr>\nwhere F: FnOnce() -> T {{\n    catch_unwind(AssertUnwindSafe(f)).map_err(|_| HostPanicErr::sanitized())\n}}\n\n"
    );
    let has_print_i64 = module
        .fn_sigs
        .iter()
        .any(|s| BuiltinIntrinsic::from_name(&s.name) == Some(BuiltinIntrinsic::PrintI64));
    let has_write_stdout = module
        .fn_sigs
        .iter()
        .any(|s| BuiltinIntrinsic::from_name(&s.name) == Some(BuiltinIntrinsic::WriteStdout));
    if has_print_i64 {
        let stmt = emit_zone_c_builtin_stmt(BuiltinIntrinsic::PrintI64, "value");
        let _ = writeln!(
            src,
            "/// Zone C stdout integer printer lowered from `BuiltinIntrinsic::PrintI64`.\n#[inline]\npub fn host_print_i64(value: i64) {{\n    {stmt}\n}}\n"
        );
    }
    if has_write_stdout {
        let stmt = emit_zone_c_builtin_stmt(BuiltinIntrinsic::WriteStdout, "text");
        let _ = writeln!(
            src,
            "/// Zone C stdout string writer lowered from `BuiltinIntrinsic::WriteStdout`.\n#[inline]\npub fn host_write_stdout(text: &str) {{\n    {stmt}\n}}\n"
        );
    }
    let _ = write!(
        src,
        "fn main() -> ExitCode {{\n    if Untrusted::new(0i64).validate(|v| -> Result<i64, DomainError> {{ Ok(v) }}).is_err() {{ return ExitCode::FAILURE; }}\n    match run_panic_firewall(core_domain::main_entry) {{\n        Ok(res) => match Outcome4::from_domain_result(res) {{\n            Outcome4::Ok(_) => ExitCode::SUCCESS,\n            Outcome4::TypedErr(_) | Outcome4::BoundedAbort(_) | Outcome4::HostPanic(_) => ExitCode::FAILURE,\n        }},\n        Err(_panic_err) => ExitCode::FAILURE,\n    }}\n}}\n"
    );
    normalize_whitespace(&src)
}

/// Rust 2024 three-zone isolation profile (`spec/rust2024_zone_abc_matrix.json`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RustZoneProfile {
    /// Zone A (`core_domain`): strict `#![no_std]`, zero `std::`, zero `catch_unwind`, zero `unsafe`.
    ZoneA = 0,
    /// Zone B (`app_workflow`): deterministic workflow orchestration, `#![forbid(unsafe_code)]`, zero `catch_unwind`.
    ZoneB = 1,
    /// Zone C (`host_runtime`): host composition root with `#![forbid(unsafe_code)]` and explicit unwind firewall policy.
    ZoneC = 2,
}

/// Zone C panic containment strategy (`P0-1`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum PanicIsolationMode {
    /// In-process `std::panic::catch_unwind` firewall; requires `panic = \"unwind\"`
    /// and is strictly forbidden under `panic = \"abort\"`.
    InProcessUnwindFirewall = 0,
    /// Out-of-process / Wasm-Det / OS sandbox isolation; compatible with `panic = \"abort\"`
    /// and must not depend on in-process `catch_unwind`.
    OutOfProcessSandbox = 1,
}

impl PanicIsolationMode {
    /// Returns the required Cargo `[profile.*]` panic strategy string for this mode.
    #[must_use]
    pub const fn required_cargo_panic_strategy(self) -> &'static str {
        match self {
            Self::InProcessUnwindFirewall => "unwind",
            Self::OutOfProcessSandbox => "abort",
        }
    }
}

/// Zone C safety sub-partition (`P0-3` / `RFC-005` Pillar 3).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ZoneCSafetyClass {
    /// `ZoneC-Safe`: `#![forbid(unsafe_code)]` Rust host adapters implementing `port` contracts.
    Safe = 0,
    /// `ZoneC-UnsafeFFI`: quarantined foreign C/C++/OS/MMIO boundary confined behind
    /// `GFABI1`/`GFPORT1` and explicit panic isolation.
    UnsafeFfi = 1,
}

/// Emits a canonical `ZoneC-Safe` or `ZoneC-UnsafeFFI` crate header documenting
/// the active [`PanicIsolationMode`] (`P0-3`).
#[must_use]
pub fn emit_zone_c_header(
    module_name: &str,
    safety: ZoneCSafetyClass,
    isolation: PanicIsolationMode,
) -> String {
    let mod_clean = match module_name.trim() {
        "" => "gift_domain",
        t => t,
    };
    let policy_note = match isolation {
        PanicIsolationMode::InProcessUnwindFirewall => {
            "`InProcessUnwindFirewall`, requires `panic = \"unwind\"`"
        }
        PanicIsolationMode::OutOfProcessSandbox => {
            "`OutOfProcessSandbox`, compatible with `panic = \"abort\"`"
        }
    };
    match safety {
        ZoneCSafetyClass::Safe => format!(
            "// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
#![forbid(unsafe_code)]
//! Zone C-Safe host runtime ({policy_note}) with ingress taint sanitization and panic firewall for `{mod_clean}`.
"
        ),
        ZoneCSafetyClass::UnsafeFfi => format!(
            "// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
#![deny(unsafe_op_in_unsafe_fn)]
//! Zone C-UnsafeFFI quarantined foreign boundary ({policy_note}) behind `GFABI1`/`GFPORT1` for `{mod_clean}`.
"
        ),
    }
}

/// Default audited Tier 2 Zone C host adapter crates permitted in `host_runtime/Cargo.toml` (`P0-7`).
pub const DEFAULT_AUDITED_HOST_CRATES: &[&str] = &[
    "axum",
    "blake3",
    "bytes",
    "clap",
    "duckdb",
    "governor",
    "jiff",
    "moka",
    "prost",
    "rdkafka",
    "reqwest",
    "rustls",
    "serde",
    "serde_json",
    "sqlx",
    "tantivy",
    "tokio",
    "tonic",
    "tracing",
    "wasmtime",
];

#[must_use]
pub(super) fn module_uses_slice_or_array_sum(module: &UpqModule) -> bool {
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
