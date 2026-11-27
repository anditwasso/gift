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
//! 1. **Iterator Pipeline Fusion (Loop Deforestation)**:
//!    - Scans `&crate::Program` for chained `.filter()` / `.map()` / `.take()` /
//!      `.fold()` (as well as `.filter_map()`, `.flat_map()`, `.skip()`, `.sum()`,
//!      `.count()`, `.any()`, `.all()`, `.for_each()`, `.collect()`) and `|>` pipe
//!      chains (including single-use `let`-bound pipeline chains inside blocks).
//!    - Fuses each chain into a single bounded, zero-intermediate-`Vec` loop plan
//!      ([`FusedIterPipeline`]), tracking `fused_iter_pipelines` and
//!      `eliminated_intermediate_vecs`.
//! 2. **Minimal Closure Capture Analysis**:
//!    - Identifies explicit closures, HOF iterator callbacks, and boxed dynamic
//!      closure wrappers across functions and `design` transitions.
//!    - Classifies every captured free variable into the minimal-privilege lattice
//!      [`CaptureMode`]: `ByCopy` < `BySharedRef` < `ByMutRef` < `ByMove`,
//!      deriving the tightest static Rust trait bound (`Fn` / `FnMut` / `FnOnce`).
//!    - Eliminates unnecessary `.clone()` calls on `Copy` and read-only borrowed
//!      captures and devirtualizes `Box<dyn Fn>` wrappers into zero-cost static
//!      monomorphized closures.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{BinOp, Block, DesignDecl, Expr, FnDecl, Program, Stmt, Type};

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
    let mut analyzer = FusionAndCaptureAnalyzer::new(prog_ctx);

    for func in &program.functions {
        analyzer.analyze_function(func);
    }
    for design in &program.designs {
        analyzer.analyze_design(design);
    }

    analyzer.into_report()
}

// ============================================================================
// Internal Type & Copy-Semantics Context
// ============================================================================

struct ProgramTypeContext {
    fn_names: BTreeSet<String>,
    fn_ret_types: BTreeMap<String, Type>,
    enum_names: BTreeSet<String>,
    record_fields: BTreeMap<String, Vec<(String, Type)>>,
    effect_names: BTreeSet<String>,
}

impl ProgramTypeContext {
    fn from_program(program: &Program) -> Self {
        let mut fn_names = BTreeSet::new();
        let mut fn_ret_types = BTreeMap::new();
        for f in &program.functions {
            fn_names.insert(f.name.clone());
            fn_ret_types.insert(f.name.clone(), f.ret_ty.clone());
        }

        let mut enum_names = BTreeSet::new();
        for e in &program.enums {
            enum_names.insert(e.name.clone());
        }

        let mut record_fields = BTreeMap::new();
        for r in &program.records {
            let fields = r
                .fields
                .iter()
                .map(|field| (field.name.clone(), field.ty.clone()))
                .collect();
            record_fields.insert(r.name.clone(), fields);
        }

        let mut effect_names = BTreeSet::new();
        for eff in &program.effects {
            effect_names.insert(eff.name.clone());
        }

        Self {
            fn_names,
            fn_ret_types,
            enum_names,
            record_fields,
            effect_names,
        }
    }

    fn is_global_symbol(&self, name: &str) -> bool {
        self.fn_names.contains(name)
            || self.enum_names.contains(name)
            || self.effect_names.contains(name)
            || self.record_fields.contains_key(name)
            || is_builtin_symbol(name)
    }

    fn is_copy_type(&self, ty: &Type) -> bool {
        let mut visited = BTreeSet::new();
        self.is_copy_type_inner(ty, &mut visited)
            && self.estimate_type_size(ty, &mut BTreeSet::new()) <= SMALL_COPY_CAPTURE_MAX_BYTES
    }

    fn is_copy_type_inner(&self, ty: &Type, visited: &mut BTreeSet<String>) -> bool {
        match ty {
            Type::Int | Type::Bool => true,
            Type::Named(name) => {
                if is_copy_scalar_name(name) || self.enum_names.contains(name) {
                    return true;
                }
                if is_heap_type_name(name) {
                    return false;
                }
                if let Some(fields) = self.record_fields.get(name) {
                    if !visited.insert(name.clone()) {
                        return false;
                    }
                    let all_copy = fields
                        .iter()
                        .all(|(_, fty)| self.is_copy_type_inner(fty, visited));
                    visited.remove(name);
                    return all_copy;
                }
                false
            }
            Type::Generic { name, args } => match name.as_str() {
                "Option" | "Result" => args
                    .iter()
                    .all(|arg| self.is_copy_type_inner(arg, visited)),
                _ => false,
            },
        }
    }

    fn estimate_type_size(&self, ty: &Type, visited: &mut BTreeSet<String>) -> usize {
        match ty {
            Type::Bool => 1,
            Type::Int => 8,
            Type::Named(name) => match name.as_str() {
                "Bool" | "U8" | "I8" | "Unit" | "()" => 1,
                "U16" | "I16" => 2,
                "U32" | "I32" => 4,
                "U64" | "I64" | "Int" | "Decimal" | "Duration" => 8,
                "U128" | "I128" => 16,
                "String" | "Vec" | "BTreeMap" | "BTreeSet" | "Bytes" | "Buffer" => 24,
                other => {
                    if self.enum_names.contains(other) {
                        1
                    } else if let Some(fields) = self.record_fields.get(other) {
                        if !visited.insert(other.to_string()) {
                            return 32;
                        }
                        let mut total = 0usize;
                        for (_, fty) in fields {
                            total = total.saturating_add(self.estimate_type_size(fty, visited));
                        }
                        visited.remove(other);
                        total
                    } else {
                        24
                    }
                }
            },
            Type::Generic { name, args } => match name.as_str() {
                "Option" => args
                    .first()
                    .map_or(8, |inner| self.estimate_type_size(inner, visited).saturating_add(8)),
                "Result" => {
                    let mut max_arg = 0usize;
                    for a in args {
                        let sz = self.estimate_type_size(a, visited);
                        if sz > max_arg {
                            max_arg = sz;
                        }
                    }
                    max_arg.saturating_add(8)
                }
                _ => 24,
            },
        }
    }

    fn infer_expr_type(&self, expr: &Expr, env: &ScopeEnv) -> Option<Type> {
        match expr {
            Expr::IntLit(_) => Some(Type::Int),
            Expr::DecimalLit { .. } => Some(Type::Named("Decimal".to_string())),
            Expr::DurationLit { .. } => Some(Type::Named("Duration".to_string())),
            Expr::BoolLit(_) => Some(Type::Bool),
            Expr::StrLit(_) => Some(Type::Named("String".to_string())),
            Expr::Var(name) => env.lookup(name).and_then(|v| v.ty.clone()),
            Expr::UnaryNeg(_) => Some(Type::Int),
            Expr::UnaryNot(_) => Some(Type::Bool),
            Expr::BinOp { op, .. } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => Some(Type::Bool),
                BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul => Some(Type::Int),
            },
            Expr::If { then_expr, .. } => self.infer_expr_type(then_expr, env),
            Expr::Call { name, args } => {
                if let Some(ret) = self.fn_ret_types.get(name) {
                    return Some(ret.clone());
                }
                let lower = last_segment(name);
                match lower {
                    "vec_new" | "new_vec" | "collect" | "to_vec" => Some(Type::Generic {
                        name: "Vec".to_string(),
                        args: vec![Type::Int],
                    }),
                    "map_new" | "btree_map_new" => Some(Type::Generic {
                        name: "BTreeMap".to_string(),
                        args: vec![Type::Int, Type::Int],
                    }),
                    "clone" => args.first().and_then(|a| self.infer_expr_type(a, env)),
                    "len" | "count" | "sum" => Some(Type::Int),
                    "any" | "all" | "is_empty" | "contains" => Some(Type::Bool),
                    _ => None,
                }
            }
            Expr::Perform { .. } => None,
            Expr::RecordLit { type_name, .. } => Some(Type::Named(type_name.clone())),
            Expr::FieldAccess { target, field } => {
                if let Some(Type::Named(rec_name)) = self.infer_expr_type(target, env) {
                    if let Some(fields) = self.record_fields.get(&rec_name) {
                        for (fname, fty) in fields {
                            if fname == field {
                                return Some(fty.clone());
                            }
                        }
                    }
                }
                None
            }
            Expr::EnumVariant { enum_name, .. } => Some(Type::Named(enum_name.clone())),
            Expr::Match { arms, .. } => arms.first().and_then(|arm| self.infer_expr_type(&arm.body, env)),
            Expr::Block(blk) => blk
                .tail
                .as_deref()
                .and_then(|t| self.infer_expr_type(t, env)),
        }
    }
}

fn is_copy_scalar_name(name: &str) -> bool {
    matches!(
        name,
        "Int"
            | "Bool"
            | "U8"
            | "U16"
            | "U32"
            | "U64"
            | "U128"
            | "I8"
            | "I16"
            | "I32"
            | "I64"
            | "I128"
            | "Decimal"
            | "Duration"
            | "Unit"
            | "()"
    )
}

fn is_heap_type_name(name: &str) -> bool {
    matches!(
        name,
        "String" | "Vec" | "BTreeMap" | "BTreeSet" | "Bytes" | "Buffer" | "DynFn"
    ) || name.starts_with("Box<")
        || name.contains("dyn Fn")
}

fn is_dyn_fn_type(ty: &Type) -> bool {
    match ty {
        Type::Named(n) => {
            n.contains("dyn Fn") || n == "DynFn" || n.starts_with("Box<dyn")
        }
        Type::Generic { name, args } => {
            if name == "Box" {
                args.iter().any(is_dyn_fn_type)
            } else {
                name.contains("DynFn")
            }
        }
        Type::Int | Type::Bool => false,
    }
}

fn is_builtin_symbol(name: &str) -> bool {
    matches!(
        name,
        "filter"
            | "filter_map"
            | "map"
            | "flat_map"
            | "take"
            | "take_while"
            | "limit"
            | "skip"
            | "skip_while"
            | "fold"
            | "reduce"
            | "sum"
            | "count"
            | "any"
            | "all"
            | "for_each"
            | "collect"
            | "to_vec"
            | "pipe"
            | "|>"
            | "closure"
            | "lambda"
            | "fn"
            | "clone"
            | "drop"
            | "consume"
            | "move"
            | "len"
            | "get"
            | "push"
            | "insert"
            | "remove"
            | "pop"
            | "clear"
            | "set"
            | "is_empty"
            | "contains"
            | "into_iter"
            | "Box::new"
            | "box_dyn_fn"
            | "dyn_fn"
            | "to_dyn_fn"
            | "boxed_closure"
            | "box_closure"
            | "true"
            | "false"
    )
}

// ============================================================================
// Lexical Scope Environment
// ============================================================================

#[derive(Debug, Clone)]
struct VarInfo {
    ty: Option<Type>,
    is_copy: bool,
    is_local: bool,
    cloned_from: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct ScopeEnv {
    frames: Vec<BTreeMap<String, VarInfo>>,
}

impl ScopeEnv {
    fn push_frame(&mut self) {
        self.frames.push(BTreeMap::new());
    }

    fn pop_frame(&mut self) {
        self.frames.pop();
    }

    fn insert(&mut self, name: String, info: VarInfo) {
        if let Some(frame) = self.frames.last_mut() {
            frame.insert(name, info);
        }
    }

    fn lookup(&self, name: &str) -> Option<&VarInfo> {
        for frame in self.frames.iter().rev() {
            if let Some(info) = frame.get(name) {
                return Some(info);
            }
        }
        None
    }
}

// ============================================================================
// Raw Pipeline Representation (Internal)
// ============================================================================

#[derive(Debug, Clone)]
struct RawPipeline {
    source_expr: String,
    source_ast: Option<Expr>,
    stages: Vec<FusedIterStage>,
    callback_exprs: Vec<CallbackSite>,
    has_pipe_syntax: bool,
}

#[derive(Debug, Clone)]
struct CallbackSite {
    stage_kind: IterStageKind,
    expr: Expr,
}

// ============================================================================
// Core Analyzer Engine
// ============================================================================

struct FusionAndCaptureAnalyzer {
    ctx: ProgramTypeContext,
    pipelines: Vec<FusedIterPipeline>,
    closures: Vec<ClosureCapturePlan>,
    extra_eliminated_dyn_boxes: usize,
    extra_eliminated_clones: usize,
}

impl FusionAndCaptureAnalyzer {
    fn new(ctx: ProgramTypeContext) -> Self {
        Self {
            ctx,
            pipelines: Vec::new(),
            closures: Vec::new(),
            extra_eliminated_dyn_boxes: 0,
            extra_eliminated_clones: 0,
        }
    }

    fn analyze_function(&mut self, func: &FnDecl) {
        let mut env = ScopeEnv::default();
        env.push_frame();

        for param in &func.params {
            if is_dyn_fn_type(&param.ty) {
                self.extra_eliminated_dyn_boxes += 1;
            }
            let is_copy = self.ctx.is_copy_type(&param.ty);
            env.insert(
                param.name.clone(),
                VarInfo {
                    ty: Some(param.ty.clone()),
                    is_copy,
                    is_local: false,
                    cloned_from: None,
                },
            );
        }

        self.analyze_block(&func.name, &func.body, &mut env, true);
        env.pop_frame();
    }

    fn analyze_design(&mut self, design: &DesignDecl) {
        let mut env = ScopeEnv::default();
        env.push_frame();

        for state in &design.states {
            let is_copy = self.ctx.is_copy_type(&state.ty);
            env.insert(
                state.name.clone(),
                VarInfo {
                    ty: Some(state.ty.clone()),
                    is_copy,
                    is_local: false,
                    cloned_from: None,
                },
            );
        }

        for trans in &design.transitions {
            let fn_label = format!("{}::on_{}", design.name, trans.cmd_name);
            env.push_frame();
            let param_copy = self.ctx.is_copy_type(&trans.param_ty);
            env.insert(
                trans.param_name.clone(),
                VarInfo {
                    ty: Some(trans.param_ty.clone()),
                    is_copy: param_copy,
                    is_local: false,
                    cloned_from: None,
                },
            );

            let empty_lets = BTreeMap::new();
            if let Some(guard) = &trans.guard {
                self.analyze_expr(&fn_label, guard, &env, false, &mut empty_lets.clone());
            }
            for (_, rhs) in &trans.updates {
                self.analyze_expr(&fn_label, rhs, &env, false, &mut empty_lets.clone());
            }
            env.pop_frame();
        }

        env.pop_frame();
    }

    fn analyze_block(
        &mut self,
        fn_name: &str,
        block: &Block,
        env: &mut ScopeEnv,
        tail_escapes: bool,
    ) {
        env.push_frame();

        // Pre-count local variable references in this block so single-use `let`
        // pipeline stages can be deforested across statements without double counting.
        let use_counts = count_block_var_uses(block);
        let mut single_use_pipe_lets: BTreeMap<String, RawPipeline> = BTreeMap::new();

        for stmt in &block.stmts {
            match stmt {
                Stmt::Let {
                    name, ty, value, ..
                } => {
                    if let Some(declared_ty) = ty {
                        if is_dyn_fn_type(declared_ty) {
                            self.extra_eliminated_dyn_boxes += 1;
                        }
                    }

                    let uses = use_counts.get(name).copied().unwrap_or(0);
                    let mut deferred_pipe = false;
                    if uses == 1 {
                        if let Some(raw) = self.try_extract_pipeline(value, &mut single_use_pipe_lets)
                        {
                            single_use_pipe_lets.insert(name.clone(), raw);
                            deferred_pipe = true;
                        }
                    }

                    if !deferred_pipe {
                        self.analyze_expr(fn_name, value, env, false, &mut single_use_pipe_lets);
                    }

                    let inferred_ty = ty
                        .clone()
                        .or_else(|| self.ctx.infer_expr_type(value, env));
                    let is_copy = inferred_ty
                        .as_ref()
                        .map_or(false, |t| self.ctx.is_copy_type(t));
                    let cloned_from = detect_direct_clone_source(value);
                    env.insert(
                        name.clone(),
                        VarInfo {
                            ty: inferred_ty,
                            is_copy,
                            is_local: true,
                            cloned_from,
                        },
                    );
                }
                Stmt::Var {
                    name, ty, value, ..
                } => {
                    if let Some(declared_ty) = ty {
                        if is_dyn_fn_type(declared_ty) {
                            self.extra_eliminated_dyn_boxes += 1;
                        }
                    }
                    self.analyze_expr(fn_name, value, env, false, &mut single_use_pipe_lets);
                    let inferred_ty = ty
                        .clone()
                        .or_else(|| self.ctx.infer_expr_type(value, env));
                    let is_copy = inferred_ty
                        .as_ref()
                        .map_or(false, |t| self.ctx.is_copy_type(t));
                    env.insert(
                        name.clone(),
                        VarInfo {
                            ty: inferred_ty,
                            is_copy,
                            is_local: true,
                            cloned_from: detect_direct_clone_source(value),
                        },
                    );
                }
                Stmt::Assign { value, .. } => {
                    self.analyze_expr(fn_name, value, env, false, &mut single_use_pipe_lets);
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    self.analyze_expr(fn_name, start, env, false, &mut single_use_pipe_lets);
                    self.analyze_expr(fn_name, end, env, false, &mut single_use_pipe_lets);
                    env.push_frame();
                    env.insert(
                        var.clone(),
                        VarInfo {
                            ty: Some(Type::Int),
                            is_copy: true,
                            is_local: true,
                            cloned_from: None,
                        },
                    );
                    self.analyze_block(fn_name, body, env, false);
                    env.pop_frame();
                }
                Stmt::Return { value, .. } => {
                    self.analyze_expr(fn_name, value, env, true, &mut single_use_pipe_lets);
                }
                Stmt::Expr { expr, .. } => {
                    self.analyze_expr(fn_name, expr, env, false, &mut single_use_pipe_lets);
                }
            }
        }

        if let Some(tail) = &block.tail {
            self.analyze_expr(fn_name, tail, env, tail_escapes, &mut single_use_pipe_lets);
        }

        // Flush any unconsumed deferred pipelines (e.g. returned directly via variable).
        let remaining: Vec<(String, RawPipeline)> = single_use_pipe_lets.into_iter().collect();
        for (_, raw) in remaining {
            self.finalize_raw_pipeline(fn_name, raw, env);
        }

        env.pop_frame();
    }

    fn analyze_expr(
        &mut self,
        fn_name: &str,
        expr: &Expr,
        env: &ScopeEnv,
        escapes: bool,
        single_use_pipe_lets: &mut BTreeMap<String, RawPipeline>,
    ) {
        // 1. Check for boxed dynamic closure wrapper (`Box::new(closure(...))`, `box_dyn_fn(...)`).
        if let Some(inner) = unwrap_dyn_fn_box(expr) {
            if let Some((params, body)) = extract_explicit_closure(inner) {
                self.record_closure(fn_name, params, body, env, escapes, 1);
                return;
            }
            // Even if wrapping a non-explicit closure expression, devirtualize the box.
            self.extra_eliminated_dyn_boxes += 1;
            self.analyze_expr(fn_name, inner, env, escapes, single_use_pipe_lets);
            return;
        }

        // 2. Check for explicit closure expression (`closure(x, body)`, `lambda(x, y, body)`).
        if let Some((params, body)) = extract_explicit_closure(expr) {
            self.record_closure(fn_name, params, body, env, escapes, 0);
            return;
        }

        // 3. Check for fusible iterator pipeline or `|>` pipe chain.
        if let Some(raw) = self.try_extract_pipeline(expr, single_use_pipe_lets) {
            if is_fusible_pipeline(&raw) {
                self.finalize_raw_pipeline(fn_name, raw, env);
                return;
            }
            // Single standalone stage (e.g. a lone `filter(xs, pred)`): still analyze
            // its source and callback closures without recording a multi-stage fusion.
            if let Some(src) = &raw.source_ast {
                self.analyze_expr(fn_name, src, env, false, single_use_pipe_lets);
            }
            for cb in &raw.callback_exprs {
                self.analyze_hof_callback(fn_name, cb.stage_kind, &cb.expr, env);
            }
            return;
        }

        // 4. Recurse into subexpressions.
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::StrLit(_)
            | Expr::Var(_)
            | Expr::EnumVariant { .. } => {}
            Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
                self.analyze_expr(fn_name, inner, env, false, single_use_pipe_lets);
            }
            Expr::BinOp { lhs, rhs, .. } => {
                self.analyze_expr(fn_name, lhs, env, false, single_use_pipe_lets);
                self.analyze_expr(fn_name, rhs, env, false, single_use_pipe_lets);
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                self.analyze_expr(fn_name, cond, env, false, single_use_pipe_lets);
                self.analyze_expr(fn_name, then_expr, env, escapes, single_use_pipe_lets);
                self.analyze_expr(fn_name, else_expr, env, escapes, single_use_pipe_lets);
            }
            Expr::Call { args, .. } | Expr::Perform { args, .. } => {
                for arg in args {
                    self.analyze_expr(fn_name, arg, env, false, single_use_pipe_lets);
                }
            }
            Expr::RecordLit { fields, .. } => {
                for (_, val) in fields {
                    self.analyze_expr(fn_name, val, env, escapes, single_use_pipe_lets);
                }
            }
            Expr::FieldAccess { target, .. } => {
                self.analyze_expr(fn_name, target, env, false, single_use_pipe_lets);
            }
            Expr::Match { scrutinee, arms } => {
                self.analyze_expr(fn_name, scrutinee, env, false, single_use_pipe_lets);
                for arm in arms {
                    self.analyze_expr(fn_name, &arm.body, env, escapes, single_use_pipe_lets);
                }
            }
            Expr::Block(blk) => {
                let mut cloned_env = env.clone();
                self.analyze_block(fn_name, blk, &mut cloned_env, escapes);
            }
        }
    }

    fn finalize_raw_pipeline(
        &mut self,
        fn_name: &str,
        raw: RawPipeline,
        env: &ScopeEnv,
    ) {
        if !is_fusible_pipeline(&raw) {
            for cb in &raw.callback_exprs {
                self.analyze_hof_callback(fn_name, cb.stage_kind, &cb.expr, env);
            }
            return;
        }

        // Analyze any nested expressions inside the base source (if not a trivial var).
        if let Some(src) = &raw.source_ast {
            let mut empty_lets = BTreeMap::new();
            self.analyze_expr(fn_name, src, env, false, &mut empty_lets);
        }

        // Analyze every callback closure inside the fused stages.
        for cb in &raw.callback_exprs {
            self.analyze_hof_callback(fn_name, cb.stage_kind, &cb.expr, env);
        }

        let terminal = raw
            .stages
            .last()
            .map_or(IterTerminalKind::LazyStream, |s| s.kind.to_terminal_kind());
        let zero_heap_alloc = terminal != IterTerminalKind::Collect;

        // Every stage-to-stage boundary in a fused pipeline eliminates an intermediate Vec.
        let eliminated_intermediate_vecs = raw.stages.len().saturating_sub(1);

        // Compute tightest static loop bound (minimum of any `Take(k)` caps).
        let mut min_cap: Option<i128> = None;
        for st in &raw.stages {
            if let Some(cap) = st.static_take_cap {
                let non_neg = cap.max(0);
                min_cap = Some(match min_cap {
                    Some(prev) => prev.min(non_neg),
                    None => non_neg,
                });
            }
        }
        let bound = match min_cap {
            Some(cap) => LoopBoundSpec::StaticCap(cap),
            None => LoopBoundSpec::SourceLength(raw.source_expr.clone()),
        };

        let fused_loop_plan_rust =
            render_fused_loop_plan(&raw.source_expr, &raw.stages, terminal);
        let pipeline_id = format!("{}::pipe_{}", fn_name, self.pipelines.len());

        self.pipelines.push(FusedIterPipeline {
            pipeline_id,
            function_name: fn_name.to_string(),
            source_expr: raw.source_expr,
            stages: raw.stages,
            terminal,
            bound,
            eliminated_intermediate_vecs,
            zero_heap_alloc,
            fused_loop_plan_rust,
        });
    }

    fn try_extract_pipeline(
        &self,
        expr: &Expr,
        single_use_pipe_lets: &mut BTreeMap<String, RawPipeline>,
    ) -> Option<RawPipeline> {
        let Expr::Call { name, args } = expr else {
            return None;
        };

        // Case A: Explicit `|>` / `pipe(lhs, rhs)` operator.
        if (name == "|>" || name == "pipe") && args.len() == 2 {
            let lhs = &args[0];
            let rhs = &args[1];
            let mut base = self
                .extract_upstream_or_source(lhs, single_use_pipe_lets)
                .unwrap_or_else(|| RawPipeline {
                    source_expr: render_expr(lhs),
                    source_ast: Some(lhs.clone()),
                    stages: Vec::new(),
                    callback_exprs: Vec::new(),
                    has_pipe_syntax: true,
                });
            base.has_pipe_syntax = true;
            if let Some((stage, cb)) = extract_pipe_rhs_stage(rhs) {
                base.stages.push(stage);
                if let Some(site) = cb {
                    base.callback_exprs.push(site);
                }
                return Some(base);
            }
            return None;
        }

        // Case B: Iterator stage call (`filter`, `map`, `take`, `fold`, `iter.map`, `xs.filter`, etc.).
        let (stage_kind, implicit_receiver) = classify_call_stage(name, args.len())?;

        let (receiver_opt, stage_args): (Option<&Expr>, &[Expr]) =
            if let Some(recv_name) = implicit_receiver {
                let _ = recv_name;
                (None, args.as_slice())
            } else if !args.is_empty() {
                (Some(&args[0]), &args[1..])
            } else {
                return None;
            };

        let mut base = if let Some(recv_expr) = receiver_opt {
            self.extract_upstream_or_source(recv_expr, single_use_pipe_lets)
                .unwrap_or_else(|| RawPipeline {
                    source_expr: render_expr(recv_expr),
                    source_ast: Some(recv_expr.clone()),
                    stages: Vec::new(),
                    callback_exprs: Vec::new(),
                    has_pipe_syntax: false,
                })
        } else {
            let recv_name = implicit_receiver.unwrap_or("source");
            if let Some(deferred) = single_use_pipe_lets.remove(recv_name) {
                deferred
            } else {
                RawPipeline {
                    source_expr: recv_name.to_string(),
                    source_ast: None,
                    stages: Vec::new(),
                    callback_exprs: Vec::new(),
                    has_pipe_syntax: false,
                }
            }
        };

        let (stage, cb) = build_stage_from_args(stage_kind, name, stage_args, false);
        base.stages.push(stage);
        if let Some(site) = cb {
            base.callback_exprs.push(site);
        }
        Some(base)
    }

    fn extract_upstream_or_source(
        &self,
        expr: &Expr,
        single_use_pipe_lets: &mut BTreeMap<String, RawPipeline>,
    ) -> Option<RawPipeline> {
        if let Expr::Var(var_name) = expr {
            if let Some(deferred) = single_use_pipe_lets.remove(var_name) {
                return Some(deferred);
            }
            return None;
        }
        self.try_extract_pipeline(expr, single_use_pipe_lets)
    }

    fn analyze_hof_callback(
        &mut self,
        fn_name: &str,
        stage_kind: IterStageKind,
        cb_expr: &Expr,
        env: &ScopeEnv,
    ) {
        // Unwrap optional `Box::new` / `box_dyn_fn` around the HOF callback.
        let (inner_expr, dyn_boxes) = match unwrap_dyn_fn_box(cb_expr) {
            Some(inner) => (inner, 1usize),
            None => (cb_expr, 0usize),
        };

        // Explicit closure `closure(x, body)` / `lambda(x, body)`.
        if let Some((params, body)) = extract_explicit_closure(inner_expr) {
            self.record_closure(fn_name, params, body, env, false, dyn_boxes);
            return;
        }

        // Bare top-level function pointer (e.g., `map(xs, double)`): zero captures.
        if let Expr::Var(v) = inner_expr {
            if self.ctx.is_global_symbol(v) && env.lookup(v).is_none() {
                if dyn_boxes > 0 {
                    self.extra_eliminated_dyn_boxes += dyn_boxes;
                }
                return;
            }
        }

        // Inline expression or block callback (e.g. `filter(xs, x > threshold)`).
        let default_params = match stage_kind {
            IterStageKind::Fold => vec!["__acc".to_string(), "__item".to_string()],
            _ => vec!["__item".to_string()],
        };
        self.record_closure(fn_name, default_params, inner_expr, env, false, dyn_boxes);
    }

    fn record_closure(
        &mut self,
        fn_name: &str,
        params: Vec<String>,
        body: &Expr,
        env: &ScopeEnv,
        escapes: bool,
        eliminated_dyn_fn_boxes: usize,
    ) {
        let mut local_bound = BTreeSet::new();
        for p in &params {
            local_bound.insert(p.clone());
        }

        let mut usage_map: BTreeMap<String, VarUsage> = BTreeMap::new();
        scan_closure_body(
            body,
            &self.ctx,
            env,
            &mut local_bound,
            &mut usage_map,
            true,
        );

        let mut captures = BTreeMap::new();
        let mut capture_details = Vec::new();
        let mut total_eliminated_clones = 0usize;

        for (var_name, usage) in usage_map {
            let Some(info) = env.lookup(&var_name) else {
                continue;
            };
            let inferred_type = info
                .ty
                .as_ref()
                .map_or_else(|| "Unknown".to_string(), Type::to_gift_string);

            // Minimal-privilege classification:
            // 1. Mutated -> ByMutRef (or ByMove if escaping a stack local)
            // 2. Consumed non-Copy -> ByMove
            // 3. Escaping non-Copy local -> ByMove
            // 4. Copy -> ByCopy
            // 5. Read-only non-Copy -> BySharedRef
            let mode = if usage.is_mutated {
                if escapes && info.is_local {
                    CaptureMode::ByMove
                } else {
                    CaptureMode::ByMutRef
                }
            } else if usage.is_consumed && !info.is_copy {
                CaptureMode::ByMove
            } else if escapes && !info.is_copy && info.is_local {
                CaptureMode::ByMove
            } else if info.is_copy {
                CaptureMode::ByCopy
            } else {
                CaptureMode::BySharedRef
            };

            // Count redundant `.clone()` calls eliminated by `ByCopy` / `BySharedRef`.
            let mut clones_eliminated = if info.is_copy || !usage.is_consumed {
                usage.clone_calls
            } else {
                0
            };

            // If this captured binding was created via `let x_copy = clone(orig);`
            // solely for a read-only non-escaping capture, eliminate that pre-closure clone too.
            if !escapes
                && info.cloned_from.is_some()
                && matches!(mode, CaptureMode::ByCopy | CaptureMode::BySharedRef)
            {
                clones_eliminated += 1;
                self.extra_eliminated_clones += 1;
            }

            total_eliminated_clones += clones_eliminated;
            captures.insert(var_name.clone(), mode);
            capture_details.push(CapturedVarDetail {
                name: var_name,
                inferred_type,
                is_copy: info.is_copy,
                is_read: usage.is_read,
                is_mutated: usage.is_mutated,
                is_consumed: usage.is_consumed,
                mode,
                redundant_clones_eliminated: clones_eliminated,
            });
        }

        let trait_kind = ClosureTraitKind::from_captures(&captures);
        let dispatch_kind = if captures.is_empty() {
            ClosureDispatchKind::ZeroSizedFnItem
        } else {
            ClosureDispatchKind::StaticMonomorphized
        };

        let rust_signature_hint = format!(
            "impl {}({}) /* dispatch: {:?}, captures: {} */",
            trait_kind.rust_trait_name(),
            params.join(", "),
            dispatch_kind,
            captures.len()
        );

        let closure_id = format!("{}::closure_{}", fn_name, self.closures.len());
        self.closures.push(ClosureCapturePlan {
            closure_id,
            function_name: fn_name.to_string(),
            params,
            captures,
            capture_details,
            trait_kind,
            dispatch_kind,
            escapes_defining_scope: escapes,
            eliminated_clones: total_eliminated_clones,
            eliminated_dyn_fn_boxes,
            rust_signature_hint,
        });
    }

    fn into_report(self) -> P1ClosureIterFusionReport {
        let fused_iter_pipelines = self.pipelines.len();
        let mut eliminated_intermediate_vecs = 0usize;
        for pipe in &self.pipelines {
            eliminated_intermediate_vecs += pipe.eliminated_intermediate_vecs;
        }

        let analyzed_closures = self.closures.len();
        let mut capture_mode_counts: BTreeMap<CaptureMode, usize> = BTreeMap::new();
        let mut closure_trait_counts: BTreeMap<ClosureTraitKind, usize> = BTreeMap::new();
        let mut eliminated_clones = 0usize;
        let mut eliminated_dyn_fn_boxes = self.extra_eliminated_dyn_boxes;

        for cl in &self.closures {
            *closure_trait_counts.entry(cl.trait_kind).or_insert(0) += 1;
            for mode in cl.captures.values() {
                *capture_mode_counts.entry(*mode).or_insert(0) += 1;
            }
            eliminated_clones += cl.eliminated_clones;
            eliminated_dyn_fn_boxes += cl.eliminated_dyn_fn_boxes;
        }

        // `extra_eliminated_clones` is already folded into each closure's `eliminated_clones`.
        let _ = self.extra_eliminated_clones;

        let zero_alloc_and_zero_dyn_dispatch = self
            .pipelines
            .iter()
            .all(|p| p.zero_heap_alloc)
            && self.closures.iter().all(|c| {
                matches!(
                    c.dispatch_kind,
                    ClosureDispatchKind::ZeroSizedFnItem
                        | ClosureDispatchKind::StaticMonomorphized
                )
            });

        P1ClosureIterFusionReport {
            fused_iter_pipelines,
            eliminated_intermediate_vecs,
            pipelines: self.pipelines,
            analyzed_closures,
            closures: self.closures,
            capture_mode_counts,
            closure_trait_counts,
            eliminated_clones,
            eliminated_dyn_fn_boxes,
            zero_alloc_and_zero_dyn_dispatch,
        }
    }
}

// ============================================================================
// Pipeline Recognition & Loop Plan Rendering Helpers
// ============================================================================

fn is_fusible_pipeline(raw: &RawPipeline) -> bool {
    raw.stages.len() >= 2 || (raw.has_pipe_syntax && !raw.stages.is_empty())
}

fn last_segment(name: &str) -> &str {
    let after_colon = match name.rsplit_once("::") {
        Some((_, tail)) => tail,
        None => name,
    };
    match after_colon.rsplit_once('.') {
        Some((_, tail)) => tail,
        None => after_colon,
    }
}

fn classify_stage_name(raw_name: &str) -> Option<IterStageKind> {
    let seg = last_segment(raw_name);
    let stripped = seg
        .strip_prefix("iter_")
        .or_else(|| seg.strip_prefix("vec_"))
        .or_else(|| seg.strip_prefix("list_"))
        .or_else(|| seg.strip_prefix("slice_"))
        .unwrap_or(seg);
    match stripped {
        "filter" => Some(IterStageKind::Filter),
        "filter_map" => Some(IterStageKind::FilterMap),
        "map" => Some(IterStageKind::Map),
        "flat_map" => Some(IterStageKind::FlatMap),
        "take" | "take_while" | "limit" => Some(IterStageKind::Take),
        "skip" | "skip_while" => Some(IterStageKind::Skip),
        "fold" | "reduce" => Some(IterStageKind::Fold),
        "sum" => Some(IterStageKind::Sum),
        "count" => Some(IterStageKind::Count),
        "any" => Some(IterStageKind::Any),
        "all" => Some(IterStageKind::All),
        "for_each" => Some(IterStageKind::ForEach),
        "collect" | "to_vec" => Some(IterStageKind::Collect),
        _ => None,
    }
}

fn is_namespace_prefix(prefix: &str) -> bool {
    let tail = last_segment(prefix);
    matches!(
        tail,
        "iter" | "vec" | "list" | "slice" | "seq" | "stream" | "std" | "core" | "Iterator" | "Iter" | "Vec"
    )
}

/// Classifies a call expression's name as an iterator stage, returning
/// `(stage_kind, optional_implicit_receiver_var)`.
fn classify_call_stage(name: &str, arg_count: usize) -> Option<(IterStageKind, Option<&str>)> {
    let kind = classify_stage_name(name)?;
    if let Some((prefix, _)) = name.rsplit_once('.') {
        if !is_namespace_prefix(prefix) {
            let expected_no_recv = match kind {
                IterStageKind::Sum | IterStageKind::Count | IterStageKind::Collect => 0,
                IterStageKind::Fold => 2,
                _ => 1,
            };
            if arg_count == expected_no_recv {
                return Some((kind, Some(prefix)));
            }
        }
    }
    Some((kind, None))
}

fn extract_pipe_rhs_stage(rhs: &Expr) -> Option<(FusedIterStage, Option<CallbackSite>)> {
    match rhs {
        Expr::Call { name, args } => {
            if let Some(kind) = classify_stage_name(name) {
                return Some(build_stage_from_args(kind, name, args, true));
            }
            // Generic piped function call `xs |> transform(k)` treated as a fused Map stage.
            let stage = FusedIterStage {
                kind: IterStageKind::Map,
                op_name: name.clone(),
                binders: vec!["__item".to_string()],
                expr_summary: render_expr(rhs),
                fold_init: None,
                static_take_cap: None,
                from_pipe: true,
            };
            Some((stage, None))
        }
        Expr::Var(name) => {
            let kind = classify_stage_name(name).unwrap_or(IterStageKind::Map);
            let stage = FusedIterStage {
                kind,
                op_name: name.clone(),
                binders: vec!["__item".to_string()],
                expr_summary: name.clone(),
                fold_init: None,
                static_take_cap: None,
                from_pipe: true,
            };
            Some((stage, None))
        }
        Expr::Block(_) => {
            let stage = FusedIterStage {
                kind: IterStageKind::Map,
                op_name: "pipe_closure".to_string(),
                binders: vec!["__item".to_string()],
                expr_summary: render_expr(rhs),
                fold_init: None,
                static_take_cap: None,
                from_pipe: true,
            };
            Some((
                stage,
                Some(CallbackSite {
                    stage_kind: IterStageKind::Map,
                    expr: rhs.clone(),
                }),
            ))
        }
        _ => None,
    }
}

fn build_stage_from_args(
    kind: IterStageKind,
    raw_name: &str,
    stage_args: &[Expr],
    from_pipe: bool,
) -> (FusedIterStage, Option<CallbackSite>) {
    match kind {
        IterStageKind::Fold => {
            let init = stage_args.first().map(render_expr);
            let cb_expr = stage_args.get(1);
            let (binders, expr_summary) = match cb_expr {
                Some(cb) => describe_callback(cb, &["__acc", "__item"]),
                None => (
                    vec!["__acc".to_string(), "__item".to_string()],
                    "__acc".to_string(),
                ),
            };
            let site = cb_expr.map(|cb| CallbackSite {
                stage_kind: kind,
                expr: cb.clone(),
            });
            (
                FusedIterStage {
                    kind,
                    op_name: raw_name.to_string(),
                    binders,
                    expr_summary,
                    fold_init: init,
                    static_take_cap: None,
                    from_pipe,
                },
                site,
            )
        }
        IterStageKind::Take | IterStageKind::Skip => {
            let cap = stage_args.first().and_then(eval_const_int);
            let summary = stage_args
                .first()
                .map_or_else(|| "0".to_string(), render_expr);
            let site = if raw_name.ends_with("_while") {
                stage_args.first().map(|cb| CallbackSite {
                    stage_kind: kind,
                    expr: cb.clone(),
                })
            } else {
                None
            };
            (
                FusedIterStage {
                    kind,
                    op_name: raw_name.to_string(),
                    binders: Vec::new(),
                    expr_summary: summary,
                    fold_init: None,
                    static_take_cap: if kind == IterStageKind::Take { cap } else { None },
                    from_pipe,
                },
                site,
            )
        }
        IterStageKind::Sum | IterStageKind::Count | IterStageKind::Collect => (
            FusedIterStage {
                kind,
                op_name: raw_name.to_string(),
                binders: Vec::new(),
                expr_summary: kind.as_str().to_string(),
                fold_init: None,
                static_take_cap: None,
                from_pipe,
            },
            None,
        ),
        IterStageKind::Filter
        | IterStageKind::FilterMap
        | IterStageKind::Map
        | IterStageKind::FlatMap
        | IterStageKind::Any
        | IterStageKind::All
        | IterStageKind::ForEach => {
            let cb_expr = stage_args.first();
            let (binders, expr_summary) = match cb_expr {
                Some(cb) => describe_callback(cb, &["__item"]),
                None => (vec!["__item".to_string()], "__item".to_string()),
            };
            let site = cb_expr.map(|cb| CallbackSite {
                stage_kind: kind,
                expr: cb.clone(),
            });
            (
                FusedIterStage {
                    kind,
                    op_name: raw_name.to_string(),
                    binders,
                    expr_summary,
                    fold_init: None,
                    static_take_cap: None,
                    from_pipe,
                },
                site,
            )
        }
    }
}

fn describe_callback(expr: &Expr, default_binders: &[&str]) -> (Vec<String>, String) {
    let inner = unwrap_dyn_fn_box(expr).unwrap_or(expr);
    if let Some((params, body)) = extract_explicit_closure(inner) {
        let binders = if params.is_empty() {
            default_binders.iter().map(|s| (*s).to_string()).collect()
        } else {
            params
        };
        return (binders, render_expr(body));
    }
    (
        default_binders.iter().map(|s| (*s).to_string()).collect(),
        render_expr(inner),
    )
}

fn eval_const_int(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::IntLit(v) => Some(*v),
        Expr::UnaryNeg(inner) => eval_const_int(inner).and_then(i128::checked_neg),
        Expr::BinOp { op, lhs, rhs } => {
            let l = eval_const_int(lhs)?;
            let r = eval_const_int(rhs)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => l.checked_add(r),
                BinOp::Sub | BinOp::CheckedSub => l.checked_sub(r),
                BinOp::Mul | BinOp::CheckedMul => l.checked_mul(r),
                BinOp::CheckedDiv => l.checked_div(r),
                BinOp::CheckedMod => l.checked_rem(r),
                _ => None,
            }
        }
        _ => None,
    }
}

fn render_fused_loop_plan(
    source_expr: &str,
    stages: &[FusedIterStage],
    terminal: IterTerminalKind,
) -> String {
    let mut lines = Vec::new();
    let has_take = stages.iter().any(|s| s.kind == IterStageKind::Take);
    let has_skip = stages.iter().any(|s| s.kind == IterStageKind::Skip);

    if has_take {
        lines.push("let mut __taken: i128 = 0;".to_string());
    }
    if has_skip {
        lines.push("let mut __skipped: i128 = 0;".to_string());
    }

    match terminal {
        IterTerminalKind::Fold => {
            let init = stages
                .last()
                .and_then(|s| s.fold_init.as_deref())
                .unwrap_or("0");
            lines.push(format!("let mut __acc = {init};"));
        }
        IterTerminalKind::Sum => {
            lines.push("let mut __acc: i128 = 0;".to_string());
        }
        IterTerminalKind::Count => {
            lines.push("let mut __count: usize = 0;".to_string());
        }
        IterTerminalKind::Any => {
            lines.push("let mut __found: bool = false;".to_string());
        }
        IterTerminalKind::All => {
            lines.push("let mut __all: bool = true;".to_string());
        }
        IterTerminalKind::Collect => {
            lines.push("let mut __out = Vec::new();".to_string());
        }
        IterTerminalKind::ForEach | IterTerminalKind::LazyStream => {}
    }

    lines.push(format!("for __item in ({source_expr}).into_iter() {{"));

    for stage in stages {
        match stage.kind {
            IterStageKind::Skip => {
                lines.push(format!(
                    "    if __skipped < ({}) {{ __skipped += 1; continue; }}",
                    stage.expr_summary
                ));
            }
            IterStageKind::Filter => {
                lines.push(format!("    if !({}) {{ continue; }}", stage.expr_summary));
            }
            IterStageKind::FilterMap => {
                lines.push(format!(
                    "    let Some(__item) = ({}) else {{ continue; }};",
                    stage.expr_summary
                ));
            }
            IterStageKind::Map => {
                lines.push(format!("    let __item = ({});", stage.expr_summary));
            }
            IterStageKind::FlatMap => {
                lines.push(format!("    let __item = ({});", stage.expr_summary));
            }
            IterStageKind::Take => {
                lines.push(format!(
                    "    if __taken >= ({}) {{ break; }}",
                    stage.expr_summary
                ));
                lines.push("    __taken += 1;".to_string());
            }
            IterStageKind::Fold => {
                lines.push(format!("    __acc = ({});", stage.expr_summary));
            }
            IterStageKind::Sum => {
                lines.push("    __acc = __acc.saturating_add(__item);".to_string());
            }
            IterStageKind::Count => {
                lines.push("    __count += 1;".to_string());
            }
            IterStageKind::Any => {
                lines.push(format!(
                    "    if ({}) {{ __found = true; break; }}",
                    stage.expr_summary
                ));
            }
            IterStageKind::All => {
                lines.push(format!(
                    "    if !({}) {{ __all = false; break; }}",
                    stage.expr_summary
                ));
            }
            IterStageKind::ForEach => {
                lines.push(format!("    let _ = ({});", stage.expr_summary));
            }
            IterStageKind::Collect => {
                lines.push("    __out.push(__item);".to_string());
            }
        }
    }

    lines.push("}".to_string());
    lines.join("\n")
}

// ============================================================================
// Closure Detection & Free-Variable Usage Scanner
// ============================================================================

#[derive(Debug, Default)]
struct VarUsage {
    is_read: bool,
    is_mutated: bool,
    is_consumed: bool,
    clone_calls: usize,
}

fn unwrap_dyn_fn_box(expr: &Expr) -> Option<&Expr> {
    if let Expr::Call { name, args } = expr {
        let is_box_wrapper = matches!(
            name.as_str(),
            "Box::new"
                | "box_dyn_fn"
                | "dyn_fn"
                | "to_dyn_fn"
                | "boxed_closure"
                | "box_closure"
        );
        if is_box_wrapper && args.len() == 1 {
            return Some(&args[0]);
        }
    }
    None
}

fn extract_explicit_closure(expr: &Expr) -> Option<(Vec<String>, &Expr)> {
    let Expr::Call { name, args } = expr else {
        return None;
    };
    let is_closure_ctor = matches!(
        name.as_str(),
        "closure" | "lambda" | "fn" | "__closure" | "__lambda"
    ) || name.starts_with("closure_")
        || name.starts_with("__closure_");
    if !is_closure_ctor || args.is_empty() {
        return None;
    }

    if args.len() == 1 {
        return Some((Vec::new(), &args[0]));
    }

    let mut params = Vec::new();
    for param_arg in &args[..args.len() - 1] {
        match param_arg {
            Expr::Var(p) => params.push(p.clone()),
            Expr::StrLit(p) => params.push(p.clone()),
            _ => return None,
        }
    }
    Some((params, &args[args.len() - 1]))
}

fn detect_direct_clone_source(expr: &Expr) -> Option<String> {
    if let Expr::Call { name, args } = expr {
        if name == "clone" && args.len() == 1 {
            if let Expr::Var(src) = &args[0] {
                return Some(src.clone());
            }
        }
        if let Some(target) = name.strip_suffix(".clone") {
            if args.is_empty() && !target.is_empty() {
                return Some(target.to_string());
            }
        }
    }
    None
}

fn scan_closure_body(
    expr: &Expr,
    ctx: &ProgramTypeContext,
    env: &ScopeEnv,
    local_bound: &mut BTreeSet<String>,
    usage_map: &mut BTreeMap<String, VarUsage>,
    in_return_pos: bool,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}

        Expr::Var(name) => {
            if is_captured_free_var(name, ctx, env, local_bound) {
                let entry = usage_map.entry(name.clone()).or_default();
                entry.is_read = true;
                if in_return_pos {
                    let is_copy = env.lookup(name).map_or(false, |v| v.is_copy);
                    if !is_copy {
                        entry.is_consumed = true;
                    }
                }
            }
        }

        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            scan_closure_body(inner, ctx, env, local_bound, usage_map, false);
        }

        Expr::BinOp { lhs, rhs, .. } => {
            scan_closure_body(lhs, ctx, env, local_bound, usage_map, false);
            scan_closure_body(rhs, ctx, env, local_bound, usage_map, false);
        }

        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            scan_closure_body(cond, ctx, env, local_bound, usage_map, false);
            scan_closure_body(then_expr, ctx, env, local_bound, usage_map, in_return_pos);
            scan_closure_body(else_expr, ctx, env, local_bound, usage_map, in_return_pos);
        }

        Expr::Call { name, args } => {
            // Check explicit `clone(v)` or `v.clone()`.
            if name == "clone" && args.len() == 1 {
                if let Expr::Var(v) = &args[0] {
                    if is_captured_free_var(v, ctx, env, local_bound) {
                        let entry = usage_map.entry(v.clone()).or_default();
                        entry.is_read = true;
                        entry.clone_calls += 1;
                        return;
                    }
                }
            }
            if let Some(target) = name.strip_suffix(".clone") {
                if args.is_empty() && is_captured_free_var(target, ctx, env, local_bound) {
                    let entry = usage_map.entry(target.to_string()).or_default();
                    entry.is_read = true;
                    entry.clone_calls += 1;
                    return;
                }
            }

            // Check dotted method calls like `v.push(x)` (mutating) or `v.into_iter()` (consuming)
            // or `v.len()` (read-only).
            if let Some((target, method)) = name.rsplit_once('.') {
                if is_captured_free_var(target, ctx, env, local_bound) {
                    let entry = usage_map.entry(target.to_string()).or_default();
                    if is_mutating_op(method) {
                        entry.is_mutated = true;
                    } else if is_consuming_op(method) {
                        entry.is_consumed = true;
                    } else {
                        entry.is_read = true;
                    }
                }
            }

            // Check free-function mutating or consuming calls where arg[0] is the target variable.
            let op_tail = last_segment(name);
            if is_mutating_op(op_tail) {
                if let Some(Expr::Var(target)) = args.first() {
                    if is_captured_free_var(target, ctx, env, local_bound) {
                        usage_map.entry(target.clone()).or_default().is_mutated = true;
                        for rest in &args[1..] {
                            scan_closure_body(rest, ctx, env, local_bound, usage_map, false);
                        }
                        return;
                    }
                }
            } else if is_consuming_op(op_tail) {
                if let Some(Expr::Var(target)) = args.first() {
                    if is_captured_free_var(target, ctx, env, local_bound) {
                        usage_map.entry(target.clone()).or_default().is_consumed = true;
                        for rest in &args[1..] {
                            scan_closure_body(rest, ctx, env, local_bound, usage_map, false);
                        }
                        return;
                    }
                }
            }

            for arg in args {
                scan_closure_body(arg, ctx, env, local_bound, usage_map, false);
            }
        }

        Expr::Perform { args, .. } => {
            for arg in args {
                scan_closure_body(arg, ctx, env, local_bound, usage_map, false);
            }
        }

        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                scan_closure_body(val, ctx, env, local_bound, usage_map, in_return_pos);
            }
        }

        Expr::FieldAccess { target, .. } => {
            scan_closure_body(target, ctx, env, local_bound, usage_map, false);
        }

        Expr::Match { scrutinee, arms } => {
            scan_closure_body(scrutinee, ctx, env, local_bound, usage_map, false);
            for arm in arms {
                scan_closure_body(&arm.body, ctx, env, local_bound, usage_map, in_return_pos);
            }
        }

        Expr::Block(block) => {
            scan_closure_block(block, ctx, env, local_bound, usage_map, in_return_pos);
        }
    }
}

fn scan_closure_block(
    block: &Block,
    ctx: &ProgramTypeContext,
    env: &ScopeEnv,
    local_bound: &mut BTreeSet<String>,
    usage_map: &mut BTreeMap<String, VarUsage>,
    in_return_pos: bool,
) {
    let mut newly_bound = Vec::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                scan_closure_body(value, ctx, env, local_bound, usage_map, false);
                if local_bound.insert(name.clone()) {
                    newly_bound.push(name.clone());
                }
            }
            Stmt::Assign { name, value, .. } => {
                scan_closure_body(value, ctx, env, local_bound, usage_map, false);
                if is_captured_free_var(name, ctx, env, local_bound) {
                    usage_map.entry(name.clone()).or_default().is_mutated = true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                scan_closure_body(start, ctx, env, local_bound, usage_map, false);
                scan_closure_body(end, ctx, env, local_bound, usage_map, false);
                let inserted = local_bound.insert(var.clone());
                scan_closure_block(body, ctx, env, local_bound, usage_map, false);
                if inserted {
                    local_bound.remove(var);
                }
            }
            Stmt::Return { value, .. } => {
                scan_closure_body(value, ctx, env, local_bound, usage_map, true);
            }
            Stmt::Expr { expr, .. } => {
                scan_closure_body(expr, ctx, env, local_bound, usage_map, false);
            }
        }
    }

    if let Some(tail) = &block.tail {
        scan_closure_body(tail, ctx, env, local_bound, usage_map, in_return_pos);
    }

    for name in newly_bound {
        local_bound.remove(&name);
    }
}

fn is_captured_free_var(
    name: &str,
    ctx: &ProgramTypeContext,
    env: &ScopeEnv,
    local_bound: &BTreeSet<String>,
) -> bool {
    !local_bound.contains(name) && env.lookup(name).is_some() && !ctx.is_global_symbol(name)
}

fn is_mutating_op(op: &str) -> bool {
    matches!(
        op,
        "push"
            | "insert"
            | "remove"
            | "pop"
            | "clear"
            | "set"
            | "append"
            | "swap"
            | "extend"
            | "truncate"
            | "vec_push"
            | "map_insert"
    )
}

fn is_consuming_op(op: &str) -> bool {
    matches!(
        op,
        "drop"
            | "consume"
            | "move"
            | "into_iter"
            | "into_inner"
            | "into_bytes"
            | "send"
            | "take_ownership"
            | "finalize"
    )
}

// ============================================================================
// Block Variable Use Counter & Deterministic Expression Renderer
// ============================================================================

fn count_block_var_uses(block: &Block) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Return { value, .. } => {
                count_expr_var_uses(value, &mut counts);
            }
            Stmt::Assign { name, value, .. } => {
                // Reassigned variables cannot be treated as single-use deforested `let` bindings.
                *counts.entry(name.clone()).or_insert(0) += 2;
                count_expr_var_uses(value, &mut counts);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                count_expr_var_uses(start, &mut counts);
                count_expr_var_uses(end, &mut counts);
                let inner = count_block_var_uses(body);
                for (k, v) in inner {
                    *counts.entry(k).or_insert(0) += v;
                }
            }
            Stmt::Expr { expr, .. } => {
                count_expr_var_uses(expr, &mut counts);
            }
        }
    }
    if let Some(tail) = &block.tail {
        count_expr_var_uses(tail, &mut counts);
    }
    counts
}

fn count_expr_var_uses(expr: &Expr, counts: &mut BTreeMap<String, usize>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
        Expr::Var(name) => {
            *counts.entry(name.clone()).or_insert(0) += 1;
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            count_expr_var_uses(inner, counts);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            count_expr_var_uses(lhs, counts);
            count_expr_var_uses(rhs, counts);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            count_expr_var_uses(cond, counts);
            count_expr_var_uses(then_expr, counts);
            count_expr_var_uses(else_expr, counts);
        }
        Expr::Call { name, args } => {
            if let Some((prefix, _)) = name.rsplit_once('.') {
                if !is_namespace_prefix(prefix) {
                    *counts.entry(prefix.to_string()).or_insert(0) += 1;
                }
            }
            for arg in args {
                count_expr_var_uses(arg, counts);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                count_expr_var_uses(arg, counts);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                count_expr_var_uses(val, counts);
            }
        }
        Expr::FieldAccess { target, .. } => {
            count_expr_var_uses(target, counts);
        }
        Expr::Match { scrutinee, arms } => {
            count_expr_var_uses(scrutinee, counts);
            for arm in arms {
                count_expr_var_uses(&arm.body, counts);
            }
        }
        Expr::Block(blk) => {
            let inner = count_block_var_uses(blk);
            for (k, v) in inner {
                *counts.entry(k).or_insert(0) += v;
            }
        }
    }
}

fn render_expr(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit { raw, .. } => raw.clone(),
        Expr::DurationLit { raw, .. } => raw.clone(),
        Expr::BoolLit(b) => b.to_string(),
        Expr::StrLit(s) => format!("{s:?}"),
        Expr::Var(name) => name.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", render_expr(inner)),
        Expr::UnaryNot(inner) => format!("(!{})", render_expr(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!("({} {sym} {})", render_expr(lhs), render_expr(rhs))
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => format!(
            "if {} {{ {} }} else {{ {} }}",
            render_expr(cond),
            render_expr(then_expr),
            render_expr(else_expr)
        ),
        Expr::Call { name, args } => {
            let rendered_args: Vec<String> = args.iter().map(render_expr).collect();
            format!("{name}({})", rendered_args.join(", "))
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            let rendered_args: Vec<String> = args.iter().map(render_expr).collect();
            format!("perform {effect_name}.{op}({})", rendered_args.join(", "))
        }
        Expr::RecordLit { type_name, fields } => {
            let rendered_fields: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", render_expr(v)))
                .collect();
            format!("{type_name} {{ {} }}", rendered_fields.join(", "))
        }
        Expr::FieldAccess { target, field } => format!("{}.{field}", render_expr(target)),
        Expr::EnumVariant { enum_name, variant } => format!("{enum_name}::{variant}"),
        Expr::Match { scrutinee, arms } => {
            format!("match {} {{ /* {} arms */ }}", render_expr(scrutinee), arms.len())
        }
        Expr::Block(blk) => match &blk.tail {
            Some(t) => format!("{{ {} }}", render_expr(t)),
            None => "{ /* block */ }".to_string(),
        },
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Param, RecordDecl, RecordField, Span};

    fn empty_program(functions: Vec<FnDecl>) -> Program {
        Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions,
        }
    }

    fn make_fn(name: &str, params: Vec<Param>, ret_ty: Type, block: Block) -> FnDecl {
        FnDecl {
            name: name.to_string(),
            type_params: Vec::new(),
            params,
            ret_ty,
            effects: BTreeSet::new(),
            body: block,
            span: Span::zero(),
        }
    }

    fn param(name: &str, ty: Type) -> Param {
        Param {
            name: name.to_string(),
            ty,
            span: Span::zero(),
        }
    }

    fn call(name: &str, args: Vec<Expr>) -> Expr {
        Expr::Call {
            name: name.to_string(),
            args,
        }
    }

    #[test]
    fn fuses_filter_map_take_fold_chain_with_zero_intermediate_vecs() {
        // fold(take(map(filter(xs, closure(x, x > threshold)), closure(x, x * factor)), 16), 0, closure(acc, x, acc + x))
        let filter_call = call(
            "iter.filter",
            vec![
                Expr::Var("xs".to_string()),
                call(
                    "closure",
                    vec![
                        Expr::Var("x".to_string()),
                        Expr::BinOp {
                            op: BinOp::Gt,
                            lhs: Box::new(Expr::Var("x".to_string())),
                            rhs: Box::new(Expr::Var("threshold".to_string())),
                        },
                    ],
                ),
            ],
        );
        let map_call = call(
            "iter.map",
            vec![
                filter_call,
                call(
                    "closure",
                    vec![
                        Expr::Var("x".to_string()),
                        Expr::BinOp {
                            op: BinOp::Mul,
                            lhs: Box::new(Expr::Var("x".to_string())),
                            rhs: Box::new(Expr::Var("factor".to_string())),
                        },
                    ],
                ),
            ],
        );
        let take_call = call("iter.take", vec![map_call, Expr::IntLit(16)]);
        let fold_call = call(
            "iter.fold",
            vec![
                take_call,
                Expr::IntLit(0),
                call(
                    "closure",
                    vec![
                        Expr::Var("acc".to_string()),
                        Expr::Var("x".to_string()),
                        Expr::BinOp {
                            op: BinOp::Add,
                            lhs: Box::new(Expr::Var("acc".to_string())),
                            rhs: Box::new(Expr::Var("x".to_string())),
                        },
                    ],
                ),
            ],
        );

        let func = make_fn(
            "sum_scaled_top16",
            vec![
                param(
                    "xs",
                    Type::Generic {
                        name: "Vec".to_string(),
                        args: vec![Type::Int],
                    },
                ),
                param("threshold", Type::Int),
                param("factor", Type::Int),
            ],
            Type::Int,
            Block {
                stmts: Vec::new(),
                tail: Some(Box::new(fold_call)),
                span: Span::zero(),
            },
        );

        let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
        assert_eq!(report.fused_iter_pipelines, 1);
        assert_eq!(report.eliminated_intermediate_vecs, 3);
        assert!(report.zero_alloc_and_zero_dyn_dispatch);
        assert!(report.all_pipelines_zero_heap());

        let pipe = &report.pipelines[0];
        assert_eq!(pipe.stages.len(), 4);
        assert_eq!(pipe.stages[0].kind, IterStageKind::Filter);
        assert_eq!(pipe.stages[1].kind, IterStageKind::Map);
        assert_eq!(pipe.stages[2].kind, IterStageKind::Take);
        assert_eq!(pipe.stages[3].kind, IterStageKind::Fold);
        assert_eq!(pipe.terminal, IterTerminalKind::Fold);
        assert_eq!(pipe.bound, LoopBoundSpec::StaticCap(16));
        assert!(pipe.fused_loop_plan_rust.contains("if __taken >= (16) { break; }"));

        // Closures: filter captures `threshold` ByCopy, map captures `factor` ByCopy, fold captures nothing (ZeroSizedFnItem).
        assert_eq!(report.analyzed_closures, 3);
        assert_eq!(report.capture_mode_count(CaptureMode::ByCopy), 2);
        assert_eq!(report.trait_kind_count(ClosureTraitKind::Fn), 3);
        assert_eq!(
            report.closures[2].dispatch_kind,
            ClosureDispatchKind::ZeroSizedFnItem
        );
    }

    #[test]
    fn fuses_explicit_pipe_operator_and_single_use_let_bindings() {
        // let s1 = xs |> filter(closure(x, x > 0));
        // let s2 = s1 |> map(closure(x, x + 1));
        // s2 |> take(8) |> sum
        let s1_expr = call(
            "|>",
            vec![
                Expr::Var("xs".to_string()),
                call(
                    "filter",
                    vec![call(
                        "closure",
                        vec![
                            Expr::Var("x".to_string()),
                            Expr::BinOp {
                                op: BinOp::Gt,
                                lhs: Box::new(Expr::Var("x".to_string())),
                                rhs: Box::new(Expr::IntLit(0)),
                            },
                        ],
                    )],
                ),
            ],
        );
        let s2_expr = call(
            "|>",
            vec![
                Expr::Var("s1".to_string()),
                call(
                    "map",
                    vec![call(
                        "closure",
                        vec![
                            Expr::Var("x".to_string()),
                            Expr::BinOp {
                                op: BinOp::Add,
                                lhs: Box::new(Expr::Var("x".to_string())),
                                rhs: Box::new(Expr::IntLit(1)),
                            },
                        ],
                    )],
                ),
            ],
        );
        let tail_expr = call(
            "|>",
            vec![
                call(
                    "|>",
                    vec![Expr::Var("s2".to_string()), call("take", vec![Expr::IntLit(8)])],
                ),
                Expr::Var("sum".to_string()),
            ],
        );

        let func = make_fn(
            "pipe_let_deforestation",
            vec![param(
                "xs",
                Type::Generic {
                    name: "Vec".to_string(),
                    args: vec![Type::Int],
                },
            )],
            Type::Int,
            Block {
                stmts: vec![
                    Stmt::Let {
                        name: "s1".to_string(),
                        ty: None,
                        value: s1_expr,
                        span: Span::zero(),
                    },
                    Stmt::Let {
                        name: "s2".to_string(),
                        ty: None,
                        value: s2_expr,
                        span: Span::zero(),
                    },
                ],
                tail: Some(Box::new(tail_expr)),
                span: Span::zero(),
            },
        );

        let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
        assert_eq!(report.fused_iter_pipelines, 1);
        assert_eq!(report.eliminated_intermediate_vecs, 3);
        assert_eq!(report.pipelines[0].source_expr, "xs");
        assert_eq!(report.pipelines[0].terminal, IterTerminalKind::Sum);
        assert_eq!(report.pipelines[0].bound, LoopBoundSpec::StaticCap(8));
    }

    #[test]
    fn classifies_all_four_capture_modes_and_eliminates_clones_and_dyn_boxes() {
        // Local non-Copy String `label`, Copy Int `bias`, mutable counter `hits`, and consumed Vec `payload`.
        // 1. Fn closure wrapped in Box::new: reads `bias.clone()` (ByCopy) & `label.clone()` (BySharedRef) -> eliminates 2 clones & 1 Box<dyn Fn>.
        // 2. FnMut closure: mutates `hits = hits + 1` (ByMutRef).
        // 3. FnOnce closure: consumes `payload` via `consume(payload)` (ByMove).
        let fn_closure = call(
            "Box::new",
            vec![call(
                "closure",
                vec![
                    Expr::Var("item".to_string()),
                    Expr::BinOp {
                        op: BinOp::Add,
                        lhs: Box::new(call("len", vec![call("label.clone", vec![])])),
                        rhs: Box::new(call("clone", vec![Expr::Var("bias".to_string())])),
                    },
                ],
            )],
        );

        let fn_mut_closure = call(
            "closure",
            vec![
                Expr::Var("item".to_string()),
                Expr::Block(Block {
                    stmts: vec![Stmt::Assign {
                        name: "hits".to_string(),
                        value: Expr::BinOp {
                            op: BinOp::Add,
                            lhs: Box::new(Expr::Var("hits".to_string())),
                            rhs: Box::new(Expr::IntLit(1)),
                        },
                        span: Span::zero(),
                    }],
                    tail: Some(Box::new(Expr::Var("item".to_string()))),
                    span: Span::zero(),
                }),
            ],
        );

        let fn_once_closure = call(
            "box_dyn_fn",
            vec![call(
                "closure",
                vec![call("consume", vec![Expr::Var("payload".to_string())])],
            )],
        );

        let func = make_fn(
            "capture_lattice_demo",
            vec![
                param("bias", Type::Int),
                param("label", Type::Named("String".to_string())),
                param(
                    "payload",
                    Type::Generic {
                        name: "Vec".to_string(),
                        args: vec![Type::Int],
                    },
                ),
            ],
            Type::Int,
            Block {
                stmts: vec![
                    Stmt::Var {
                        name: "hits".to_string(),
                        ty: Some(Type::Int),
                        value: Expr::IntLit(0),
                        span: Span::zero(),
                    },
                    Stmt::Expr {
                        expr: fn_closure,
                        span: Span::zero(),
                    },
                    Stmt::Expr {
                        expr: fn_mut_closure,
                        span: Span::zero(),
                    },
                    Stmt::Expr {
                        expr: fn_once_closure,
                        span: Span::zero(),
                    },
                ],
                tail: Some(Box::new(Expr::Var("hits".to_string()))),
                span: Span::zero(),
            },
        );

        let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
        assert_eq!(report.analyzed_closures, 3);
        assert_eq!(report.capture_mode_count(CaptureMode::ByCopy), 1);
        assert_eq!(report.capture_mode_count(CaptureMode::BySharedRef), 1);
        assert_eq!(report.capture_mode_count(CaptureMode::ByMutRef), 1);
        assert_eq!(report.capture_mode_count(CaptureMode::ByMove), 1);

        assert_eq!(report.trait_kind_count(ClosureTraitKind::Fn), 1);
        assert_eq!(report.trait_kind_count(ClosureTraitKind::FnMut), 1);
        assert_eq!(report.trait_kind_count(ClosureTraitKind::FnOnce), 1);

        assert_eq!(report.eliminated_clones, 2);
        assert_eq!(report.eliminated_dyn_fn_boxes, 2);
        assert!(report.zero_alloc_and_zero_dyn_dispatch);

        assert_eq!(
            report.closures[0].captures.get("bias"),
            Some(&CaptureMode::ByCopy)
        );
        assert_eq!(
            report.closures[0].captures.get("label"),
            Some(&CaptureMode::BySharedRef)
        );
        assert_eq!(
            report.closures[1].captures.get("hits"),
            Some(&CaptureMode::ByMutRef)
        );
        assert_eq!(
            report.closures[2].captures.get("payload"),
            Some(&CaptureMode::ByMove)
        );
    }

    #[test]
    fn escaping_closure_upgrades_non_copy_local_to_by_move_and_preserves_small_copy_record() {
        let mut program = empty_program(vec![make_fn(
            "returning_closure",
            Vec::new(),
            Type::Int,
            Block {
                stmts: vec![
                    Stmt::Let {
                        name: "point".to_string(),
                        ty: Some(Type::Named("Point2D".to_string())),
                        value: Expr::RecordLit {
                            type_name: "Point2D".to_string(),
                            fields: vec![
                                ("x".to_string(), Expr::IntLit(3)),
                                ("y".to_string(), Expr::IntLit(4)),
                            ],
                        },
                        span: Span::zero(),
                    },
                    Stmt::Let {
                        name: "msg".to_string(),
                        ty: Some(Type::Named("String".to_string())),
                        value: Expr::StrLit("hello".to_string()),
                        span: Span::zero(),
                    },
                ],
                tail: Some(Box::new(call(
                    "closure",
                    vec![Expr::BinOp {
                        op: BinOp::Add,
                        lhs: Box::new(Expr::FieldAccess {
                            target: Box::new(Expr::Var("point".to_string())),
                            field: "x".to_string(),
                        }),
                        rhs: Box::new(call("len", vec![Expr::Var("msg".to_string())])),
                    }],
                ))),
                span: Span::zero(),
            },
        )]);

        program.records.push(RecordDecl {
            name: "Point2D".to_string(),
            fields: vec![
                RecordField {
                    name: "x".to_string(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
                RecordField {
                    name: "y".to_string(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
            ],
            span: Span::zero(),
        });

        let report = analyze_p1_closures_and_iter_fusion(&program);
        assert_eq!(report.analyzed_closures, 1);
        let cl = &report.closures[0];
        assert!(cl.escapes_defining_scope);
        // `Point2D` is 16 bytes all-Copy -> ByCopy even when escaping!
        assert_eq!(cl.captures.get("point"), Some(&CaptureMode::ByCopy));
        // `msg: String` is non-Copy local in escaping closure -> must upgrade to ByMove!
        assert_eq!(cl.captures.get("msg"), Some(&CaptureMode::ByMove));
        assert_eq!(cl.trait_kind, ClosureTraitKind::FnOnce);
    }

    #[test]
    fn eliminates_pre_closure_clone_binding_for_read_only_capture() {
        // let cfg_copy = clone(cfg);
        // closure(x, len(cfg_copy) + x)
        let func = make_fn(
            "pre_closure_clone",
            vec![param("cfg", Type::Named("String".to_string()))],
            Type::Int,
            Block {
                stmts: vec![Stmt::Let {
                    name: "cfg_copy".to_string(),
                    ty: None,
                    value: call("clone", vec![Expr::Var("cfg".to_string())]),
                    span: Span::zero(),
                }],
                tail: Some(Box::new(call(
                    "closure",
                    vec![
                        Expr::Var("x".to_string()),
                        Expr::BinOp {
                            op: BinOp::Add,
                            lhs: Box::new(call("len", vec![Expr::Var("cfg_copy".to_string())])),
                            rhs: Box::new(Expr::Var("x".to_string())),
                        },
                    ],
                ))),
                span: Span::zero(),
            },
        );

        let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
        assert_eq!(report.analyzed_closures, 1);
        assert_eq!(report.closures[0].captures.get("cfg_copy"), Some(&CaptureMode::ByMove));

        // When non-escaping (statement position), `cfg_copy` is BySharedRef and eliminates the pre-closure clone.
        let func_non_escaping = make_fn(
            "pre_closure_clone_non_escaping",
            vec![param("cfg", Type::Named("String".to_string()))],
            Type::Int,
            Block {
                stmts: vec![
                    Stmt::Let {
                        name: "cfg_copy".to_string(),
                        ty: None,
                        value: call("clone", vec![Expr::Var("cfg".to_string())]),
                        span: Span::zero(),
                    },
                    Stmt::Expr {
                        expr: call(
                            "closure",
                            vec![
                                Expr::Var("x".to_string()),
                                Expr::BinOp {
                                    op: BinOp::Add,
                                    lhs: Box::new(call(
                                        "len",
                                        vec![Expr::Var("cfg_copy".to_string())],
                                    )),
                                    rhs: Box::new(Expr::Var("x".to_string())),
                                },
                            ],
                        ),
                        span: Span::zero(),
                    },
                ],
                tail: Some(Box::new(Expr::IntLit(0))),
                span: Span::zero(),
            },
        );
        let report2 = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func_non_escaping]));
        assert_eq!(
            report2.closures[0].captures.get("cfg_copy"),
            Some(&CaptureMode::BySharedRef)
        );
        assert_eq!(report2.eliminated_clones, 1);
    }
}
