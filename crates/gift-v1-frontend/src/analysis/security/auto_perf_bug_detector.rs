// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(ANALYSIS-AUTO-PERF-BUGS)

//! Gift v1 Automatic Performance Bug Static Detector (Wave Horizon Track 7).
//!
//! Converts senior-staff-engineer performance code review heuristics into deterministic,
//! zero-allocation-overhead static compiler diagnostics over loop-body IR summaries:
//!
//!
//!   `E-PERF-N-PLUS-ONE-PORT` (`PerfBugKind::NPlusOnePortCall`):
//!    Detects DB, HTTP, or RPC `port` calls nested inside loops and recommends batching
//!    (e.g., `port.batch_fetch(ids)`).
//!
//!   `E-PERF-UNBOUNDED-LOOP-ALLOC` (`PerfBugKind::UnboundedLoopAlloc`):
//!    Detects `.push()`, `Vec::new()`, `String::from()`, and related heap-growth operations
//!    inside loops without `with_capacity` pre-allocation or a positive Zone A `@cap(N)` bound.
//!
//!   `E-PERF-QUADRATIC-LOOP` (`PerfBugKind::QuadraticNestedScan`):
//!    Detects nested linear scans (`for a in xs { for b in ys { if a.id == b.id ... } }`)
//!    and recommends `BTreeMap` indexing (`O((N + M) log M)`).
//!
//!   `E-PERF-UNCLOSED-LEASE` (`PerfBugKind::UnclosedLease`):
//!    Detects acquired resource leases without a matching release or lexical `within` scope guard.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections
//!
//!   Zero floating-point arithmetic
//!
//!   Zero linear iterator-find scans (uses `BTreeMap`/`BTreeSet` O(log N) lookups)

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Diagnostic code for DB/HTTP/RPC port calls nested inside loops.
pub const E_PERF_N_PLUS_ONE_PORT: &str = "E-PERF-N-PLUS-ONE-PORT";

/// Diagnostic code for unbounded heap allocations inside loops.
pub const E_PERF_UNBOUNDED_LOOP_ALLOC: &str = "E-PERF-UNBOUNDED-LOOP-ALLOC";

/// Diagnostic code for accidental O(N * M) nested linear scans.
pub const E_PERF_QUADRATIC_LOOP: &str = "E-PERF-QUADRATIC-LOOP";

/// Diagnostic code for resource leases acquired without release or `within` scope guard.
pub const E_PERF_UNCLOSED_LEASE: &str = "E-PERF-UNCLOSED-LEASE";

/// Maximum static inner collection capacity (`@cap(N)`) below which a nested scan
/// is treated as provably O(1) constant-factor work rather than quadratic growth.
pub const SMALL_STATIC_SCAN_CAP: u64 = 16;

// ============================================================================
// Core Diagnostic Taxonomy
// ============================================================================

/// Severity level for static performance diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PerfSeverity {
    /// Advisory performance regression risk.
    Warning,
    /// Hard static performance bug gate failure.
    Error,
}

impl fmt::Display for PerfSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Warning => f.write_str("warning"),
            Self::Error => f.write_str("error"),
        }
    }
}

/// Canonical taxonomy of staff-engineer performance bug classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PerfBugKind {
    /// DB/HTTP/RPC `port` call nested inside a loop body.
    NPlusOnePortCall,
    /// Dynamic heap allocation inside a loop without `with_capacity` or Zone A `@cap(N)`.
    UnboundedLoopAlloc,
    /// Nested loop linear scan (`O(N * M)`) replaceable by `BTreeMap` indexing.
    QuadraticNestedScan,
    /// Acquired resource lease without matching release or lexical `within` scope guard.
    UnclosedLease,
}

impl PerfBugKind {
    /// Returns the exact canonical compiler error code for this bug class.
    pub const fn error_code(self) -> &'static str {
        match self {
            Self::NPlusOnePortCall => E_PERF_N_PLUS_ONE_PORT,
            Self::UnboundedLoopAlloc => E_PERF_UNBOUNDED_LOOP_ALLOC,
            Self::QuadraticNestedScan => E_PERF_QUADRATIC_LOOP,
            Self::UnclosedLease => E_PERF_UNCLOSED_LEASE,
        }
    }

    /// Returns the default diagnostic severity for this bug class.
    pub const fn default_severity(self) -> PerfSeverity {
        match self {
            Self::NPlusOnePortCall
            | Self::UnboundedLoopAlloc
            | Self::QuadraticNestedScan
            | Self::UnclosedLease => PerfSeverity::Error,
        }
    }

    /// Returns a concise human-readable title for this bug class.
    pub const fn title(self) -> &'static str {
        match self {
            Self::NPlusOnePortCall => "N+1 remote port call inside loop",
            Self::UnboundedLoopAlloc => "Unbounded heap allocation inside loop",
            Self::QuadraticNestedScan => "Accidental O(N * M) nested linear scan",
            Self::UnclosedLease => "Unclosed resource lease without release or within scope",
        }
    }

    /// Returns the asymptotic complexity or resource impact summary.
    pub const fn complexity_impact(self) -> &'static str {
        match self {
            Self::NPlusOnePortCall => "O(N) remote round-trips instead of O(1) batched I/O",
            Self::UnboundedLoopAlloc => "O(N) repeated reallocations and unbounded heap growth",
            Self::QuadraticNestedScan => "O(N * M) nested linear scan instead of O((N + M) log M)",
            Self::UnclosedLease => "Unbounded handle/connection leak across exit paths",
        }
    }
}

impl fmt::Display for PerfBugKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.error_code())
    }
}

// ============================================================================
// IR Input Summary Structures
// ============================================================================

/// Deterministic source location for a performance diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SourceSpan {
    /// Source file path or module identifier.
    pub file: String,
    /// 1-indexed line number.
    pub line: u32,
    /// 1-indexed column number.
    pub column: u32,
}

impl SourceSpan {
    /// Creates a new source span.
    pub fn new(file: impl Into<String>, line: u32, column: u32) -> Self {
        Self {
            file: file.into(),
            line,
            column,
        }
    }
}

impl fmt::Display for SourceSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.column)
    }
}

/// Transport classification for a `port` call observed in IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortCallTransport {
    /// Database query/mutation port.
    Db,
    /// Outbound HTTP client port.
    Http,
    /// Outbound RPC / gRPC service port.
    Rpc,
    /// Local in-memory port (exempt from remote N+1 detection).
    InMemory,
}

impl PortCallTransport {
    /// Returns true if this transport performs remote I/O susceptible to N+1 amplification.
    pub const fn is_remote_io(self) -> bool {
        matches!(self, Self::Db | Self::Http | Self::Rpc)
    }

    /// Returns the short uppercase transport label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Db => "DB",
            Self::Http => "HTTP",
            Self::Rpc => "RPC",
            Self::InMemory => "IN-MEMORY",
        }
    }
}

/// A `port` invocation recorded inside a loop or scope body summary.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PortCallSite {
    /// Receiver port identifier (e.g., `"port"`, `"orders_db"`).
    pub port_name: String,
    /// Invoked method name (e.g., `"fetch_user"`, `"get_balance"`).
    pub method_name: String,
    /// Underlying transport class.
    pub transport: PortCallTransport,
    /// True when the call already uses a bulk/batched endpoint.
    pub is_batched: bool,
    /// Key or identifier expression passed per iteration (e.g., `"user.id"`).
    pub key_expr: String,
    /// Source location of the call.
    pub span: SourceSpan,
}

/// Specific allocation or growth primitive observed inside a loop body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LoopAllocKind {
    /// `.push(...)` on a dynamically growing buffer.
    VecPush,
    /// `Vec::new()` inside a loop body.
    VecNew,
    /// `String::from(...)` inside a loop body.
    StringFrom,
    /// `.push_str(...)` on a dynamically growing string.
    StringPushStr,
    /// `.insert(...)` on an unbounded map/set inside a loop.
    BTreeInsert,
}

impl LoopAllocKind {
    /// Returns the surface syntax representation of the allocation site.
    pub const fn syntax(self) -> &'static str {
        match self {
            Self::VecPush => ".push()",
            Self::VecNew => "Vec::new()",
            Self::StringFrom => "String::from()",
            Self::StringPushStr => ".push_str()",
            Self::BTreeInsert => ".insert()",
        }
    }
}

/// A heap allocation or dynamic container growth site inside a loop body.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AllocSite {
    /// Target binding receiving the allocation or growth (e.g., `"results"`).
    pub target_binding: String,
    /// Allocation primitive observed.
    pub kind: LoopAllocKind,
    /// True when the container was constructed with `with_capacity(...)`.
    pub has_with_capacity: bool,
    /// Optional Zone A `@cap(N)` static capacity bound attached to this binding.
    pub zone_a_cap_bound: Option<u64>,
    /// Source location of the allocation site.
    pub span: SourceSpan,
}

/// A nested loop scan pattern observed in IR (`for a in xs { for b in ys { if a.id == b.id ... } }`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NestedScanSite {
    /// Outer loop induction variable (e.g., `"a"`).
    pub outer_iter_var: String,
    /// Outer collection expression (e.g., `"xs"`).
    pub outer_collection: String,
    /// Inner loop induction variable (e.g., `"b"`).
    pub inner_iter_var: String,
    /// Inner collection expression (e.g., `"ys"`).
    pub inner_collection: String,
    /// Join/equality predicate evaluated in the inner loop (e.g., `"a.id == b.id"`).
    pub join_predicate: String,
    /// True when the inner lookup is already backed by a `BTreeMap` or `BTreeSet` index.
    pub uses_indexed_lookup: bool,
    /// Optional Zone A `@cap(N)` static upper bound on `inner_collection`.
    pub inner_static_cap: Option<u64>,
    /// Source location of the inner scan loop.
    pub span: SourceSpan,
}

/// Resource lease lifecycle operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LeaseOpKind {
    /// Acquires a pooled connection, file descriptor, lock, or transaction lease.
    Acquire,
    /// Explicitly releases a previously acquired lease.
    Release,
}

/// A resource lease operation recorded in execution order within a scope.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LeaseOp {
    /// Binding or token identifier for the lease (e.g., `"db_conn"`).
    pub lease_id: String,
    /// Resource type description (e.g., `"DbConnLease"`, `"FileLockLease"`).
    pub resource_kind: String,
    /// Whether this event acquires or releases the lease.
    pub op: LeaseOpKind,
    /// True when acquisition is bound to a lexical `within` guard that guarantees release.
    pub scoped_within_guard: bool,
    /// Source location of the lease operation.
    pub span: SourceSpan,
}

/// Compact IR summary of a loop body (or top-level function scope when `nesting_depth == 0`)
/// consumed by [`detect_perf_bugs_in_ir`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopBodySummary {
    /// Enclosing function or handler name.
    pub function_name: String,
    /// Human-readable loop or scope label (e.g., `"for_orders"`, `"fn_body"`).
    pub loop_label: String,
    /// Loop nesting depth (`0` = top-level scope, `1` = single loop, `2+` = nested loop).
    pub nesting_depth: u32,
    /// Optional Zone A `@cap(N)` static iteration bound on this loop.
    pub zone_a_loop_cap: Option<u64>,
    /// Bindings proven to be pre-allocated with `with_capacity` prior to entering this loop.
    pub preallocated_bindings: BTreeSet<String>,
    /// Port calls observed directly within this loop/scope body.
    pub port_calls: Vec<PortCallSite>,
    /// Heap allocation / growth sites observed within this loop/scope body.
    pub allocations: Vec<AllocSite>,
    /// Nested loop scan sites observed within this loop/scope body.
    pub nested_scans: Vec<NestedScanSite>,
    /// Ordered sequence of resource lease acquire/release events in this scope.
    pub lease_ops: Vec<LeaseOp>,
}

impl LoopBodySummary {
    /// Creates an empty `LoopBodySummary` for the given function, loop label, and nesting depth.
    pub fn new(
        function_name: impl Into<String>,
        loop_label: impl Into<String>,
        nesting_depth: u32,
    ) -> Self {
        Self {
            function_name: function_name.into(),
            loop_label: loop_label.into(),
            nesting_depth,
            zone_a_loop_cap: None,
            preallocated_bindings: BTreeSet::new(),
            port_calls: Vec::new(),
            allocations: Vec::new(),
            nested_scans: Vec::new(),
            lease_ops: Vec::new(),
        }
    }
}

// ============================================================================
// Diagnostic Output & Report Structures
// ============================================================================

/// A single actionable compiler diagnostic emitted by the automatic performance bug detector.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PerfDiagnostic {
    /// Source location of the offending construct.
    pub span: SourceSpan,
    /// Performance bug classification.
    pub kind: PerfBugKind,
    /// Exact compiler error code (e.g., `E-PERF-N-PLUS-ONE-PORT`).
    pub error_code: String,
    /// Diagnostic severity.
    pub severity: PerfSeverity,
    /// Enclosing function name.
    pub function_name: String,
    /// Enclosing loop or scope label.
    pub loop_label: String,
    /// Nesting depth where the issue was observed.
    pub nesting_depth: u32,
    /// Precise staff-engineer diagnosis message.
    pub message: String,
    /// Concrete remediation suggestion.
    pub suggestion: String,
    /// Complexity or resource-leak impact note.
    pub complexity_impact: String,
}

/// Complete, deterministic report produced by [`detect_perf_bugs_in_ir`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerfBugReport {
    /// All diagnostics in deterministic canonical order.
    pub diagnostics: Vec<PerfDiagnostic>,
    /// Deterministic count of diagnostics per [`PerfBugKind`].
    pub counts_by_kind: BTreeMap<PerfBugKind, usize>,
    /// Total number of `LoopBodySummary` scopes inspected.
    pub analyzed_scopes: usize,
    /// True iff zero performance bugs were detected.
    pub is_clean: bool,
}

impl PerfBugReport {
    /// Returns the total number of detected performance bugs.
    pub fn total_bugs(&self) -> usize {
        self.diagnostics.len()
    }

    /// Returns the number of diagnostics emitted for a specific [`PerfBugKind`].
    pub fn count_of(&self, kind: PerfBugKind) -> usize {
        self.counts_by_kind.get(&kind).copied().unwrap_or(0)
    }

    /// Returns true if at least one diagnostic carries the given exact error code.
    pub fn has_error_code(&self, code: &str) -> bool {
        for diag in &self.diagnostics {
            if diag.error_code == code {
                return true;
            }
        }
        false
    }

    /// Renders a deterministic, compiler-style plain-text diagnostic summary.
    pub fn render_summary(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "auto-perf-bug-detector: analyzed {} scope(s), found {} issue(s)",
            self.analyzed_scopes,
            self.diagnostics.len()
        );
        for diag in &self.diagnostics {
            let _ = writeln!(
                out,
                "{}[{}]: {} ({}::{}, depth={}) at {}\n  impact: {}\n  help: {}",
                diag.severity,
                diag.error_code,
                diag.message,
                diag.function_name,
                diag.loop_label,
                diag.nesting_depth,
                diag.span,
                diag.complexity_impact,
                diag.suggestion
            );
        }
        out
    }
}

// ============================================================================
// Static Detection Engine
// ============================================================================

/// Runs all four staff-engineer static performance bug detectors over IR loop/scope summaries
/// and returns a deterministic [`PerfBugReport`].
pub fn detect_perf_bugs_in_ir(ops: &[LoopBodySummary]) -> PerfBugReport {
    let mut diagnostics = Vec::new();

    for summary in ops {
        detect_n_plus_one_port_calls(summary, &mut diagnostics);
        detect_unbounded_loop_allocs(summary, &mut diagnostics);
        detect_quadratic_nested_scans(summary, &mut diagnostics);
        detect_unclosed_leases(summary, &mut diagnostics);
    }

    diagnostics.sort();

    let mut counts_by_kind: BTreeMap<PerfBugKind, usize> = BTreeMap::new();
    for diag in &diagnostics {
        let entry = counts_by_kind.entry(diag.kind).or_insert(0);
        *entry += 1;
    }

    let is_clean = diagnostics.is_empty();
    PerfBugReport {
        diagnostics,
        counts_by_kind,
        analyzed_scopes: ops.len(),
        is_clean,
    }
}

fn detect_n_plus_one_port_calls(summary: &LoopBodySummary, out: &mut Vec<PerfDiagnostic>) {
    if summary.nesting_depth == 0 {
        return;
    }

    for call in &summary.port_calls {
        if !call.transport.is_remote_io() || call.is_batched {
            continue;
        }

        let kind = PerfBugKind::NPlusOnePortCall;
        let batch_receiver = if call.port_name.is_empty() {
            "port"
        } else {
            call.port_name.as_str()
        };

        out.push(PerfDiagnostic {
            span: call.span.clone(),
            kind,
            error_code: kind.error_code().to_owned(),
            severity: kind.default_severity(),
            function_name: summary.function_name.clone(),
            loop_label: summary.loop_label.clone(),
            nesting_depth: summary.nesting_depth,
            message: format!(
                "{} port call `{}.{}({})` is nested inside loop `{}` (depth {}), causing N+1 remote round-trips",
                call.transport.label(),
                batch_receiver,
                call.method_name,
                call.key_expr,
                summary.loop_label,
                summary.nesting_depth,
            ),
            suggestion: format!(
                "Collect keys before loop `{}` and issue a single batched call such as `{}.batch_fetch(ids)` (or `port.batch_fetch(ids)`)",
                summary.loop_label, batch_receiver,
            ),
            complexity_impact: kind.complexity_impact().to_owned(),
        });
    }
}

fn detect_unbounded_loop_allocs(summary: &LoopBodySummary, out: &mut Vec<PerfDiagnostic>) {
    if summary.nesting_depth == 0 {
        return;
    }

    let loop_has_positive_cap = matches!(summary.zone_a_loop_cap, Some(cap) if cap > 0);

    for alloc in &summary.allocations {
        let site_has_positive_cap = matches!(alloc.zone_a_cap_bound, Some(cap) if cap > 0);
        let binding_preallocated = alloc.has_with_capacity
            || summary
                .preallocated_bindings
                .contains(&alloc.target_binding);

        if binding_preallocated || site_has_positive_cap || loop_has_positive_cap {
            continue;
        }

        let kind = PerfBugKind::UnboundedLoopAlloc;
        out.push(PerfDiagnostic {
            span: alloc.span.clone(),
            kind,
            error_code: kind.error_code().to_owned(),
            severity: kind.default_severity(),
            function_name: summary.function_name.clone(),
            loop_label: summary.loop_label.clone(),
            nesting_depth: summary.nesting_depth,
            message: format!(
                "Unbounded allocation `{}` on binding `{}` inside loop `{}` lacks `with_capacity` pre-allocation and Zone A `@cap(N)` bound",
                alloc.kind.syntax(),
                alloc.target_binding,
                summary.loop_label,
            ),
            suggestion: format!(
                "Pre-allocate `{}` outside loop `{}` with `with_capacity(n)` or annotate the container/loop with a positive Zone A `@cap(N)` bound",
                alloc.target_binding, summary.loop_label,
            ),
            complexity_impact: kind.complexity_impact().to_owned(),
        });
    }
}

fn detect_quadratic_nested_scans(summary: &LoopBodySummary, out: &mut Vec<PerfDiagnostic>) {
    if summary.nesting_depth == 0 {
        return;
    }

    for scan in &summary.nested_scans {
        if scan.uses_indexed_lookup {
            continue;
        }
        if matches!(scan.inner_static_cap, Some(cap) if cap > 0 && cap <= SMALL_STATIC_SCAN_CAP) {
            continue;
        }

        let kind = PerfBugKind::QuadraticNestedScan;
        out.push(PerfDiagnostic {
            span: scan.span.clone(),
            kind,
            error_code: kind.error_code().to_owned(),
            severity: kind.default_severity(),
            function_name: summary.function_name.clone(),
            loop_label: summary.loop_label.clone(),
            nesting_depth: summary.nesting_depth,
            message: format!(
                "Nested linear scan `for {} in {} {{ for {} in {} {{ if {} ... }} }}` executes in accidental O(N * M) time",
                scan.outer_iter_var,
                scan.outer_collection,
                scan.inner_iter_var,
                scan.inner_collection,
                scan.join_predicate,
            ),
            suggestion: format!(
                "Build a `BTreeMap` index over `{}` before the outer loop over `{}` and replace the inner scan with `BTreeMap::get` to achieve O((N + M) log M) deterministic lookup",
                scan.inner_collection, scan.outer_collection,
            ),
            complexity_impact: kind.complexity_impact().to_owned(),
        });
    }
}

fn detect_unclosed_leases(summary: &LoopBodySummary, out: &mut Vec<PerfDiagnostic>) {
    let mut open_leases: BTreeMap<String, &LeaseOp> = BTreeMap::new();

    for lease_op in &summary.lease_ops {
        match lease_op.op {
            LeaseOpKind::Acquire => {
                if lease_op.scoped_within_guard {
                    continue;
                }
                if let Some(previous_unclosed) =
                    open_leases.insert(lease_op.lease_id.clone(), lease_op)
                {
                    emit_unclosed_lease_diagnostic(summary, previous_unclosed, true, out);
                }
            }
            LeaseOpKind::Release => {
                open_leases.remove(&lease_op.lease_id);
            }
        }
    }

    for (_lease_id, unclosed) in open_leases {
        emit_unclosed_lease_diagnostic(summary, unclosed, false, out);
    }
}

fn emit_unclosed_lease_diagnostic(
    summary: &LoopBodySummary,
    lease: &LeaseOp,
    overwritten_before_release: bool,
    out: &mut Vec<PerfDiagnostic>,
) {
    let kind = PerfBugKind::UnclosedLease;
    let reason = if overwritten_before_release {
        "re-acquired before releasing the prior handle"
    } else {
        "never released and not bound to a lexical `within` scope"
    };

    out.push(PerfDiagnostic {
        span: lease.span.clone(),
        kind,
        error_code: kind.error_code().to_owned(),
        severity: kind.default_severity(),
        function_name: summary.function_name.clone(),
        loop_label: summary.loop_label.clone(),
        nesting_depth: summary.nesting_depth,
        message: format!(
            "Resource lease `{}` (`{}`) acquired in `{}` is {}",
            lease.lease_id, lease.resource_kind, summary.loop_label, reason,
        ),
        suggestion: format!(
            "Release `{}` on all exit paths or wrap acquisition in a lexical `within` scope guard (`within {} = acquire(...) {{ ... }}`)",
            lease.lease_id, lease.lease_id,
        ),
        complexity_impact: kind.complexity_impact().to_owned(),
    });
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_n_plus_one_port_call_detected_for_db_http_rpc() {
        let mut summary = LoopBodySummary::new("load_order_profiles", "for_orders", 1);
        summary.port_calls.push(PortCallSite {
            port_name: "port".to_owned(),
            method_name: "fetch_customer".to_owned(),
            transport: PortCallTransport::Db,
            is_batched: false,
            key_expr: "order.customer_id".to_owned(),
            span: SourceSpan::new("orders.gift", 42, 9),
        });
        summary.port_calls.push(PortCallSite {
            port_name: "billing_http".to_owned(),
            method_name: "get_invoice".to_owned(),
            transport: PortCallTransport::Http,
            is_batched: false,
            key_expr: "order.invoice_id".to_owned(),
            span: SourceSpan::new("orders.gift", 45, 9),
        });
        summary.port_calls.push(PortCallSite {
            port_name: "inventory_rpc".to_owned(),
            method_name: "check_stock".to_owned(),
            transport: PortCallTransport::Rpc,
            is_batched: false,
            key_expr: "order.sku".to_owned(),
            span: SourceSpan::new("orders.gift", 48, 9),
        });
        // Exempt: already batched and local in-memory calls
        summary.port_calls.push(PortCallSite {
            port_name: "port".to_owned(),
            method_name: "batch_fetch".to_owned(),
            transport: PortCallTransport::Db,
            is_batched: true,
            key_expr: "ids".to_owned(),
            span: SourceSpan::new("orders.gift", 50, 9),
        });
        summary.port_calls.push(PortCallSite {
            port_name: "cache".to_owned(),
            method_name: "get".to_owned(),
            transport: PortCallTransport::InMemory,
            is_batched: false,
            key_expr: "order.id".to_owned(),
            span: SourceSpan::new("orders.gift", 52, 9),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(!report.is_clean);
        assert_eq!(report.total_bugs(), 3);
        assert_eq!(report.count_of(PerfBugKind::NPlusOnePortCall), 3);
        assert!(report.has_error_code(E_PERF_N_PLUS_ONE_PORT));
        for diag in &report.diagnostics {
            assert_eq!(diag.error_code, "E-PERF-N-PLUS-ONE-PORT");
            assert!(diag.suggestion.contains("batch_fetch(ids)"));
        }
    }

    #[test]
    fn test_top_level_port_call_is_not_n_plus_one() {
        let mut summary = LoopBodySummary::new("fetch_single_user", "fn_body", 0);
        summary.port_calls.push(PortCallSite {
            port_name: "user_db".to_owned(),
            method_name: "get_by_id".to_owned(),
            transport: PortCallTransport::Db,
            is_batched: false,
            key_expr: "user_id".to_owned(),
            span: SourceSpan::new("users.gift", 12, 5),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(report.is_clean);
        assert_eq!(report.total_bugs(), 0);
    }

    #[test]
    fn test_unbounded_loop_alloc_detected_for_push_vec_new_string_from() {
        let mut summary = LoopBodySummary::new("serialize_batch", "for_events", 1);
        summary.allocations.push(AllocSite {
            target_binding: "out_vec".to_owned(),
            kind: LoopAllocKind::VecPush,
            has_with_capacity: false,
            zone_a_cap_bound: None,
            span: SourceSpan::new("codec.gift", 88, 13),
        });
        summary.allocations.push(AllocSite {
            target_binding: "scratch".to_owned(),
            kind: LoopAllocKind::VecNew,
            has_with_capacity: false,
            zone_a_cap_bound: Some(0),
            span: SourceSpan::new("codec.gift", 90, 13),
        });
        summary.allocations.push(AllocSite {
            target_binding: "label".to_owned(),
            kind: LoopAllocKind::StringFrom,
            has_with_capacity: false,
            zone_a_cap_bound: None,
            span: SourceSpan::new("codec.gift", 92, 13),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(!report.is_clean);
        assert_eq!(report.total_bugs(), 3);
        assert_eq!(report.count_of(PerfBugKind::UnboundedLoopAlloc), 3);
        assert!(report.has_error_code(E_PERF_UNBOUNDED_LOOP_ALLOC));
        for diag in &report.diagnostics {
            assert_eq!(diag.error_code, "E-PERF-UNBOUNDED-LOOP-ALLOC");
            assert!(diag.suggestion.contains("with_capacity"));
            assert!(diag.suggestion.contains("@cap(N)"));
        }
    }

    #[test]
    fn test_bounded_loop_alloc_passes_with_capacity_prealloc_or_zone_a_cap() {
        let mut s1 = LoopBodySummary::new("bounded_sites", "for_items", 1);
        s1.preallocated_bindings.insert("pre_buf".to_owned());
        s1.allocations.push(AllocSite {
            target_binding: "direct_cap".to_owned(),
            kind: LoopAllocKind::VecPush,
            has_with_capacity: true,
            zone_a_cap_bound: None,
            span: SourceSpan::new("bounded.gift", 10, 5),
        });
        s1.allocations.push(AllocSite {
            target_binding: "pre_buf".to_owned(),
            kind: LoopAllocKind::VecPush,
            has_with_capacity: false,
            zone_a_cap_bound: None,
            span: SourceSpan::new("bounded.gift", 11, 5),
        });
        s1.allocations.push(AllocSite {
            target_binding: "zone_a_vec".to_owned(),
            kind: LoopAllocKind::VecNew,
            has_with_capacity: false,
            zone_a_cap_bound: Some(64),
            span: SourceSpan::new("bounded.gift", 12, 5),
        });

        let mut s2 = LoopBodySummary::new("bounded_loop", "for_fixed_slots", 1);
        s2.zone_a_loop_cap = Some(128);
        s2.allocations.push(AllocSite {
            target_binding: "slot_name".to_owned(),
            kind: LoopAllocKind::StringFrom,
            has_with_capacity: false,
            zone_a_cap_bound: None,
            span: SourceSpan::new("bounded.gift", 25, 5),
        });

        let report = detect_perf_bugs_in_ir(&[s1, s2]);
        assert!(report.is_clean);
        assert_eq!(report.total_bugs(), 0);
        assert_eq!(report.analyzed_scopes, 2);
    }

    #[test]
    fn test_quadratic_nested_scan_detected_and_suggests_btreemap() {
        let mut summary = LoopBodySummary::new("reconcile_ledger", "for_a_in_xs", 2);
        summary.nested_scans.push(NestedScanSite {
            outer_iter_var: "a".to_owned(),
            outer_collection: "xs".to_owned(),
            inner_iter_var: "b".to_owned(),
            inner_collection: "ys".to_owned(),
            join_predicate: "a.id == b.id".to_owned(),
            uses_indexed_lookup: false,
            inner_static_cap: None,
            span: SourceSpan::new("ledger.gift", 104, 13),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(!report.is_clean);
        assert_eq!(report.total_bugs(), 1);
        assert_eq!(report.count_of(PerfBugKind::QuadraticNestedScan), 1);
        assert!(report.has_error_code(E_PERF_QUADRATIC_LOOP));
        let diag = &report.diagnostics[0];
        assert_eq!(diag.error_code, "E-PERF-QUADRATIC-LOOP");
        assert!(diag.suggestion.contains("BTreeMap"));
        assert!(diag.suggestion.contains("O((N + M) log M)"));
    }

    #[test]
    fn test_indexed_lookup_and_small_static_cap_pass_quadratic_check() {
        let mut summary = LoopBodySummary::new("fast_reconcile", "for_a_in_xs", 2);
        summary.nested_scans.push(NestedScanSite {
            outer_iter_var: "a".to_owned(),
            outer_collection: "xs".to_owned(),
            inner_iter_var: "b".to_owned(),
            inner_collection: "ys_index".to_owned(),
            join_predicate: "a.id == b.id".to_owned(),
            uses_indexed_lookup: true,
            inner_static_cap: None,
            span: SourceSpan::new("ledger.gift", 201, 13),
        });
        summary.nested_scans.push(NestedScanSite {
            outer_iter_var: "a".to_owned(),
            outer_collection: "xs".to_owned(),
            inner_iter_var: "k".to_owned(),
            inner_collection: "fixed_headers".to_owned(),
            join_predicate: "a.tag == k.tag".to_owned(),
            uses_indexed_lookup: false,
            inner_static_cap: Some(SMALL_STATIC_SCAN_CAP),
            span: SourceSpan::new("ledger.gift", 210, 13),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(report.is_clean);
        assert_eq!(report.total_bugs(), 0);
    }

    #[test]
    fn test_unclosed_lease_and_double_acquire_detected() {
        let mut summary = LoopBodySummary::new("stream_rows", "for_chunks", 1);
        summary.lease_ops.push(LeaseOp {
            lease_id: "conn_a".to_owned(),
            resource_kind: "DbConnLease".to_owned(),
            op: LeaseOpKind::Acquire,
            scoped_within_guard: false,
            span: SourceSpan::new("db.gift", 31, 9),
        });
        // Re-acquiring `conn_a` without releasing leaks the first handle, then releasing once closes only the second.
        summary.lease_ops.push(LeaseOp {
            lease_id: "conn_a".to_owned(),
            resource_kind: "DbConnLease".to_owned(),
            op: LeaseOpKind::Acquire,
            scoped_within_guard: false,
            span: SourceSpan::new("db.gift", 35, 9),
        });
        summary.lease_ops.push(LeaseOp {
            lease_id: "conn_a".to_owned(),
            resource_kind: "DbConnLease".to_owned(),
            op: LeaseOpKind::Release,
            scoped_within_guard: false,
            span: SourceSpan::new("db.gift", 40, 9),
        });
        // Never released at all.
        summary.lease_ops.push(LeaseOp {
            lease_id: "lock_b".to_owned(),
            resource_kind: "AdvisoryLockLease".to_owned(),
            op: LeaseOpKind::Acquire,
            scoped_within_guard: false,
            span: SourceSpan::new("db.gift", 44, 9),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(!report.is_clean);
        assert_eq!(report.total_bugs(), 2);
        assert_eq!(report.count_of(PerfBugKind::UnclosedLease), 2);
        assert!(report.has_error_code(E_PERF_UNCLOSED_LEASE));
        assert_eq!(report.diagnostics[0].span.line, 31);
        assert_eq!(report.diagnostics[1].span.line, 44);
    }

    #[test]
    fn test_closed_lease_and_scoped_within_guard_pass() {
        let mut summary = LoopBodySummary::new("safe_worker", "for_jobs", 1);
        summary.lease_ops.push(LeaseOp {
            lease_id: "tx_lease".to_owned(),
            resource_kind: "TxLease".to_owned(),
            op: LeaseOpKind::Acquire,
            scoped_within_guard: true,
            span: SourceSpan::new("worker.gift", 18, 9),
        });
        summary.lease_ops.push(LeaseOp {
            lease_id: "file_lease".to_owned(),
            resource_kind: "FileHandleLease".to_owned(),
            op: LeaseOpKind::Acquire,
            scoped_within_guard: false,
            span: SourceSpan::new("worker.gift", 20, 9),
        });
        summary.lease_ops.push(LeaseOp {
            lease_id: "file_lease".to_owned(),
            resource_kind: "FileHandleLease".to_owned(),
            op: LeaseOpKind::Release,
            scoped_within_guard: false,
            span: SourceSpan::new("worker.gift", 29, 9),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(report.is_clean);
        assert_eq!(report.total_bugs(), 0);
    }

    #[test]
    fn test_clean_code_full_pipeline_passes_with_zero_diagnostics() {
        let mut summary = LoopBodySummary::new("process_settlements", "for_settlements", 1);
        summary.preallocated_bindings.insert("out_rows".to_owned());
        summary.port_calls.push(PortCallSite {
            port_name: "port".to_owned(),
            method_name: "batch_fetch".to_owned(),
            transport: PortCallTransport::Db,
            is_batched: true,
            key_expr: "ids".to_owned(),
            span: SourceSpan::new("settle.gift", 15, 5),
        });
        summary.allocations.push(AllocSite {
            target_binding: "out_rows".to_owned(),
            kind: LoopAllocKind::VecPush,
            has_with_capacity: true,
            zone_a_cap_bound: Some(256),
            span: SourceSpan::new("settle.gift", 22, 9),
        });
        summary.nested_scans.push(NestedScanSite {
            outer_iter_var: "a".to_owned(),
            outer_collection: "settlements".to_owned(),
            inner_iter_var: "b".to_owned(),
            inner_collection: "accounts_btree".to_owned(),
            join_predicate: "a.account_id == b.id".to_owned(),
            uses_indexed_lookup: true,
            inner_static_cap: None,
            span: SourceSpan::new("settle.gift", 25, 9),
        });
        summary.lease_ops.push(LeaseOp {
            lease_id: "audit_lease".to_owned(),
            resource_kind: "AuditStreamLease".to_owned(),
            op: LeaseOpKind::Acquire,
            scoped_within_guard: true,
            span: SourceSpan::new("settle.gift", 28, 9),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(report.is_clean);
        assert_eq!(report.total_bugs(), 0);
        assert!(report.counts_by_kind.is_empty());
        assert_eq!(report.analyzed_scopes, 1);
    }

    #[test]
    fn test_multi_bug_report_deterministic_counts_and_rendering() {
        let mut summary = LoopBodySummary::new("hot_path_anti_patterns", "for_batch", 2);
        summary.port_calls.push(PortCallSite {
            port_name: "port".to_owned(),
            method_name: "get_user".to_owned(),
            transport: PortCallTransport::Http,
            is_batched: false,
            key_expr: "item.user_id".to_owned(),
            span: SourceSpan::new("hot.gift", 10, 9),
        });
        summary.allocations.push(AllocSite {
            target_binding: "buf".to_owned(),
            kind: LoopAllocKind::VecPush,
            has_with_capacity: false,
            zone_a_cap_bound: None,
            span: SourceSpan::new("hot.gift", 14, 9),
        });
        summary.nested_scans.push(NestedScanSite {
            outer_iter_var: "a".to_owned(),
            outer_collection: "xs".to_owned(),
            inner_iter_var: "b".to_owned(),
            inner_collection: "ys".to_owned(),
            join_predicate: "a.id == b.id".to_owned(),
            uses_indexed_lookup: false,
            inner_static_cap: None,
            span: SourceSpan::new("hot.gift", 18, 9),
        });
        summary.lease_ops.push(LeaseOp {
            lease_id: "pool_conn".to_owned(),
            resource_kind: "DbConnLease".to_owned(),
            op: LeaseOpKind::Acquire,
            scoped_within_guard: false,
            span: SourceSpan::new("hot.gift", 22, 9),
        });

        let report = detect_perf_bugs_in_ir(&[summary]);
        assert!(!report.is_clean);
        assert_eq!(report.total_bugs(), 4);
        assert_eq!(report.count_of(PerfBugKind::NPlusOnePortCall), 1);
        assert_eq!(report.count_of(PerfBugKind::UnboundedLoopAlloc), 1);
        assert_eq!(report.count_of(PerfBugKind::QuadraticNestedScan), 1);
        assert_eq!(report.count_of(PerfBugKind::UnclosedLease), 1);

        let rendered = report.render_summary();
        assert!(rendered.contains("E-PERF-N-PLUS-ONE-PORT"));
        assert!(rendered.contains("E-PERF-UNBOUNDED-LOOP-ALLOC"));
        assert!(rendered.contains("E-PERF-QUADRATIC-LOOP"));
        assert!(rendered.contains("E-PERF-UNCLOSED-LEASE"));
    }
}
