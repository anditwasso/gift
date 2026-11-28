// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 Zone C FFI, Typed Host-Adapter Contract, Ingress Taint,
//! Panic-Containment, and Zero-Contamination verifier.
//!
//! Pure `std` implementation with deterministic `BTreeMap`/`BTreeSet` ordering
//! and zero `unsafe` code.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use crate::diagnostic_catalog_ssot::ERR_E_ZON_RECURSIVE_ADT_ZONE_A;

const ERR_E_TCB_PANIC_UNCONTAINED: &str = "E-TCB-PANIC-UNCONTAINED";
const ERR_E_TYP_HOST_LEAK: &str = "E-TYP-HOST-LEAK";
const ERR_E_TYP_UNTRUSTED_BYPASS: &str = "E-TYP-UNTRUSTED-BYPASS";
const ERR_E_ZON_FFI_IN_ZONE_A: &str = "E-ZON-FFI-IN-ZONE-A";
const ERR_E_ZON_FFI_IN_ZONE_B: &str = "E-ZON-FFI-IN-ZONE-B";
const ERR_E_ZON_FORBIDDEN_UNSAFE: &str = "E-ZON-FORBIDDEN-UNSAFE";

/// Execution zone classification for Gift v1.0 code and host adapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExecutionZone {
    /// Deterministic, `#![no_std]`, zero-alloc, zero-unsafe core (`core_m0`).
    ZoneACoreM0,
    /// Replay-deterministic distributed workflow layer (`dist_m2`), zero-unsafe.
    ZoneBDistM2,
    /// Host boundary layer (`app_host`) where mediated FFI adapters live.
    ZoneCFfiHost,
}

impl fmt::Display for ExecutionZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZoneACoreM0 => f.write_str("ZoneACoreM0"),
            Self::ZoneBDistM2 => f.write_str("ZoneBDistM2"),
            Self::ZoneCFfiHost => f.write_str("ZoneCFfiHost"),
        }
    }
}

/// Ingress taint classification for parameters crossing the Zone C boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaintState {
    /// Value is trusted or has already passed a verified boundary policy.
    Clean,
    /// Value originates from untrusted external/host ingress and requires sanitization.
    TaintedIngress,
}

impl fmt::Display for TaintState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clean => f.write_str("Clean"),
            Self::TaintedIngress => f.write_str("TaintedIngress"),
        }
    }
}

/// Typed parameter descriptor on a Zone C host-adapter contract.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FfiParam {
    pub name: String,
    pub ty: String,
    pub taint: TaintState,
}

/// Declarative contract for a typed Zone C host adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAdapterContract {
    pub name: String,
    pub caller_zone: ExecutionZone,
    pub extern_symbol: String,
    pub params: Vec<FfiParam>,
    pub return_ty: String,
    pub has_sanitizer: bool,
    pub panic_contained: bool,
    pub uses_raw_ptr: bool,
}

/// Static verification violations for the Zone C FFI gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ZoneCViolation {
    /// Zone A (`core_m0`) attempted to invoke an FFI/host adapter directly.
    DirectZoneAToFfi,
    /// Zone B (`dist_m2`) attempted to invoke an FFI/host adapter directly.
    DirectZoneBToFfi,
    /// One or more `TaintedIngress` parameters lack a declared boundary sanitizer.
    UnsanitizedIngressTaint,
    /// Adapter boundary does not guarantee deterministic `catch_unwind` panic containment.
    UncontainedPanicBoundary,
    /// Surface ABI exposes raw pointers (`*const` / `*mut`) or flags `uses_raw_ptr`.
    RawPointerInSurfaceAbi,
    /// Forbidden `unsafe` block or unsafe ABI token detected in contract or surface code.
    ForbiddenUnsafeBlock,
}

impl ZoneCViolation {
    /// Returns the canonical Gift v1.0 diagnostic code for this violation.
    pub fn diagnostic_code(self) -> &'static str {
        match self {
            Self::DirectZoneAToFfi => ERR_E_ZON_FFI_IN_ZONE_A,
            Self::DirectZoneBToFfi => ERR_E_ZON_FFI_IN_ZONE_B,
            Self::UnsanitizedIngressTaint => ERR_E_TYP_UNTRUSTED_BYPASS,
            Self::UncontainedPanicBoundary => ERR_E_TCB_PANIC_UNCONTAINED,
            Self::RawPointerInSurfaceAbi => ERR_E_TYP_HOST_LEAK,
            Self::ForbiddenUnsafeBlock => ERR_E_ZON_FORBIDDEN_UNSAFE,
        }
    }
}

impl fmt::Display for ZoneCViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let detail = match self {
            Self::DirectZoneAToFfi => {
                "Zone A (core_m0) cannot invoke Zone C FFI directly without a mediated host boundary"
            }
            Self::DirectZoneBToFfi => {
                "Zone B (dist_m2) cannot invoke Zone C FFI directly without a mediated host boundary"
            }
            Self::UnsanitizedIngressTaint => {
                "TaintedIngress parameter crosses host adapter without a declared sanitizer"
            }
            Self::UncontainedPanicBoundary => {
                "Host adapter lacks mandatory panic-containment boundary (catch_unwind)"
            }
            Self::RawPointerInSurfaceAbi => {
                "Raw pointers (*const/*mut) are forbidden in the Gift surface ABI"
            }
            Self::ForbiddenUnsafeBlock => "Forbidden unsafe block or unsafe ABI token detected",
        };
        write!(f, "[{}] {}", self.diagnostic_code(), detail)
    }
}

impl std::error::Error for ZoneCViolation {}

/// Deterministic error returned across a panic-contained Zone C FFI boundary.
///
/// Carries only static identifiers so dynamic panic payloads or secrets never leak
/// across the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FfiBoundaryError {
    /// A panic inside the host implementation was deterministically caught and contained.
    PanicContained {
        adapter_id: &'static str,
        symbol: &'static str,
    },
    /// Ingress sanitization rejected the input payload before host execution.
    SanitizationFailed { adapter_id: &'static str },
    /// Host call was rejected by policy before dispatch.
    HostCallRejected { adapter_id: &'static str },
}

impl fmt::Display for FfiBoundaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PanicContained { adapter_id, symbol } => {
                write!(
                    f,
                    "FfiBoundaryError::PanicContained(adapter={adapter_id}, symbol={symbol})"
                )
            }
            Self::SanitizationFailed { adapter_id } => {
                write!(
                    f,
                    "FfiBoundaryError::SanitizationFailed(adapter={adapter_id})"
                )
            }
            Self::HostCallRejected { adapter_id } => {
                write!(
                    f,
                    "FfiBoundaryError::HostCallRejected(adapter={adapter_id})"
                )
            }
        }
    }
}

impl std::error::Error for FfiBoundaryError {}

/// Witness token proving a [`HostAdapterContract`] passed all Zone C gate checks.
///
/// Constructible exclusively via [`verify_host_adapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAdapter {
    name: String,
    caller_zone: ExecutionZone,
    extern_symbol: String,
    params: Vec<FfiParam>,
    return_ty: String,
    sanitized_param_names: BTreeSet<String>,
    param_taint_audit: BTreeMap<String, TaintState>,
}

impl VerifiedAdapter {
    /// Adapter name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Verified execution zone (always [`ExecutionZone::ZoneCFfiHost`]).
    pub fn caller_zone(&self) -> ExecutionZone {
        self.caller_zone
    }

    /// Target external symbol mediated by this adapter.
    pub fn extern_symbol(&self) -> &str {
        &self.extern_symbol
    }

    /// Verified typed parameters.
    pub fn params(&self) -> &[FfiParam] {
        &self.params
    }

    /// Verified surface return type.
    pub fn return_ty(&self) -> &str {
        &self.return_ty
    }

    /// Deterministically ordered set of `TaintedIngress` parameter names covered by the sanitizer.
    pub fn sanitized_param_names(&self) -> &BTreeSet<String> {
        &self.sanitized_param_names
    }

    /// Deterministically ordered map of parameter names to their audited [`TaintState`].
    pub fn param_taint_audit(&self) -> &BTreeMap<String, TaintState> {
        &self.param_taint_audit
    }
}

/// Verifies a [`HostAdapterContract`] against Gift v1.0 Zone C Zero-Contamination,
/// Ingress Taint, Panic-Containment, Raw-Pointer, and Zero-Unsafe invariants.
pub fn verify_host_adapter(
    contract: &HostAdapterContract,
) -> Result<VerifiedAdapter, Vec<ZoneCViolation>> {
    let mut violations = BTreeSet::new();

    // 1. Zero-Contamination: Zone A and Zone B cannot invoke Zone C FFI directly.
    match contract.caller_zone {
        ExecutionZone::ZoneACoreM0 => {
            violations.insert(ZoneCViolation::DirectZoneAToFfi);
        }
        ExecutionZone::ZoneBDistM2 => {
            violations.insert(ZoneCViolation::DirectZoneBToFfi);
        }
        ExecutionZone::ZoneCFfiHost => {}
    }

    // 2. Ingress Taint Sanitization.
    let mut sanitized_param_names = BTreeSet::new();
    let mut param_taint_audit = BTreeMap::new();
    let mut has_tainted_ingress = false;

    for param in &contract.params {
        param_taint_audit.insert(param.name.clone(), param.taint);
        if param.taint == TaintState::TaintedIngress {
            has_tainted_ingress = true;
            sanitized_param_names.insert(param.name.clone());
        }
    }

    if has_tainted_ingress && !contract.has_sanitizer {
        violations.insert(ZoneCViolation::UnsanitizedIngressTaint);
    }

    // 3. Panic-Containment Boundary.
    if !contract.panic_contained {
        violations.insert(ZoneCViolation::UncontainedPanicBoundary);
    }

    // 4. No Raw Pointers in Surface ABI.
    let mut raw_ptr_detected =
        contract.uses_raw_ptr || contains_raw_pointer_type(&contract.return_ty);
    for param in &contract.params {
        if contains_raw_pointer_type(&param.ty) {
            raw_ptr_detected = true;
        }
    }
    if raw_ptr_detected {
        violations.insert(ZoneCViolation::RawPointerInSurfaceAbi);
    }

    // 5. Forbidden `unsafe` keyword in contract declarations or ABI signatures.
    let mut unsafe_detected = contains_keyword(&contract.name, "unsafe")
        || contains_keyword(&contract.extern_symbol, "unsafe")
        || contains_keyword(&contract.return_ty, "unsafe");
    for param in &contract.params {
        if contains_keyword(&param.name, "unsafe") || contains_keyword(&param.ty, "unsafe") {
            unsafe_detected = true;
        }
    }
    if unsafe_detected {
        violations.insert(ZoneCViolation::ForbiddenUnsafeBlock);
    }

    if !violations.is_empty() {
        return Err(violations.into_iter().collect());
    }

    Ok(VerifiedAdapter {
        name: contract.name.clone(),
        caller_zone: contract.caller_zone,
        extern_symbol: contract.extern_symbol.clone(),
        params: contract.params.clone(),
        return_ty: contract.return_ty.clone(),
        sanitized_param_names,
        param_taint_audit,
    })
}

/// Scans a surface source snippet in a given [`ExecutionZone`] for Zero-Contamination,
/// raw pointer, and forbidden `unsafe` violations.
pub fn scan_surface_source_for_zone_c_violations(
    zone: ExecutionZone,
    source: &str,
) -> Vec<ZoneCViolation> {
    let mut violations = BTreeSet::new();

    if contains_keyword(source, "unsafe") {
        violations.insert(ZoneCViolation::ForbiddenUnsafeBlock);
    }

    if contains_raw_pointer_type(source) {
        violations.insert(ZoneCViolation::RawPointerInSurfaceAbi);
    }

    let mentions_ffi = source.contains("extern \"C\"")
        || source.contains("#[link")
        || contains_keyword(source, "extern");

    if mentions_ffi {
        match zone {
            ExecutionZone::ZoneACoreM0 => {
                violations.insert(ZoneCViolation::DirectZoneAToFfi);
            }
            ExecutionZone::ZoneBDistM2 => {
                violations.insert(ZoneCViolation::DirectZoneBToFfi);
            }
            ExecutionZone::ZoneCFfiHost => {}
        }
    }

    violations.into_iter().collect()
}

/// Emits a pure-safe Rust 2024 panic-contained wrapper stub using
/// `std::panic::catch_unwind` and deterministic [`FfiBoundaryError`].
pub fn emit_panic_contained_rust_wrapper(adapter: &VerifiedAdapter) -> String {
    let fn_ident = sanitize_rust_ident(&adapter.name);
    let mut out = String::new();

    let _ = writeln!(
        out,
        "/// Auto-generated Gift v1.0 Zone C panic-contained host adapter wrapper."
    );
    let _ = writeln!(
        out,
        "/// Adapter: `{}` | Extern Symbol: `{}` | Zone: {}",
        adapter.name, adapter.extern_symbol, adapter.caller_zone
    );

    if !adapter.sanitized_param_names.is_empty() {
        let joined: Vec<&str> = adapter
            .sanitized_param_names
            .iter()
            .map(String::as_str)
            .collect();
        let _ = writeln!(out, "/// Sanitized Ingress Params: {}", joined.join(", "));
    }

    let _ = writeln!(out, "pub fn zone_c_adapter_{fn_ident}<F>(");
    for param in &adapter.params {
        let p_ident = sanitize_rust_ident(&param.name);
        let _ = writeln!(out, "    {p_ident}: {},", param.ty);
    }
    let _ = writeln!(out, "    host_impl: F,");
    let _ = writeln!(out, ") -> Result<{}, FfiBoundaryError>", adapter.return_ty);

    let param_types: Vec<&str> = adapter.params.iter().map(|p| p.ty.as_str()).collect();
    let _ = writeln!(out, "where");
    let _ = writeln!(
        out,
        "    F: FnOnce({}) -> {},",
        param_types.join(", "),
        adapter.return_ty
    );
    let _ = writeln!(out, "{{");

    let call_args: Vec<String> = adapter
        .params
        .iter()
        .map(|p| sanitize_rust_ident(&p.name))
        .collect();

    let _ = writeln!(
        out,
        "    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {{"
    );
    let _ = writeln!(out, "        host_impl({})", call_args.join(", "));
    let _ = writeln!(out, "    }}));");
    let _ = writeln!(out, "    match outcome {{");
    let _ = writeln!(out, "        Ok(value) => Ok(value),");
    let _ = writeln!(
        out,
        "        Err(_panic_payload) => Err(FfiBoundaryError::PanicContained {{"
    );
    let _ = writeln!(out, "            adapter_id: {:?},", adapter.name);
    let _ = writeln!(out, "            symbol: {:?},", adapter.extern_symbol);
    let _ = writeln!(out, "        }}),");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

fn contains_raw_pointer_type(ty: &str) -> bool {
    ty.contains("*const") || ty.contains("*mut")
}

fn contains_keyword(text: &str, keyword: &str) -> bool {
    let bytes = text.as_bytes();
    let kw_bytes = keyword.as_bytes();
    if kw_bytes.is_empty() || bytes.len() < kw_bytes.len() {
        return false;
    }

    let mut idx = 0;
    while idx + kw_bytes.len() <= bytes.len() {
        if &bytes[idx..idx + kw_bytes.len()] == kw_bytes {
            let prev_is_ident = idx > 0 && is_ident_char(bytes[idx - 1]);
            let next_pos = idx + kw_bytes.len();
            let next_is_ident = next_pos < bytes.len() && is_ident_char(bytes[next_pos]);
            if !prev_is_ident && !next_is_ident {
                return true;
            }
        }
        idx += 1;
    }
    false
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn sanitize_rust_ident(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            cleaned.push(ch);
        } else {
            cleaned.push('_');
        }
    }
    if cleaned.is_empty()
        || cleaned
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_digit())
    {
        cleaned.insert(0, '_');
    }
    if cleaned == "gen" {
        cleaned.push_str("_arg");
    }
    cleaned
}

/// Declarative Algebraic Data Type (ADT) definition checked for unbounded recursion in Zone A.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdtTypeDef {
    pub name: String,
    pub zone: ExecutionZone,
    /// Field or variant payload type expressions (e.g. `"Option<Node>"`, `"BoundedArena<Node>"`).
    pub field_types: Vec<String>,
}

/// Diagnostic emitted when a Zone A (`core_m0`) ADT exhibits unbounded direct or mutual recursion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneAAdtDiagnostic {
    pub code: &'static str,
    pub type_name: String,
    pub cycle_path: Vec<String>,
    pub message: String,
}

fn is_bounded_arena_indirection(ty: &str) -> bool {
    let trimmed = ty.trim();
    trimmed.starts_with("BoundedArena<")
        || trimmed.starts_with("ArenaIndex<")
        || trimmed.starts_with("ArenaRef<")
}

fn extract_type_ident_refs<'a>(ty: &str, known_types: &BTreeSet<&'a str>) -> Vec<&'a str> {
    if is_bounded_arena_indirection(ty) {
        return Vec::new();
    }
    let mut refs = Vec::new();
    let bytes = ty.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let ident = &ty[start..i];
            if let Some(&known) = known_types.get(ident) {
                refs.push(known);
            }
        } else {
            i += 1;
        }
    }
    refs
}

/// Validates ADT definitions for unbounded direct or mutual recursion in Zone A (`core_m0`).
///
/// Zone A requires `#![no_std]`, zero-alloc, statically bounded stack layout. Any direct or mutual
/// type-reference cycle among Zone A ADTs that is not broken by bounded indirection
/// (`BoundedArena<T>`, `ArenaIndex<T>`, `ArenaRef<T>`) is rejected with
/// `ERR_E_ZON_RECURSIVE_ADT_ZONE_A`. Zone B and Zone C ADTs are permitted.
pub fn verify_zone_a_adt_defs(defs: &[AdtTypeDef]) -> Result<(), Vec<ZoneAAdtDiagnostic>> {
    let zone_a_names: BTreeSet<&str> = defs
        .iter()
        .filter(|d| d.zone == ExecutionZone::ZoneACoreM0)
        .map(|d| d.name.as_str())
        .collect();

    let mut edges: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for def in defs {
        if def.zone != ExecutionZone::ZoneACoreM0 {
            continue;
        }
        let mut targets = Vec::new();
        for field_ty in &def.field_types {
            targets.extend(extract_type_ident_refs(field_ty, &zone_a_names));
        }
        edges.insert(def.name.as_str(), targets);
    }

    let mut diagnostics = Vec::new();
    for def in defs {
        if def.zone != ExecutionZone::ZoneACoreM0 {
            continue;
        }
        let target = def.name.as_str();
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut stack: Vec<(&str, Vec<String>)> = edges
            .get(target)
            .into_iter()
            .flat_map(|nbrs| nbrs.iter())
            .map(|&nbr| (nbr, vec![target.to_string(), nbr.to_string()]))
            .collect();

        while let Some((curr, path)) = stack.pop() {
            if curr == target {
                diagnostics.push(ZoneAAdtDiagnostic {
                    code: ERR_E_ZON_RECURSIVE_ADT_ZONE_A,
                    type_name: def.name.clone(),
                    cycle_path: path.clone(),
                    message: format!(
                        "unbounded recursive ADT `{}` forbidden in Zone A (cycle: {}); use BoundedArena or move to Zone B",
                        def.name,
                        path.join(" -> ")
                    ),
                });
                break;
            }
            if !visited.insert(curr) {
                continue;
            }
            if let Some(nbrs) = edges.get(curr) {
                for &next in nbrs {
                    let mut next_path = path.clone();
                    next_path.push(next.to_string());
                    stack.push((next, next_path));
                }
            }
        }
    }

    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_clean_zone_c_contract() -> HostAdapterContract {
        HostAdapterContract {
            name: "fetch_ledger_quote".to_string(),
            caller_zone: ExecutionZone::ZoneCFfiHost,
            extern_symbol: "host_fetch_ledger_quote".to_string(),
            params: vec![
                FfiParam {
                    name: "account_id".to_string(),
                    ty: "u64".to_string(),
                    taint: TaintState::Clean,
                },
                FfiParam {
                    name: "payload".to_string(),
                    ty: "String".to_string(),
                    taint: TaintState::TaintedIngress,
                },
            ],
            return_ty: "u64".to_string(),
            has_sanitizer: true,
            panic_contained: true,
            uses_raw_ptr: false,
        }
    }

    #[test]
    fn clean_zone_c_adapter_passes_verification() {
        let contract = sample_clean_zone_c_contract();
        let verified = verify_host_adapter(&contract).expect("clean Zone C adapter must pass");

        assert_eq!(verified.name(), "fetch_ledger_quote");
        assert_eq!(verified.caller_zone(), ExecutionZone::ZoneCFfiHost);
        assert_eq!(verified.extern_symbol(), "host_fetch_ledger_quote");
        assert_eq!(verified.return_ty(), "u64");
        assert_eq!(verified.params().len(), 2);
        assert!(verified.sanitized_param_names().contains("payload"));
        assert!(!verified.sanitized_param_names().contains("account_id"));
        assert_eq!(
            verified.param_taint_audit().get("account_id"),
            Some(&TaintState::Clean)
        );
        assert_eq!(
            verified.param_taint_audit().get("payload"),
            Some(&TaintState::TaintedIngress)
        );
    }

    #[test]
    fn clean_zone_c_adapter_without_taint_does_not_require_sanitizer() {
        let mut contract = sample_clean_zone_c_contract();
        contract.params = vec![FfiParam {
            name: "epoch".to_string(),
            ty: "u64".to_string(),
            taint: TaintState::Clean,
        }];
        contract.has_sanitizer = false;

        let verified = verify_host_adapter(&contract)
            .expect("adapter with only Clean params should pass without sanitizer");
        assert!(verified.sanitized_param_names().is_empty());
    }

    #[test]
    fn rejects_zone_a_direct_ffi_contamination() {
        let mut contract = sample_clean_zone_c_contract();
        contract.caller_zone = ExecutionZone::ZoneACoreM0;

        let errs = verify_host_adapter(&contract).expect_err("Zone A direct FFI must fail");
        assert_eq!(errs, vec![ZoneCViolation::DirectZoneAToFfi]);
        assert_eq!(errs[0].diagnostic_code(), ERR_E_ZON_FFI_IN_ZONE_A);
    }

    #[test]
    fn rejects_zone_b_direct_ffi_contamination() {
        let mut contract = sample_clean_zone_c_contract();
        contract.caller_zone = ExecutionZone::ZoneBDistM2;

        let errs = verify_host_adapter(&contract).expect_err("Zone B direct FFI must fail");
        assert_eq!(errs, vec![ZoneCViolation::DirectZoneBToFfi]);
        assert_eq!(errs[0].diagnostic_code(), ERR_E_ZON_FFI_IN_ZONE_B);
    }

    #[test]
    fn rejects_unsanitized_ingress_taint() {
        let mut contract = sample_clean_zone_c_contract();
        contract.has_sanitizer = false;

        let errs = verify_host_adapter(&contract).expect_err("unsanitized ingress taint must fail");
        assert_eq!(errs, vec![ZoneCViolation::UnsanitizedIngressTaint]);
        assert_eq!(errs[0].diagnostic_code(), ERR_E_TYP_UNTRUSTED_BYPASS);
    }

    #[test]
    fn rejects_uncontained_panic_boundary() {
        let mut contract = sample_clean_zone_c_contract();
        contract.panic_contained = false;

        let errs =
            verify_host_adapter(&contract).expect_err("uncontained panic boundary must fail");
        assert_eq!(errs, vec![ZoneCViolation::UncontainedPanicBoundary]);
        assert_eq!(errs[0].diagnostic_code(), ERR_E_TCB_PANIC_UNCONTAINED);
    }

    #[test]
    fn rejects_raw_pointer_flag_and_surface_abi_types() {
        let mut flagged = sample_clean_zone_c_contract();
        flagged.uses_raw_ptr = true;
        let errs_flag =
            verify_host_adapter(&flagged).expect_err("uses_raw_ptr=true must be rejected");
        assert_eq!(errs_flag, vec![ZoneCViolation::RawPointerInSurfaceAbi]);

        let mut typed = sample_clean_zone_c_contract();
        typed.params.push(FfiParam {
            name: "buf".to_string(),
            ty: "*const u8".to_string(),
            taint: TaintState::Clean,
        });
        let errs_param = verify_host_adapter(&typed).expect_err("*const u8 param must be rejected");
        assert_eq!(errs_param, vec![ZoneCViolation::RawPointerInSurfaceAbi]);

        let mut ret_typed = sample_clean_zone_c_contract();
        ret_typed.return_ty = "*mut u8".to_string();
        let errs_ret =
            verify_host_adapter(&ret_typed).expect_err("*mut u8 return type must be rejected");
        assert_eq!(errs_ret, vec![ZoneCViolation::RawPointerInSurfaceAbi]);
    }

    #[test]
    fn rejects_forbidden_unsafe_and_accumulates_multiple_violations_deterministically() {
        let contract = HostAdapterContract {
            name: "unsafe_adapter".to_string(),
            caller_zone: ExecutionZone::ZoneACoreM0,
            extern_symbol: "unsafe extern_call".to_string(),
            params: vec![FfiParam {
                name: "raw_in".to_string(),
                ty: "*const u8".to_string(),
                taint: TaintState::TaintedIngress,
            }],
            return_ty: "u64".to_string(),
            has_sanitizer: false,
            panic_contained: false,
            uses_raw_ptr: true,
        };

        let errs = verify_host_adapter(&contract).expect_err("multiple violations must fail");
        assert_eq!(
            errs,
            vec![
                ZoneCViolation::DirectZoneAToFfi,
                ZoneCViolation::UnsanitizedIngressTaint,
                ZoneCViolation::UncontainedPanicBoundary,
                ZoneCViolation::RawPointerInSurfaceAbi,
                ZoneCViolation::ForbiddenUnsafeBlock,
            ]
        );
    }

    #[test]
    fn emits_safe_panic_contained_rust_wrapper() {
        let contract = sample_clean_zone_c_contract();
        let verified = verify_host_adapter(&contract).expect("contract must verify");
        let wrapper = emit_panic_contained_rust_wrapper(&verified);

        assert!(wrapper.contains("pub fn zone_c_adapter_fetch_ledger_quote<F>("));
        assert!(wrapper.contains("account_id: u64,"));
        assert!(wrapper.contains("payload: String,"));
        assert!(wrapper.contains("-> Result<u64, FfiBoundaryError>"));
        assert!(wrapper.contains("std::panic::catch_unwind(std::panic::AssertUnwindSafe("));
        assert!(wrapper.contains("FfiBoundaryError::PanicContained"));
        assert!(wrapper.contains("adapter_id: \"fetch_ledger_quote\""));
        assert!(wrapper.contains("symbol: \"host_fetch_ledger_quote\""));
        assert!(wrapper.contains("Sanitized Ingress Params: payload"));
        assert!(!contains_keyword(&wrapper, "unsafe"));
    }

    #[test]
    fn emits_wrapper_for_zero_param_adapter_and_avoids_rust_2024_gen_keyword() {
        let contract = HostAdapterContract {
            name: "gen".to_string(),
            caller_zone: ExecutionZone::ZoneCFfiHost,
            extern_symbol: "host_clock_now".to_string(),
            params: Vec::new(),
            return_ty: "u64".to_string(),
            has_sanitizer: false,
            panic_contained: true,
            uses_raw_ptr: false,
        };

        let verified = verify_host_adapter(&contract).expect("zero-param adapter must verify");
        let wrapper = emit_panic_contained_rust_wrapper(&verified);

        assert!(wrapper.contains("pub fn zone_c_adapter_gen_arg<F>("));
        assert!(wrapper.contains("F: FnOnce() -> u64,"));
        assert!(wrapper.contains("host_impl()"));
    }

    #[test]
    fn scans_surface_source_for_zone_a_and_b_contamination() {
        let bad_zone_a = "unsafe { extern \"C\" { fn raw_op(p: *mut u8); } }";
        let errs_a =
            scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneACoreM0, bad_zone_a);
        assert_eq!(
            errs_a,
            vec![
                ZoneCViolation::DirectZoneAToFfi,
                ZoneCViolation::RawPointerInSurfaceAbi,
                ZoneCViolation::ForbiddenUnsafeBlock,
            ]
        );

        let bad_zone_b = "extern \"C\" fn direct_b() {}";
        let errs_b =
            scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneBDistM2, bad_zone_b);
        assert_eq!(errs_b, vec![ZoneCViolation::DirectZoneBToFfi]);

        let clean_zone_a = "pub fn pure_step(x: u64) -> u64 { x.saturating_add(1) }";
        let errs_clean =
            scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneACoreM0, clean_zone_a);
        assert!(errs_clean.is_empty());
    }

    #[test]
    fn rejects_unbounded_recursive_adt_in_zone_a_and_allows_bounded_or_zone_b() {
        // Direct recursive ADT in Zone A -> E-ZON-RECURSIVE-ADT-ZONE-A
        let direct_zone_a = vec![AdtTypeDef {
            name: "ListNode".to_string(),
            zone: ExecutionZone::ZoneACoreM0,
            field_types: vec!["u64".to_string(), "Option<ListNode>".to_string()],
        }];
        let errs_direct = verify_zone_a_adt_defs(&direct_zone_a)
            .expect_err("direct recursive ADT in Zone A must be rejected");
        assert_eq!(errs_direct.len(), 1);
        assert_eq!(errs_direct[0].code, ERR_E_ZON_RECURSIVE_ADT_ZONE_A);
        assert_eq!(errs_direct[0].type_name, "ListNode");

        // Mutual recursive ADTs in Zone A -> E-ZON-RECURSIVE-ADT-ZONE-A
        let mutual_zone_a = vec![
            AdtTypeDef {
                name: "Expr".to_string(),
                zone: ExecutionZone::ZoneACoreM0,
                field_types: vec!["Stmt".to_string()],
            },
            AdtTypeDef {
                name: "Stmt".to_string(),
                zone: ExecutionZone::ZoneACoreM0,
                field_types: vec!["Expr".to_string()],
            },
        ];
        let errs_mutual = verify_zone_a_adt_defs(&mutual_zone_a)
            .expect_err("mutual recursive ADTs in Zone A must be rejected");
        assert_eq!(errs_mutual.len(), 2);
        assert!(
            errs_mutual
                .iter()
                .all(|d| d.code == ERR_E_ZON_RECURSIVE_ADT_ZONE_A)
        );

        // Clean: Zone A ADT using BoundedArena indirection
        let bounded_zone_a = vec![AdtTypeDef {
            name: "TreeNode".to_string(),
            zone: ExecutionZone::ZoneACoreM0,
            field_types: vec!["u64".to_string(), "BoundedArena<TreeNode>".to_string()],
        }];
        verify_zone_a_adt_defs(&bounded_zone_a)
            .expect("BoundedArena indirection in Zone A must pass");

        // Clean: Recursive ADT in Zone B (dist_m2 permits boxed/arena recursion)
        let recursive_zone_b = vec![AdtTypeDef {
            name: "WorkflowTree".to_string(),
            zone: ExecutionZone::ZoneBDistM2,
            field_types: vec!["Option<WorkflowTree>".to_string()],
        }];
        verify_zone_a_adt_defs(&recursive_zone_b).expect("recursive ADT in Zone B must pass");
    }
}
