// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//! Zone C automatic firewall wrapper, codegen templates, and Panic Containment / Zero Contamination theorem assertions.
//!
//! Standalone test invocation: `rustc --edition 2024 --test crates/gift-security/src/zone_c_firewall.rs`

use std::any::Any;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

// Centralized canonical diagnostic code table (SSOT within this module).
pub const ERR_SEC_ZONE_C_PANIC_CONTAINED: &str = "E-SEC-ZONE-C-PANIC-CONTAINED";
pub const ERR_SEC_ZONE_C_DEADLINE_EXCEEDED: &str = "E-SEC-ZONE-C-DEADLINE-EXCEEDED";
pub const ERR_SEC_ZONE_C_FUEL_EXHAUSTED: &str = "E-SEC-ZONE-C-FUEL-EXHAUSTED";
pub const ERR_SEC_TAINT_UNVALIDATED_INGRESS: &str = "E-SEC-TAINT-UNVALIDATED-INGRESS";
pub const ERR_SEC_FIREWALL_AUDIT_MISSING: &str = "E-SEC-FIREWALL-AUDIT-MISSING";
pub const ERR_SEC_ZONE_C_FFI_IN_ZONE_A: &str = "E-SEC-ZONE-C-FFI-IN-ZONE-A";
pub const ERR_SEC_SECRET_LEAKAGE: &str = "E-SEC-SECRET-LEAKAGE";

/// Classification of Zone C external native call backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeBackendKind {
    RustCrate,
    CFfi,
    ZigFfi,
    InlineAsm,
    CudaKernel,
}

impl NativeBackendKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RustCrate => "RustCrate",
            Self::CFfi => "CFfi",
            Self::ZigFfi => "ZigFfi",
            Self::InlineAsm => "InlineAsm",
            Self::CudaKernel => "CudaKernel",
        }
    }
}

/// Closed, sanitized panic classification enum preventing `Secret<T>` leakage through dynamic strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicKind {
    AssertionFailed,
    IndexOutOfBounds,
    ArithmeticOverflow,
    ExplicitPanic,
    ForeignAbort,
    UnknownNonStringPayload,
}

/// Deterministic cross-boundary panic descriptor containing no dynamic user strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostPanicErr {
    pub adapter_id: u32,
    pub op_id: u32,
    pub span_id: u64,
    pub backend: NativeBackendKind,
    pub panic_kind: PanicKind,
}

/// Unified algebraic failure type for Zone C calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostFailure {
    Panic(HostPanicErr),
    Timeout { deadline_ms: u64, elapsed_ms: u64 },
    FuelExhausted { remaining: u64, required: u64 },
    TaintRejected { reason: &'static str },
    AdapterError { code: u32, message: &'static str },
}

impl HostFailure {
    /// Returns the canonical Gift security diagnostic code for this Zone C failure.
    #[must_use]
    pub const fn diagnostic_code(&self) -> Option<&'static str> {
        match self {
            Self::Panic(_) => Some(ERR_SEC_ZONE_C_PANIC_CONTAINED),
            Self::Timeout { .. } => Some(ERR_SEC_ZONE_C_DEADLINE_EXCEEDED),
            Self::FuelExhausted { .. } => Some(ERR_SEC_ZONE_C_FUEL_EXHAUSTED),
            Self::TaintRejected { .. } => Some(ERR_SEC_TAINT_UNVALIDATED_INGRESS),
            Self::AdapterError { .. } => None,
        }
    }
}

impl fmt::Display for HostFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Panic(err) => write!(
                f,
                "[{}] Zone C panic contained (adapter={}, op={}, backend={}, kind={:?})",
                ERR_SEC_ZONE_C_PANIC_CONTAINED,
                err.adapter_id,
                err.op_id,
                err.backend.as_str(),
                err.panic_kind,
            ),
            Self::Timeout {
                deadline_ms,
                elapsed_ms,
            } => write!(
                f,
                "[{code}] Zone C deadline exceeded: elapsed {elapsed_ms}ms > deadline {deadline_ms}ms",
                code = ERR_SEC_ZONE_C_DEADLINE_EXCEEDED,
            ),
            Self::FuelExhausted {
                remaining,
                required,
            } => write!(
                f,
                "[{code}] Zone C fuel exhausted: required {required} > remaining {remaining}",
                code = ERR_SEC_ZONE_C_FUEL_EXHAUSTED,
            ),
            Self::TaintRejected { reason } => write!(
                f,
                "[{code}] Zone C untrusted ingress rejected: {reason}",
                code = ERR_SEC_TAINT_UNVALIDATED_INGRESS,
            ),
            Self::AdapterError { code, message } => {
                write!(f, "Zone C adapter error ({code}): {message}")
            }
        }
    }
}

impl std::error::Error for HostFailure {}

/// Default maximum Zone C ingress payload length (64 KiB).
pub const DEFAULT_ZONE_C_MAX_PAYLOAD_BYTES: usize = 64 * 1024;

/// Fail-closed ingress taint validation policy for Zone C boundary payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneCIngressPolicy {
    /// Maximum allowed payload length in bytes (0 fails closed).
    pub max_payload_bytes: usize,
    /// Reject empty payloads (default: `true`).
    pub reject_empty: bool,
    /// Reject NUL, C0/C1/DEL control characters, and Unicode bidi override controls (default: `true`).
    pub reject_control_chars: bool,
    /// Allow benign whitespace (`\t`, `\n`, `\r`) when `reject_control_chars` is enabled (default: `false`).
    pub allow_whitespace_controls: bool,
    /// Reject path traversal patterns (`..`, absolute `/` or `\`, drive prefixes, percent-encoded traversal/NUL) (default: `true`).
    pub reject_path_traversal: bool,
}

impl Default for ZoneCIngressPolicy {
    fn default() -> Self {
        Self {
            max_payload_bytes: DEFAULT_ZONE_C_MAX_PAYLOAD_BYTES,
            reject_empty: true,
            reject_control_chars: true,
            allow_whitespace_controls: false,
            reject_path_traversal: true,
        }
    }
}

impl ZoneCIngressPolicy {
    /// Creates a policy with a custom maximum payload byte length and all fail-closed guards enabled.
    #[inline]
    #[must_use]
    pub const fn with_max_payload_bytes(mut self, max_payload_bytes: usize) -> Self {
        self.max_payload_bytes = max_payload_bytes;
        self
    }

    /// Configures whether benign whitespace controls (`\t`, `\n`, `\r`) are permitted.
    #[inline]
    #[must_use]
    pub const fn with_allow_whitespace_controls(mut self, allow: bool) -> Self {
        self.allow_whitespace_controls = allow;
        self
    }

    /// Validates a UTF-8 string payload at the Zone C ingress boundary (fail-closed).
    pub fn validate_str(&self, payload: &str) -> Result<(), HostFailure> {
        if self.max_payload_bytes == 0 {
            return Err(HostFailure::TaintRejected {
                reason: "policy-max-payload-zero",
            });
        }
        if self.reject_empty && payload.is_empty() {
            return Err(HostFailure::TaintRejected {
                reason: "empty-payload",
            });
        }
        if payload.len() > self.max_payload_bytes {
            return Err(HostFailure::TaintRejected {
                reason: "payload-exceeds-max-bytes",
            });
        }
        if self.reject_control_chars {
            for ch in payload.chars() {
                if ch == '\0' {
                    return Err(HostFailure::TaintRejected {
                        reason: "illegal-nul-byte",
                    });
                }
                if is_forbidden_control_char(ch, self.allow_whitespace_controls) {
                    return Err(HostFailure::TaintRejected {
                        reason: "illegal-control-char",
                    });
                }
            }
        }
        if self.reject_path_traversal && contains_path_traversal_str(payload) {
            return Err(HostFailure::TaintRejected {
                reason: "path-traversal-detected",
            });
        }
        Ok(())
    }

    /// Validates a raw byte payload at the Zone C ingress boundary (fail-closed).
    pub fn validate_bytes(&self, payload: &[u8]) -> Result<(), HostFailure> {
        if self.max_payload_bytes == 0 {
            return Err(HostFailure::TaintRejected {
                reason: "policy-max-payload-zero",
            });
        }
        if self.reject_empty && payload.is_empty() {
            return Err(HostFailure::TaintRejected {
                reason: "empty-payload",
            });
        }
        if payload.len() > self.max_payload_bytes {
            return Err(HostFailure::TaintRejected {
                reason: "payload-exceeds-max-bytes",
            });
        }
        if self.reject_control_chars {
            for &b in payload {
                if b == 0 {
                    return Err(HostFailure::TaintRejected {
                        reason: "illegal-nul-byte",
                    });
                }
                if b < 0x20 || b == 0x7F {
                    if self.allow_whitespace_controls && matches!(b, b'\t' | b'\n' | b'\r') {
                        continue;
                    }
                    return Err(HostFailure::TaintRejected {
                        reason: "illegal-control-char",
                    });
                }
            }
            if let Ok(text) = std::str::from_utf8(payload) {
                for ch in text.chars() {
                    if is_forbidden_control_char(ch, self.allow_whitespace_controls) {
                        return Err(HostFailure::TaintRejected {
                            reason: "illegal-control-char",
                        });
                    }
                }
            }
        }
        if self.reject_path_traversal && contains_path_traversal_bytes(payload) {
            return Err(HostFailure::TaintRejected {
                reason: "path-traversal-detected",
            });
        }
        Ok(())
    }
}

#[inline]
fn is_forbidden_control_char(ch: char, allow_whitespace_controls: bool) -> bool {
    if allow_whitespace_controls && matches!(ch, '\t' | '\n' | '\r') {
        return false;
    }
    ch.is_control()
        || matches!(
            ch,
            '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
}

fn contains_percent_encoded_traversal(bytes: &[u8]) -> bool {
    for window in bytes.windows(3) {
        if let [b'%', raw_h1, raw_h2] = window {
            let h1 = raw_h1.to_ascii_lowercase();
            let h2 = raw_h2.to_ascii_lowercase();
            if matches!(
                (h1, h2),
                (b'0', b'0') | (b'2', b'e') | (b'2', b'f') | (b'5', b'c')
            ) {
                return true;
            }
        }
    }
    false
}

fn contains_path_traversal_bytes(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"/") || bytes.starts_with(b"\\") {
        return true;
    }
    if matches!(bytes, [first, b':', ..] if first.is_ascii_alphabetic()) {
        return true;
    }
    if contains_percent_encoded_traversal(bytes) {
        return true;
    }
    for segment in bytes.split(|&b| b == b'/' || b == b'\\') {
        if segment == b".." {
            return true;
        }
    }
    false
}

#[inline]
fn contains_path_traversal_str(s: &str) -> bool {
    contains_path_traversal_bytes(s.as_bytes())
}

/// Taint isolation container: all Zone C external return values are wrapped in this type and cannot enter `core_m0` or `dist_m2` directly.
/// `Debug` redacts the inner payload so unvalidated/sensitive data and its length are never leaked to logs.
#[derive(Clone, PartialEq, Eq)]
pub struct Untrusted<T> {
    inner: T,
    origin: NativeBackendKind,
    taint_id: u64,
}

impl<T> fmt::Debug for Untrusted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Untrusted")
            .field("origin", &self.origin)
            .field("taint_id", &self.taint_id)
            .field("inner", &"[REDACTED]")
            .finish()
    }
}

/// Sealed sanitized wrapper constructible only via `Untrusted::validate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validated<T> {
    inner: T,
    origin: NativeBackendKind,
    taint_id: u64,
}

/// Type witness permitting ingress into `core_m0` (accepts only `Validated<T>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreM0Ingress<T> {
    value: T,
    taint_id: u64,
}

/// Type witness permitting ingress into `dist_m2` (accepts only `Validated<T>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistM2Ingress<T> {
    value: T,
    taint_id: u64,
}

impl<T> Untrusted<T> {
    fn new(inner: T, origin: NativeBackendKind, taint_id: u64) -> Self {
        Self {
            inner,
            origin,
            taint_id,
        }
    }

    pub fn origin(&self) -> NativeBackendKind {
        self.origin
    }

    pub fn taint_id(&self) -> u64 {
        self.taint_id
    }

    /// Sole legal sanitization channel: values must pass explicit `validate` checks before taint removal.
    pub fn validate<F, E>(self, validator: F) -> Result<Validated<T>, E>
    where
        F: FnOnce(&T) -> Result<(), E>,
    {
        validator(&self.inner)?;
        Ok(Validated {
            inner: self.inner,
            origin: self.origin,
            taint_id: self.taint_id,
        })
    }
}

impl Untrusted<String> {
    /// Fail-closed Zone C ingress validation for untrusted string payloads.
    pub fn validate_with_policy(
        self,
        policy: &ZoneCIngressPolicy,
    ) -> Result<Validated<String>, HostFailure> {
        self.validate(|s| policy.validate_str(s))
    }
}

impl Untrusted<Vec<u8>> {
    /// Fail-closed Zone C ingress validation for untrusted byte payloads.
    pub fn validate_with_policy(
        self,
        policy: &ZoneCIngressPolicy,
    ) -> Result<Validated<Vec<u8>>, HostFailure> {
        self.validate(|b| policy.validate_bytes(b))
    }
}

impl<T> Validated<T> {
    pub fn origin(&self) -> NativeBackendKind {
        self.origin
    }

    pub fn into_core_m0(self) -> CoreM0Ingress<T> {
        CoreM0Ingress {
            value: self.inner,
            taint_id: self.taint_id,
        }
    }

    pub fn into_dist_m2(self) -> DistM2Ingress<T> {
        DistM2Ingress {
            value: self.inner,
            taint_id: self.taint_id,
        }
    }
}

impl<T> AsRef<T> for Validated<T> {
    fn as_ref(&self) -> &T {
        &self.inner
    }
}

impl<T> CoreM0Ingress<T> {
    pub fn into_inner(self) -> T {
        self.value
    }

    pub fn taint_id(&self) -> u64 {
        self.taint_id
    }
}

impl<T> DistM2Ingress<T> {
    pub fn into_inner(self) -> T {
        self.value
    }

    pub fn taint_id(&self) -> u64 {
        self.taint_id
    }
}

/// `within` deadline budget supporting deterministic virtual clock advancement to avoid test flakiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeadlineBudget {
    pub deadline_ms: u64,
    pub elapsed_ms: u64,
}

impl DeadlineBudget {
    pub fn new(deadline_ms: u64) -> Self {
        Self {
            deadline_ms,
            elapsed_ms: 0,
        }
    }

    pub fn advance(&mut self, delta_ms: u64) {
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);
    }

    pub fn check(&self) -> Result<(), HostFailure> {
        if self.elapsed_ms > self.deadline_ms {
            Err(HostFailure::Timeout {
                deadline_ms: self.deadline_ms,
                elapsed_ms: self.elapsed_ms,
            })
        } else {
            Ok(())
        }
    }
}

/// Deterministic fuel budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FuelBudget {
    pub remaining: u64,
    pub consumed: u64,
}

impl FuelBudget {
    pub fn new(initial: u64) -> Self {
        Self {
            remaining: initial,
            consumed: 0,
        }
    }

    pub fn try_consume(&mut self, cost: u64) -> Result<(), HostFailure> {
        if cost > self.remaining {
            return Err(HostFailure::FuelExhausted {
                remaining: self.remaining,
                required: cost,
            });
        }
        self.remaining -= cost;
        self.consumed = self.consumed.saturating_add(cost);
        Ok(())
    }
}

/// Resource quarantine event log verifying automatic rollback or quarantine of external handles on Panic / Timeout / FuelExhausted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineEvent {
    pub resource_id: u64,
    pub adapter_id: u32,
    pub reason: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct QuarantineLedger {
    events: Arc<Mutex<Vec<QuarantineEvent>>>,
}

impl QuarantineLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, event: QuarantineEvent) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(event);
        }
    }

    pub fn snapshot(&self) -> Vec<QuarantineEvent> {
        self.events.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

/// RAII quarantine guard: unless `commit()` is called explicitly, `Drop` (including unwind paths) automatically quarantines/rolls back external resources.
#[derive(Debug)]
pub struct QuarantineGuard {
    resource_id: u64,
    adapter_id: u32,
    reason: &'static str,
    committed: bool,
    ledger: QuarantineLedger,
}

impl QuarantineGuard {
    pub fn new(resource_id: u64, adapter_id: u32, ledger: QuarantineLedger) -> Self {
        Self {
            resource_id,
            adapter_id,
            reason: "panic-or-uncommitted-drop",
            committed: false,
            ledger,
        }
    }

    pub fn set_abort_reason(&mut self, reason: &'static str) {
        self.reason = reason;
    }

    pub fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for QuarantineGuard {
    fn drop(&mut self) {
        if !self.committed {
            self.ledger.record(QuarantineEvent {
                resource_id: self.resource_id,
                adapter_id: self.adapter_id,
                reason: self.reason,
            });
        }
    }
}

/// Context for a single firewall-guarded invocation.
#[derive(Debug, Clone)]
pub struct FirewallCallCtx {
    pub adapter_id: u32,
    pub op_id: u32,
    pub span_id: u64,
    pub taint_id: u64,
    pub backend: NativeBackendKind,
    pub base_fuel_cost: u64,
    pub deadline: DeadlineBudget,
    pub fuel: FuelBudget,
}

/// Classifies an arbitrary panic payload into a closed `PanicKind` without retaining the raw string.
fn classify_and_redact_panic(payload: Box<dyn Any + Send>) -> PanicKind {
    if let Some(s) = payload.downcast_ref::<&str>() {
        classify_str_only(s)
    } else if let Some(s) = payload.downcast_ref::<String>() {
        classify_str_only(s)
    } else {
        PanicKind::UnknownNonStringPayload
    }
}

fn classify_str_only(msg: &str) -> PanicKind {
    if msg.contains("assertion") {
        PanicKind::AssertionFailed
    } else if msg.contains("index out of bounds") {
        PanicKind::IndexOutOfBounds
    } else if msg.contains("overflow") {
        PanicKind::ArithmeticOverflow
    } else if msg.contains("SIGABRT") || msg.contains("foreign abort") {
        PanicKind::ForeignAbort
    } else {
        PanicKind::ExplicitPanic
    }
}

/// Automatic Zone C firewall executor.
#[derive(Debug)]
pub struct ZoneCFirewall {
    ledger: QuarantineLedger,
}

impl ZoneCFirewall {
    pub fn new(ledger: QuarantineLedger) -> Self {
        Self { ledger }
    }

    pub fn ledger(&self) -> &QuarantineLedger {
        &self.ledger
    }

    /// Enforces `catch_unwind`, `QuarantineGuard`, `within` deadline, fuel budget, and `Untrusted<T>` wrapping.
    ///
    /// # Unwind vs. FFI Abort Boundary
    /// - `std::panic::catch_unwind` **only** intercepts Rust unwinding panics (`panic = "unwind"`)
    ///   raised within Rust frames inside `f`, allowing `QuarantineGuard::drop` to run and
    ///   converting the panic into a redacted `HostFailure::Panic`.
    /// - `catch_unwind` **cannot** catch `panic = "abort"`, non-unwinding foreign FFI aborts
    ///   (`abort()`, `SIGABRT`, `SIGSEGV`, `SIGBUS`, hardware traps), or foreign exceptions
    ///   crossing an `extern "C"` boundary (which abort under the Rust 2024 ABI).
    /// - Containment of hard FFI aborts/signals requires out-of-process OS isolation (e.g.,
    ///   sandboxed worker process / Landlock / seccomp) in addition to this in-process firewall.
    pub fn invoke<T, F>(
        &self,
        ctx: &mut FirewallCallCtx,
        resource_id: u64,
        simulated_elapsed_ms: u64,
        dynamic_fuel_cost: u64,
        f: F,
    ) -> Result<Untrusted<T>, HostFailure>
    where
        F: FnOnce() -> T,
    {
        // 1. Pre-call fuel and deadline checks.
        ctx.fuel.try_consume(ctx.base_fuel_cost)?;
        ctx.deadline.check()?;

        // 2. Arm the resource quarantine guard.
        let mut guard = QuarantineGuard::new(resource_id, ctx.adapter_id, self.ledger.clone());

        // 3. Enforce `catch_unwind` to contain Rust unwinding panics (`panic = "unwind"`)
        //    within Zone C. Note: foreign FFI aborts (`SIGABRT`/`SIGSEGV`) and `panic = "abort"`
        //    cannot be caught by `catch_unwind` and require OS/process-level isolation.
        let outcome = panic::catch_unwind(AssertUnwindSafe(f));

        match outcome {
            Err(payload) => {
                guard.set_abort_reason(ERR_SEC_ZONE_C_PANIC_CONTAINED);
                drop(guard);
                let panic_kind = classify_and_redact_panic(payload);
                Err(HostFailure::Panic(HostPanicErr {
                    adapter_id: ctx.adapter_id,
                    op_id: ctx.op_id,
                    span_id: ctx.span_id,
                    backend: ctx.backend,
                    panic_kind,
                }))
            }
            Ok(raw_val) => {
                // 4. Post-call deadline and dynamic fuel settlement.
                ctx.deadline.advance(simulated_elapsed_ms);
                if let Err(err) = ctx.deadline.check() {
                    guard.set_abort_reason(ERR_SEC_ZONE_C_DEADLINE_EXCEEDED);
                    drop(guard);
                    return Err(err);
                }
                if let Err(err) = ctx.fuel.try_consume(dynamic_fuel_cost) {
                    guard.set_abort_reason(ERR_SEC_ZONE_C_FUEL_EXHAUSTED);
                    drop(guard);
                    return Err(err);
                }
                // 5. Commit the guard and wrap the result in `Untrusted<T>`.
                guard.commit();
                Ok(Untrusted::new(raw_val, ctx.backend, ctx.taint_id))
            }
        }
    }

    /// Fail-closed boundary check rejecting direct ingress of an unvalidated `Untrusted<T>`
    /// value into Zone A (`core_m0`) or Zone B (`dist_m2`) with `E-SEC-TAINT-UNVALIDATED-INGRESS`.
    pub fn reject_unvalidated_ingress<T>(
        &self,
        _untrusted: &Untrusted<T>,
    ) -> Result<(), HostFailure> {
        Err(HostFailure::TaintRejected {
            reason: ERR_SEC_TAINT_UNVALIDATED_INGRESS,
        })
    }
}

// ============================================================================
// Zone C automatic firewall codegen templates and static self-audit.
// ============================================================================

/// External native call declaration spec used by the code generator to emit standard firewall wrappers.
#[derive(Debug, Clone)]
pub struct ForeignCallSpec {
    pub wrapper_fn_name: String,
    pub target_symbol: String,
    pub backend: NativeBackendKind,
    pub adapter_id: u32,
    pub op_id: u32,
    pub deadline_ms: u64,
    pub base_fuel_cost: u64,
    pub dynamic_fuel_cost: u64,
    pub arg_signature: String,
    pub call_args: String,
    pub return_type: String,
}

#[derive(Debug)]
pub struct ZoneCFirewallCodegen;

impl ZoneCFirewallCodegen {
    /// Generates a Rust 2024 firewall wrapper template for Rust / C / Zig / ASM / CUDA external calls.
    pub fn emit_wrapper(spec: &ForeignCallSpec) -> String {
        let invocation_expr = match spec.backend {
            NativeBackendKind::RustCrate => {
                format!("{}({})", spec.target_symbol, spec.call_args)
            }
            NativeBackendKind::CFfi => format!(
                "// C FFI ABI boundary (forbid unwinding across extern \"C\")\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
            NativeBackendKind::ZigFfi => format!(
                "// Zig C-ABI boundary (explicit error-code return, zero unwind)\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
            NativeBackendKind::InlineAsm => format!(
                "// Inline assembly isolation boundary (covered strictly by Zone C Trusted Native Lock)\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
            NativeBackendKind::CudaKernel => format!(
                "// CUDA device kernel launch and sync barrier (bounded by within timeout and fuel budget)\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
        };

        format!(
            r#"/// Auto-generated Zone C Firewall Wrapper [{backend}]
pub fn {wrapper_fn}(
    firewall: &ZoneCFirewall,
    ctx: &mut FirewallCallCtx,
    resource_id: u64,
    {arg_sig}
) -> Result<Untrusted<{ret_ty}>, HostFailure> {{
    // Enforces adapter metadata, `within` deadline, and minimum fuel bounds.
    ctx.adapter_id = {adapter_id};
    ctx.op_id = {op_id};
    ctx.backend = NativeBackendKind::{backend};
    ctx.base_fuel_cost = ctx.base_fuel_cost.max({base_fuel});
    ctx.deadline.deadline_ms = ctx.deadline.deadline_ms.min({deadline_ms});


    // Note: `catch_unwind` contains Rust unwinding panics only; foreign FFI aborts
    // (`abort()`/`SIGABRT`/`SIGSEGV`) cannot be caught in-process and require OS isolation.
    firewall.invoke(ctx, resource_id, 0, {dyn_fuel}, || {{
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{
            {invocation}
        }}))
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    }})
}}
"#,
            backend = spec.backend.as_str(),
            wrapper_fn = spec.wrapper_fn_name,
            arg_sig = spec.arg_signature,
            ret_ty = spec.return_type,
            adapter_id = spec.adapter_id,
            op_id = spec.op_id,
            base_fuel = spec.base_fuel_cost,
            deadline_ms = spec.deadline_ms,
            dyn_fuel = spec.dynamic_fuel_cost,
            invocation = invocation_expr,
        )
    }

    /// Statically audits generated code to verify presence of `catch_unwind`, `Untrusted`, `within`, and fuel budget enforcement.
    pub fn audit_generated_wrapper(src: &str) -> Result<(), Vec<&'static str>> {
        let mut missing = Vec::new();
        if !src.contains("catch_unwind") {
            missing.push("MISSING_CATCH_UNWIND");
        }
        if !src.contains("Result<Untrusted<") {
            missing.push("MISSING_UNTRUSTED_RETURN_WRAPPER");
        }
        if !src.contains("deadline_ms") {
            missing.push("MISSING_WITHIN_DEADLINE");
        }
        if !src.contains("base_fuel_cost") {
            missing.push("MISSING_FUEL_BUDGET");
        }
        if !src.contains("firewall.invoke") {
            missing.push("MISSING_FIREWALL_INVOKE");
        }
        if missing.is_empty() {
            Ok(())
        } else {
            missing.insert(0, ERR_SEC_FIREWALL_AUDIT_MISSING);
            Err(missing)
        }
    }
}

// ============================================================================
// Runtime theorem assertions: Panic Containment and Zero Contamination.
// ============================================================================

/// Simulated deterministic `core_m0` state kernel accepting only `CoreM0Ingress<T>` sanitized via `Validated<T>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreM0State {
    pub balance: i64,
    pub accepted_taints: Vec<u64>,
}

impl CoreM0State {
    pub fn new(balance: i64) -> Self {
        Self {
            balance,
            accepted_taints: Vec::new(),
        }
    }

    pub fn apply_ingress(&mut self, ingress: CoreM0Ingress<i64>) {
        self.accepted_taints.push(ingress.taint_id());
        self.balance = self.balance.saturating_add(ingress.into_inner());
    }

    /// Deterministic state fingerprint used to verify the Zero Contamination theorem.
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        h ^= self.balance as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
        for &t in &self.accepted_taints {
            h ^= t;
            h = h.wrapping_mul(0x1000_0000_01b3);
        }
        h
    }
}

/// Runtime verification for the Panic Containment theorem (fallible, panic-free):
/// 1) External Rust unwinding panics must be caught and converted into `HostFailure::Panic`;
/// 2) Sensitive credentials from raw panic strings must never appear in debug output;
/// 3) `QuarantineGuard` must trigger resource quarantine.
pub fn assert_panic_containment_theorem<F>(
    firewall: &ZoneCFirewall,
    ctx: &mut FirewallCallCtx,
    resource_id: u64,
    secret_needle: &str,
    panicking_fn: F,
) -> Result<HostPanicErr, String>
where
    F: FnOnce() -> i64,
{
    let before_events = firewall.ledger().snapshot().len();
    let res = firewall.invoke(ctx, resource_id, 0, 0, panicking_fn);
    let after_events = firewall.ledger().snapshot();

    let panic_err = match res {
        Err(HostFailure::Panic(err)) => err,
        other => {
            return Err(format!(
                "Panic Containment violated: expected HostFailure::Panic, got {other:?}"
            ));
        }
    };

    let formatted = format!("{panic_err:?}");
    if enforce_no_secret_leakage(&formatted, &[secret_needle]).is_err() {
        return Err(format!(
            "[{code}] Secret leakage detected in HostPanicErr: {formatted}",
            code = ERR_SEC_SECRET_LEAKAGE
        ));
    }
    if after_events.len() != before_events + 1 {
        return Err(format!(
            "QuarantineGuard must record quarantine event on panic: expected {}, got {}",
            before_events + 1,
            after_events.len()
        ));
    }
    match after_events.last() {
        Some(last) if last.resource_id == resource_id => Ok(panic_err),
        Some(last) => Err(format!(
            "QuarantineGuard recorded unexpected resource_id: expected {resource_id}, got {}",
            last.resource_id
        )),
        None => Err("QuarantineGuard recorded no quarantine event".to_string()),
    }
}

/// Runtime verification for the Zero Contamination theorem (fallible, panic-free):
/// 1) The `core_m0` state fingerprint remains byte-identical across Zone C failures (Panic / Timeout / FuelExhausted / taint validation failure);
/// 2) Source token audits of `core_m0` / `dist_m2` guarantee zero `unsafe`, `extern "C"`, `#[link]`, and `tokio::`.
pub fn assert_zero_contamination_theorem(
    before_fingerprint: u64,
    core_state: &CoreM0State,
    core_m0_source: &str,
    dist_m2_source: &str,
) -> Result<(), Vec<&'static str>> {
    let mut violations = Vec::new();
    if before_fingerprint != core_state.fingerprint() {
        violations.push("STATE_CONTAMINATION");
    }

    let forbidden = ["unsafe", "extern \"C\"", "#[link", "tokio::"];
    let mut found_zone_a_ffi = false;
    for token in forbidden {
        if core_m0_source.contains(token) || dist_m2_source.contains(token) {
            found_zone_a_ffi = true;
            violations.push(token);
        }
    }
    if found_zone_a_ffi {
        violations.push(ERR_SEC_ZONE_C_FFI_IN_ZONE_A);
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Enforces that an observable Zone C boundary output (Response DTO, log sink, or panic text)
/// contains none of the provided raw secret needles, returning `E-SEC-SECRET-LEAKAGE` on leak.
pub fn enforce_no_secret_leakage(
    output: &str,
    secret_needles: &[&str],
) -> Result<(), (&'static str, usize)> {
    for (idx, &needle) in secret_needles.iter().enumerate() {
        if !needle.is_empty() && output.contains(needle) {
            return Err((ERR_SEC_SECRET_LEAKAGE, idx));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ctx(backend: NativeBackendKind) -> FirewallCallCtx {
        FirewallCallCtx {
            adapter_id: 101,
            op_id: 7,
            span_id: 0xABCD,
            taint_id: 42,
            backend,
            base_fuel_cost: 10,
            deadline: DeadlineBudget::new(100),
            fuel: FuelBudget::new(50),
        }
    }

    #[test]
    fn test_taint_isolation_requires_explicit_validate() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let mut ctx = sample_ctx(NativeBackendKind::CFfi);
        let mut state = CoreM0State::new(1000);
        let fp_before = state.fingerprint();

        // External call returns a negative value (invalid domain input).
        let tainted = fw.invoke(&mut ctx, 1, 5, 5, || -500).expect("call ok");
        assert_eq!(tainted.origin(), NativeBackendKind::CFfi);

        // Validation fails: ingress into `core_m0` is rejected with zero state contamination.
        let rejected = tainted.validate(|&v| {
            if v > 0 {
                Ok(())
            } else {
                Err(HostFailure::TaintRejected {
                    reason: "amount-must-be-positive",
                })
            }
        });
        assert!(matches!(rejected, Err(HostFailure::TaintRejected { .. })));
        assert_eq!(state.fingerprint(), fp_before);

        // Validation succeeds: enters `core_m0` safely via `Validated` -> `CoreM0Ingress`.
        let mut ctx2 = sample_ctx(NativeBackendKind::ZigFfi);
        let tainted_ok = fw.invoke(&mut ctx2, 2, 5, 5, || 250).expect("call ok");
        let validated = tainted_ok
            .validate(|&v| if v > 0 { Ok(()) } else { Err("bad") })
            .expect("valid");
        state.apply_ingress(validated.into_core_m0());
        assert_eq!(state.balance, 1250);
    }

    #[test]
    fn test_panic_containment_and_secret_redaction() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let mut ctx = sample_ctx(NativeBackendKind::RustCrate);
        let secret = "sk_live_SUPER_SECRET_TOKEN_999";

        let err = assert_panic_containment_theorem(&fw, &mut ctx, 77, secret, || {
            panic!("assertion failed while auth header={secret}");
        })
        .expect("panic containment theorem must hold");
        assert_eq!(err.panic_kind, PanicKind::AssertionFailed);
        assert_eq!(err.adapter_id, 101);
        assert_eq!(err.backend, NativeBackendKind::RustCrate);
    }

    #[test]
    fn test_within_deadline_and_fuel_exhaustion_quarantine() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());

        // Timeout path.
        let mut ctx_timeout = sample_ctx(NativeBackendKind::CudaKernel);
        let res_timeout = fw.invoke(&mut ctx_timeout, 88, 150, 5, || 123);
        assert!(matches!(
            res_timeout,
            Err(HostFailure::Timeout {
                deadline_ms: 100,
                elapsed_ms: 150
            })
        ));

        // Fuel-exhausted path.
        let mut ctx_fuel = sample_ctx(NativeBackendKind::InlineAsm);
        let res_fuel = fw.invoke(&mut ctx_fuel, 89, 10, 100, || 456);
        assert!(matches!(
            res_fuel,
            Err(HostFailure::FuelExhausted {
                remaining: 40,
                required: 100
            })
        ));

        // Both failures must trigger `QuarantineGuard`.
        let events = fw.ledger().snapshot();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].resource_id, 88);
        assert_eq!(events[1].resource_id, 89);
    }

    #[test]
    fn test_zero_contamination_theorem_and_token_audit() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let state = CoreM0State::new(500);
        let fp = state.fingerprint();

        let mut ctx = sample_ctx(NativeBackendKind::CFfi);
        let _ = assert_panic_containment_theorem(&fw, &mut ctx, 91, "SECRET", || {
            panic!("foreign abort SIGABRT SECRET");
        })
        .expect("panic containment theorem must hold");

        let clean_core_m0 = "pub fn step(balance: i64, delta: i64) -> i64 { balance + delta }";
        let clean_dist_m2 = "pub fn workflow() -> Result<i64, u32> { Ok(1) }";
        assert!(
            assert_zero_contamination_theorem(fp, &state, clean_core_m0, clean_dist_m2).is_ok()
        );

        // If `core_m0` contains `unsafe` or `tokio`, the zero-contamination audit must fail.
        let polluted = "unsafe { tokio::spawn(async {}) }";
        let audit_err =
            assert_zero_contamination_theorem(fp, &state, polluted, clean_dist_m2).unwrap_err();
        assert!(audit_err.contains(&"unsafe"));
        assert!(audit_err.contains(&"tokio::"));
    }

    #[test]
    fn test_codegen_templates_for_all_five_native_backends() {
        let backends = [
            NativeBackendKind::RustCrate,
            NativeBackendKind::CFfi,
            NativeBackendKind::ZigFfi,
            NativeBackendKind::InlineAsm,
            NativeBackendKind::CudaKernel,
        ];
        for (i, backend) in backends.into_iter().enumerate() {
            let spec = ForeignCallSpec {
                wrapper_fn_name: format!("wrap_native_{i}"),
                target_symbol: format!("native_sym_{i}"),
                backend,
                adapter_id: 200 + i as u32,
                op_id: i as u32,
                deadline_ms: 250,
                base_fuel_cost: 15,
                dynamic_fuel_cost: 5,
                arg_signature: "input: i64".to_string(),
                call_args: "input".to_string(),
                return_type: "i64".to_string(),
            };
            let code = ZoneCFirewallCodegen::emit_wrapper(&spec);
            assert!(
                ZoneCFirewallCodegen::audit_generated_wrapper(&code).is_ok(),
                "Generated wrapper failed audit for {backend:?}:\n{code}"
            );
        }
    }

    #[test]
    fn rt13_zone_c_ingress_policy_blocks_empty_oversize_controls_and_traversal() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let policy = ZoneCIngressPolicy::default().with_max_payload_bytes(32);

        // 1. Empty payload rejected fail-closed (both str and bytes).
        let mut ctx = sample_ctx(NativeBackendKind::CFfi);
        let empty_str = fw
            .invoke(&mut ctx, 301, 1, 1, String::new)
            .expect("call ok");
        assert_eq!(
            empty_str.validate_with_policy(&policy),
            Err(HostFailure::TaintRejected {
                reason: "empty-payload"
            })
        );
        let mut ctx_b = sample_ctx(NativeBackendKind::CFfi);
        let empty_bytes = fw
            .invoke(&mut ctx_b, 302, 1, 1, Vec::<u8>::new)
            .expect("call ok");
        assert_eq!(
            empty_bytes.validate_with_policy(&policy),
            Err(HostFailure::TaintRejected {
                reason: "empty-payload"
            })
        );

        // 2. Oversized payload rejected fail-closed.
        let mut ctx_big = sample_ctx(NativeBackendKind::RustCrate);
        let big = fw
            .invoke(&mut ctx_big, 303, 1, 1, || "a".repeat(33))
            .expect("call ok");
        assert_eq!(
            big.validate_with_policy(&policy),
            Err(HostFailure::TaintRejected {
                reason: "payload-exceeds-max-bytes"
            })
        );

        // 3. Zero max_payload_bytes policy fails closed.
        let zero_policy = ZoneCIngressPolicy::default().with_max_payload_bytes(0);
        assert_eq!(
            zero_policy.validate_str("safe"),
            Err(HostFailure::TaintRejected {
                reason: "policy-max-payload-zero"
            })
        );

        // 4. NUL byte, ASCII C0/DEL control chars, and Unicode bidi overrides rejected.
        assert_eq!(
            policy.validate_str("abc\0def"),
            Err(HostFailure::TaintRejected {
                reason: "illegal-nul-byte"
            })
        );
        assert_eq!(
            policy.validate_str("line1\nline2"),
            Err(HostFailure::TaintRejected {
                reason: "illegal-control-char"
            })
        );
        assert_eq!(
            policy.validate_str("esc\x1b[31m"),
            Err(HostFailure::TaintRejected {
                reason: "illegal-control-char"
            })
        );
        assert_eq!(
            policy.validate_str("bidi\u{202E}txt"),
            Err(HostFailure::TaintRejected {
                reason: "illegal-control-char"
            })
        );
        assert_eq!(
            policy.validate_bytes(b"bad\x7fbyte"),
            Err(HostFailure::TaintRejected {
                reason: "illegal-control-char"
            })
        );
        // Benign whitespace allowed only when explicitly opted in.
        let ws_policy = policy.with_allow_whitespace_controls(true);
        assert!(ws_policy.validate_str("ok\tline\n").is_ok());

        // 5. Path traversal and encoded traversal rejected fail-closed.
        for attack in [
            "../etc/passwd",
            "a/../../secret",
            "a\\..\\secret",
            "/etc/passwd",
            "\\Windows\\System32",
            "C:boot.ini",
            "%2e%2e%2fetc%2fpasswd",
            "foo%00bar",
        ] {
            assert_eq!(
                policy.validate_str(attack),
                Err(HostFailure::TaintRejected {
                    reason: "path-traversal-detected"
                }),
                "must reject traversal payload: {attack}"
            );
            assert_eq!(
                policy.validate_bytes(attack.as_bytes()),
                Err(HostFailure::TaintRejected {
                    reason: "path-traversal-detected"
                }),
                "must reject byte traversal payload: {attack}"
            );
        }

        // 6. Clean payload passes validation and Untrusted::Debug redacts inner content.
        let mut ctx_ok = sample_ctx(NativeBackendKind::ZigFfi);
        let tainted_ok = fw
            .invoke(&mut ctx_ok, 304, 1, 1, || {
                "ledger/2026/entry_01.bin".to_owned()
            })
            .expect("call ok");
        let dbg_out = format!("{tainted_ok:?}");
        assert!(dbg_out.contains("[REDACTED]"));
        assert!(!dbg_out.contains("entry_01.bin"));

        let validated = tainted_ok
            .validate_with_policy(&policy)
            .expect("clean relative path must pass");
        assert_eq!(validated.as_ref(), "ledger/2026/entry_01.bin");
    }

    #[test]
    fn test_diagnostic_code_firewall_audit_missing() {
        let incomplete_wrapper = "pub fn bad_wrapper(x: i64) -> i64 { x }";
        let err = ZoneCFirewallCodegen::audit_generated_wrapper(incomplete_wrapper).unwrap_err();
        assert!(err.contains(&ERR_SEC_FIREWALL_AUDIT_MISSING));
        assert!(err.contains(&"MISSING_CATCH_UNWIND"));
    }

    #[test]
    fn test_diagnostic_code_secret_leakage() {
        let secret = "sk_live_top_secret_token";
        assert_eq!(
            enforce_no_secret_leakage("response: ok (redacted)", &[secret]),
            Ok(())
        );
        let leaked_dto = format!("error payload leaked {secret}");
        assert_eq!(
            enforce_no_secret_leakage(&leaked_dto, &[secret]),
            Err((ERR_SEC_SECRET_LEAKAGE, 0))
        );
    }

    #[test]
    fn test_diagnostic_code_taint_unvalidated_ingress() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let mut ctx = sample_ctx(NativeBackendKind::CFfi);
        let tainted = fw
            .invoke(&mut ctx, 401, 1, 1, || "raw".to_owned())
            .expect("call ok");

        let direct_err = fw.reject_unvalidated_ingress(&tainted).unwrap_err();
        assert_eq!(
            direct_err.diagnostic_code(),
            Some(ERR_SEC_TAINT_UNVALIDATED_INGRESS)
        );
        assert!(
            direct_err
                .to_string()
                .contains(ERR_SEC_TAINT_UNVALIDATED_INGRESS)
        );

        let policy = ZoneCIngressPolicy::default();
        let policy_err = policy.validate_str("../escape").unwrap_err();
        assert_eq!(
            policy_err.diagnostic_code(),
            Some(ERR_SEC_TAINT_UNVALIDATED_INGRESS)
        );
        assert!(
            policy_err
                .to_string()
                .contains(ERR_SEC_TAINT_UNVALIDATED_INGRESS)
        );
    }

    #[test]
    fn test_diagnostic_code_zone_c_deadline_fuel_and_panic_contained() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());

        // E-SEC-ZONE-C-DEADLINE-EXCEEDED
        let mut ctx_deadline = sample_ctx(NativeBackendKind::CudaKernel);
        let deadline_err = fw.invoke(&mut ctx_deadline, 501, 200, 1, || 1).unwrap_err();
        assert_eq!(
            deadline_err.diagnostic_code(),
            Some(ERR_SEC_ZONE_C_DEADLINE_EXCEEDED)
        );
        assert!(
            deadline_err
                .to_string()
                .contains(ERR_SEC_ZONE_C_DEADLINE_EXCEEDED)
        );

        // E-SEC-ZONE-C-FUEL-EXHAUSTED
        let mut ctx_fuel = sample_ctx(NativeBackendKind::InlineAsm);
        let fuel_err = fw.invoke(&mut ctx_fuel, 502, 1, 999, || 2).unwrap_err();
        assert_eq!(
            fuel_err.diagnostic_code(),
            Some(ERR_SEC_ZONE_C_FUEL_EXHAUSTED)
        );
        assert!(fuel_err.to_string().contains(ERR_SEC_ZONE_C_FUEL_EXHAUSTED));

        // E-SEC-ZONE-C-PANIC-CONTAINED
        let mut ctx_panic = sample_ctx(NativeBackendKind::RustCrate);
        let panic_err: HostFailure = fw
            .invoke(&mut ctx_panic, 503, 1, 1, || -> i64 {
                panic!("boom secret_value")
            })
            .unwrap_err();
        assert_eq!(
            panic_err.diagnostic_code(),
            Some(ERR_SEC_ZONE_C_PANIC_CONTAINED)
        );
        assert!(
            panic_err
                .to_string()
                .contains(ERR_SEC_ZONE_C_PANIC_CONTAINED)
        );

        // Quarantine ledger also records canonical diagnostic codes
        let events = fw.ledger().snapshot();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].reason, ERR_SEC_ZONE_C_DEADLINE_EXCEEDED);
        assert_eq!(events[1].reason, ERR_SEC_ZONE_C_FUEL_EXHAUSTED);
        assert_eq!(events[2].reason, ERR_SEC_ZONE_C_PANIC_CONTAINED);
    }

    #[test]
    fn test_diagnostic_code_zone_c_ffi_in_zone_a() {
        let state = CoreM0State::new(100);
        let fp = state.fingerprint();
        let bad_core_m0 = "extern \"C\" { fn raw_c_fn(); }";
        let clean_dist_m2 = "pub fn ok() {}";

        let violations =
            assert_zero_contamination_theorem(fp, &state, bad_core_m0, clean_dist_m2).unwrap_err();
        assert!(violations.contains(&ERR_SEC_ZONE_C_FFI_IN_ZONE_A));
        assert!(violations.contains(&"extern \"C\""));
    }
}
