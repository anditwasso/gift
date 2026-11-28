// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(OPT-LOOP-BOUNDS-HOIST)

//! Wave Sigma Track 3 — Interval Abstract Interpretation & Loop-Invariant
//! Slice-Bound Hoisting (`p1_loop_bounds_hoist`).
//!
//! `@spec(OPT-LOOP-BOUNDS-HOIST)`
//!
//! Performs sound, fail-closed interval abstract interpretation over counted
//! loops and slice indexing expressions (`arr[stride * i + offset]`) so that
//! Rust-0 codegen can emit pre-loop slice narrowing (`let arr_slice = &arr[..hoisted_len];`)
//! paired with safe iterator / zipped iterator patterns. LLVM statically elides
//! 100% of inner-loop bounds-check panic branches under `#![forbid(unsafe_code)]`.
//!
//! # Soundness Contract (Fail-Closed)
//!
//!
//!   **Complete Integer Lattice**: [`Interval`] forms a complete lattice over
//!    `i128` with canonical empty bottom (`min > max`) and unbounded top
//!    (`[i128::MIN, i128::MAX]`). All arithmetic operations use checked `i128`
//!    math and widen to [`Interval::TOP`] on any overflow, guaranteeing zero
//!    arithmetic panics and sound over-approximation.
//!
//!   **No Underflow / No Overflow**: Hoisting succeeds if and only if every
//!    slice access is proven non-negative (`min >= 0`), strictly within the
//!    hoisted slice length (`max < hoisted_len`), and—when a static array
//!    length interval is known—strictly within `0..known_len.min`.
//!
//!   **Borrow-Checker & Panic Equivalence**: Conflicting mutable aliases to
//!    the same slice are rejected; loops that may execute zero iterations when
//!    an offset or stride widens the hoisted length emit a pre-loop non-empty
//!    guard so zero-trip executions never introduce a spurious panic.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

// ============================================================================
// 1. Complete Integer Interval Lattice
// ============================================================================

/// Closed integer interval `[min, max]` over `i128` forming a complete lattice.
///
/// The canonical empty element ([`Interval::BOTTOM`]) is represented by
/// `min = i128::MAX, max = i128::MIN` (`min > max`). Any constructed interval
/// with `min > max` normalizes to [`Interval::BOTTOM`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Interval {
    pub min: i128,
    pub max: i128,
}

impl Interval {
    /// Canonical empty (bottom) element of the interval lattice.
    pub const BOTTOM: Self = Self {
        min: i128::MAX,
        max: i128::MIN,
    };

    /// Unbounded (top) element of the interval lattice.
    pub const TOP: Self = Self {
        min: i128::MIN,
        max: i128::MAX,
    };

    /// Constructs a normalized closed interval `[min, max]`.
    ///
    /// If `min > max`, returns [`Interval::BOTTOM`].
    pub const fn new(min: i128, max: i128) -> Self {
        if min > max {
            Self::BOTTOM
        } else {
            Self { min, max }
        }
    }

    /// Constructs a singleton (constant) interval `[value, value]`.
    pub const fn point(value: i128) -> Self {
        Self {
            min: value,
            max: value,
        }
    }

    /// Returns the canonical empty (bottom) interval.
    pub const fn bottom() -> Self {
        Self::BOTTOM
    }

    /// Returns the unbounded (top) interval.
    pub const fn top() -> Self {
        Self::TOP
    }

    /// Returns `true` if this interval is empty (bottom).
    pub const fn is_bottom(&self) -> bool {
        self.min > self.max
    }

    /// Returns `true` if this interval is the unbounded top element.
    pub const fn is_top(&self) -> bool {
        self.min == i128::MIN && self.max == i128::MAX
    }

    /// Returns `true` if this interval represents a single constant value.
    pub const fn is_point(&self) -> bool {
        !self.is_bottom() && self.min == self.max
    }

    /// Returns `true` if `value` lies within `[self.min, self.max]`.
    pub const fn contains(&self, value: i128) -> bool {
        !self.is_bottom() && value >= self.min && value <= self.max
    }

    /// Returns `true` if every integer in `self` is also in `other` (`self <= other`).
    pub const fn is_subset_of(&self, other: Self) -> bool {
        if self.is_bottom() {
            true
        } else if other.is_bottom() {
            false
        } else {
            self.min >= other.min && self.max <= other.max
        }
    }

    /// Least upper bound (convex hull) in the interval lattice.
    pub const fn join(self, other: Self) -> Self {
        if self.is_bottom() {
            return other;
        }
        if other.is_bottom() {
            return self;
        }
        let min = if self.min < other.min {
            self.min
        } else {
            other.min
        };
        let max = if self.max > other.max {
            self.max
        } else {
            other.max
        };
        Self { min, max }
    }

    /// Greatest lower bound (intersection) in the interval lattice.
    pub const fn meet(self, other: Self) -> Self {
        if self.is_bottom() || other.is_bottom() {
            return Self::BOTTOM;
        }
        let min = if self.min > other.min {
            self.min
        } else {
            other.min
        };
        let max = if self.max < other.max {
            self.max
        } else {
            other.max
        };
        Self::new(min, max)
    }

    /// Standard Cousot-Cousot widening operator for loop fixpoint convergence.
    pub const fn widen(self, next: Self) -> Self {
        if self.is_bottom() {
            return next;
        }
        if next.is_bottom() {
            return self;
        }
        let min = if next.min < self.min {
            i128::MIN
        } else {
            self.min
        };
        let max = if next.max > self.max {
            i128::MAX
        } else {
            self.max
        };
        Self { min, max }
    }

    /// Sound interval negation (`-self`).
    ///
    /// If negation overflows `i128` (i.e., `min == i128::MIN`), widens soundly
    /// to [`Interval::TOP`].
    pub const fn neg(self) -> Self {
        if self.is_bottom() {
            return Self::BOTTOM;
        }
        match (self.max.checked_neg(), self.min.checked_neg()) {
            (Some(lo), Some(hi)) => Self::new(lo, hi),
            _ => Self::TOP,
        }
    }

    /// Sound interval addition (`self + other`).
    ///
    /// Widens to [`Interval::TOP`] on any `i128` overflow so bounds remain
    /// fail-closed.
    pub const fn add(self, other: Self) -> Self {
        if self.is_bottom() || other.is_bottom() {
            return Self::BOTTOM;
        }
        match (
            self.min.checked_add(other.min),
            self.max.checked_add(other.max),
        ) {
            (Some(lo), Some(hi)) => Self::new(lo, hi),
            _ => Self::TOP,
        }
    }

    /// Sound interval subtraction (`self - other`).
    ///
    /// Widens to [`Interval::TOP`] on any `i128` overflow so bounds remain
    /// fail-closed.
    pub const fn sub(self, other: Self) -> Self {
        if self.is_bottom() || other.is_bottom() {
            return Self::BOTTOM;
        }
        match (
            self.min.checked_sub(other.max),
            self.max.checked_sub(other.min),
        ) {
            (Some(lo), Some(hi)) => Self::new(lo, hi),
            _ => Self::TOP,
        }
    }

    /// Sound interval multiplication (`self * other`).
    ///
    /// Evaluates all four endpoint products with checked arithmetic; widens to
    /// [`Interval::TOP`] if any product overflows `i128`.
    pub const fn mul(self, other: Self) -> Self {
        if self.is_bottom() || other.is_bottom() {
            return Self::BOTTOM;
        }
        let p1 = match self.min.checked_mul(other.min) {
            Some(v) => v,
            None => return Self::TOP,
        };
        let p2 = match self.min.checked_mul(other.max) {
            Some(v) => v,
            None => return Self::TOP,
        };
        let p3 = match self.max.checked_mul(other.min) {
            Some(v) => v,
            None => return Self::TOP,
        };
        let p4 = match self.max.checked_mul(other.max) {
            Some(v) => v,
            None => return Self::TOP,
        };

        let mut lo = p1;
        if p2 < lo {
            lo = p2;
        }
        if p3 < lo {
            lo = p3;
        }
        if p4 < lo {
            lo = p4;
        }

        let mut hi = p1;
        if p2 > hi {
            hi = p2;
        }
        if p3 > hi {
            hi = p3;
        }
        if p4 > hi {
            hi = p4;
        }

        Self::new(lo, hi)
    }

    /// Returns `true` iff the interval is non-empty and every value is `>= 0`.
    pub const fn is_non_negative(&self) -> bool {
        !self.is_bottom() && self.min >= 0
    }

    /// Returns `true` iff the interval is non-empty and every value lies
    /// strictly within the half-open slice range `lower..upper` (`lower <= x < upper`).
    pub const fn is_strictly_within(&self, lower: i128, upper: i128) -> bool {
        !self.is_bottom() && lower < upper && self.min >= lower && self.max < upper
    }
}

// ============================================================================
// 2. Loop & Slice Access Specifications
// ============================================================================

/// Access mutability for a slice indexed inside a counted loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AccessMode {
    Read,
    Write,
    ReadWrite,
}

impl AccessMode {
    /// Returns `true` if this access requires mutable slice borrowing (`&mut`).
    pub const fn is_mutable(self) -> bool {
        matches!(self, Self::Write | Self::ReadWrite)
    }
}

/// A single affine slice indexing expression `array_name[stride * i + offset]`
/// occurring inside a counted loop.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SliceAccess {
    /// Identifier of the target slice/array (e.g., `"arr"`, `"dst"`).
    pub array_name: String,
    /// Constant additive offset from `stride * i`.
    pub offset: i128,
    /// Positive multiplicative stride on the induction variable (normally `1`).
    pub stride: i128,
    /// Optional known length interval of `array_name` prior to the loop.
    pub known_len: Option<Interval>,
    /// Read/write mutability of the access.
    pub mode: AccessMode,
}

impl SliceAccess {
    /// Creates a unit-stride (`stride = 1`) slice access with the given mode.
    pub fn new(array_name: impl Into<String>, offset: i128, mode: AccessMode) -> Self {
        Self {
            array_name: array_name.into(),
            offset,
            stride: 1,
            known_len: None,
            mode,
        }
    }

    /// Creates a unit-stride read-only slice access `array_name[i + offset]`.
    pub fn read(array_name: impl Into<String>, offset: i128) -> Self {
        Self::new(array_name, offset, AccessMode::Read)
    }

    /// Creates a unit-stride mutable slice access `array_name[i + offset]`.
    pub fn write(array_name: impl Into<String>, offset: i128) -> Self {
        Self::new(array_name, offset, AccessMode::Write)
    }

    /// Sets the multiplicative stride on the induction variable.
    pub fn with_stride(mut self, stride: i128) -> Self {
        self.stride = stride;
        self
    }

    /// Attaches a known length interval for `array_name`.
    pub fn with_known_len(mut self, known_len: Interval) -> Self {
        self.known_len = Some(known_len);
        self
    }
}

/// Specification of a counted loop `for induction_var in start..end_var` and
/// all slice accesses performed in its body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopSpec {
    pub induction_var: String,
    pub start: Interval,
    pub end_var: String,
    pub end_interval: Interval,
    pub accesses: Vec<SliceAccess>,
}

// ============================================================================
// 3. Hoisting Plan, Diagnostics, and Batch Telemetry
// ============================================================================

/// Outcome status of loop-invariant slice-bound hoisting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HoistStatus {
    /// Every access was proven strictly in-bounds and hoisted into safe Rust-0.
    Hoisted,
    /// One or more soundness obligations failed; loop remains unhoisted.
    Rejected,
}

/// Fail-closed reason why a loop could not be hoisted.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HoistRejectionReason {
    /// The loop body contains no slice accesses to hoist.
    NoAccesses,
    /// An identifier in the loop specification is empty or invalid Rust syntax.
    InvalidIdentifier { ident: String },
    /// Either `start` or `end_interval` is the empty bottom interval.
    BottomBoundInterval { which: String },
    /// The loop can never execute (`end_interval.max <= start.min`).
    EmptyIterationDomain { start: Interval, end: Interval },
    /// Stride must be strictly positive (`>= 1`) for forward slice iteration.
    NonPositiveStride { array_name: String, stride: i128 },
    /// Interval arithmetic overflowed `i128` during index bound derivation.
    IndexArithmeticOverflow {
        array_name: String,
        stride: i128,
        offset: i128,
    },
    /// Access index can underflow below `0`.
    PotentialUnderflow {
        array_name: String,
        access_interval: Interval,
    },
    /// Access index can reach or exceed `known_len.min`.
    PotentialOverflow {
        array_name: String,
        access_interval: Interval,
        known_len: Interval,
    },
    /// Multiple accesses to the same slice include at least one mutable access,
    /// which would violate Rust's aliasing rules in a zipped iterator pattern.
    MutableAliasingConflict { array_name: String },
}

/// Proven pre-loop slice narrowing and iterator binding for one slice access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoistedSliceBinding {
    pub array_name: String,
    pub slice_ident: String,
    pub elem_ident: String,
    pub mode: AccessMode,
    pub stride: i128,
    pub offset: i128,
    pub access_interval: Interval,
    pub hoisted_len_bound: i128,
    pub hoisted_len_expr: String,
    pub narrowing_stmt: String,
    pub iter_expr: String,
}

/// Result of interval abstract interpretation and slice-bound hoisting for a
/// single counted loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundsHoistPlan {
    pub status: HoistStatus,
    pub induction_var: String,
    pub induction_interval: Interval,
    pub requires_non_empty_guard: bool,
    pub hoisted_bindings: Vec<HoistedSliceBinding>,
    pub access_proofs: BTreeMap<String, Vec<Interval>>,
    pub emitted_rust0: Option<String>,
    pub eliminated_bounds_checks: usize,
    pub rejection_reasons: Vec<HoistRejectionReason>,
}

impl BoundsHoistPlan {
    /// Returns `true` iff all accesses were proven safe and hoisted.
    pub const fn is_hoisted(&self) -> bool {
        matches!(self.status, HoistStatus::Hoisted)
    }
}

/// Aggregate telemetry report across a batch of analyzed loops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundsHoistBatchReport {
    pub total_loops: usize,
    pub hoisted_loops: usize,
    pub rejected_loops: usize,
    pub eliminated_inner_bounds_checks: usize,
    pub plans: Vec<BoundsHoistPlan>,
}

// ============================================================================
// 4. Core Analysis & Safe Rust-0 Codegen
// ============================================================================

/// Validates that an identifier is a non-empty ASCII Rust identifier.
fn is_valid_rust_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    let first = match chars.next() {
        Some(c) => c,
        None => return false,
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Formats a symbolic Rust-0 upper-bound expression for `stride * i + offset`
/// over `i in start..end_var`.
///
/// For `stride == 1`, the exclusive upper bound is `end_var + offset`.
/// For `stride > 1`, the tight exclusive upper bound is
/// `(stride * (end_var - 1)) + (offset + 1)`.
fn format_hoisted_len_expr(end_var: &str, stride: i128, offset: i128) -> String {
    if stride == 1 {
        if offset == 0 {
            end_var.to_string()
        } else if offset > 0 {
            format!("{end_var} + {offset}")
        } else {
            let abs_off = offset.unsigned_abs();
            format!("{end_var} - {abs_off}")
        }
    } else {
        let tail = offset.saturating_add(1);
        if tail == 0 {
            format!("{stride} * ({end_var} - 1)")
        } else if tail > 0 {
            format!("{stride} * ({end_var} - 1) + {tail}")
        } else {
            let abs_tail = tail.unsigned_abs();
            format!("{stride} * ({end_var} - 1) - {abs_tail}")
        }
    }
}

/// Formats the starting index expression inside the narrowed slice for the
/// iterator view.
fn format_iter_start_expr(start: Interval, stride: i128, offset: i128) -> Option<String> {
    let base = stride.checked_mul(start.min)?.checked_add(offset)?;
    if base == 0 {
        Some(String::new())
    } else {
        Some(base.to_string())
    }
}

/// Builds the complete safe Rust-0 code block containing pre-loop slice
/// narrowing bindings and an iterator / zipped loop header.
fn emit_safe_rust0_loop(
    loop_spec: &LoopSpec,
    bindings: &[HoistedSliceBinding],
    requires_non_empty_guard: bool,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    let indent = if requires_non_empty_guard { "    " } else { "" };

    if requires_non_empty_guard {
        lines.push(format!(
            "if {} > {} {{",
            loop_spec.end_var, loop_spec.start.min
        ));
    }

    // Emit pre-loop slice narrowing statements (one per unique slice_ident).
    let mut emitted_narrowings: BTreeSet<String> = BTreeSet::new();
    for binding in bindings {
        if emitted_narrowings.insert(binding.slice_ident.clone()) {
            lines.push(format!("{indent}{}", binding.narrowing_stmt));
        }
    }

    // Build iterator pattern and zipped iterator expression.
    if bindings.len() == 1 {
        let b = &bindings[0];
        lines.push(format!(
            "{indent}for {} in {} {{",
            b.elem_ident, b.iter_expr
        ));
    } else {
        let mut pat = bindings[0].elem_ident.clone();
        let mut iter_chain = bindings[0].iter_expr.clone();
        for b in bindings.iter().skip(1) {
            pat = format!("({pat}, {})", b.elem_ident);
            iter_chain = format!("{iter_chain}.zip({})", b.iter_expr);
        }
        lines.push(format!("{indent}for {pat} in {iter_chain} {{"));
    }

    lines.push(format!(
        "{indent}    // Inner-loop bounds checks elided for `{}` (0 unsafe)",
        loop_spec.induction_var
    ));
    lines.push(format!("{indent}}}"));

    if requires_non_empty_guard {
        lines.push("}".to_string());
    }

    lines.join("\n")
}

/// Analyzes a counted loop with interval abstract interpretation and produces
/// a fail-closed [`BoundsHoistPlan`].
///
/// Proves whether every `arr[stride * i + offset]` remains strictly within
/// `0..hoisted_len` (and within `0..known_len.min` whenever `known_len` is
/// supplied). On success, emits safe `#![forbid(unsafe_code)]` Rust-0 pre-loop
/// slice narrowing (`let arr_slice = &arr[..hoisted_len];`) and an iterator or
/// lockstep zipped loop so LLVM statically eliminates 100% of inner-loop
/// bounds-check panic branches.
pub fn analyze_and_hoist_loop_bounds(loop_spec: &LoopSpec) -> BoundsHoistPlan {
    let mut rejections: Vec<HoistRejectionReason> = Vec::new();
    let mut access_proofs: BTreeMap<String, Vec<Interval>> = BTreeMap::new();

    if !is_valid_rust_ident(&loop_spec.induction_var) {
        rejections.push(HoistRejectionReason::InvalidIdentifier {
            ident: loop_spec.induction_var.clone(),
        });
    }
    if !is_valid_rust_ident(&loop_spec.end_var) {
        rejections.push(HoistRejectionReason::InvalidIdentifier {
            ident: loop_spec.end_var.clone(),
        });
    }
    if loop_spec.accesses.is_empty() {
        rejections.push(HoistRejectionReason::NoAccesses);
    }
    if loop_spec.start.is_bottom() {
        rejections.push(HoistRejectionReason::BottomBoundInterval {
            which: "start".to_string(),
        });
    }
    if loop_spec.end_interval.is_bottom() {
        rejections.push(HoistRejectionReason::BottomBoundInterval {
            which: "end_interval".to_string(),
        });
    }

    // Derive induction variable interval: i in [start.min, end_interval.max - 1].
    let induction_interval = if loop_spec.start.is_bottom() || loop_spec.end_interval.is_bottom() {
        Interval::BOTTOM
    } else if loop_spec.end_interval.max <= loop_spec.start.min {
        rejections.push(HoistRejectionReason::EmptyIterationDomain {
            start: loop_spec.start,
            end: loop_spec.end_interval,
        });
        Interval::BOTTOM
    } else {
        match loop_spec.end_interval.max.checked_sub(1) {
            Some(hi) => Interval::new(loop_spec.start.min, hi),
            None => {
                rejections.push(HoistRejectionReason::EmptyIterationDomain {
                    start: loop_spec.start,
                    end: loop_spec.end_interval,
                });
                Interval::BOTTOM
            }
        }
    };

    // Detect mutable aliasing conflicts per array name (deterministic BTreeMap).
    let mut access_counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for acc in &loop_spec.accesses {
        if !is_valid_rust_ident(&acc.array_name) {
            rejections.push(HoistRejectionReason::InvalidIdentifier {
                ident: acc.array_name.clone(),
            });
        }
        let entry = access_counts
            .entry(acc.array_name.clone())
            .or_insert((0, 0));
        entry.0 += 1;
        if acc.mode.is_mutable() {
            entry.1 += 1;
        }
    }
    for (array_name, (total, mutable)) in &access_counts {
        if *mutable > 0 && *total > 1 {
            rejections.push(HoistRejectionReason::MutableAliasingConflict {
                array_name: array_name.clone(),
            });
        }
    }

    // Evaluate interval bounds for every access when the induction domain is valid.
    let mut bindings: Vec<HoistedSliceBinding> = Vec::new();
    let mut per_array_occurrence: BTreeMap<String, usize> = BTreeMap::new();
    let mut requires_non_empty_guard = false;

    if !induction_interval.is_bottom() {
        for acc in &loop_spec.accesses {
            if acc.stride <= 0 {
                rejections.push(HoistRejectionReason::NonPositiveStride {
                    array_name: acc.array_name.clone(),
                    stride: acc.stride,
                });
                continue;
            }

            let stride_iv = Interval::point(acc.stride);
            let offset_iv = Interval::point(acc.offset);
            let scaled = stride_iv.mul(induction_interval);
            let access_iv = scaled.add(offset_iv);

            // Detect overflow to TOP when inputs were finite.
            if access_iv.is_top() && !induction_interval.is_top() {
                rejections.push(HoistRejectionReason::IndexArithmeticOverflow {
                    array_name: acc.array_name.clone(),
                    stride: acc.stride,
                    offset: acc.offset,
                });
                continue;
            }

            access_proofs
                .entry(acc.array_name.clone())
                .or_default()
                .push(access_iv);

            // Obligation 1: Prove index cannot underflow (< 0).
            if !access_iv.is_non_negative() {
                rejections.push(HoistRejectionReason::PotentialUnderflow {
                    array_name: acc.array_name.clone(),
                    access_interval: access_iv,
                });
                continue;
            }

            // Obligation 2: Derive finite exclusive upper bound `hoisted_len_bound = max + 1`.
            let hoisted_len_bound = match access_iv.max.checked_add(1) {
                Some(v) => v,
                None => {
                    rejections.push(HoistRejectionReason::IndexArithmeticOverflow {
                        array_name: acc.array_name.clone(),
                        stride: acc.stride,
                        offset: acc.offset,
                    });
                    continue;
                }
            };

            // Verify strict containment in `0..hoisted_len_bound`.
            if !access_iv.is_strictly_within(0, hoisted_len_bound) {
                rejections.push(HoistRejectionReason::IndexArithmeticOverflow {
                    array_name: acc.array_name.clone(),
                    stride: acc.stride,
                    offset: acc.offset,
                });
                continue;
            }

            // Obligation 3: When static array length is known, prove strict containment
            // in `0..known_len.min` (fail-closed if any length in known_len could overflow).
            if let Some(known_len) = acc.known_len
                && (known_len.is_bottom()
                    || !known_len.is_non_negative()
                    || !access_iv.is_strictly_within(0, known_len.min))
            {
                rejections.push(HoistRejectionReason::PotentialOverflow {
                    array_name: acc.array_name.clone(),
                    access_interval: access_iv,
                    known_len,
                });
                continue;
            }

            // Check whether a zero-trip guard is required to preserve panic equivalence.
            let may_be_zero_trip = loop_spec.end_interval.min <= loop_spec.start.max;
            if may_be_zero_trip && (acc.offset != 0 || acc.stride > 1) {
                requires_non_empty_guard = true;
            }

            let occ = per_array_occurrence
                .entry(acc.array_name.clone())
                .or_insert(0);
            let occ_idx = *occ;
            *occ += 1;

            let slice_ident = if occ_idx == 0 {
                format!("{}_slice", acc.array_name)
            } else {
                format!("{}_slice_{}", acc.array_name, occ_idx)
            };
            let elem_ident = if occ_idx == 0 {
                format!("{}_elem", acc.array_name)
            } else {
                format!("{}_elem_{}", acc.array_name, occ_idx)
            };

            let hoisted_len_expr =
                format_hoisted_len_expr(&loop_spec.end_var, acc.stride, acc.offset);
            let borrow_prefix = if acc.mode.is_mutable() { "&mut " } else { "&" };
            let narrowing_stmt = format!(
                "let {slice_ident} = {borrow_prefix}{}[..{hoisted_len_expr}];",
                acc.array_name
            );

            let iter_method = if acc.mode.is_mutable() {
                "iter_mut()"
            } else {
                "iter()"
            };

            let iter_start = match format_iter_start_expr(loop_spec.start, acc.stride, acc.offset) {
                Some(s) => s,
                None => {
                    rejections.push(HoistRejectionReason::IndexArithmeticOverflow {
                        array_name: acc.array_name.clone(),
                        stride: acc.stride,
                        offset: acc.offset,
                    });
                    continue;
                }
            };

            let base_iter = if iter_start.is_empty() {
                format!("{slice_ident}.{iter_method}")
            } else {
                format!("{slice_ident}[{iter_start}..].{iter_method}")
            };

            let iter_expr = if acc.stride == 1 {
                base_iter
            } else {
                format!("{base_iter}.step_by({})", acc.stride)
            };

            bindings.push(HoistedSliceBinding {
                array_name: acc.array_name.clone(),
                slice_ident,
                elem_ident,
                mode: acc.mode,
                stride: acc.stride,
                offset: acc.offset,
                access_interval: access_iv,
                hoisted_len_bound,
                hoisted_len_expr,
                narrowing_stmt,
                iter_expr,
            });
        }
    }

    if rejections.is_empty() && !bindings.is_empty() {
        let emitted = emit_safe_rust0_loop(loop_spec, &bindings, requires_non_empty_guard);
        let eliminated = bindings.len();
        BoundsHoistPlan {
            status: HoistStatus::Hoisted,
            induction_var: loop_spec.induction_var.clone(),
            induction_interval,
            requires_non_empty_guard,
            hoisted_bindings: bindings,
            access_proofs,
            emitted_rust0: Some(emitted),
            eliminated_bounds_checks: eliminated,
            rejection_reasons: Vec::new(),
        }
    } else {
        BoundsHoistPlan {
            status: HoistStatus::Rejected,
            induction_var: loop_spec.induction_var.clone(),
            induction_interval,
            requires_non_empty_guard: false,
            hoisted_bindings: Vec::new(),
            access_proofs,
            emitted_rust0: None,
            eliminated_bounds_checks: 0,
            rejection_reasons: rejections,
        }
    }
}

/// Runs loop-invariant slice-bound hoisting across a slice of loop
/// specifications and returns an aggregate deterministic report.
pub fn analyze_loop_batch(loops: &[LoopSpec]) -> BoundsHoistBatchReport {
    let mut plans: Vec<BoundsHoistPlan> = Vec::with_capacity(loops.len());
    let mut hoisted_loops = 0usize;
    let mut rejected_loops = 0usize;
    let mut eliminated_inner_bounds_checks = 0usize;

    for loop_spec in loops {
        let plan = analyze_and_hoist_loop_bounds(loop_spec);
        if plan.is_hoisted() {
            hoisted_loops += 1;
            eliminated_inner_bounds_checks += plan.eliminated_bounds_checks;
        } else {
            rejected_loops += 1;
        }
        plans.push(plan);
    }

    BoundsHoistBatchReport {
        total_loops: loops.len(),
        hoisted_loops,
        rejected_loops,
        eliminated_inner_bounds_checks,
        plans,
    }
}

// ============================================================================
// 5. Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interval_lattice_and_arithmetic() {
        let a = Interval::new(2, 5);
        let b = Interval::new(4, 10);

        assert_eq!(a.join(b), Interval::new(2, 10));
        assert_eq!(a.meet(b), Interval::new(4, 5));
        assert_eq!(a.join(Interval::BOTTOM), a);
        assert_eq!(a.meet(Interval::BOTTOM), Interval::BOTTOM);
        assert!(Interval::new(5, 2).is_bottom());

        assert_eq!(a.add(b), Interval::new(6, 15));
        assert_eq!(a.sub(b), Interval::new(-8, 1));
        assert_eq!(
            Interval::new(-2, 3).mul(Interval::new(-4, 5)),
            Interval::new(-12, 15)
        );
        assert_eq!(Interval::new(-3, 7).neg(), Interval::new(-7, 3));

        // Sound overflow widening to TOP.
        assert_eq!(
            Interval::point(i128::MAX).add(Interval::point(1)),
            Interval::TOP
        );
        assert_eq!(
            Interval::point(i128::MAX).mul(Interval::point(2)),
            Interval::TOP
        );

        // Predicates.
        assert!(Interval::new(0, 9).is_non_negative());
        assert!(!Interval::new(-1, 9).is_non_negative());
        assert!(!Interval::BOTTOM.is_non_negative());
        assert!(Interval::new(0, 9).is_strictly_within(0, 10));
        assert!(!Interval::new(0, 10).is_strictly_within(0, 10));
        assert!(!Interval::new(-1, 5).is_strictly_within(0, 10));

        // Widening.
        assert_eq!(
            Interval::new(0, 4).widen(Interval::new(0, 8)),
            Interval::new(0, i128::MAX)
        );
    }

    #[test]
    fn test_safe_single_array_hoist() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(0),
            end_var: "n".to_string(),
            end_interval: Interval::new(1, 1024),
            accesses: vec![SliceAccess::read("arr", 0).with_known_len(Interval::point(1024))],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(plan.is_hoisted());
        assert_eq!(plan.induction_interval, Interval::new(0, 1023));
        assert_eq!(plan.eliminated_bounds_checks, 1);
        assert!(!plan.requires_non_empty_guard);
        assert_eq!(plan.hoisted_bindings.len(), 1);
        assert_eq!(
            plan.hoisted_bindings[0].narrowing_stmt,
            "let arr_slice = &arr[..n];"
        );
        assert_eq!(plan.hoisted_bindings[0].iter_expr, "arr_slice.iter()");

        let code = plan.emitted_rust0.as_deref().unwrap_or("");
        assert!(code.contains("let arr_slice = &arr[..n];"));
        assert!(code.contains("for arr_elem in arr_slice.iter()"));
    }

    #[test]
    fn test_safe_offset_plus_one_hoist() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(0),
            end_var: "n".to_string(),
            end_interval: Interval::new(1, 63),
            accesses: vec![SliceAccess::read("buf", 1).with_known_len(Interval::point(64))],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(plan.is_hoisted());
        assert_eq!(
            plan.hoisted_bindings[0].access_interval,
            Interval::new(1, 63)
        );
        assert_eq!(plan.hoisted_bindings[0].hoisted_len_bound, 64);
        assert_eq!(plan.hoisted_bindings[0].hoisted_len_expr, "n + 1");
        assert_eq!(
            plan.hoisted_bindings[0].narrowing_stmt,
            "let buf_slice = &buf[..n + 1];"
        );
        assert_eq!(plan.hoisted_bindings[0].iter_expr, "buf_slice[1..].iter()");
    }

    #[test]
    fn test_unsafe_negative_offset_rejected() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(0),
            end_var: "n".to_string(),
            end_interval: Interval::new(1, 32),
            accesses: vec![SliceAccess::read("arr", -1).with_known_len(Interval::point(32))],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(!plan.is_hoisted());
        assert_eq!(plan.status, HoistStatus::Rejected);
        assert_eq!(plan.eliminated_bounds_checks, 0);
        assert!(plan.emitted_rust0.is_none());
        assert_eq!(
            plan.rejection_reasons,
            vec![HoistRejectionReason::PotentialUnderflow {
                array_name: "arr".to_string(),
                access_interval: Interval::new(-1, 30),
            }]
        );
    }

    #[test]
    fn test_safe_negative_offset_with_shifted_start() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(1),
            end_var: "n".to_string(),
            end_interval: Interval::new(2, 32),
            accesses: vec![SliceAccess::read("prev", -1).with_known_len(Interval::point(32))],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(plan.is_hoisted());
        assert_eq!(
            plan.hoisted_bindings[0].access_interval,
            Interval::new(0, 30)
        );
        assert_eq!(
            plan.hoisted_bindings[0].narrowing_stmt,
            "let prev_slice = &prev[..n - 1];"
        );
        assert_eq!(plan.hoisted_bindings[0].iter_expr, "prev_slice.iter()");
    }

    #[test]
    fn test_unsafe_upper_bound_overflow_rejected() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(0),
            end_var: "n".to_string(),
            end_interval: Interval::new(1, 64),
            accesses: vec![SliceAccess::read("buf", 1).with_known_len(Interval::point(64))],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(!plan.is_hoisted());
        assert!(plan.emitted_rust0.is_none());
        assert_eq!(
            plan.rejection_reasons,
            vec![HoistRejectionReason::PotentialOverflow {
                array_name: "buf".to_string(),
                access_interval: Interval::new(1, 64),
                known_len: Interval::point(64),
            }]
        );
    }

    #[test]
    fn test_multi_array_lockstep_zip_hoist() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(0),
            end_var: "n".to_string(),
            end_interval: Interval::new(0, 256),
            accesses: vec![
                SliceAccess::read("lhs", 0).with_known_len(Interval::new(256, 512)),
                SliceAccess::read("rhs", 0).with_known_len(Interval::new(256, 512)),
                SliceAccess::write("out", 0).with_known_len(Interval::new(256, 512)),
            ],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(plan.is_hoisted());
        assert_eq!(plan.eliminated_bounds_checks, 3);
        assert!(!plan.requires_non_empty_guard);

        let code = plan.emitted_rust0.as_deref().unwrap_or("");
        assert!(code.contains("let lhs_slice = &lhs[..n];"));
        assert!(code.contains("let rhs_slice = &rhs[..n];"));
        assert!(code.contains("let out_slice = &mut out[..n];"));
        assert!(code.contains(
            "for ((lhs_elem, rhs_elem), out_elem) in lhs_slice.iter().zip(rhs_slice.iter()).zip(out_slice.iter_mut())"
        ));
    }

    #[test]
    fn test_mutable_aliasing_conflict_rejected() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(0),
            end_var: "n".to_string(),
            end_interval: Interval::new(1, 16),
            accesses: vec![
                SliceAccess::read("data", 0).with_known_len(Interval::point(32)),
                SliceAccess::write("data", 1).with_known_len(Interval::point(32)),
            ],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(!plan.is_hoisted());
        assert!(plan.emitted_rust0.is_none());
        assert_eq!(
            plan.rejection_reasons,
            vec![HoistRejectionReason::MutableAliasingConflict {
                array_name: "data".to_string(),
            }]
        );
    }

    #[test]
    fn test_strided_access_emits_zero_trip_guard() {
        let spec = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(0),
            end_var: "n".to_string(),
            end_interval: Interval::new(0, 16),
            accesses: vec![
                SliceAccess::read("samples", 0)
                    .with_stride(2)
                    .with_known_len(Interval::point(32)),
            ],
        };

        let plan = analyze_and_hoist_loop_bounds(&spec);
        assert!(plan.is_hoisted());
        assert!(plan.requires_non_empty_guard);
        assert_eq!(
            plan.hoisted_bindings[0].access_interval,
            Interval::new(0, 30)
        );
        assert_eq!(plan.hoisted_bindings[0].hoisted_len_bound, 31);

        let code = plan.emitted_rust0.as_deref().unwrap_or("");
        assert!(code.starts_with("if n > 0 {"));
        assert!(code.contains("let samples_slice = &samples[..2 * (n - 1) + 1];"));
        assert!(code.contains("samples_slice.iter().step_by(2)"));
    }

    #[test]
    fn test_empty_domain_and_batch_report() {
        let empty_loop = LoopSpec {
            induction_var: "i".to_string(),
            start: Interval::point(10),
            end_var: "n".to_string(),
            end_interval: Interval::new(0, 10),
            accesses: vec![SliceAccess::read("arr", 0)],
        };
        let valid_loop = LoopSpec {
            induction_var: "j".to_string(),
            start: Interval::point(0),
            end_var: "m".to_string(),
            end_interval: Interval::new(1, 128),
            accesses: vec![SliceAccess::read("src", 0), SliceAccess::write("dst", 0)],
        };

        let report = analyze_loop_batch(&[empty_loop, valid_loop]);
        assert_eq!(report.total_loops, 2);
        assert_eq!(report.hoisted_loops, 1);
        assert_eq!(report.rejected_loops, 1);
        assert_eq!(report.eliminated_inner_bounds_checks, 2);
        assert!(!report.plans[0].is_hoisted());
        assert!(report.plans[1].is_hoisted());
    }
}
