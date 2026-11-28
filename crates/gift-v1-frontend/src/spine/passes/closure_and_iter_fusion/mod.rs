// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

//! Zero-Allocation Iterator Pipeline Fusion (Loop Deforestation) &
//! Minimal Closure Capture Analyzer (`p1_closure_and_iter_fusion`).
//!
//! Operates deterministically over [`crate::Program`] using exclusively ordered
//! collections (`BTreeMap`, `BTreeSet`, `Vec`) with `#![forbid(unsafe_code)]`.
//!
//! Two core P-1 middle-end passes:
//!
//!   **Iterator Pipeline Fusion (Loop Deforestation)**:
//!
//!   Scans `&crate::Program` for chained `.filter()` / `.map()` / `.take()` /
//!      `.fold()` (as well as `.filter_map()`, `.flat_map()`, `.skip()`, `.sum()`,
//!      `.count()`, `.any()`, `.all()`, `.for_each()`, `.collect()`) and `|>` pipe
//!      chains (including single-use `let`-bound pipeline chains inside blocks).
//!
//!   Fuses each chain into a single bounded, zero-intermediate-`Vec` loop plan
//!      ([`FusedIterPipeline`]), tracking `fused_iter_pipelines` and
//!      `eliminated_intermediate_vecs`.
//!
//!   **Minimal Closure Capture Analysis**:
//!
//!   Identifies explicit closures, HOF iterator callbacks, and boxed dynamic
//!      closure wrappers across functions and `design` transitions.
//!
//!   Classifies every captured free variable into the minimal-privilege lattice
//!      [`CaptureMode`]: `ByCopy` < `BySharedRef` < `ByMutRef` < `ByMove`,
//!      deriving the tightest static Rust trait bound (`Fn` / `FnMut` / `FnOnce`).
//!
//!   Eliminates unnecessary `.clone()` calls on `Copy` and read-only borrowed
//!      captures and devirtualizes `Box<dyn Fn>` wrappers into zero-cost static
//!      monomorphized closures.

mod analyzer;
mod ast_utils;
mod closure_scanner;
mod pipeline_helpers;
mod type_context;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Program;

use self::analyzer::FusionAndCaptureAnalyzer;
use self::type_context::ProgramTypeContext;

/// Maximum byte size for an all-`Copy` record to be captured via [`CaptureMode::ByCopy`]
/// rather than [`CaptureMode::BySharedRef`].
pub const SMALL_COPY_CAPTURE_MAX_BYTES: usize = 24;

// ============================================================================
// Public Types: Iterator Pipeline Fusion (Loop Deforestation)
// ============================================================================

/// Kind of iterator adapter or terminal consumer in a fused pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum IterStageKind {
    Filter,
    FilterMap,
    Map,
    FlatMap,
    Take,
    Skip,
    Fold,
    Sum,
    Count,
    Any,
    All,
    ForEach,
    Collect,
}

impl IterStageKind {
    /// Returns `true` if this stage terminates an iterator chain.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Fold
                | Self::Sum
                | Self::Count
                | Self::Any
                | Self::All
                | Self::ForEach
                | Self::Collect
        )
    }

    /// Maps a terminal stage kind to its [`IterTerminalKind`].
    pub fn to_terminal_kind(self) -> IterTerminalKind {
        match self {
            Self::Fold => IterTerminalKind::Fold,
            Self::Sum => IterTerminalKind::Sum,
            Self::Count => IterTerminalKind::Count,
            Self::Any => IterTerminalKind::Any,
            Self::All => IterTerminalKind::All,
            Self::ForEach => IterTerminalKind::ForEach,
            Self::Collect => IterTerminalKind::Collect,
            Self::Filter
            | Self::FilterMap
            | Self::Map
            | Self::FlatMap
            | Self::Take
            | Self::Skip => IterTerminalKind::LazyStream,
        }
    }

    /// Canonical lowercase stage name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Filter => "filter",
            Self::FilterMap => "filter_map",
            Self::Map => "map",
            Self::FlatMap => "flat_map",
            Self::Take => "take",
            Self::Skip => "skip",
            Self::Fold => "fold",
            Self::Sum => "sum",
            Self::Count => "count",
            Self::Any => "any",
            Self::All => "all",
            Self::ForEach => "for_each",
            Self::Collect => "collect",
        }
    }
}

/// Terminal reduction or sink of a fused iterator pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum IterTerminalKind {
    Fold,
    Sum,
    Count,
    Any,
    All,
    ForEach,
    Collect,
    LazyStream,
}

/// Static totality bound for a fused single-pass loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoopBoundSpec {
    /// Statically bounded iteration cap (e.g., from `.take(k)` or constant range).
    StaticCap(i128),
    /// Bounded by the finite length of the source expression.
    SourceLength(String),
}

/// A single stage inside a [`FusedIterPipeline`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FusedIterStage {
    pub kind: IterStageKind,
    pub op_name: String,
    pub binders: Vec<String>,
    pub expr_summary: String,
    pub fold_init: Option<String>,
    pub static_take_cap: Option<i128>,
    pub from_pipe: bool,
}

/// Monotone 4-point effect-purity lattice governing iterator deforestation fusion:
/// `Pure < ReadOnly < LocalMut < ExternalPort` (height 4).
///
/// Deforestation fusion is permitted ONLY when `joined_purity <= EffectPurityLattice::ReadOnly`
/// and no short-circuiting stage exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EffectPurityLattice {
    /// Side-effect-free computation over literals, local bindings, and pure callees.
    Pure,
    /// Reads outer-scope or immutable reference state without mutating or performing effects.
    ReadOnly,
    /// Mutates captured outer state or invokes a local mutating operation (`ByMutRef`/`FnMut`).
    LocalMut,
    /// Performs an algebraic effect (`Expr::Perform`), declares non-empty `FnDecl.effects`,
    /// or calls an external I/O / port operation.
    ExternalPort,
}

impl EffectPurityLattice {
    /// Monotone lattice join (`max` in `Pure < ReadOnly < LocalMut < ExternalPort`).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::ExternalPort, _) | (_, Self::ExternalPort) => Self::ExternalPort,
            (Self::LocalMut, _) | (_, Self::LocalMut) => Self::LocalMut,
            (Self::ReadOnly, _) | (_, Self::ReadOnly) => Self::ReadOnly,
            (Self::Pure, Self::Pure) => Self::Pure,
        }
    }

    /// Returns `true` iff this purity level permits single-pass deforestation fusion
    /// (`self <= EffectPurityLattice::ReadOnly`).
    #[must_use]
    pub const fn is_fusion_eligible(self) -> bool {
        matches!(self, Self::Pure | Self::ReadOnly)
    }

    /// Lifts a closure [`CaptureMode`] into the effect-purity lattice.
    #[must_use]
    pub const fn from_capture_mode(mode: CaptureMode) -> Self {
        match mode {
            CaptureMode::ByCopy => Self::Pure,
            CaptureMode::BySharedRef => Self::ReadOnly,
            CaptureMode::ByMutRef | CaptureMode::ByMove => Self::LocalMut,
        }
    }
}

/// Reason why a candidate iterator or `|>` pipe chain was rejected by the
/// D5/D6 `GATED_MECHANIZE` fusion gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FusionGateRejection {
    /// Stage or callback performs an effect or invokes a side-effecting sink (e.g. `ForEach`).
    ImpureEffect,
    /// Stage callback mutably captures an outer variable (`ByMutRef` / `FnMut`).
    MutableCapture,
    /// Pipeline contains a short-circuiting stage or consumer (`Take`, `Any`, `All`).
    ShortCircuitingStage,
    /// Pipeline contains `FlatMap`, which is not eligible for 1-to-1 single-pass fusion.
    UnsupportedFlatMap,
}

/// Record of a candidate iterator/pipe chain rejected by the D5/D6 fusion gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedIterPipeline {
    pub function_name: String,
    pub source_expr: String,
    pub reason: FusionGateRejection,
}

/// A single-pass, bounded, zero-intermediate-`Vec` fused loop plan produced by
/// Loop Deforestation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FusedIterPipeline {
    pub pipeline_id: String,
    pub function_name: String,
    pub source_expr: String,
    pub stages: Vec<FusedIterStage>,
    pub terminal: IterTerminalKind,
    pub bound: LoopBoundSpec,
    pub eliminated_intermediate_vecs: usize,
    pub zero_heap_alloc: bool,
    pub effect_purity: EffectPurityLattice,
    pub fused_loop_plan_rust: String,
}

// ============================================================================
// Public Types: Minimal Closure Capture Analysis
// ============================================================================

/// Minimal-privilege capture classification for a closure's free variable.
///
/// Ordered from least restrictive to most restrictive:
/// `ByCopy < BySharedRef < ByMutRef < ByMove`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CaptureMode {
    /// Small `Copy` scalar or all-`Copy` value captured by register copy (`Fn`).
    ByCopy,
    /// Non-`Copy` value captured via immutable borrow `&T` (`Fn`, zero `.clone()`).
    BySharedRef,
    /// Variable mutated inside the closure via exclusive borrow `&mut T` (`FnMut`).
    ByMutRef,
    /// Non-`Copy` variable consumed or escaping its defining scope (`FnOnce`, move).
    ByMove,
}

impl CaptureMode {
    /// Corresponding minimum Rust closure trait required by this capture mode.
    pub fn required_trait(self) -> ClosureTraitKind {
        match self {
            Self::ByCopy | Self::BySharedRef => ClosureTraitKind::Fn,
            Self::ByMutRef => ClosureTraitKind::FnMut,
            Self::ByMove => ClosureTraitKind::FnOnce,
        }
    }
}

/// Static Rust closure trait bound derived from minimal captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ClosureTraitKind {
    Fn,
    FnMut,
    FnOnce,
}

impl ClosureTraitKind {
    /// Derives the tightest trait bound across all captured free variables.
    pub fn from_captures(captures: &BTreeMap<String, CaptureMode>) -> Self {
        let mut kind = Self::Fn;
        for mode in captures.values() {
            let req = mode.required_trait();
            if req > kind {
                kind = req;
            }
        }
        kind
    }

    /// Canonical Rust trait name.
    pub fn rust_trait_name(self) -> &'static str {
        match self {
            Self::Fn => "Fn",
            Self::FnMut => "FnMut",
            Self::FnOnce => "FnOnce",
        }
    }
}

/// Static monomorphized dispatch lowering for a closure (zero `Box<dyn Fn>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ClosureDispatchKind {
    /// Closure captures zero outer variables and lowers to a zero-sized `fn` item.
    ZeroSizedFnItem,
    /// Closure lowers to a concrete unboxed static `impl Fn`/`FnMut`/`FnOnce`.
    StaticMonomorphized,
}

/// Detailed minimal-capture analysis record for a single free variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedVarDetail {
    pub name: String,
    pub inferred_type: String,
    pub is_copy: bool,
    pub is_read: bool,
    pub is_mutated: bool,
    pub is_consumed: bool,
    pub mode: CaptureMode,
    pub redundant_clones_eliminated: usize,
}

/// Complete minimal-capture and static-dispatch plan for one closure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosureCapturePlan {
    pub closure_id: String,
    pub function_name: String,
    pub params: Vec<String>,
    pub captures: BTreeMap<String, CaptureMode>,
    pub capture_details: Vec<CapturedVarDetail>,
    pub trait_kind: ClosureTraitKind,
    pub dispatch_kind: ClosureDispatchKind,
    pub escapes_defining_scope: bool,
    pub eliminated_clones: usize,
    pub eliminated_dyn_fn_boxes: usize,
    pub rust_signature_hint: String,
}

// ============================================================================
// Public Report & Entrypoint
// ============================================================================

/// Combined deterministic report emitted by [`analyze_p1_closures_and_iter_fusion`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1ClosureIterFusionReport {
    /// Number of iterator pipelines fused into single-pass bounded loops.
    pub fused_iter_pipelines: usize,
    /// Total intermediate `Vec` allocations eliminated by loop deforestation.
    pub eliminated_intermediate_vecs: usize,
    /// Detailed fused loop plans in deterministic discovery order.
    pub pipelines: Vec<FusedIterPipeline>,
    /// Candidate pipelines rejected by the D5/D6 purity / non-short-circuiting fusion gate.
    pub rejected_pipelines: Vec<RejectedIterPipeline>,
    /// Number of closures analyzed for minimal capture.
    pub analyzed_closures: usize,
    /// Detailed per-closure capture and static-dispatch plans.
    pub closures: Vec<ClosureCapturePlan>,
    /// Histogram of capture modes across all captured variables.
    pub capture_mode_counts: BTreeMap<CaptureMode, usize>,
    /// Histogram of inferred Rust closure trait bounds (`Fn`, `FnMut`, `FnOnce`).
    pub closure_trait_counts: BTreeMap<ClosureTraitKind, usize>,
    /// Total redundant `.clone()` calls eliminated across all closures.
    pub eliminated_clones: usize,
    /// Total `Box<dyn Fn>` virtual dispatch wrappers devirtualized.
    pub eliminated_dyn_fn_boxes: usize,
    /// `true` when zero `Box<dyn Fn>` remain and every fused pipeline avoids intermediate `Vec`s.
    pub zero_alloc_and_zero_dyn_dispatch: bool,
}

impl P1ClosureIterFusionReport {
    /// Returns `true` if every discovered fused pipeline has zero heap allocations.
    pub fn all_pipelines_zero_heap(&self) -> bool {
        self.pipelines.iter().all(|p| p.zero_heap_alloc)
    }

    /// Returns the number of captured variables classified with `mode`.
    pub fn capture_mode_count(&self, mode: CaptureMode) -> usize {
        self.capture_mode_counts.get(&mode).copied().unwrap_or(0)
    }

    /// Returns the number of closures lowered to `kind`.
    pub fn trait_kind_count(&self, kind: ClosureTraitKind) -> usize {
        self.closure_trait_counts.get(&kind).copied().unwrap_or(0)
    }
}

/// Analyzes a P-1 [`Program`] for zero-allocation iterator pipeline fusion
/// (loop deforestation) and minimal closure capture classification.
pub fn analyze_p1_closures_and_iter_fusion(program: &Program) -> P1ClosureIterFusionReport {
    let prog_ctx = ProgramTypeContext::from_program(program);
    let fn_purity = self::pipeline_helpers::compute_program_effect_purity(program);
    let mut analyzer = FusionAndCaptureAnalyzer::new(prog_ctx, fn_purity);

    for func in &program.functions {
        analyzer.analyze_function(func);
    }
    for design in &program.designs {
        analyzer.analyze_design(design);
    }

    analyzer.into_report()
}

