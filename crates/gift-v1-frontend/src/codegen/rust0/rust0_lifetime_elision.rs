// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-LIFETIME-AUTO-ELISION)

//! Wave Apex Track 2: Automatic Rust-0 Lifetime Elision, Disjoint Split-Borrow & 5-Trap Eliminator.
//!
//! Eliminates all explicit lifetime syntax (`'a`) from `.gift` source while emitting
//! borrow-checker-clean Rust 2024 code that resolves all 5 real Rust lifetime traps:
//!
//!
//!   **Multi-Input Borrowed Return Provenance Inference** ([`infer_fn_lifetimes`]):
//!    Applies Rust's 3 elision rules to emit zero explicit lifetimes whenever elision
//!    suffices, and synthesizes minimal `'a` / `'b` parameters and `'b: 'a` outlives
//!    bounds when multiple borrowed inputs or non-`self` method parameters feed a
//!    borrowed return value.
//!
//!   **Two-Phase `&mut self` + `self.field` ANF Hoisting** ([`hoist_two_phase_self_borrows`]):
//!    Rewrites simultaneous mutable-receiver and field-read calls such as
//!    `self.apply(self.balance)` into `let __gift_arg0 = self.balance; self.apply(__gift_arg0);`
//!    eliminating `E0502` / `E0499` borrow conflicts.
//!
//!   **Disjoint-Field Struct Split-Borrow Lowering** ([`plan_disjoint_split_borrow`]):
//!    Lowers disjoint read/mutable field accesses into `let Self { f1, f2, .. } = self;`
//!    while deterministically rejecting overlapping read/mut field conflicts.
//!
//!   **Self-Referential Struct Guard** ([`check_no_self_referential_borrow`]):
//!    Rejects stored references borrowing sibling fields or `Self`, recommending
//!    `ArenaIdx<T>` or `BoundedStr<N>`.
//!
//!   **`PersistedCps` / Async Yield `'static` Boundary Gate** ([`verify_cps_yield_static_boundary`]):
//!    Rejects any non-`'static` reference (`&'a T`, `&T`) or mutable reference (`&mut T`)
//!    live across a CPS yield point (`E-LIFE-CPS-NON-STATIC`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Diagnostic code emitted when disjoint split-borrow lowering encounters an empty struct name.
pub const ERR_SPLIT_EMPTY_STRUCT: &str = "E-LIFE-SPLIT-EMPTY-STRUCT";
/// Diagnostic code emitted when disjoint split-borrow lowering has no fields to bind.
pub const ERR_SPLIT_NO_FIELDS: &str = "E-LIFE-SPLIT-NO-FIELDS";
/// Diagnostic code emitted when a field identifier is invalid.
pub const ERR_SPLIT_INVALID_FIELD: &str = "E-LIFE-SPLIT-INVALID-FIELD";
/// Diagnostic code emitted when read and mutable field sets overlap.
pub const ERR_SPLIT_OVERLAP: &str = "E-LIFE-SPLIT-OVERLAP";
/// Diagnostic code emitted when a struct stores a self-referential borrow.
pub const ERR_SELF_REF_STRUCT: &str = "E-LIFE-SELF-REF-STRUCT";
/// Diagnostic code emitted when a non-`'static` or mutable borrow crosses a CPS yield point.
pub const ERR_CPS_NON_STATIC: &str = "E-LIFE-CPS-NON-STATIC";

// ============================================================================
// 1. Multi-Input Borrowed Return Provenance Inference
// ============================================================================

/// Ownership or borrow mode of a function parameter or return type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BorrowKind {
    /// Value is owned (no borrowed reference).
    Owned,
    /// Shared immutable borrow (`&T`).
    Shared,
    /// Exclusive mutable borrow (`&mut T`).
    Mutable,
}

impl BorrowKind {
    /// Returns `true` when this mode represents a borrowed reference (`Shared` or `Mutable`).
    #[must_use]
    pub const fn is_borrowed(self) -> bool {
        !matches!(self, Self::Owned)
    }
}

/// Function parameter descriptor for lifetime elision and provenance inference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BorrowParam {
    /// Parameter identifier (e.g., `"self"`, `"lhs"`, `"account"`).
    pub name: String,
    /// Unannotated Rust type string (e.g., `"&str"`, `"&mut Account"`, `"i64"`, `"&self"`).
    pub ty: String,
    /// Borrow mode of this parameter.
    pub kind: BorrowKind,
    /// Whether this parameter is a method receiver (`self`, `&self`, or `&mut self`).
    pub is_self_receiver: bool,
}

impl BorrowParam {
    /// Creates an owned parameter.
    #[must_use]
    pub fn owned(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: ty.into(),
            kind: BorrowKind::Owned,
            is_self_receiver: false,
        }
    }

    /// Creates a shared-borrow parameter.
    #[must_use]
    pub fn shared(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: ty.into(),
            kind: BorrowKind::Shared,
            is_self_receiver: false,
        }
    }

    /// Creates a mutable-borrow parameter.
    #[must_use]
    pub fn mutable(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: ty.into(),
            kind: BorrowKind::Mutable,
            is_self_receiver: false,
        }
    }

    /// Creates a `&self` method receiver parameter.
    #[must_use]
    pub fn self_shared() -> Self {
        Self {
            name: String::from("self"),
            ty: String::from("&self"),
            kind: BorrowKind::Shared,
            is_self_receiver: true,
        }
    }

    /// Creates a `&mut self` method receiver parameter.
    #[must_use]
    pub fn self_mut() -> Self {
        Self {
            name: String::from("self"),
            ty: String::from("&mut self"),
            kind: BorrowKind::Mutable,
            is_self_receiver: true,
        }
    }
}

/// Unannotated function signature plus dataflow provenance for borrowed returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnBorrowSig {
    /// Function or method identifier.
    pub fn_name: String,
    /// Ordered parameter list.
    pub params: Vec<BorrowParam>,
    /// Optional return type string (`None` denotes unit `()`).
    pub return_ty: Option<String>,
    /// Borrow mode of the return type.
    pub return_borrow_kind: BorrowKind,
    /// Names of input parameters whose borrows may flow into the returned borrow.
    pub return_provenance: BTreeSet<String>,
}

/// Which Rust lifetime elision or explicit annotation rule was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ElisionRuleApplied {
    /// Return type is unit or owned; zero explicit lifetimes required.
    NoBorrowedReturn,
    /// Rust Elision Rule 2: exactly one borrowed input parameter automatically binds output.
    Rule2SingleInputBorrow,
    /// Rust Elision Rule 3: `&self` or `&mut self` receiver automatically binds output.
    Rule3SelfReceiverBorrow,
    /// Multiple borrowed inputs feed the return with a unified `'a` lifetime.
    ExplicitMultiInputUnified,
    /// Mixed mutable/shared provenance requires distinct `'a` and `'b` with `'b: 'a`.
    ExplicitOutlivesBound,
    /// Method has `&self`/`&mut self`, but return flows from a non-`self` parameter.
    ExplicitNonSelfMethodReturn,
}

/// Lifetime-inferred Rust function signature emitted by [`infer_fn_lifetimes`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifetimeAnnotatedSig {
    /// Function or method identifier.
    pub fn_name: String,
    /// Minimal explicit lifetime parameters emitted (empty when elided).
    pub lifetime_params: Vec<String>,
    /// Explicit lifetime outlives predicates (e.g., `["'b: 'a"]`).
    pub lifetime_bounds: Vec<String>,
    /// Rendered parameter declarations with minimal explicit lifetimes.
    pub annotated_params: Vec<String>,
    /// Rendered return type with explicit lifetime when required.
    pub annotated_return_ty: Option<String>,
    /// `true` when Rust's 3 elision rules suffice and zero `'a` annotations are emitted.
    pub elided: bool,
    /// Exact elision or explicit lifetime rule selected.
    pub rule_applied: ElisionRuleApplied,
    /// Complete rendered Rust function header (`fn name<...>(...) -> ...`).
    pub rendered_signature: String,
}

/// Infers minimal Rust lifetime annotations for a function signature from borrow provenance.
///
/// Follows Rust's 3 lifetime elision rules so zero explicit `'a` annotations are emitted
/// whenever elision suffices:
///
///   Owned / unit return -> elided.
///
///   Exactly one borrowed input parameter -> elided (Rule 2).
///
///   Method with `&self` / `&mut self` whose return provenance is exclusively `self` -> elided (Rule 3).
///
///   Multi-input borrowed return with uniform borrow kind -> unified `<'a>`.
///
///   Multi-input borrowed return mixing `&mut` and `&` provenance -> `<'a, 'b>` with `where 'b: 'a`.
///
///   Method with `&self` / `&mut self` returning a borrow from a non-`self` parameter -> explicit `<'a>`.
#[must_use]
pub fn infer_fn_lifetimes(sig: &FnBorrowSig) -> LifetimeAnnotatedSig {
    let return_needs_lifetime = match (&sig.return_ty, sig.return_borrow_kind) {
        (None, _) => false,
        (Some(ret_ty), kind) => {
            if is_explicitly_static_ref(ret_ty) {
                false
            } else {
                kind.is_borrowed() || contains_elided_reference(ret_ty)
            }
        }
    };

    if !return_needs_lifetime {
        return build_elided_sig(sig, ElisionRuleApplied::NoBorrowedReturn);
    }

    let mut borrowed_indices: Vec<usize> = Vec::new();
    let mut self_borrowed_idx: Option<usize> = None;
    for (idx, param) in sig.params.iter().enumerate() {
        let is_borrowed_param = param.kind.is_borrowed() || contains_elided_reference(&param.ty);
        if is_borrowed_param {
            borrowed_indices.push(idx);
            if param.is_self_receiver {
                self_borrowed_idx = Some(idx);
            }
        }
    }

    // Rule 2: Exactly one borrowed input parameter -> Rust elides output lifetime automatically.
    if borrowed_indices.len() == 1 {
        return build_elided_sig(sig, ElisionRuleApplied::Rule2SingleInputBorrow);
    }

    // Resolve effective provenance set among borrowed inputs.
    let mut provenance_indices: Vec<usize> = Vec::new();
    for &idx in &borrowed_indices {
        if sig.return_provenance.contains(&sig.params[idx].name) {
            provenance_indices.push(idx);
        }
    }

    // Rule 3: Method with `&self` / `&mut self` when return provenance is strictly `self` (or unspecified).
    if let Some(self_idx) = self_borrowed_idx {
        let only_self = provenance_indices.is_empty()
            || (provenance_indices.len() == 1 && provenance_indices[0] == self_idx);
        if only_self {
            return build_elided_sig(sig, ElisionRuleApplied::Rule3SelfReceiverBorrow);
        }
    }

    // If no provenance was explicitly provided for a multi-input free function, conservatively
    // tie all borrowed inputs to `'a`.
    if provenance_indices.is_empty() {
        provenance_indices = borrowed_indices;
    }

    // Check if provenance mixes mutable and shared borrows (e.g., `&mut` primary + `&` fallback).
    let mut has_mut_prov = false;
    let mut has_shared_prov = false;
    for &idx in &provenance_indices {
        match sig.params[idx].kind {
            BorrowKind::Mutable => has_mut_prov = true,
            BorrowKind::Shared => has_shared_prov = true,
            BorrowKind::Owned => {
                if contains_mut_reference(&sig.params[idx].ty) {
                    has_mut_prov = true;
                } else {
                    has_shared_prov = true;
                }
            }
        }
    }

    let self_in_provenance = match self_borrowed_idx {
        Some(self_idx) => provenance_indices.contains(&self_idx),
        None => false,
    };

    let mut param_lifetimes: BTreeMap<usize, &'static str> = BTreeMap::new();
    let mut lifetime_params: Vec<String> = Vec::new();
    let mut lifetime_bounds: Vec<String> = Vec::new();

    let rule_applied: ElisionRuleApplied =
        if has_mut_prov && has_shared_prov && provenance_indices.len() >= 2 {
            lifetime_params.push(String::from("'a"));
            lifetime_params.push(String::from("'b"));
            lifetime_bounds.push(String::from("'b: 'a"));
            for &idx in &provenance_indices {
                let is_mut = sig.params[idx].kind == BorrowKind::Mutable
                    || contains_mut_reference(&sig.params[idx].ty);
                if is_mut {
                    param_lifetimes.insert(idx, "'a");
                } else {
                    param_lifetimes.insert(idx, "'b");
                }
            }
            ElisionRuleApplied::ExplicitOutlivesBound
        } else {
            lifetime_params.push(String::from("'a"));
            for &idx in &provenance_indices {
                param_lifetimes.insert(idx, "'a");
            }
            if self_borrowed_idx.is_some() && !self_in_provenance {
                ElisionRuleApplied::ExplicitNonSelfMethodReturn
            } else {
                ElisionRuleApplied::ExplicitMultiInputUnified
            }
        };

    let mut annotated_params: Vec<String> = Vec::with_capacity(sig.params.len());
    for (idx, param) in sig.params.iter().enumerate() {
        let rendered = match param_lifetimes.get(&idx) {
            Some(&lt) => render_param_with_lifetime(param, Some(lt)),
            None => render_param_with_lifetime(param, None),
        };
        annotated_params.push(rendered);
    }

    let annotated_return_ty = sig
        .return_ty
        .as_deref()
        .map(|ret_ty| inject_lifetime_into_ref_ty(ret_ty, "'a"));

    let rendered_signature = render_fn_header(
        &sig.fn_name,
        &lifetime_params,
        &annotated_params,
        annotated_return_ty.as_deref(),
        &lifetime_bounds,
    );

    LifetimeAnnotatedSig {
        fn_name: sig.fn_name.clone(),
        lifetime_params,
        lifetime_bounds,
        annotated_params,
        annotated_return_ty,
        elided: false,
        rule_applied,
        rendered_signature,
    }
}

fn build_elided_sig(sig: &FnBorrowSig, rule: ElisionRuleApplied) -> LifetimeAnnotatedSig {
    let mut annotated_params = Vec::with_capacity(sig.params.len());
    for param in &sig.params {
        annotated_params.push(render_param_with_lifetime(param, None));
    }
    let annotated_return_ty = sig.return_ty.clone();
    let rendered_signature = render_fn_header(
        &sig.fn_name,
        &[],
        &annotated_params,
        annotated_return_ty.as_deref(),
        &[],
    );
    LifetimeAnnotatedSig {
        fn_name: sig.fn_name.clone(),
        lifetime_params: Vec::new(),
        lifetime_bounds: Vec::new(),
        annotated_params,
        annotated_return_ty,
        elided: true,
        rule_applied: rule,
        rendered_signature,
    }
}

fn render_param_with_lifetime(param: &BorrowParam, lt: Option<&str>) -> String {
    let ty = match lt {
        Some(lifetime) => inject_lifetime_into_ref_ty(&param.ty, lifetime),
        None => param.ty.trim().to_string(),
    };
    if param.is_self_receiver {
        ty
    } else {
        format!("{}: {}", param.name, ty)
    }
}

fn render_fn_header(
    fn_name: &str,
    lifetime_params: &[String],
    params: &[String],
    return_ty: Option<&str>,
    lifetime_bounds: &[String],
) -> String {
    let mut out = String::from("fn ");
    out.push_str(fn_name);
    if !lifetime_params.is_empty() {
        out.push('<');
        out.push_str(&lifetime_params.join(", "));
        out.push('>');
    }
    out.push('(');
    out.push_str(&params.join(", "));
    out.push(')');
    if let Some(ret) = return_ty {
        let trimmed = ret.trim();
        if !trimmed.is_empty() && trimmed != "()" {
            out.push_str(" -> ");
            out.push_str(trimmed);
        }
    }
    if !lifetime_bounds.is_empty() {
        out.push_str(" where ");
        out.push_str(&lifetime_bounds.join(", "));
    }
    out
}

/// Inserts a lifetime into every unannotated `&` reference and anonymous `'_` lifetime slot
/// (such as `Cow<'_, str>` or `std::borrow::Cow<'_, [u8]>`) inside `ty`, preserving `'static`
/// and any existing explicit lifetime annotations.
#[must_use]
pub fn inject_lifetime_into_ref_ty(ty: &str, lifetime: &str) -> String {
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + lifetime.len() + 2);
    let mut i = 0;

    while i < len {
        if bytes[i] == b'&' {
            out.push('&');
            i += 1;
            let ws_start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if is_anonymous_lifetime_at(bytes, i) {
                out.push_str(&ty[ws_start..i]);
                out.push_str(lifetime);
                i += 2;
            } else if i < len && bytes[i] == b'\'' {
                // Existing explicit lifetime (e.g. `'static` or `'a`): preserve verbatim.
                out.push_str(&ty[ws_start..i]);
            } else {
                out.push_str(lifetime);
                out.push(' ');
            }
        } else if is_anonymous_lifetime_at(bytes, i) {
            // Anonymous lifetime slot inside generic types such as `Cow<'_, T>` -> `Cow<'a, T>`.
            out.push_str(lifetime);
            i += 2;
        } else {
            let ch = ty[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out.trim().to_string()
}

fn is_anonymous_lifetime_at(bytes: &[u8], idx: usize) -> bool {
    let len = bytes.len();
    if idx + 1 >= len || bytes[idx] != b'\'' || bytes[idx + 1] != b'_' {
        return false;
    }
    let after = idx + 2;
    if after < len && (is_ident_continue(bytes[after]) || bytes[after] == b'\'') {
        return false;
    }
    true
}

fn is_explicitly_static_ref(ty: &str) -> bool {
    let trimmed = ty.trim();
    trimmed.starts_with("&'static ") && !contains_mut_reference(trimmed)
}

fn contains_elided_reference(ty: &str) -> bool {
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'&' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len || bytes[i] != b'\'' || is_anonymous_lifetime_at(bytes, i) {
                return true;
            }
        } else if is_anonymous_lifetime_at(bytes, i) {
            return true;
        } else {
            i += 1;
        }
    }
    false
}

fn contains_mut_reference(ty: &str) -> bool {
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'&' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < len && bytes[i] == b'\'' {
                i += 1;
                while i < len && is_ident_continue(bytes[i]) {
                    i += 1;
                }
                while i < len && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
            }
            if starts_with_keyword(&bytes[i..], b"mut") {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

// ============================================================================
// 2. Two-Phase `&mut self` + `self.field` ANF Hoisting
// ============================================================================

/// Single argument hoisted into an ANF temporary prior to a `&mut` method call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoistedBinding {
    /// Generated deterministic temporary identifier (e.g., `"__gift_arg0"`).
    pub temp_name: String,
    /// Original argument expression hoisted out of the call site.
    pub expr: String,
    /// Zero-based argument position in the method call.
    pub arg_index: usize,
}

/// Outcome of two-phase `&mut self` + `self.field` ANF hoisting on a single Rust statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TwoPhaseHoistResult {
    /// Original input statement (trimmed).
    pub original_stmt: String,
    /// Rewritten statement with hoisted `let __gift_argN = ...;` bindings, or original if unchanged.
    pub rewritten_stmt: String,
    /// Ordered list of hoisted temporary bindings.
    pub hoisted_bindings: Vec<HoistedBinding>,
    /// `true` when at least one conflicting argument was hoisted.
    pub was_hoisted: bool,
}

/// Rewrites simultaneous receiver-borrow calls such as `self.apply(self.balance)` into
/// value-first ANF form: `let __gift_arg0 = self.balance; self.apply(__gift_arg0);`.
///
/// Eliminates Rust `E0502` / `E0499` errors caused by passing `self.<field>` or
/// `self.<getter>()` into a `&mut self` method (or general `recv.method(recv.field)` calls).
#[must_use]
pub fn hoist_two_phase_self_borrows(stmt: &str) -> TwoPhaseHoistResult {
    let trimmed = stmt.trim();
    let no_semi = trimmed.strip_suffix(';').unwrap_or(trimmed).trim();

    let Some(call) = parse_receiver_method_call(no_semi) else {
        return TwoPhaseHoistResult {
            original_stmt: trimmed.to_string(),
            rewritten_stmt: trimmed.to_string(),
            hoisted_bindings: Vec::new(),
            was_hoisted: false,
        };
    };

    let args = split_top_level_args(&call.args_inner);
    let mut hoisted_bindings: Vec<HoistedBinding> = Vec::new();
    let mut rewritten_args: Vec<String> = Vec::with_capacity(args.len());
    let mut next_temp_idx: usize = 0;

    for (arg_index, raw_arg) in args.iter().enumerate() {
        let arg = raw_arg.trim();
        if !arg.is_empty() && expr_references_receiver_member(arg, &call.receiver) {
            let temp_name = format!("__gift_arg{next_temp_idx}");
            next_temp_idx += 1;
            hoisted_bindings.push(HoistedBinding {
                temp_name: temp_name.clone(),
                expr: arg.to_string(),
                arg_index,
            });
            rewritten_args.push(temp_name);
        } else {
            rewritten_args.push(arg.to_string());
        }
    }

    if hoisted_bindings.is_empty() {
        return TwoPhaseHoistResult {
            original_stmt: trimmed.to_string(),
            rewritten_stmt: trimmed.to_string(),
            hoisted_bindings,
            was_hoisted: false,
        };
    }

    let mut rewritten = String::new();
    for binding in &hoisted_bindings {
        rewritten.push_str("let ");
        rewritten.push_str(&binding.temp_name);
        rewritten.push_str(" = ");
        rewritten.push_str(&binding.expr);
        rewritten.push_str("; ");
    }

    if !call.prefix.is_empty() {
        rewritten.push_str(&call.prefix);
    }
    rewritten.push_str(&call.receiver);
    rewritten.push('.');
    rewritten.push_str(&call.method);
    rewritten.push('(');
    rewritten.push_str(&rewritten_args.join(", "));
    rewritten.push(')');
    if !call.suffix.is_empty() {
        rewritten.push_str(&call.suffix);
    }
    rewritten.push(';');

    TwoPhaseHoistResult {
        original_stmt: trimmed.to_string(),
        rewritten_stmt: rewritten,
        hoisted_bindings,
        was_hoisted: true,
    }
}

struct ParsedMethodCall {
    prefix: String,
    receiver: String,
    method: String,
    args_inner: String,
    suffix: String,
}

fn parse_receiver_method_call(expr: &str) -> Option<ParsedMethodCall> {
    let bytes = expr.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut escaped = false;

    // Scan for `<ident>.<ident>(` at top level (supporting optional `let x = ` prefix).
    while i < len {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }

        if is_ident_start(b) {
            let recv_start = i;
            let mut j = i + 1;
            while j < len && is_ident_continue(bytes[j]) {
                j += 1;
            }
            let receiver = &expr[recv_start..j];
            if j < len && bytes[j] == b'.' {
                let method_start = j + 1;
                if method_start < len && is_ident_start(bytes[method_start]) {
                    let mut k = method_start + 1;
                    while k < len && is_ident_continue(bytes[k]) {
                        k += 1;
                    }
                    let method = &expr[method_start..k];
                    if k < len
                        && bytes[k] == b'('
                        && let Some(close_paren) = find_matching_paren(expr, k)
                    {
                        return Some(ParsedMethodCall {
                            prefix: expr[..recv_start].to_string(),
                            receiver: receiver.to_string(),
                            method: method.to_string(),
                            args_inner: expr[k + 1..close_paren].to_string(),
                            suffix: expr[close_paren + 1..].to_string(),
                        });
                    }
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    None
}

fn find_matching_paren(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut depth: usize = 0;
    let mut i = open_idx;
    let mut in_str = false;
    let mut escaped = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_args(args_inner: &str) -> Vec<String> {
    if args_inner.trim().is_empty() {
        return Vec::new();
    }
    let bytes = args_inner.as_bytes();
    let len = bytes.len();
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0;
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_str = false;
    let mut escaped = false;
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b',' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                parts.push(args_inner[start..i].to_string());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(args_inner[start..].to_string());
    parts
}

/// Returns `true` when `expr` contains a non-literal reference to `<receiver>.` or
/// passes `&<receiver>` / `<receiver>` as an identifier token.
fn expr_references_receiver_member(expr: &str, receiver: &str) -> bool {
    let bytes = expr.as_bytes();
    let recv_bytes = receiver.as_bytes();
    let len = bytes.len();
    let recv_len = recv_bytes.len();
    if recv_len == 0 {
        return false;
    }

    let mut i = 0;
    let mut in_str = false;
    let mut escaped = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }

        if i + recv_len <= len && &bytes[i..i + recv_len] == recv_bytes {
            let prev_ok = i == 0 || !is_ident_continue(bytes[i - 1]);
            let next_idx = i + recv_len;
            let next_ok = next_idx == len || !is_ident_continue(bytes[next_idx]);
            if prev_ok && next_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

// ============================================================================
// 3. Disjoint-Field Struct Split-Borrow Lowering
// ============================================================================

/// Plans disjoint-field struct split-borrow lowering for `&mut self` methods.
///
/// When `read_fields` and `mut_fields` are strictly disjoint and non-empty, emits:
/// `let Self { f1, f2, .. } = self;` in deterministic sorted field order.
///
/// Rejects overlapping read/mut fields with [`ERR_SPLIT_OVERLAP`], empty struct names
/// with [`ERR_SPLIT_EMPTY_STRUCT`], empty field sets with [`ERR_SPLIT_NO_FIELDS`], and
/// invalid field identifiers with [`ERR_SPLIT_INVALID_FIELD`].
///
/// # Errors
/// Returns a structured diagnostic string prefixed with an `E-LIFE-SPLIT-*` error code.
pub fn plan_disjoint_split_borrow(
    struct_name: &str,
    read_fields: &BTreeSet<String>,
    mut_fields: &BTreeSet<String>,
) -> Result<String, String> {
    let trimmed_struct = struct_name.trim();
    if trimmed_struct.is_empty() {
        return Err(format!(
            "{ERR_SPLIT_EMPTY_STRUCT}: struct name must not be empty for disjoint split-borrow lowering"
        ));
    }

    if read_fields.is_empty() && mut_fields.is_empty() {
        return Err(format!(
            "{ERR_SPLIT_NO_FIELDS}: struct `{trimmed_struct}` has no read or mutable fields to split-borrow"
        ));
    }

    let mut overlap: Vec<String> = Vec::new();
    for field in read_fields {
        if !is_valid_rust_ident(field) {
            return Err(format!(
                "{ERR_SPLIT_INVALID_FIELD}: invalid read field identifier `{field}` on struct `{trimmed_struct}`"
            ));
        }
        if mut_fields.contains(field) {
            overlap.push(field.clone());
        }
    }

    for field in mut_fields {
        if !is_valid_rust_ident(field) {
            return Err(format!(
                "{ERR_SPLIT_INVALID_FIELD}: invalid mutable field identifier `{field}` on struct `{trimmed_struct}`"
            ));
        }
    }

    if !overlap.is_empty() {
        return Err(format!(
            "{ERR_SPLIT_OVERLAP}: struct `{trimmed_struct}` has overlapping read and mutable borrows on field(s): {}",
            overlap.join(", ")
        ));
    }

    let mut all_fields: BTreeSet<&str> = BTreeSet::new();
    for field in read_fields {
        all_fields.insert(field.as_str());
    }
    for field in mut_fields {
        all_fields.insert(field.as_str());
    }

    let joined: Vec<&str> = all_fields.into_iter().collect();
    Ok(format!("let Self {{ {}, .. }} = self;", joined.join(", ")))
}

// ============================================================================
// 4. Self-Referential Struct Guard
// ============================================================================

/// Struct field borrow specification inspected by [`check_no_self_referential_borrow`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructFieldBorrowSpec {
    /// Name of the struct field.
    pub field_name: String,
    /// Rust type string declared for the field.
    pub field_ty: String,
    /// Optional sibling field name from which this field borrows.
    pub borrows_from_field: Option<String>,
}

impl StructFieldBorrowSpec {
    /// Creates an owned or non-self-referential field descriptor.
    #[must_use]
    pub fn owned(field_name: impl Into<String>, field_ty: impl Into<String>) -> Self {
        Self {
            field_name: field_name.into(),
            field_ty: field_ty.into(),
            borrows_from_field: None,
        }
    }

    /// Creates a field descriptor that explicitly borrows from a sibling field.
    #[must_use]
    pub fn borrowing_from(
        field_name: impl Into<String>,
        field_ty: impl Into<String>,
        target_field: impl Into<String>,
    ) -> Self {
        Self {
            field_name: field_name.into(),
            field_ty: field_ty.into(),
            borrows_from_field: Some(target_field.into()),
        }
    }
}

/// Rejects any struct storing a reference that borrows a sibling field or `Self`.
///
/// Safe Rust forbids movable self-referential structs. When a violation is detected,
/// returns an [`ERR_SELF_REF_STRUCT`] diagnostic recommending `ArenaIdx<T>` or `BoundedStr<N>`.
///
/// # Errors
/// Returns `Err(String)` with [`ERR_SELF_REF_STRUCT`] when a self-referential borrow is found.
pub fn check_no_self_referential_borrow(
    struct_name: &str,
    fields: &[StructFieldBorrowSpec],
) -> Result<(), String> {
    let trimmed_struct = struct_name.trim();
    let mut declared_fields: BTreeSet<&str> = BTreeSet::new();
    for field in fields {
        declared_fields.insert(field.field_name.as_str());
    }

    for field in fields {
        if let Some(ref target) = field.borrows_from_field {
            let target_trimmed = target.trim();
            if target_trimmed == "self" || declared_fields.contains(target_trimmed) {
                return Err(format!(
                    "{ERR_SELF_REF_STRUCT}: field `{}` (`{}`) on struct `{trimmed_struct}` cannot store a borrow referencing sibling field `{target_trimmed}`; replace the stored borrow with `ArenaIdx<T>` or `BoundedStr<N>`",
                    field.field_name, field.field_ty
                ));
            }
        }

        if field_type_borrows_self(&field.field_ty, trimmed_struct) {
            return Err(format!(
                "{ERR_SELF_REF_STRUCT}: field `{}` (`{}`) on struct `{trimmed_struct}` stores a self-referential borrow to `{trimmed_struct}`; replace the stored borrow with `ArenaIdx<T>` or `BoundedStr<N>`",
                field.field_name, field.field_ty
            ));
        }
    }

    Ok(())
}

fn field_type_borrows_self(field_ty: &str, struct_name: &str) -> bool {
    if !field_ty.contains('&') {
        return false;
    }
    contains_whole_ident(field_ty, "Self")
        || (!struct_name.is_empty() && contains_whole_ident(field_ty, struct_name))
}

// ============================================================================
// 5. `PersistedCps` / Async Yield `'static` Boundary Gate
// ============================================================================

/// Verifies that every binding live across a `PersistedCps` / async yield boundary is
/// `'static` and holds no borrowed (`&'a T`, `&T`) or mutable (`&mut T`) references.
///
/// Owned types (`i64`, `String`, `BoundedStr<N>`, `ArenaIdx<T>`, `Vec<T>`) and immutable
/// `&'static T` references are permitted. Any `&'a T`, elided `&T`, `&mut T` (including
/// `&'static mut T`), or generic type carrying a non-`'static` lifetime parameter is rejected
/// with [`ERR_CPS_NON_STATIC`].
///
/// # Errors
/// Returns `Err(Vec<String>)` containing one deterministic [`ERR_CPS_NON_STATIC`] diagnostic
/// per offending binding in sorted `BTreeMap` key order.
pub fn verify_cps_yield_static_boundary(
    live_types: &BTreeMap<String, String>,
) -> Result<(), Vec<String>> {
    let mut violations: Vec<String> = Vec::new();

    for (binding, ty) in live_types {
        if let Some(reason) = diagnose_non_static_cps_type(ty) {
            violations.push(format!(
                "{ERR_CPS_NON_STATIC}: binding `{binding}` with type `{ty}` cannot remain live across a PersistedCps / async yield point ({reason}); materialize to an owned `'static` value (e.g., `BoundedStr<N>` or `ArenaIdx<T>`) before yielding"
            ));
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

fn diagnose_non_static_cps_type(ty: &str) -> Option<&'static str> {
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        match bytes[i] {
            b'&' => {
                i += 1;
                while i < len && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                let mut is_static_lt = false;
                if i < len && bytes[i] == b'\'' {
                    let lt_start = i + 1;
                    let mut lt_end = lt_start;
                    while lt_end < len && is_ident_continue(bytes[lt_end]) {
                        lt_end += 1;
                    }
                    let lt_name = &ty[lt_start..lt_end];
                    if lt_name == "static" {
                        is_static_lt = true;
                        i = lt_end;
                    } else {
                        return Some("contains non-'static borrowed reference");
                    }
                    while i < len && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                }
                if starts_with_keyword(&bytes[i..], b"mut") {
                    return Some("contains mutable reference `&mut T`");
                }
                if !is_static_lt {
                    return Some("contains elided borrowed reference `&T`");
                }
            }
            b'\'' => {
                // Distinguish Rust lifetime `'a` from char literal `'x'` or `'\n'`.
                let next_idx = i + 1;
                if next_idx < len && is_ident_start(bytes[next_idx]) {
                    let mut lt_end = next_idx + 1;
                    while lt_end < len && is_ident_continue(bytes[lt_end]) {
                        lt_end += 1;
                    }
                    // If immediately followed by `'`, it is a char literal, not a lifetime.
                    if lt_end < len && bytes[lt_end] == b'\'' {
                        i = lt_end + 1;
                        continue;
                    }
                    let lt_name = &ty[next_idx..lt_end];
                    if lt_name != "static" {
                        return Some("contains non-'static lifetime parameter");
                    }
                    i = lt_end;
                } else {
                    i += 1;
                }
            }
            _ => {
                i += 1;
            }
        }
    }

    None
}

// ============================================================================
// Shared Lexical Helpers
// ============================================================================

const fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_valid_rust_ident(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return false;
    }
    for &b in &bytes[1..] {
        if !is_ident_continue(b) {
            return false;
        }
    }
    true
}

fn starts_with_keyword(slice: &[u8], kw: &[u8]) -> bool {
    if slice.len() < kw.len() {
        return false;
    }
    if &slice[..kw.len()] != kw {
        return false;
    }
    slice.len() == kw.len() || !is_ident_continue(slice[kw.len()])
}

fn contains_whole_ident(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return false;
    }
    let mut i = 0;
    while i + n.len() <= h.len() {
        if &h[i..i + n.len()] == n {
            let prev_ok = i == 0 || !is_ident_continue(h[i - 1]);
            let next_idx = i + n.len();
            let next_ok = next_idx == h.len() || !is_ident_continue(h[next_idx]);
            if prev_ok && next_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_infer_elided_single_input_borrow_rule2() {
        let sig = FnBorrowSig {
            fn_name: String::from("trim_label"),
            params: vec![
                BorrowParam::shared("input", "&str"),
                BorrowParam::owned("max_len", "usize"),
            ],
            return_ty: Some(String::from("&str")),
            return_borrow_kind: BorrowKind::Shared,
            return_provenance: BTreeSet::from([String::from("input")]),
        };

        let inferred = infer_fn_lifetimes(&sig);
        assert!(inferred.elided);
        assert!(inferred.lifetime_params.is_empty());
        assert_eq!(
            inferred.rule_applied,
            ElisionRuleApplied::Rule2SingleInputBorrow
        );
        assert_eq!(
            inferred.rendered_signature,
            "fn trim_label(input: &str, max_len: usize) -> &str"
        );
    }

    #[test]
    fn test_infer_elided_self_receiver_rule3() {
        let sig = FnBorrowSig {
            fn_name: String::from("account_name"),
            params: vec![
                BorrowParam::self_shared(),
                BorrowParam::shared("fallback", "&str"),
            ],
            return_ty: Some(String::from("&str")),
            return_borrow_kind: BorrowKind::Shared,
            return_provenance: BTreeSet::from([String::from("self")]),
        };

        let inferred = infer_fn_lifetimes(&sig);
        assert!(inferred.elided);
        assert!(inferred.lifetime_params.is_empty());
        assert_eq!(
            inferred.rule_applied,
            ElisionRuleApplied::Rule3SelfReceiverBorrow
        );
        assert_eq!(
            inferred.rendered_signature,
            "fn account_name(&self, fallback: &str) -> &str"
        );
    }

    #[test]
    fn test_infer_multi_input_unified_lifetime() {
        let sig = FnBorrowSig {
            fn_name: String::from("longest"),
            params: vec![
                BorrowParam::shared("lhs", "&str"),
                BorrowParam::shared("rhs", "&str"),
            ],
            return_ty: Some(String::from("&str")),
            return_borrow_kind: BorrowKind::Shared,
            return_provenance: BTreeSet::from([String::from("lhs"), String::from("rhs")]),
        };

        let inferred = infer_fn_lifetimes(&sig);
        assert!(!inferred.elided);
        assert_eq!(inferred.lifetime_params, vec![String::from("'a")]);
        assert!(inferred.lifetime_bounds.is_empty());
        assert_eq!(
            inferred.rule_applied,
            ElisionRuleApplied::ExplicitMultiInputUnified
        );
        assert_eq!(
            inferred.rendered_signature,
            "fn longest<'a>(lhs: &'a str, rhs: &'a str) -> &'a str"
        );
    }

    #[test]
    fn test_infer_mixed_mut_and_shared_outlives_bound() {
        let sig = FnBorrowSig {
            fn_name: String::from("select_or_fallback"),
            params: vec![
                BorrowParam::mutable("primary", "&mut str"),
                BorrowParam::shared("fallback", "&str"),
            ],
            return_ty: Some(String::from("&str")),
            return_borrow_kind: BorrowKind::Shared,
            return_provenance: BTreeSet::from([String::from("primary"), String::from("fallback")]),
        };

        let inferred = infer_fn_lifetimes(&sig);
        assert!(!inferred.elided);
        assert_eq!(
            inferred.lifetime_params,
            vec![String::from("'a"), String::from("'b")]
        );
        assert_eq!(inferred.lifetime_bounds, vec![String::from("'b: 'a")]);
        assert_eq!(
            inferred.rule_applied,
            ElisionRuleApplied::ExplicitOutlivesBound
        );
        assert_eq!(
            inferred.rendered_signature,
            "fn select_or_fallback<'a, 'b>(primary: &'a mut str, fallback: &'b str) -> &'a str where 'b: 'a"
        );
    }

    #[test]
    fn test_infer_method_returning_non_self_borrow() {
        let sig = FnBorrowSig {
            fn_name: String::from("pick_external"),
            params: vec![
                BorrowParam::self_shared(),
                BorrowParam::shared("external", "&str"),
            ],
            return_ty: Some(String::from("&str")),
            return_borrow_kind: BorrowKind::Shared,
            return_provenance: BTreeSet::from([String::from("external")]),
        };

        let inferred = infer_fn_lifetimes(&sig);
        assert!(!inferred.elided);
        assert_eq!(inferred.lifetime_params, vec![String::from("'a")]);
        assert_eq!(
            inferred.rule_applied,
            ElisionRuleApplied::ExplicitNonSelfMethodReturn
        );
        assert_eq!(
            inferred.rendered_signature,
            "fn pick_external<'a>(&self, external: &'a str) -> &'a str"
        );
    }

    #[test]
    fn test_hoist_two_phase_self_borrow_single_arg() {
        let res = hoist_two_phase_self_borrows("self.apply(self.balance)");
        assert!(res.was_hoisted);
        assert_eq!(res.hoisted_bindings.len(), 1);
        assert_eq!(res.hoisted_bindings[0].temp_name, "__gift_arg0");
        assert_eq!(res.hoisted_bindings[0].expr, "self.balance");
        assert_eq!(
            res.rewritten_stmt,
            "let __gift_arg0 = self.balance; self.apply(__gift_arg0);"
        );
    }

    #[test]
    fn test_hoist_two_phase_self_borrow_multiple_args_and_noop() {
        let multi = hoist_two_phase_self_borrows("self.transfer(10, self.balance, self.fee);");
        assert!(multi.was_hoisted);
        assert_eq!(multi.hoisted_bindings.len(), 2);
        assert_eq!(
            multi.rewritten_stmt,
            "let __gift_arg0 = self.balance; let __gift_arg1 = self.fee; self.transfer(10, __gift_arg0, __gift_arg1);"
        );

        let noop = hoist_two_phase_self_borrows("self.apply(amount);");
        assert!(!noop.was_hoisted);
        assert!(noop.hoisted_bindings.is_empty());
        assert_eq!(noop.rewritten_stmt, "self.apply(amount);");
    }

    #[test]
    fn test_plan_disjoint_split_borrow_success_and_overlap_rejection() {
        let read_fields = BTreeSet::from([String::from("fee_rate"), String::from("currency")]);
        let mut_fields = BTreeSet::from([String::from("balance")]);
        let ok_plan = plan_disjoint_split_borrow("Ledger", &read_fields, &mut_fields);
        assert_eq!(
            ok_plan,
            Ok(String::from(
                "let Self { balance, currency, fee_rate, .. } = self;"
            ))
        );

        let overlapping_mut = BTreeSet::from([String::from("balance"), String::from("fee_rate")]);
        let err_plan = plan_disjoint_split_borrow("Ledger", &read_fields, &overlapping_mut);
        assert!(err_plan.is_err());
        if let Err(msg) = err_plan {
            assert!(msg.contains(ERR_SPLIT_OVERLAP));
            assert!(msg.contains("fee_rate"));
        }
    }

    #[test]
    fn test_check_no_self_referential_borrow_rejects_sibling_and_allows_arena() {
        let bad_fields = vec![
            StructFieldBorrowSpec::owned("buffer", "String"),
            StructFieldBorrowSpec::borrowing_from("slice", "&'a str", "buffer"),
        ];
        let bad_res = check_no_self_referential_borrow("PacketView", &bad_fields);
        assert!(bad_res.is_err());
        if let Err(msg) = bad_res {
            assert!(msg.contains(ERR_SELF_REF_STRUCT));
            assert!(msg.contains("ArenaIdx<T>"));
            assert!(msg.contains("BoundedStr<N>"));
        }

        let good_fields = vec![
            StructFieldBorrowSpec::owned("buffer", "BoundedStr<128>"),
            StructFieldBorrowSpec::owned("node_ref", "ArenaIdx<Node>"),
        ];
        assert_eq!(
            check_no_self_referential_borrow("PacketOwned", &good_fields),
            Ok(())
        );
    }

    #[test]
    fn test_check_no_self_referential_borrow_rejects_direct_self_ref_type() {
        let fields = vec![StructFieldBorrowSpec::owned(
            "parent",
            "Option<&'a TreeNode>",
        )];
        let res = check_no_self_referential_borrow("TreeNode", &fields);
        assert!(res.is_err());
        if let Err(msg) = res {
            assert!(msg.contains(ERR_SELF_REF_STRUCT));
            assert!(msg.contains("ArenaIdx<T>"));
        }
    }

    #[test]
    fn test_verify_cps_yield_static_boundary_rejects_borrowed_and_mut_refs() {
        let mut live = BTreeMap::new();
        live.insert(String::from("account_id"), String::from("u64"));
        live.insert(String::from("label"), String::from("&'static str"));
        live.insert(String::from("cursor"), String::from("&'a str"));
        live.insert(String::from("scratch"), String::from("&mut Account"));
        live.insert(String::from("nested"), String::from("Option<&[u8]>"));

        let res = verify_cps_yield_static_boundary(&live);
        assert!(res.is_err());
        if let Err(errs) = res {
            assert_eq!(errs.len(), 3);
            assert!(errs[0].contains(ERR_CPS_NON_STATIC));
            assert!(errs[0].contains("cursor"));
            assert!(errs[1].contains(ERR_CPS_NON_STATIC));
            assert!(errs[1].contains("nested"));
            assert!(errs[2].contains(ERR_CPS_NON_STATIC));
            assert!(errs[2].contains("scratch"));
        }
    }

    #[test]
    fn test_verify_cps_yield_static_boundary_allows_owned_and_static_refs() {
        let mut live = BTreeMap::new();
        live.insert(String::from("id"), String::from("u64"));
        live.insert(String::from("name"), String::from("BoundedStr<64>"));
        live.insert(String::from("node"), String::from("ArenaIdx<Step>"));
        live.insert(String::from("tag"), String::from("&'static str"));
        live.insert(String::from("delim"), String::from("char"));

        assert_eq!(verify_cps_yield_static_boundary(&live), Ok(()));
    }

    #[test]
    fn test_infer_cow_elided_single_input_and_explicit_multi_input() {
        // Rule 2: single borrowed input -> keep `Cow<'_, str>` elided
        let single = FnBorrowSig {
            fn_name: String::from("normalize"),
            params: vec![BorrowParam::shared("input", "&str")],
            return_ty: Some(String::from("Cow<'_, str>")),
            return_borrow_kind: BorrowKind::Shared,
            return_provenance: BTreeSet::from([String::from("input")]),
        };
        let single_res = infer_fn_lifetimes(&single);
        assert!(single_res.elided);
        assert!(single_res.lifetime_params.is_empty());
        assert_eq!(
            single_res.rule_applied,
            ElisionRuleApplied::Rule2SingleInputBorrow
        );
        assert_eq!(
            single_res.rendered_signature,
            "fn normalize(input: &str) -> Cow<'_, str>"
        );

        // Multi-input borrowed return -> synthesize `'a` into `Cow<'a, str>`
        let multi = FnBorrowSig {
            fn_name: String::from("pick_or_escape"),
            params: vec![
                BorrowParam::shared("lhs", "&str"),
                BorrowParam::shared("rhs", "&str"),
            ],
            return_ty: Some(String::from("std::borrow::Cow<'_, str>")),
            return_borrow_kind: BorrowKind::Owned,
            return_provenance: BTreeSet::from([String::from("lhs"), String::from("rhs")]),
        };
        let multi_res = infer_fn_lifetimes(&multi);
        assert!(!multi_res.elided);
        assert_eq!(multi_res.lifetime_params, vec![String::from("'a")]);
        assert_eq!(
            multi_res.rule_applied,
            ElisionRuleApplied::ExplicitMultiInputUnified
        );
        assert_eq!(
            multi_res.rendered_signature,
            "fn pick_or_escape<'a>(lhs: &'a str, rhs: &'a str) -> std::borrow::Cow<'a, str>"
        );

        // Preserves explicit `'static` on `Cow<'static, str>` while rewriting `Cow<'_, [u8]>`
        assert_eq!(
            inject_lifetime_into_ref_ty("Cow<'static, str>", "'a"),
            "Cow<'static, str>"
        );
        assert_eq!(
            inject_lifetime_into_ref_ty("Option<Cow<'_, [u8]>>", "'a"),
            "Option<Cow<'a, [u8]>>"
        );
    }

    #[test]
    fn test_verify_cps_yield_static_boundary_rejects_cow_elided_lifetime() {
        let mut live = BTreeMap::new();
        live.insert(String::from("cached"), String::from("Cow<'_, str>"));
        live.insert(String::from("static_cow"), String::from("Cow<'static, str>"));

        let res = verify_cps_yield_static_boundary(&live);
        assert!(res.is_err());
        if let Err(errs) = res {
            assert_eq!(errs.len(), 1);
            assert!(errs[0].contains(ERR_CPS_NON_STATIC));
            assert!(errs[0].contains("cached"));
        }
    }
}
