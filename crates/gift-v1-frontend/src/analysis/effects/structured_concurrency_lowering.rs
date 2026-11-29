// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 Zero-Coloring Structured Concurrency Lowering.
//!
//! Lowers Gift structured concurrency constructs (`parallel { ... }`, `race { ... }`,
//! `with Clock.timeout(dur) { ... }`, `for item in stream`) to safe, deterministic
//! Rust 2024 code with explicit 4-way recovery algebra (`Outcome4`), deterministic
//! join order, and automatic cooperative cancellation propagation.

const ERR_E_CONC_BAD_IDENT: &str = "E-CONC-BAD-IDENT";
const ERR_E_CONC_DUP_BRANCH: &str = "E-CONC-DUP-BRANCH";
const ERR_E_CONC_EMPTY_BODY: &str = "E-CONC-EMPTY-BODY";
const ERR_E_CONC_EMPTY_PARALLEL: &str = "E-CONC-EMPTY-PARALLEL";
const ERR_E_CONC_EMPTY_SOURCE: &str = "E-CONC-EMPTY-SOURCE";
const ERR_E_CONC_MIN_RACE: &str = "E-CONC-MIN-RACE";
const ERR_E_CONC_ZERO_TIMEOUT: &str = "E-CONC-ZERO-TIMEOUT";
const ERR_E_ZONE_CORE_M0: &str = "E-ZONE-CORE-M0";
const ERR_E_ZONE_UNKNOWN: &str = "E-ZONE-UNKNOWN";

use std::collections::BTreeSet;
use std::fmt::{self, Write};

/// 4-way recovery algebra for Gift v1.0 structured concurrency.
///
/// Precedence lattice for structured joins:
/// `Ok` (0) < `Fail` (1) < `Cancel` (2) < `Halt` (3).
///
/// Ordering rationale (`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` §2.1.1): `join` must never increase permissions.
/// `Cancel` covers timeouts and lost races whose branches **may have already committed external side effects**
/// (`lower_timeout` directly yields `Cancel` on timeout), so its permission set is strictly smaller than `Fail`
/// (business rejection, known state, safe to retry).
/// Ordering `Cancel` below `Fail` would yield `Fail ⊔ Cancel = Fail`, falsely claiming automatic retry is safe
/// and discarding the possibility of an already-committed timed-out branch (risking duplicate charges/orders).
///
///
///   `Ok(T)`: normal completion with a value.
///
///   `Fail(E)`: recoverable domain/typed failure.
///
///   `Cancel(String)`: cooperative structured cancellation (e.g., sibling failed,
///   race lost, or timeout elapsed).
///
///   `Halt(String)`: non-recoverable fatal fault or invariant violation; always
///   dominates `Ok`, `Cancel`, and `Fail` and cannot be caught by recovery handlers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome4<T, E> {
    Ok(T),
    Fail(E),
    Cancel(String),
    Halt(String),
}

impl<T, E> Outcome4<T, E> {
    /// Returns `true` if the outcome is `Outcome4::Ok`.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }

    /// Returns `true` if the outcome is `Outcome4::Fail`.
    #[must_use]
    pub fn is_fail(&self) -> bool {
        matches!(self, Self::Fail(_))
    }

    /// Returns `true` if the outcome is `Outcome4::Cancel`.
    #[must_use]
    pub fn is_cancel(&self) -> bool {
        matches!(self, Self::Cancel(_))
    }

    /// Returns `true` if the outcome is `Outcome4::Halt`.
    #[must_use]
    pub fn is_halt(&self) -> bool {
        matches!(self, Self::Halt(_))
    }

    /// Returns the deterministic severity rank in the 4-way join lattice:
    /// `Ok => 0`, `Fail => 1`, `Cancel => 2`, `Halt => 3`.
    ///
    /// This order must match the canonical lattice [`crate::recovery_algebra::Outcome4`]
    /// (`#[repr(u8)]` `Ok < Fail < Cancel < Halt`) **pairwise**; `recovery_algebra`'s `join`/`meet`
    /// define the supremum and infimum, while this function provides the numeric projection of the same lattice.
    ///
    /// Note: Lattice order (severity) and retry permission are two **independent** rules -- `recovery_algebra` R1
    /// specifies that only `Fail` permits automatic retry within a single call chain, whereas `Cancel`
    /// (cooperative cancellation/timeout) must be re-initiated by the caller. There is no contradiction:
    /// `Cancel` ranks higher in severity on the lattice while carrying lower retry permission.
    #[must_use]
    pub fn severity_rank(&self) -> u8 {
        match self {
            Self::Ok(_) => 0,
            Self::Fail(_) => 1,
            Self::Cancel(_) => 2,
            Self::Halt(_) => 3,
        }
    }

    /// Maps an `Outcome4<T, E>` to `Outcome4<U, E>` by transforming the `Ok` value.
    pub fn map<U, F>(self, f: F) -> Outcome4<U, E>
    where
        F: FnOnce(T) -> U,
    {
        match self {
            Self::Ok(v) => Outcome4::Ok(f(v)),
            Self::Fail(e) => Outcome4::Fail(e),
            Self::Cancel(reason) => Outcome4::Cancel(reason),
            Self::Halt(reason) => Outcome4::Halt(reason),
        }
    }

    /// Maps an `Outcome4<T, E>` to `Outcome4<T, E2>` by transforming the `Fail` error.
    pub fn map_err<E2, F>(self, f: F) -> Outcome4<T, E2>
    where
        F: FnOnce(E) -> E2,
    {
        match self {
            Self::Ok(v) => Outcome4::Ok(v),
            Self::Fail(e) => Outcome4::Fail(f(e)),
            Self::Cancel(reason) => Outcome4::Cancel(reason),
            Self::Halt(reason) => Outcome4::Halt(reason),
        }
    }

    /// Monadic bind over `Ok`; propagates `Fail`, `Cancel`, and `Halt` untouched.
    pub fn and_then<U, F>(self, f: F) -> Outcome4<U, E>
    where
        F: FnOnce(T) -> Outcome4<U, E>,
    {
        match self {
            Self::Ok(v) => f(v),
            Self::Fail(e) => Outcome4::Fail(e),
            Self::Cancel(reason) => Outcome4::Cancel(reason),
            Self::Halt(reason) => Outcome4::Halt(reason),
        }
    }

    /// Recovers from `Fail(E)` only. `Cancel` and `Halt` strictly bypass recovery.
    pub fn recover_fail<F>(self, f: F) -> Self
    where
        F: FnOnce(E) -> Self,
    {
        match self {
            Self::Fail(e) => f(e),
            other => other,
        }
    }

    /// Recovers from `Cancel(String)` only. `Halt` strictly bypasses recovery.
    pub fn recover_cancel<F>(self, f: F) -> Self
    where
        F: FnOnce(String) -> Self,
    {
        match self {
            Self::Cancel(reason) => f(reason),
            other => other,
        }
    }

    /// Joins two branch outcomes deterministically using the 4-way lattice:
    /// `Halt > Cancel > Fail > Ok`, preserving the left branch on equal severity.
    ///
    /// `Cancel` takes precedence over `Fail`: a timed-out or race-losing branch may have already
    /// committed externally, so the combined result must preserve its "unknown state, no auto-retry"
    /// obligation (see §2.1.1 permission monotonicity).
    pub fn join_pair<U>(self, other: Outcome4<U, E>) -> Outcome4<(T, U), E> {
        match (self, other) {
            (Self::Halt(r), _) | (_, Outcome4::Halt(r)) => Outcome4::Halt(r),
            (Self::Cancel(r), _) | (_, Outcome4::Cancel(r)) => Outcome4::Cancel(r),
            (Self::Fail(e), _) | (_, Outcome4::Fail(e)) => Outcome4::Fail(e),
            (Self::Ok(a), Outcome4::Ok(b)) => Outcome4::Ok((a, b)),
        }
    }

    /// Deterministically joins an ordered list of branch outcomes.
    ///
    /// - Any `Halt` wins (first in lexical order).
    /// - Else any `Cancel` wins (first in lexical order) -- timed-out branch may have committed.
    /// - Else any `Fail` wins (first in lexical order).
    /// - Else returns `Ok(values)` in exact input order.
    pub fn join_all(outcomes: Vec<Self>) -> Outcome4<Vec<T>, E> {
        let mut values = Vec::with_capacity(outcomes.len());
        let mut first_fail: Option<E> = None;
        let mut first_cancel: Option<String> = None;

        for outcome in outcomes {
            match outcome {
                Self::Halt(reason) => return Outcome4::Halt(reason),
                Self::Fail(err) => {
                    if first_fail.is_none() {
                        first_fail = Some(err);
                    }
                }
                Self::Cancel(reason) => {
                    if first_cancel.is_none() {
                        first_cancel = Some(reason);
                    }
                }
                Self::Ok(v) => values.push(v),
            }
        }

        if let Some(reason) = first_cancel {
            Outcome4::Cancel(reason)
        } else if let Some(err) = first_fail {
            Outcome4::Fail(err)
        } else {
            Outcome4::Ok(values)
        }
    }

    /// Deterministically resolves a race over ordered branch outcomes.
    ///
    /// - Any `Halt` dominates and is returned immediately (first in lexical order).
    /// - Else the first `Ok(v)` in lexical order wins.
    /// - Else the first `Cancel(r)` in lexical order is returned (timed-out branch may have committed).
    /// - Else the first `Fail(e)` is returned (or `"empty race"` if empty).
    pub fn race_all(outcomes: Vec<Self>) -> Self {
        let mut first_ok: Option<T> = None;
        let mut first_fail: Option<E> = None;
        let mut first_cancel: Option<String> = None;

        for outcome in outcomes {
            match outcome {
                Self::Halt(reason) => return Self::Halt(reason),
                Self::Ok(v) => {
                    if first_ok.is_none() {
                        first_ok = Some(v);
                    }
                }
                Self::Fail(err) => {
                    if first_fail.is_none() {
                        first_fail = Some(err);
                    }
                }
                Self::Cancel(reason) => {
                    if first_cancel.is_none() {
                        first_cancel = Some(reason);
                    }
                }
            }
        }

        if let Some(v) = first_ok {
            Self::Ok(v)
        } else if let Some(reason) = first_cancel {
            Self::Cancel(reason)
        } else if let Some(err) = first_fail {
            Self::Fail(err)
        } else {
            Self::Cancel("empty race".to_string())
        }
    }

    /// Converts the 4-way outcome into a standard `Result<T, String>`.
    pub fn into_result(self) -> Result<T, String>
    where
        E: fmt::Display,
    {
        match self {
            Self::Ok(v) => Ok(v),
            Self::Fail(e) => Err(format!("fail: {e}")),
            Self::Cancel(reason) => Err(format!("cancel: {reason}")),
            Self::Halt(reason) => Err(format!("halt: {reason}")),
        }
    }
}

impl<T: fmt::Display, E: fmt::Display> fmt::Display for Outcome4<T, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok(v) => write!(f, "Ok({v})"),
            Self::Fail(e) => write!(f, "Fail({e})"),
            Self::Cancel(r) => write!(f, "Cancel({r})"),
            Self::Halt(r) => write!(f, "Halt({r})"),
        }
    }
}

/// AST representation of Gift v1.0 Zero-Coloring Structured Concurrency blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConcurrencyBlock {
    /// `parallel { branch_a: { ... }, branch_b: { ... } }`
    Parallel { branches: Vec<(String, String)> },
    /// `race { branch_a: { ... }, branch_b: { ... } }`
    Race { branches: Vec<(String, String)> },
    /// `with Clock.timeout(duration_ms) { ... }`
    Timeout { duration_ms: u64, body: String },
    /// `for var in source { ... }`
    StreamFor {
        var: String,
        source: String,
        body: String,
    },
}

/// Validates that a `ConcurrencyBlock` is permitted in the given execution zone
/// and satisfies deterministic structural invariants.
///
///
///   Zone A (`core_m0`): rejects all unbounded or non-deterministic structured
///   concurrency constructs (`parallel`, `race`, `with Clock.timeout`, `for ... in stream`).
///
///   Zone B (`dist_m2`): allows all structurally valid concurrency blocks under
///   deterministic join order and cooperative cancellation semantics.
///
///   Any other zone: rejected.
pub fn validate_concurrency_zone(zone: &str, block: &ConcurrencyBlock) -> Result<(), String> {
    validate_block_structure(block)?;

    match zone {
        "core_m0" => {
            let kind = match block {
                ConcurrencyBlock::Parallel { .. } => "parallel",
                ConcurrencyBlock::Race { .. } => "race",
                ConcurrencyBlock::Timeout { .. } => "with Clock.timeout",
                ConcurrencyBlock::StreamFor { .. } => "for-in stream",
            };
            Err(format!(
                "{ERR_E_ZONE_CORE_M0}: structured concurrency `{kind}` is forbidden in Zone A (`core_m0`); move to Zone B (`dist_m2`)"
            ))
        }
        "dist_m2" => Ok(()),
        other => Err(format!(
            "{ERR_E_ZONE_UNKNOWN}: unsupported concurrency zone `{other}`; expected `dist_m2` (Zone B)"
        )),
    }
}

/// Lowers a Gift v1.0 `ConcurrencyBlock` into clean, zero-unsafe Rust 2024
/// structured concurrency code with deterministic join order and automatic
/// cancellation propagation.
#[must_use]
pub fn lower_concurrency_to_rust(block: &ConcurrencyBlock) -> String {
    match block {
        ConcurrencyBlock::Parallel { branches } => lower_parallel(branches),
        ConcurrencyBlock::Race { branches } => lower_race(branches),
        ConcurrencyBlock::Timeout { duration_ms, body } => lower_timeout(*duration_ms, body),
        ConcurrencyBlock::StreamFor { var, source, body } => lower_stream_for(var, source, body),
    }
}

fn validate_block_structure(block: &ConcurrencyBlock) -> Result<(), String> {
    match block {
        ConcurrencyBlock::Parallel { branches } => {
            if branches.is_empty() {
                return Err(format!(
                    "{ERR_E_CONC_EMPTY_PARALLEL}: parallel block requires at least 1 branch"
                ));
            }
            validate_branches("parallel", branches)
        }
        ConcurrencyBlock::Race { branches } => {
            if branches.len() < 2 {
                return Err(format!(
                    "{ERR_E_CONC_MIN_RACE}: race block requires at least 2 branches"
                ));
            }
            validate_branches("race", branches)
        }
        ConcurrencyBlock::Timeout { duration_ms, body } => {
            if *duration_ms == 0 {
                return Err(format!(
                    "{ERR_E_CONC_ZERO_TIMEOUT}: timeout duration_ms must be > 0"
                ));
            }
            if body.trim().is_empty() {
                return Err(format!(
                    "{ERR_E_CONC_EMPTY_BODY}: timeout body cannot be empty"
                ));
            }
            Ok(())
        }
        ConcurrencyBlock::StreamFor { var, source, body } => {
            if !is_valid_rust_ident(var) {
                return Err(format!(
                    "{ERR_E_CONC_BAD_IDENT}: stream loop variable `{var}` is not a valid Rust 2024 identifier"
                ));
            }
            if source.trim().is_empty() {
                return Err(format!(
                    "{ERR_E_CONC_EMPTY_SOURCE}: stream source expression cannot be empty"
                ));
            }
            if body.trim().is_empty() {
                return Err(format!(
                    "{ERR_E_CONC_EMPTY_BODY}: stream loop body cannot be empty"
                ));
            }
            Ok(())
        }
    }
}

fn validate_branches(kind: &str, branches: &[(String, String)]) -> Result<(), String> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (name, body) in branches {
        if !is_valid_rust_ident(name) {
            return Err(format!(
                "{ERR_E_CONC_BAD_IDENT}: {kind} branch `{name}` is not a valid Rust 2024 identifier"
            ));
        }
        if !seen.insert(name.as_str()) {
            return Err(format!(
                "{ERR_E_CONC_DUP_BRANCH}: duplicate {kind} branch name `{name}`"
            ));
        }
        if body.trim().is_empty() {
            return Err(format!(
                "{ERR_E_CONC_EMPTY_BODY}: {kind} branch `{name}` body cannot be empty"
            ));
        }
    }
    Ok(())
}

fn is_valid_rust_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !is_reserved_rust_2024_keyword(name)
}

fn is_reserved_rust_2024_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "gen"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
    )
}

fn sanitize_ident(raw: &str) -> String {
    let mut sanitized = String::with_capacity(raw.len() + 2);
    for (idx, ch) in raw.chars().enumerate() {
        if idx == 0 && !(ch.is_ascii_alphabetic() || ch == '_') {
            sanitized.push_str("b_");
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            sanitized.push(ch);
        } else {
            sanitized.push('_');
        }
    }
    if sanitized.is_empty() {
        sanitized.push_str("branch");
    }
    if is_reserved_rust_2024_keyword(&sanitized) {
        sanitized.push_str("_v");
    }
    sanitized
}

fn lower_parallel(branches: &[(String, String)]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(
        out,
        "    let cancel_token = ::std::sync::atomic::AtomicBool::new(false);"
    );
    let _ = writeln!(out, "    ::std::thread::scope(|scope| {{");

    for (idx, (name, body)) in branches.iter().enumerate() {
        let safe_name = sanitize_ident(name);
        let _ = writeln!(
            out,
            "        let handle_{idx}_{safe_name} = scope.spawn(|| {{"
        );
        let _ = writeln!(
            out,
            "            if cancel_token.load(::std::sync::atomic::Ordering::Acquire) {{"
        );
        let _ = writeln!(
            out,
            "                return Outcome4::Cancel(\"cancelled before start: {safe_name}\".to_string());"
        );
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            let branch_outcome = {{");
        for line in body.lines() {
            let _ = writeln!(out, "                {line}");
        }
        let _ = writeln!(out, "            }};");
        let _ = writeln!(out, "            if !branch_outcome.is_ok() {{");
        let _ = writeln!(
            out,
            "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
        );
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            branch_outcome");
        let _ = writeln!(out, "        }});");
    }

    let _ = writeln!(
        out,
        "        // Deterministic join in declared lexical order"
    );
    let _ = writeln!(
        out,
        "        let mut joined_outcomes = Vec::with_capacity({});",
        branches.len()
    );
    for (idx, (name, _)) in branches.iter().enumerate() {
        let safe_name = sanitize_ident(name);
        let _ = writeln!(
            out,
            "        let res_{idx}_{safe_name} = match handle_{idx}_{safe_name}.join() {{"
        );
        let _ = writeln!(out, "            Ok(outcome) => outcome,");
        let _ = writeln!(out, "            Err(_) => {{");
        let _ = writeln!(
            out,
            "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
        );
        let _ = writeln!(
            out,
            "                Outcome4::Halt(\"parallel branch panicked: {safe_name}\".to_string())"
        );
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }};");
        let _ = writeln!(out, "        joined_outcomes.push(res_{idx}_{safe_name});");
    }

    let _ = writeln!(out, "        Outcome4::join_all(joined_outcomes)");
    let _ = writeln!(out, "    }})");
    let _ = writeln!(out, "}}");
    out
}

fn lower_race(branches: &[(String, String)]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(
        out,
        "    let cancel_token = ::std::sync::atomic::AtomicBool::new(false);"
    );
    let _ = writeln!(
        out,
        "    let winner_claimed = ::std::sync::atomic::AtomicBool::new(false);"
    );
    let _ = writeln!(out, "    ::std::thread::scope(|scope| {{");

    for (idx, (name, body)) in branches.iter().enumerate() {
        let safe_name = sanitize_ident(name);
        let _ = writeln!(
            out,
            "        let handle_{idx}_{safe_name} = scope.spawn(|| {{"
        );
        let _ = writeln!(
            out,
            "            if cancel_token.load(::std::sync::atomic::Ordering::Acquire) {{"
        );
        let _ = writeln!(
            out,
            "                return Outcome4::Cancel(\"race already resolved: {safe_name}\".to_string());"
        );
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            let branch_outcome = {{");
        for line in body.lines() {
            let _ = writeln!(out, "                {line}");
        }
        let _ = writeln!(out, "            }};");
        let _ = writeln!(
            out,
            "            if branch_outcome.is_ok() || branch_outcome.is_halt() {{"
        );
        let _ = writeln!(
            out,
            "                let _ = winner_claimed.compare_exchange(false, true, ::std::sync::atomic::Ordering::AcqRel, ::std::sync::atomic::Ordering::Acquire);"
        );
        let _ = writeln!(
            out,
            "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
        );
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            branch_outcome");
        let _ = writeln!(out, "        }});");
    }

    let _ = writeln!(
        out,
        "        // Deterministic join of all branches before scope exit (zero leaked tasks)"
    );
    let _ = writeln!(
        out,
        "        let mut race_outcomes = Vec::with_capacity({});",
        branches.len()
    );
    for (idx, (name, _)) in branches.iter().enumerate() {
        let safe_name = sanitize_ident(name);
        let _ = writeln!(
            out,
            "        let res_{idx}_{safe_name} = match handle_{idx}_{safe_name}.join() {{"
        );
        let _ = writeln!(out, "            Ok(outcome) => outcome,");
        let _ = writeln!(out, "            Err(_) => {{");
        let _ = writeln!(
            out,
            "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
        );
        let _ = writeln!(
            out,
            "                Outcome4::Halt(\"race branch panicked: {safe_name}\".to_string())"
        );
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }};");
        let _ = writeln!(out, "        race_outcomes.push(res_{idx}_{safe_name});");
    }

    let _ = writeln!(out, "        Outcome4::race_all(race_outcomes)");
    let _ = writeln!(out, "    }})");
    let _ = writeln!(out, "}}");
    out
}

fn lower_timeout(duration_ms: u64, body: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(
        out,
        "    let deadline = ::std::time::Instant::now() + ::std::time::Duration::from_millis({duration_ms});"
    );
    let _ = writeln!(
        out,
        "    let cancel_token = ::std::sync::atomic::AtomicBool::new(false);"
    );
    let _ = writeln!(out, "    ::std::thread::scope(|scope| {{");
    let _ = writeln!(out, "        let body_handle = scope.spawn(|| {{");
    let _ = writeln!(
        out,
        "            if ::std::time::Instant::now() >= deadline || cancel_token.load(::std::sync::atomic::Ordering::Acquire) {{"
    );
    let _ = writeln!(
        out,
        "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
    );
    let _ = writeln!(
        out,
        "                return Outcome4::Cancel(\"timeout after {duration_ms}ms\".to_string());"
    );
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "            let body_outcome = {{");
    for line in body.lines() {
        let _ = writeln!(out, "                {line}");
    }
    let _ = writeln!(out, "            }};");
    let _ = writeln!(
        out,
        "            if ::std::time::Instant::now() >= deadline && !body_outcome.is_halt() {{"
    );
    let _ = writeln!(
        out,
        "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
    );
    let _ = writeln!(
        out,
        "                return Outcome4::Cancel(\"timeout after {duration_ms}ms\".to_string());"
    );
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "            body_outcome");
    let _ = writeln!(out, "        }});");
    let _ = writeln!(out, "        match body_handle.join() {{");
    let _ = writeln!(out, "            Ok(outcome) => outcome,");
    let _ = writeln!(out, "            Err(_) => {{");
    let _ = writeln!(
        out,
        "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
    );
    let _ = writeln!(
        out,
        "                Outcome4::Halt(\"timeout body panicked\".to_string())"
    );
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }})");
    let _ = writeln!(out, "}}");
    out
}

fn lower_stream_for(var: &str, source: &str, body: &str) -> String {
    let safe_var = sanitize_ident(var);
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(
        out,
        "    let cancel_token = ::std::sync::atomic::AtomicBool::new(false);"
    );
    let _ = writeln!(
        out,
        "    let mut stream_outcome: Outcome4<(), String> = Outcome4::Ok(());"
    );
    let _ = writeln!(out, "    for {safe_var} in ({source}).into_iter() {{");
    let _ = writeln!(
        out,
        "        if cancel_token.load(::std::sync::atomic::Ordering::Acquire) {{"
    );
    let _ = writeln!(
        out,
        "            stream_outcome = Outcome4::Cancel(\"stream cancelled\".to_string());"
    );
    let _ = writeln!(out, "            break;");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        let step_outcome = {{");
    for line in body.lines() {
        let _ = writeln!(out, "            {line}");
    }
    let _ = writeln!(out, "        }};");
    let _ = writeln!(out, "        match step_outcome {{");
    let _ = writeln!(out, "            Outcome4::Ok(()) => {{}}");
    let _ = writeln!(out, "            Outcome4::Fail(err) => {{");
    let _ = writeln!(
        out,
        "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
    );
    let _ = writeln!(out, "                stream_outcome = Outcome4::Fail(err);");
    let _ = writeln!(out, "                break;");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "            Outcome4::Cancel(reason) => {{");
    let _ = writeln!(
        out,
        "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
    );
    let _ = writeln!(
        out,
        "                stream_outcome = Outcome4::Cancel(reason);"
    );
    let _ = writeln!(out, "                break;");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "            Outcome4::Halt(reason) => {{");
    let _ = writeln!(
        out,
        "                cancel_token.store(true, ::std::sync::atomic::Ordering::Release);"
    );
    let _ = writeln!(
        out,
        "                stream_outcome = Outcome4::Halt(reason);"
    );
    let _ = writeln!(out, "                break;");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    stream_outcome");
    let _ = writeln!(out, "}}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome4_predicates_and_severity_rank() {
        let ok: Outcome4<i32, &str> = Outcome4::Ok(42);
        let cancel: Outcome4<i32, &str> = Outcome4::Cancel("timeout".to_string());
        let fail: Outcome4<i32, &str> = Outcome4::Fail("bad_input");
        let halt: Outcome4<i32, &str> = Outcome4::Halt("invariant".to_string());

        assert!(ok.is_ok() && !ok.is_fail() && !ok.is_cancel() && !ok.is_halt());
        assert!(cancel.is_cancel() && !cancel.is_ok());
        assert!(fail.is_fail() && !fail.is_ok());
        assert!(halt.is_halt() && !halt.is_ok());

        assert!(ok.severity_rank() < fail.severity_rank());
        assert!(fail.severity_rank() < cancel.severity_rank());
        assert!(cancel.severity_rank() < halt.severity_rank());
    }

    #[test]
    fn outcome4_combinators_and_recovery_algebra() {
        let mapped = Outcome4::<i32, &str>::Ok(10)
            .map(|v| v * 2)
            .and_then(|v| Outcome4::Ok(v + 5));
        assert_eq!(mapped, Outcome4::Ok(25));

        let recovered_fail =
            Outcome4::<i32, &str>::Fail("transient").recover_fail(|_| Outcome4::Ok(99));
        assert_eq!(recovered_fail, Outcome4::Ok(99));

        // Cancel must bypass recover_fail.
        let cancel_bypass = Outcome4::<i32, &str>::Cancel("parent stopped".to_string())
            .recover_fail(|_| Outcome4::Ok(0));
        assert_eq!(
            cancel_bypass,
            Outcome4::Cancel("parent stopped".to_string())
        );

        // Halt must bypass both recover_fail and recover_cancel.
        let halt_bypass = Outcome4::<i32, &str>::Halt("fatal fault".to_string())
            .recover_fail(|_| Outcome4::Ok(1))
            .recover_cancel(|_| Outcome4::Ok(2));
        assert_eq!(halt_bypass, Outcome4::Halt("fatal fault".to_string()));

        // Cancel can be recovered explicitly by recover_cancel.
        let recovered_cancel = Outcome4::<i32, &str>::Cancel("timeout".to_string())
            .recover_cancel(|_| Outcome4::Ok(7));
        assert_eq!(recovered_cancel, Outcome4::Ok(7));

        let err_mapped = Outcome4::<i32, &str>::Fail("e1").map_err(|e| format!("wrapped:{e}"));
        assert_eq!(err_mapped, Outcome4::Fail("wrapped:e1".to_string()));
    }

    #[test]
    fn outcome4_join_pair_and_join_all_precedence() {
        assert_eq!(
            Outcome4::<i32, &str>::Ok(1).join_pair(Outcome4::Ok("a")),
            Outcome4::Ok((1, "a"))
        );
        // Safety rank: a timed-out/race-losing Cancel branch may have committed externally and must dominate business rejection Fail.
        assert_eq!(
            Outcome4::<i32, &str>::Cancel("c1".to_string())
                .join_pair(Outcome4::<i32, &str>::Fail("f1")),
            Outcome4::Cancel("c1".to_string())
        );
        assert_eq!(
            Outcome4::<i32, &str>::Fail("f1")
                .join_pair(Outcome4::<i32, &str>::Cancel("c1".to_string())),
            Outcome4::Cancel("c1".to_string())
        );
        assert_eq!(
            Outcome4::<i32, &str>::Fail("f1")
                .join_pair(Outcome4::<i32, &str>::Halt("h1".to_string())),
            Outcome4::Halt("h1".to_string())
        );

        let all_ok = Outcome4::join_all(vec![
            Outcome4::<i32, &str>::Ok(10),
            Outcome4::Ok(20),
            Outcome4::Ok(30),
        ]);
        assert_eq!(all_ok, Outcome4::Ok(vec![10, 20, 30]));

        // The same safety rank must hold for join_all: Cancel dominates Fail.
        let cancel_beats_fail = Outcome4::join_all(vec![
            Outcome4::<i32, &str>::Ok(10),
            Outcome4::Cancel("sibling timed out".to_string()),
            Outcome4::Fail("root cause"),
        ]);
        assert_eq!(
            cancel_beats_fail,
            Outcome4::Cancel("sibling timed out".to_string())
        );

        let halt_beats_all = Outcome4::join_all(vec![
            Outcome4::<i32, &str>::Fail("root cause"),
            Outcome4::Halt("panic".to_string()),
            Outcome4::Cancel("c".to_string()),
        ]);
        assert_eq!(halt_beats_all, Outcome4::Halt("panic".to_string()));
    }

    #[test]
    fn outcome4_race_all_resolution() {
        let winner = Outcome4::race_all(vec![
            Outcome4::<&str, &str>::Cancel("lost".to_string()),
            Outcome4::Ok("first_ok"),
            Outcome4::Ok("second_ok"),
        ]);
        assert_eq!(winner, Outcome4::Ok("first_ok"));

        let halt_dominates_ok = Outcome4::race_all(vec![
            Outcome4::<&str, &str>::Ok("first_ok"),
            Outcome4::Halt("fatal".to_string()),
        ]);
        assert_eq!(halt_dominates_ok, Outcome4::Halt("fatal".to_string()));

        let timeout_dominates_failures = Outcome4::race_all(vec![
            Outcome4::<&str, &str>::Cancel("c".to_string()),
            Outcome4::Fail("e1"),
            Outcome4::Fail("e2"),
        ]);
        assert_eq!(
            timeout_dominates_failures,
            Outcome4::Cancel("c".to_string())
        );

        let all_failed = Outcome4::race_all(vec![
            Outcome4::<&str, &str>::Fail("e1"),
            Outcome4::Fail("e2"),
        ]);
        assert_eq!(all_failed, Outcome4::Fail("e1"));

        let empty = Outcome4::race_all(Vec::<Outcome4<i32, &str>>::new());
        assert_eq!(empty, Outcome4::Cancel("empty race".to_string()));
    }

    #[test]
    fn outcome4_display_and_into_result() {
        assert_eq!(format!("{}", Outcome4::<i32, &str>::Ok(3)), "Ok(3)");
        assert_eq!(format!("{}", Outcome4::<i32, &str>::Fail("x")), "Fail(x)");
        assert_eq!(
            format!("{}", Outcome4::<i32, &str>::Cancel("c".to_string())),
            "Cancel(c)"
        );
        assert_eq!(
            format!("{}", Outcome4::<i32, &str>::Halt("h".to_string())),
            "Halt(h)"
        );

        assert_eq!(Outcome4::<i32, &str>::Ok(5).into_result(), Ok(5));
        assert_eq!(
            Outcome4::<i32, &str>::Fail("bad").into_result(),
            Err("fail: bad".to_string())
        );
        assert_eq!(
            Outcome4::<i32, &str>::Cancel("stop".to_string()).into_result(),
            Err("cancel: stop".to_string())
        );
        assert_eq!(
            Outcome4::<i32, &str>::Halt("boom".to_string()).into_result(),
            Err("halt: boom".to_string())
        );
    }

    #[test]
    fn zone_validation_rejects_core_m0_and_allows_dist_m2() {
        let par = ConcurrencyBlock::Parallel {
            branches: vec![
                ("fetch_ledger".to_string(), "Outcome4::Ok(1)".to_string()),
                ("fetch_quotes".to_string(), "Outcome4::Ok(2)".to_string()),
            ],
        };
        let race = ConcurrencyBlock::Race {
            branches: vec![
                ("primary".to_string(), "Outcome4::Ok(1)".to_string()),
                ("replica".to_string(), "Outcome4::Ok(2)".to_string()),
            ],
        };
        let timeout = ConcurrencyBlock::Timeout {
            duration_ms: 250,
            body: "Outcome4::Ok(42)".to_string(),
        };
        let stream = ConcurrencyBlock::StreamFor {
            var: "item".to_string(),
            source: "events".to_string(),
            body: "Outcome4::Ok(())".to_string(),
        };

        for block in [&par, &race, &timeout, &stream] {
            let err = validate_concurrency_zone("core_m0", block).unwrap_err();
            assert!(err.contains(ERR_E_ZONE_CORE_M0), "unexpected error: {err}");
            assert!(validate_concurrency_zone("dist_m2", block).is_ok());
            let unknown_err = validate_concurrency_zone("zone_c", block).unwrap_err();
            assert!(unknown_err.contains(ERR_E_ZONE_UNKNOWN));
        }
    }

    #[test]
    fn zone_validation_rejects_malformed_blocks_even_in_dist_m2() {
        let empty_par = ConcurrencyBlock::Parallel { branches: vec![] };
        assert!(validate_concurrency_zone("dist_m2", &empty_par).is_err());

        let dup_par = ConcurrencyBlock::Parallel {
            branches: vec![
                ("dup".to_string(), "Outcome4::Ok(1)".to_string()),
                ("dup".to_string(), "Outcome4::Ok(2)".to_string()),
            ],
        };
        assert!(
            validate_concurrency_zone("dist_m2", &dup_par)
                .unwrap_err()
                .contains(ERR_E_CONC_DUP_BRANCH)
        );

        let single_race = ConcurrencyBlock::Race {
            branches: vec![("only_one".to_string(), "Outcome4::Ok(1)".to_string())],
        };
        assert!(
            validate_concurrency_zone("dist_m2", &single_race)
                .unwrap_err()
                .contains(ERR_E_CONC_MIN_RACE)
        );

        let zero_timeout = ConcurrencyBlock::Timeout {
            duration_ms: 0,
            body: "Outcome4::Ok(1)".to_string(),
        };
        assert!(
            validate_concurrency_zone("dist_m2", &zero_timeout)
                .unwrap_err()
                .contains(ERR_E_CONC_ZERO_TIMEOUT)
        );

        let reserved_var = ConcurrencyBlock::StreamFor {
            var: "gen".to_string(),
            source: "items".to_string(),
            body: "Outcome4::Ok(())".to_string(),
        };
        assert!(
            validate_concurrency_zone("dist_m2", &reserved_var)
                .unwrap_err()
                .contains(ERR_E_CONC_BAD_IDENT)
        );
    }

    #[test]
    fn lower_parallel_emits_deterministic_zero_unsafe_rust() {
        let block = ConcurrencyBlock::Parallel {
            branches: vec![
                ("alpha".to_string(), "Outcome4::Ok(10)".to_string()),
                ("beta".to_string(), "Outcome4::Ok(20)".to_string()),
            ],
        };

        let code = lower_concurrency_to_rust(&block);
        assert!(code.contains("::std::thread::scope"));
        assert!(code.contains("cancel_token"));
        assert!(code.contains("Outcome4::join_all(joined_outcomes)"));
        assert!(!code.contains("unsafe"));
        assert!(!code.contains("HashMap"));
        assert!(!code.contains("HashSet"));

        let pos_alpha = code.find("handle_0_alpha.join()").expect("alpha join");
        let pos_beta = code.find("handle_1_beta.join()").expect("beta join");
        assert!(
            pos_alpha < pos_beta,
            "joins must follow declared lexical order"
        );

        // Determinism check.
        assert_eq!(code, lower_concurrency_to_rust(&block));
    }

    #[test]
    fn lower_race_emits_cancellation_and_deterministic_join() {
        let block = ConcurrencyBlock::Race {
            branches: vec![
                ("fast".to_string(), "Outcome4::Ok(1)".to_string()),
                ("backup".to_string(), "Outcome4::Ok(2)".to_string()),
            ],
        };

        let code = lower_concurrency_to_rust(&block);
        assert!(code.contains("::std::thread::scope"));
        assert!(code.contains("winner_claimed"));
        assert!(code.contains("cancel_token.store(true"));
        assert!(code.contains("Outcome4::race_all(race_outcomes)"));
        assert!(!code.contains("unsafe"));

        let pos_fast = code.find("handle_0_fast.join()").expect("fast join");
        let pos_backup = code.find("handle_1_backup.join()").expect("backup join");
        assert!(pos_fast < pos_backup);
    }

    #[test]
    fn lower_timeout_emits_deadline_and_halt_preservation() {
        let block = ConcurrencyBlock::Timeout {
            duration_ms: 500,
            body: "Outcome4::Ok(77)".to_string(),
        };

        let code = lower_concurrency_to_rust(&block);
        assert!(code.contains("Duration::from_millis(500)"));
        assert!(code.contains("Instant::now() >= deadline"));
        assert!(code.contains("!body_outcome.is_halt()"));
        assert!(code.contains("Outcome4::Cancel(\"timeout after 500ms\""));
        assert!(!code.contains("unsafe"));
    }

    #[test]
    fn lower_stream_for_emits_cancellation_loop_and_sanitizes_reserved_ident() {
        let block = ConcurrencyBlock::StreamFor {
            var: "gen".to_string(),
            source: "ledger_stream".to_string(),
            body: "Outcome4::Ok(())".to_string(),
        };

        let code = lower_concurrency_to_rust(&block);
        assert!(code.contains("for gen_v in (ledger_stream).into_iter()"));
        assert!(code.contains("cancel_token.load"));
        assert!(code.contains("Outcome4::Fail(err)"));
        assert!(code.contains("Outcome4::Cancel(reason)"));
        assert!(code.contains("Outcome4::Halt(reason)"));
        assert!(!code.contains("unsafe"));
    }
}
