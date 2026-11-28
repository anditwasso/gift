// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(TYPE-DEEP-50DIM)

//! P-1 Deep Type System Passes (`p1_deep_type_system`) — Wave Z Track 3.
//!
//! `@spec(TYPE-DEEP-50DIM)`
//!
//! Implements orthogonal deep type-system dimensions **#19–#22** under Gift's
//! Selective Control law (**+0 new surface keywords**): programmers declare only
//! domain intent while the compiler enforces soundness, bounds code bloat,
//! automates heap indirection where permitted, erases protocol typestates to
//! zero-sized markers, infers variance via fixed-point iteration, and verifies
//! workspace-wide RFC-2451 coherence.
//!
//! # Locked Minimal Pareto-Optimal Designs (#19–#22)
//!
//! ## Dimension #19 — Monomorphization Quota, Type-Erased Body Factoring & Pointer-Width Sharing
//!
//!   **Objective**: Eliminate exponential/unbounded code bloat and compile-time
//!   divergence without exposing manual monomorphization pragmas or `unsafe`
//!   transmutation to users (`+0` keywords).
//!
//!   **Mechanism**:
//!
//!   Decompose the generic instantiation call graph (`MonoInstanceGraph`) into
//!      deterministic Tarjan Strongly Connected Components (SCCs).
//!
//!   For every cyclic SCC, construct the Parameter Flow Graph over
//!      `(fn_name, param_idx)` with weights `0` (identity), `+1` (type constructor
//!      wrapping or non-identity const-generic shift), and `-1` (structural peel)
//!      and run Bellman-Ford positive-cycle detection. Any strictly positive cycle
//!      is rejected statically as `E-TYPE-POLY-REC`.
//!
//!   Canonicalize concrete instantiation arguments before budgeting: uniform
//!      pointer-width types (`&T`, `&mut T`, `Box<T>`, `Arc<T>`, raw thin pointers,
//!      thin fn pointers) share a single `*const ()` physical body; zero-sized
//!      types (ZSTs / phantom markers) erase to `()`.
//!
//!   Enforce configurable per-function and crate-wide physical-body quotas and
//!      flag large polymorphic bodies (`body_ops > factoring_op_threshold`) for
//!      wrapper/inner type-erased factoring.
//!
//! ## Dimension #20 — Recursive ADT Cycle SCC Detector & Auto-Boxing
//!
//!   **Objective**: Preserve zero-heap `no_std` determinism in Zone A while
//!   eliminating manual `Box<T>` boilerplate on recursive ADTs in Zone B (`+0`
//!   keywords).
//!
//!   **Mechanism**:
//!
//!   Build the by-value ADT containment graph (`AdtTypeGraph`), ignoring
//!      edges already behind heap/arena indirection.
//!
//!   Run deterministic Tarjan SCC detection to isolate every infinite-size
//!      recursive cycle (`|scc| > 1` or self-loop).
//!
//!   **Zone A**: Reject every cyclic SCC with `E-ZONEA-RECURSIVE-ADT` and emit
//!      a deterministic typed index-arena repair hint (`ArenaIdx<T>` +
//!      `FixedArena<T, N>`).
//!
//!   **Zone B**: Select a minimal deterministic feedback-arc set (self-loops
//!      plus DFS back-edges) to auto-box (`Box<T>`), then re-verify residual
//!      acyclicity via a second Tarjan pass.
//!
//!   **Zone C**: Reject by-value recursive cycles across FFI boundaries with
//!      `E-ZONEC-RECURSIVE-ADT`.
//!
//! ## Dimension #21 — Zero-Keyword Typestate Phantom-ZST & Affine Transition Verifier
//!
//!   **Objective**: Enforce finite-state protocol compliance at zero runtime
//!   memory cost and zero keyword tax (`+0` keywords).
//!
//!   **Mechanism**:
//!
//!   Lower each declared protocol state in `TypestateMachine` to a zero-sized
//!      phantom marker struct (`size_bytes = 0`, `align_bytes = 1`,
//!      `PhantomData<StateMarker>`).
//!
//!   Symbolically execute `TransitionOp` traces under strict affine ownership:
//!      every transition consumes the source handle and binds a fresh target
//!      handle in the destination state.
//!
//!   Reject replay / use-after-move with `E-TYPESTATE-DOUBLE-USE` and illegal
//!      state edges or mismatched observations with `E-TYPESTATE-INVALID-EDGE`.
//!
//! ## Dimension #22 — Variance Fixed-Point Inference & Workspace RFC-2451 Orphan Coherence
//!
//!   **Objective**: Guarantee subtyping soundness and modular open-world
//!   coherence across multi-package workspaces without manual `+T`/`-T` variance
//!   annotations (`+0` keywords).
//!
//!   **Mechanism**:
//!
//!   Solve variance over the 4-point lattice
//!      `Bivariant < {Covariant, Contravariant} < Invariant` by monotone
//!      fixed-point iteration (guaranteed termination in at most
//!      `2 * total_params + 1` steps).
//!
//!   Enforce RFC-2451 ordered covered-type orphan rules strictly per `PkgId`
//!      (workspace co-location never bypasses package ownership): a foreign trait
//!      impl in `impl_pkg` is legal iff some argument `T_k` is local to `impl_pkg`
//!      and every preceding argument `T_0..T_{k-1}` contains no uncovered type
//!      parameter (`E-COH-ORPHAN`).
//!
//!   Run first-order Robinson unification across all workspace impls for the
//!      same `(trait_owner_pkg, trait_name)` to detect open-world overlaps
//!      (`E-COH-OVERLAP`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ============================================================================
// Shared Diagnostics & Deterministic Tarjan SCC Engine
// ============================================================================

/// Diagnostic severity level shared across deep type-system passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DiagSeverity {
    /// Hard compilation error.
    Error,
    /// Actionable compiler warning.
    Warning,
}

/// Deterministic Tarjan Strongly Connected Components (SCC) solver over a
/// `BTreeSet<String>` vertex universe and `BTreeMap<String, BTreeSet<String>>`
/// directed adjacency table.
fn tarjan_scc(
    vertices: &BTreeSet<String>,
    adjacency: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<Vec<String>> {
    struct TarjanState<'a> {
        adjacency: &'a BTreeMap<String, BTreeSet<String>>,
        next_index: usize,
        indices: BTreeMap<String, usize>,
        lowlinks: BTreeMap<String, usize>,
        on_stack: BTreeSet<String>,
        stack: Vec<String>,
        sccs: Vec<Vec<String>>,
    }

    fn strong_connect(node: &str, state: &mut TarjanState<'_>) {
        let idx = state.next_index;
        state.next_index += 1;
        state.indices.insert(node.to_string(), idx);
        state.lowlinks.insert(node.to_string(), idx);
        state.stack.push(node.to_string());
        state.on_stack.insert(node.to_string());

        if let Some(neighbors) = state.adjacency.get(node) {
            for next in neighbors {
                if !state.indices.contains_key(next) {
                    strong_connect(next, state);
                    let next_low = state.lowlinks.get(next).copied().unwrap_or(usize::MAX);
                    if let Some(cur_low) = state.lowlinks.get_mut(node)
                        && next_low < *cur_low
                    {
                        *cur_low = next_low;
                    }
                } else if state.on_stack.contains(next) {
                    let next_idx = state.indices.get(next).copied().unwrap_or(usize::MAX);
                    if let Some(cur_low) = state.lowlinks.get_mut(node)
                        && next_idx < *cur_low
                    {
                        *cur_low = next_idx;
                    }
                }
            }
        }

        let is_root = state.lowlinks.get(node) == state.indices.get(node);
        if is_root {
            let mut component = Vec::new();
            while let Some(member) = state.stack.pop() {
                state.on_stack.remove(&member);
                let done = member == node;
                component.push(member);
                if done {
                    break;
                }
            }
            component.sort();
            state.sccs.push(component);
        }
    }

    let mut state = TarjanState {
        adjacency,
        next_index: 0,
        indices: BTreeMap::new(),
        lowlinks: BTreeMap::new(),
        on_stack: BTreeSet::new(),
        stack: Vec::new(),
        sccs: Vec::new(),
    };

    for vertex in vertices {
        if !state.indices.contains_key(vertex) {
            strong_connect(vertex, &mut state);
        }
    }

    state.sccs.sort();
    state.sccs
}

/// Returns `true` when an SCC contains a directed cycle (either `len > 1` or a
/// self-loop `u -> u`).
fn is_cyclic_scc(scc: &[String], adjacency: &BTreeMap<String, BTreeSet<String>>) -> bool {
    if scc.len() > 1 {
        return true;
    }
    if let Some(only) = scc.first()
        && let Some(neighbors) = adjacency.get(only)
    {
        return neighbors.contains(only);
    }
    false
}

// ============================================================================
// Dimension #19: Monomorphization Quota, Body Factoring & Pointer-Width Sharing
// ============================================================================

/// Error code emitted when static polymorphic recursion is detected.
pub const ERR_TYPE_POLY_REC: &str = "E-TYPE-POLY-REC";

/// Warning code emitted when a single generic function exceeds its physical body quota.
pub const WARN_MONO_QUOTA_FN: &str = "W-MONO-QUOTA-FN";

/// Error code emitted when crate-wide physical monomorphization quota is exceeded in strict mode.
pub const ERR_MONO_QUOTA_TOTAL: &str = "E-MONO-QUOTA-TOTAL";

/// Warning code emitted when crate-wide physical monomorphization quota is exceeded in advisory mode.
pub const WARN_MONO_QUOTA_TOTAL: &str = "W-MONO-QUOTA-TOTAL";

/// Thin pointer-width categories eligible for `*const ()` physical body sharing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PointerKind {
    /// Shared reference `&T`.
    SharedRef,
    /// Mutable reference `&mut T`.
    MutRef,
    /// Owned heap box `Box<T>`.
    BoxPtr,
    /// Atomic reference-counted pointer `Arc<T>`.
    ArcPtr,
    /// Thin raw const pointer `*const T`.
    RawConstPtr,
    /// Thin raw mut pointer `*mut T`.
    RawMutPtr,
    /// Thin function pointer `fn(...) -> ...`.
    FnPtr,
}

/// Concrete type or const-generic argument supplied to a monomorphized instance.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MonoTypeArg {
    /// Fixed-width primitive scalar (e.g., `i64`, `u32`, `bool`).
    Scalar(String),
    /// By-value aggregate with known ABI size and alignment.
    Aggregate {
        name: String,
        size_bytes: usize,
        align_bytes: usize,
    },
    /// Thin pointer-width type canonicalized to `*const ()` for code sharing.
    PointerLike { kind: PointerKind, pointee: String },
    /// Zero-sized type (e.g., `()`, phantom typestate marker) erased to `()`.
    ZeroSized(String),
    /// Compile-time const-generic argument.
    ConstGeneric { name: String, value: i128 },
}

impl MonoTypeArg {
    /// Produces the canonical physical-body key used for deduplication.
    ///
    /// - Thin pointer-width types share `*const ()`.
    /// - Zero-sized types erase to `()`.
    /// - Value aggregates and scalars retain their exact ABI key.
    pub fn canonical_physical_key(&self) -> String {
        match self {
            Self::Scalar(name) => format!("scalar:{name}"),
            Self::Aggregate {
                name,
                size_bytes,
                align_bytes,
            } => format!("agg:{name}@{size_bytes}x{align_bytes}"),
            Self::PointerLike { .. } => "*const ()".to_string(),
            Self::ZeroSized(_) => "()".to_string(),
            Self::ConstGeneric { name, value } => format!("const:{name}={value}"),
        }
    }

    /// Produces a human-readable original argument label before canonicalization.
    pub fn display_label(&self) -> String {
        match self {
            Self::Scalar(name) => name.clone(),
            Self::Aggregate { name, .. } => name.clone(),
            Self::PointerLike { kind, pointee } => match kind {
                PointerKind::SharedRef => format!("&{pointee}"),
                PointerKind::MutRef => format!("&mut {pointee}"),
                PointerKind::BoxPtr => format!("Box<{pointee}>"),
                PointerKind::ArcPtr => format!("Arc<{pointee}>"),
                PointerKind::RawConstPtr => format!("*const {pointee}"),
                PointerKind::RawMutPtr => format!("*mut {pointee}"),
                PointerKind::FnPtr => format!("fn({pointee})"),
            },
            Self::ZeroSized(name) => name.clone(),
            Self::ConstGeneric { name, value } => format!("{name}={value}"),
        }
    }
}

/// Classification of how a generic parameter flows across a call edge.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParamFlowKind {
    /// Parameter passes through unchanged (`T -> T`, weight `0`).
    Identity,
    /// Parameter is wrapped in a type constructor (`T -> Option<T>`, weight `+1`).
    Constructed(String),
    /// Parameter is structurally peeled by coherent dispatch (`C<T> -> T`, weight `-1`).
    StructuralPeel,
    /// Const-generic parameter changes non-trivially (`N -> N + 1`, weight `+1`).
    NonIdentityConst,
}

impl ParamFlowKind {
    fn weight(&self) -> i64 {
        match self {
            Self::Identity => 0,
            Self::Constructed(_) | Self::NonIdentityConst => 1,
            Self::StructuralPeel => -1,
        }
    }
}

/// Directed parameter-flow edge between a caller's type parameter and a callee's
/// type parameter.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ParamFlowEdge {
    pub caller_param: usize,
    pub callee_param: usize,
    pub kind: ParamFlowKind,
}

/// Directed call edge in the generic instantiation graph.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MonoCallEdge {
    pub caller: String,
    pub callee: String,
    pub param_flows: Vec<ParamFlowEdge>,
}

/// Concrete requested instantiation of a generic function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MonoInstantiation {
    pub fn_name: String,
    pub type_args: Vec<MonoTypeArg>,
    pub body_ops: usize,
}

/// Generic call and instantiation graph consumed by [`check_monomorphization_budget`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonoInstanceGraph {
    pub functions: BTreeSet<String>,
    pub call_edges: BTreeMap<String, Vec<MonoCallEdge>>,
    pub instantiations: Vec<MonoInstantiation>,
}

impl MonoInstanceGraph {
    /// Creates an empty monomorphization graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a generic function symbol.
    pub fn add_function(&mut self, fn_name: impl Into<String>) {
        self.functions.insert(fn_name.into());
    }

    /// Adds a directed call edge with its parameter-flow annotations.
    pub fn add_call_edge(&mut self, edge: MonoCallEdge) {
        self.functions.insert(edge.caller.clone());
        self.functions.insert(edge.callee.clone());
        self.call_edges
            .entry(edge.caller.clone())
            .or_default()
            .push(edge);
    }

    /// Records a concrete monomorphization instantiation request.
    pub fn add_instantiation(&mut self, inst: MonoInstantiation) {
        self.functions.insert(inst.fn_name.clone());
        self.instantiations.push(inst);
    }
}

/// Configurable monomorphization quota and factoring thresholds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonoQuotaConfig {
    /// Maximum deduplicated physical bodies allowed per generic function.
    pub max_instances_per_fn: usize,
    /// Maximum total deduplicated physical bodies across the compilation unit.
    pub max_total_instances: usize,
    /// Minimum MIR/SSA operation count before recommending wrapper/inner factoring.
    pub factoring_op_threshold: usize,
    /// When `true`, exceeding total quota emits a hard error; otherwise a warning.
    pub hard_fail_on_quota: bool,
}

impl Default for MonoQuotaConfig {
    fn default() -> Self {
        Self {
            max_instances_per_fn: 32,
            max_total_instances: 1024,
            factoring_op_threshold: 40,
            hard_fail_on_quota: true,
        }
    }
}

/// Diagnostic emitted by [`check_monomorphization_budget`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonoDiagnostic {
    pub code: String,
    pub fn_name: String,
    pub severity: DiagSeverity,
    pub message: String,
}

/// Complete report returned by [`check_monomorphization_budget`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonoQuotaReport {
    /// Cyclic SCCs rejected for unbounded polymorphic recursion (`E-TYPE-POLY-REC`).
    pub poly_rec_sccs: Vec<Vec<String>>,
    /// Raw requested instantiation count before pointer-width / ZST canonicalization.
    pub total_requested_instances: usize,
    /// Deduplicated physical machine-code bodies after `*const ()` and `()` sharing.
    pub total_physical_bodies: usize,
    /// Number of instantiations eliminated by pointer-width / ZST body sharing.
    pub shared_by_pointer_width: usize,
    /// Count of individual ZST arguments erased to `()`.
    pub erased_zst_args: usize,
    /// Physical body count per generic function.
    pub per_fn_physical_bodies: BTreeMap<String, usize>,
    /// Functions eligible for type-erased wrapper/inner factoring.
    pub factoring_candidates: BTreeSet<String>,
    /// Mapping from `(fn_name, canonical_args)` to original argument lists sharing that body.
    pub canonical_groups: BTreeMap<(String, Vec<String>), Vec<Vec<String>>>,
    /// Whether either per-function or crate-wide quota was exceeded.
    pub quota_exceeded: bool,
    /// Ordered diagnostics.
    pub diagnostics: Vec<MonoDiagnostic>,
}

impl MonoQuotaReport {
    /// Returns `true` iff no `DiagSeverity::Error` diagnostics were emitted.
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|diag| diag.severity == DiagSeverity::Error)
    }
}

/// Detects whether the parameter-flow subgraph induced by a cyclic SCC has a
/// strictly positive weight cycle (unbounded polymorphic recursion).
fn scc_has_positive_param_cycle(
    scc: &[String],
    call_edges: &BTreeMap<String, Vec<MonoCallEdge>>,
) -> bool {
    let members: BTreeSet<&str> = scc.iter().map(String::as_str).collect();
    let mut node_ids: BTreeMap<(String, usize), usize> = BTreeMap::new();
    let mut weighted_edges: Vec<(usize, usize, i64)> = Vec::new();

    for caller in scc {
        if let Some(edges) = call_edges.get(caller) {
            for edge in edges {
                if !members.contains(edge.callee.as_str()) {
                    continue;
                }
                for flow in &edge.param_flows {
                    let next_id_a = node_ids.len();
                    let u = *node_ids
                        .entry((edge.caller.clone(), flow.caller_param))
                        .or_insert(next_id_a);
                    let next_id_b = node_ids.len();
                    let v = *node_ids
                        .entry((edge.callee.clone(), flow.callee_param))
                        .or_insert(next_id_b);
                    weighted_edges.push((u, v, flow.kind.weight()));
                }
            }
        }
    }

    let num_nodes = node_ids.len();
    if num_nodes == 0 || weighted_edges.is_empty() {
        return false;
    }

    // Bellman-Ford on negated weights detects strictly positive cycles.
    let mut dist = vec![0i64; num_nodes];
    for _ in 1..num_nodes {
        let mut changed = false;
        for &(u, v, w) in &weighted_edges {
            let neg_w = -w;
            let cand = dist[u].saturating_add(neg_w);
            if cand < dist[v] {
                dist[v] = cand;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    for &(u, v, w) in &weighted_edges {
        let neg_w = -w;
        if dist[u].saturating_add(neg_w) < dist[v] {
            return true;
        }
    }
    false
}

/// Checks polymorphic recursion (`E-TYPE-POLY-REC`), applies pointer-width
/// (`*const ()`) and ZST (`()`) body sharing, identifies wrapper/inner
/// factoring candidates, and enforces configurable monomorphization quotas.
pub fn check_monomorphization_budget(
    graph: &MonoInstanceGraph,
    config: &MonoQuotaConfig,
) -> MonoQuotaReport {
    let mut adjacency: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (caller, edges) in &graph.call_edges {
        let entry = adjacency.entry(caller.clone()).or_default();
        for edge in edges {
            entry.insert(edge.callee.clone());
        }
    }

    let sccs = tarjan_scc(&graph.functions, &adjacency);
    let mut poly_rec_sccs = Vec::new();
    let mut diagnostics = Vec::new();

    for scc in sccs {
        if is_cyclic_scc(&scc, &adjacency) && scc_has_positive_param_cycle(&scc, &graph.call_edges)
        {
            let cycle_label = scc.join(" -> ");
            let primary_fn = scc.first().cloned().unwrap_or_default();
            diagnostics.push(MonoDiagnostic {
                code: ERR_TYPE_POLY_REC.to_string(),
                fn_name: primary_fn,
                severity: DiagSeverity::Error,
                message: format!(
                    "unbounded polymorphic recursion detected in SCC [{cycle_label}]; \
                     type argument grows strictly across recursive call cycle"
                ),
            });
            poly_rec_sccs.push(scc);
        }
    }

    let mut canonical_groups: BTreeMap<(String, Vec<String>), Vec<Vec<String>>> = BTreeMap::new();
    let mut per_fn_max_ops: BTreeMap<String, usize> = BTreeMap::new();
    let mut erased_zst_args = 0usize;

    for inst in &graph.instantiations {
        let mut canon_args = Vec::with_capacity(inst.type_args.len());
        let mut raw_args = Vec::with_capacity(inst.type_args.len());
        for arg in &inst.type_args {
            if matches!(arg, MonoTypeArg::ZeroSized(_)) {
                erased_zst_args += 1;
            }
            canon_args.push(arg.canonical_physical_key());
            raw_args.push(arg.display_label());
        }
        canonical_groups
            .entry((inst.fn_name.clone(), canon_args))
            .or_default()
            .push(raw_args);

        let max_ops = per_fn_max_ops.entry(inst.fn_name.clone()).or_insert(0);
        if inst.body_ops > *max_ops {
            *max_ops = inst.body_ops;
        }
    }

    let mut per_fn_physical_bodies: BTreeMap<String, usize> = BTreeMap::new();
    for (fn_name, _) in canonical_groups.keys() {
        *per_fn_physical_bodies.entry(fn_name.clone()).or_insert(0) += 1;
    }

    let total_requested_instances = graph.instantiations.len();
    let total_physical_bodies = canonical_groups.len();
    let shared_by_pointer_width = total_requested_instances.saturating_sub(total_physical_bodies);

    let mut factoring_candidates = BTreeSet::new();
    let mut quota_exceeded = false;

    for (fn_name, &body_count) in &per_fn_physical_bodies {
        let max_ops = per_fn_max_ops.get(fn_name).copied().unwrap_or(0);
        if body_count > 1 && max_ops >= config.factoring_op_threshold {
            factoring_candidates.insert(fn_name.clone());
        }
        if body_count > config.max_instances_per_fn {
            quota_exceeded = true;
            factoring_candidates.insert(fn_name.clone());
            diagnostics.push(MonoDiagnostic {
                code: WARN_MONO_QUOTA_FN.to_string(),
                fn_name: fn_name.clone(),
                severity: DiagSeverity::Warning,
                message: format!(
                    "function `{fn_name}` produces {body_count} physical monomorphizations \
                     (limit {}); apply type-erased wrapper/inner factoring",
                    config.max_instances_per_fn
                ),
            });
        }
    }

    if total_physical_bodies > config.max_total_instances {
        quota_exceeded = true;
        let (code, severity) = if config.hard_fail_on_quota {
            (ERR_MONO_QUOTA_TOTAL, DiagSeverity::Error)
        } else {
            (WARN_MONO_QUOTA_TOTAL, DiagSeverity::Warning)
        };
        diagnostics.push(MonoDiagnostic {
            code: code.to_string(),
            fn_name: "<crate>".to_string(),
            severity,
            message: format!(
                "crate-wide physical monomorphizations ({total_physical_bodies}) exceed \
                 configured budget ({})",
                config.max_total_instances
            ),
        });
    }

    MonoQuotaReport {
        poly_rec_sccs,
        total_requested_instances,
        total_physical_bodies,
        shared_by_pointer_width,
        erased_zst_args,
        per_fn_physical_bodies,
        factoring_candidates,
        canonical_groups,
        quota_exceeded,
        diagnostics,
    }
}

// ============================================================================
// Dimension #20: Recursive ADT Cycle SCC Detector & Auto-Boxing
// ============================================================================

/// Error code emitted when Zone A contains a by-value recursive ADT cycle.
pub const ERR_ZONEA_RECURSIVE_ADT: &str = "E-ZONEA-RECURSIVE-ADT";

/// Error code emitted when Zone C FFI boundary contains a by-value recursive ADT cycle.
pub const ERR_ZONEC_RECURSIVE_ADT: &str = "E-ZONEC-RECURSIVE-ADT";

/// Execution zone governing recursive ADT layout legality and auto-boxing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ZoneKind {
    /// Core M0 (`no_std`, zero-alloc): recursive by-value ADTs rejected with arena hint.
    ZoneA,
    /// Managed heap orchestration: minimal cycle-breaking edges auto-boxed to `Box<T>`.
    ZoneB,
    /// Foreign FFI boundary: recursive by-value ADTs rejected.
    ZoneC,
}

/// Directed field-containment edge between two ADTs (`from_adt.field_name: to_adt`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AdtFieldEdge {
    pub from_adt: String,
    pub field_name: String,
    pub to_adt: String,
    /// `true` if the field is already behind `Box<T>`, `ArenaIdx<T>`, or `&T`.
    pub already_indirected: bool,
}

/// ADT containment graph analyzed by [`plan_recursive_adt_boxing`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdtTypeGraph {
    pub adts: BTreeSet<String>,
    pub edges: BTreeMap<String, Vec<AdtFieldEdge>>,
}

impl AdtTypeGraph {
    /// Creates an empty ADT containment graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an ADT name.
    pub fn add_adt(&mut self, name: impl Into<String>) {
        self.adts.insert(name.into());
    }

    /// Adds a directed field containment edge.
    pub fn add_field_edge(&mut self, edge: AdtFieldEdge) {
        self.adts.insert(edge.from_adt.clone());
        self.adts.insert(edge.to_adt.clone());
        self.edges
            .entry(edge.from_adt.clone())
            .or_default()
            .push(edge);
    }
}

/// Concrete Zone B auto-boxing rewrite decision for one cycle-breaking field edge.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BoxedEdgeDecision {
    pub from_adt: String,
    pub field_name: String,
    pub to_adt: String,
    pub lowered_rust_type: String,
}

/// Diagnostic emitted by [`plan_recursive_adt_boxing`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdtBoxingDiagnostic {
    pub code: String,
    pub adt_cycle: Vec<String>,
    pub message: String,
    pub repair_hint: Option<String>,
}

/// Complete output of [`plan_recursive_adt_boxing`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdtBoxingPlan {
    pub zone: ZoneKind,
    pub cyclic_sccs: Vec<Vec<String>>,
    pub boxed_edges: Vec<BoxedEdgeDecision>,
    pub acyclic_after_boxing: bool,
    pub diagnostics: Vec<AdtBoxingDiagnostic>,
}

impl AdtBoxingPlan {
    /// Returns `true` iff no errors were emitted and the resulting layout is finite.
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty() && self.acyclic_after_boxing
    }
}

/// Builds the by-value adjacency map excluding already-indirected and boxed edges.
fn build_adt_by_value_adjacency(
    graph: &AdtTypeGraph,
    boxed_keys: &BTreeSet<(String, String, String)>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut adjacency: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (from_adt, field_edges) in &graph.edges {
        let entry = adjacency.entry(from_adt.clone()).or_default();
        for edge in field_edges {
            if edge.already_indirected {
                continue;
            }
            let key = (
                edge.from_adt.clone(),
                edge.field_name.clone(),
                edge.to_adt.clone(),
            );
            if boxed_keys.contains(&key) {
                continue;
            }
            entry.insert(edge.to_adt.clone());
        }
    }
    adjacency
}

/// Selects minimal deterministic cycle-breaking edges inside a cyclic SCC using
/// self-loop elimination followed by deterministic DFS back-edge cuts.
fn select_cycle_breaking_edges(
    scc: &[String],
    graph: &AdtTypeGraph,
    boxed_keys: &mut BTreeSet<(String, String, String)>,
    decisions: &mut Vec<BoxedEdgeDecision>,
) {
    let members: BTreeSet<&str> = scc.iter().map(String::as_str).collect();

    // Step 1: Every by-value self-loop `T.field: T` must be boxed.
    for adt in scc {
        if let Some(field_edges) = graph.edges.get(adt) {
            let mut sorted_edges = field_edges.clone();
            sorted_edges.sort();
            for edge in sorted_edges {
                if !edge.already_indirected && edge.from_adt == edge.to_adt {
                    let key = (
                        edge.from_adt.clone(),
                        edge.field_name.clone(),
                        edge.to_adt.clone(),
                    );
                    if boxed_keys.insert(key) {
                        decisions.push(BoxedEdgeDecision {
                            lowered_rust_type: format!("Box<{}>", edge.to_adt),
                            from_adt: edge.from_adt,
                            field_name: edge.field_name,
                            to_adt: edge.to_adt,
                        });
                    }
                }
            }
        }
    }

    // Step 2: Deterministic DFS back-edge cut for multi-node cycles in the SCC.
    struct DfsState<'a> {
        graph: &'a AdtTypeGraph,
        members: &'a BTreeSet<&'a str>,
        visiting: BTreeSet<String>,
        visited: BTreeSet<String>,
        boxed_keys: &'a mut BTreeSet<(String, String, String)>,
        decisions: &'a mut Vec<BoxedEdgeDecision>,
    }

    fn dfs_cut(node: &str, state: &mut DfsState<'_>) {
        state.visiting.insert(node.to_string());
        if let Some(field_edges) = state.graph.edges.get(node) {
            let mut sorted_edges = field_edges.clone();
            sorted_edges.sort();
            for edge in sorted_edges {
                if edge.already_indirected || !state.members.contains(edge.to_adt.as_str()) {
                    continue;
                }
                let key = (
                    edge.from_adt.clone(),
                    edge.field_name.clone(),
                    edge.to_adt.clone(),
                );
                if state.boxed_keys.contains(&key) {
                    continue;
                }
                if state.visiting.contains(&edge.to_adt) {
                    // Back-edge closes a directed cycle: box all by-value parallel fields
                    // along this directed pair (u -> v) to break the edge completely.
                    if state.boxed_keys.insert(key) {
                        state.decisions.push(BoxedEdgeDecision {
                            lowered_rust_type: format!("Box<{}>", edge.to_adt),
                            from_adt: edge.from_adt,
                            field_name: edge.field_name,
                            to_adt: edge.to_adt,
                        });
                    }
                } else if !state.visited.contains(&edge.to_adt) {
                    dfs_cut(&edge.to_adt, state);
                }
            }
        }
        state.visiting.remove(node);
        state.visited.insert(node.to_string());
    }

    let mut dfs_state = DfsState {
        graph,
        members: &members,
        visiting: BTreeSet::new(),
        visited: BTreeSet::new(),
        boxed_keys,
        decisions,
    };

    for adt in scc {
        if !dfs_state.visited.contains(adt) {
            dfs_cut(adt, &mut dfs_state);
        }
    }
}

/// Detects recursive by-value ADT cycles via Tarjan SCC and applies zone-specific
/// resolution:
///
///   `ZoneKind::ZoneA`: rejects cycles with `E-ZONEA-RECURSIVE-ADT` and an
///   index-arena repair hint.
///
///   `ZoneKind::ZoneB`: auto-boxes minimal cycle-breaking edges (`Box<T>`) and
///   verifies residual acyclicity.
///
///   `ZoneKind::ZoneC`: rejects cycles with `E-ZONEC-RECURSIVE-ADT`.
pub fn plan_recursive_adt_boxing(graph: &AdtTypeGraph, zone: ZoneKind) -> AdtBoxingPlan {
    let mut boxed_keys: BTreeSet<(String, String, String)> = BTreeSet::new();
    let initial_adj = build_adt_by_value_adjacency(graph, &boxed_keys);
    let sccs = tarjan_scc(&graph.adts, &initial_adj);

    let mut cyclic_sccs = Vec::new();
    let mut boxed_edges = Vec::new();
    let mut diagnostics = Vec::new();

    for scc in sccs {
        if !is_cyclic_scc(&scc, &initial_adj) {
            continue;
        }
        let cycle_label = scc.join(" -> ");
        match zone {
            ZoneKind::ZoneA => {
                let anchor_adt = scc.first().cloned().unwrap_or_default();
                let sample_field = graph
                    .edges
                    .get(&anchor_adt)
                    .and_then(|edges| {
                        let scc_set: BTreeSet<&str> = scc.iter().map(String::as_str).collect();
                        edges.iter().next().filter(|e| {
                            !e.already_indirected && scc_set.contains(e.to_adt.as_str())
                        })
                    })
                    .map(|e| format!("{}.{}: {}", e.from_adt, e.field_name, e.to_adt))
                    .unwrap_or_else(|| format!("{anchor_adt}::<recursive_field>"));

                diagnostics.push(AdtBoxingDiagnostic {
                    code: ERR_ZONEA_RECURSIVE_ADT.to_string(),
                    adt_cycle: scc.clone(),
                    message: format!(
                        "Zone A forbids recursive by-value ADT cycle [{cycle_label}] \
                         (infinite stack size and zero-heap invariant)"
                    ),
                    repair_hint: Some(format!(
                        "replace recursive field `{sample_field}` with typed arena index \
                         `ArenaIdx<{anchor_adt}>` stored in a bounded `FixedArena<{anchor_adt}, N>`"
                    )),
                });
            }
            ZoneKind::ZoneB => {
                select_cycle_breaking_edges(&scc, graph, &mut boxed_keys, &mut boxed_edges);
            }
            ZoneKind::ZoneC => {
                diagnostics.push(AdtBoxingDiagnostic {
                    code: ERR_ZONEC_RECURSIVE_ADT.to_string(),
                    adt_cycle: scc.clone(),
                    message: format!(
                        "Zone C FFI boundary forbids recursive by-value ADT cycle [{cycle_label}]"
                    ),
                    repair_hint: Some(
                        "pass an opaque FFI handle or materialize the recursive graph in Zone B"
                            .to_string(),
                    ),
                });
            }
        }
        cyclic_sccs.push(scc);
    }

    boxed_edges.sort();

    // Post-cut acyclicity verification via second Tarjan pass.
    let residual_adj = build_adt_by_value_adjacency(graph, &boxed_keys);
    let residual_sccs = tarjan_scc(&graph.adts, &residual_adj);
    let acyclic_after_boxing = !residual_sccs
        .iter()
        .any(|scc| is_cyclic_scc(scc, &residual_adj));

    AdtBoxingPlan {
        zone,
        cyclic_sccs,
        boxed_edges,
        acyclic_after_boxing,
        diagnostics,
    }
}

// ============================================================================
// Dimension #21: Zero-Keyword Typestate Phantom-ZST & Affine Transition Verifier
// ============================================================================

/// Error code emitted when a protocol operation requests an undeclared or invalid
/// state transition or mismatched state observation.
pub const ERR_TYPESTATE_INVALID_EDGE: &str = "E-TYPESTATE-INVALID-EDGE";

/// Error code emitted when an affine protocol handle is used after being consumed
/// by a prior transition or drop.
pub const ERR_TYPESTATE_DOUBLE_USE: &str = "E-TYPESTATE-DOUBLE-USE";

/// Finite-state protocol definition lowered to zero-sized phantom markers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypestateMachine {
    pub name: String,
    pub states: BTreeSet<String>,
    pub initial_state: String,
    pub terminal_states: BTreeSet<String>,
    /// Allowed transitions keyed by `(from_state, action_name) -> to_state`.
    pub transitions: BTreeMap<(String, String), String>,
}

impl TypestateMachine {
    /// Creates a new typestate protocol machine with its declared initial state.
    pub fn new(name: impl Into<String>, initial_state: impl Into<String>) -> Self {
        let init = initial_state.into();
        let mut states = BTreeSet::new();
        states.insert(init.clone());
        Self {
            name: name.into(),
            states,
            initial_state: init,
            terminal_states: BTreeSet::new(),
            transitions: BTreeMap::new(),
        }
    }

    /// Adds a state to the protocol machine.
    pub fn add_state(&mut self, state: impl Into<String>) {
        self.states.insert(state.into());
    }

    /// Marks a state as a valid terminal state (implicitly adding it to `states`).
    pub fn mark_terminal(&mut self, state: impl Into<String>) {
        let s = state.into();
        self.states.insert(s.clone());
        self.terminal_states.insert(s);
    }

    /// Adds an allowed directed transition `(from_state, action) -> to_state`.
    pub fn add_transition(
        &mut self,
        from_state: impl Into<String>,
        action: impl Into<String>,
        to_state: impl Into<String>,
    ) {
        let from = from_state.into();
        let to = to_state.into();
        self.states.insert(from.clone());
        self.states.insert(to.clone());
        self.transitions.insert((from, action.into()), to);
    }
}

/// Symbolic protocol trace operation verified under affine ownership.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionOp {
    /// Introduces a fresh handle in `initial_state`.
    Create {
        handle_id: String,
        initial_state: String,
    },
    /// Affinely consumes `handle_id` via `action`, producing `next_handle_id`
    /// in the target state.
    Transition {
        handle_id: String,
        action: String,
        next_handle_id: String,
    },
    /// Non-consuming borrow assertion that `handle_id` is currently in `expected_state`.
    Observe {
        handle_id: String,
        expected_state: String,
    },
    /// Explicitly terminates/drops `handle_id` (valid in terminal states or affine drop).
    DropHandle { handle_id: String },
}

/// Zero-sized Rust phantom marker generated for one protocol state.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PhantomMarkerLowering {
    pub state_name: String,
    pub rust_marker_ident: String,
    pub size_bytes: usize,
    pub align_bytes: usize,
}

/// Diagnostic emitted by [`verify_typestate_protocol`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypestateDiagnostic {
    pub code: String,
    pub step_index: usize,
    pub handle_id: String,
    pub message: String,
}

/// Complete verification and ZST lowering report returned by [`verify_typestate_protocol`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypestateVerificationReport {
    pub machine_name: String,
    /// Zero-sized phantom marker definitions (`size_bytes == 0`, `align_bytes == 1`).
    pub phantom_markers: Vec<PhantomMarkerLowering>,
    /// Handles still live at the end of the trace and their active phantom state.
    pub final_live_handles: BTreeMap<String, String>,
    /// Handles affinely consumed by a transition or drop.
    pub consumed_handles: BTreeSet<String>,
    /// Live handles whose final state is not in `terminal_states` (informational).
    pub unterminated_handles: BTreeSet<String>,
    /// Ordered verification diagnostics.
    pub diagnostics: Vec<TypestateDiagnostic>,
}

impl TypestateVerificationReport {
    /// Returns `true` iff zero protocol or affine-ownership violations occurred.
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HandleSlot {
    Live(String),
    Consumed { consumed_at_step: usize },
}

/// Lowers protocol states to zero-sized phantom markers (`PhantomData<State>`)
/// and verifies a sequence of affine [`TransitionOp`]s against `machine`.
pub fn verify_typestate_protocol(
    machine: &TypestateMachine,
    ops: &[TransitionOp],
) -> TypestateVerificationReport {
    let phantom_markers: Vec<PhantomMarkerLowering> = machine
        .states
        .iter()
        .map(|state| PhantomMarkerLowering {
            state_name: state.clone(),
            rust_marker_ident: format!("{}State_{}", machine.name, state),
            size_bytes: 0,
            align_bytes: 1,
        })
        .collect();

    let mut slots: BTreeMap<String, HandleSlot> = BTreeMap::new();
    let mut diagnostics = Vec::new();

    for (step_index, op) in ops.iter().enumerate() {
        match op {
            TransitionOp::Create {
                handle_id,
                initial_state,
            } => {
                if !machine.states.contains(initial_state)
                    || *initial_state != machine.initial_state
                {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_INVALID_EDGE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!(
                            "cannot initialize `{}` handle `{handle_id}` in state `{initial_state}` \
                             (expected initial state `{}`)",
                            machine.name, machine.initial_state
                        ),
                    });
                    continue;
                }
                if slots.contains_key(handle_id) {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_DOUBLE_USE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!(
                            "handle `{handle_id}` was already bound earlier in protocol `{}`",
                            machine.name
                        ),
                    });
                    continue;
                }
                slots.insert(handle_id.clone(), HandleSlot::Live(initial_state.clone()));
            }
            TransitionOp::Transition {
                handle_id,
                action,
                next_handle_id,
            } => match slots.get(handle_id).cloned() {
                Some(HandleSlot::Live(current_state)) => {
                    let key = (current_state.clone(), action.clone());
                    if let Some(target_state) = machine.transitions.get(&key).cloned() {
                        // Affinely consume the source handle first.
                        slots.insert(
                            handle_id.clone(),
                            HandleSlot::Consumed {
                                consumed_at_step: step_index,
                            },
                        );
                        // Allow shadowing same handle_id only if it was just consumed,
                        // otherwise guard against clobbering a distinct live/consumed handle.
                        if next_handle_id != handle_id && slots.contains_key(next_handle_id) {
                            diagnostics.push(TypestateDiagnostic {
                                code: ERR_TYPESTATE_DOUBLE_USE.to_string(),
                                step_index,
                                handle_id: next_handle_id.clone(),
                                message: format!(
                                    "target handle `{next_handle_id}` already exists in protocol `{}`",
                                    machine.name
                                ),
                            });
                        } else {
                            slots.insert(next_handle_id.clone(), HandleSlot::Live(target_state));
                        }
                    } else {
                        diagnostics.push(TypestateDiagnostic {
                            code: ERR_TYPESTATE_INVALID_EDGE.to_string(),
                            step_index,
                            handle_id: handle_id.clone(),
                            message: format!(
                                "invalid transition `{action}` from state `{current_state}` \
                                 on protocol `{}`",
                                machine.name
                            ),
                        });
                    }
                }
                Some(HandleSlot::Consumed { consumed_at_step }) => {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_DOUBLE_USE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!(
                            "affine double-use of handle `{handle_id}` on action `{action}` \
                             (already consumed at step {consumed_at_step})"
                        ),
                    });
                }
                None => {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_INVALID_EDGE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!(
                            "transition `{action}` references unknown handle `{handle_id}`"
                        ),
                    });
                }
            },
            TransitionOp::Observe {
                handle_id,
                expected_state,
            } => match slots.get(handle_id) {
                Some(HandleSlot::Live(current_state)) => {
                    if current_state != expected_state {
                        diagnostics.push(TypestateDiagnostic {
                            code: ERR_TYPESTATE_INVALID_EDGE.to_string(),
                            step_index,
                            handle_id: handle_id.clone(),
                            message: format!(
                                "handle `{handle_id}` is in state `{current_state}`, \
                                 not expected `{expected_state}`"
                            ),
                        });
                    }
                }
                Some(HandleSlot::Consumed { consumed_at_step }) => {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_DOUBLE_USE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!(
                            "cannot observe consumed handle `{handle_id}` \
                             (consumed at step {consumed_at_step})"
                        ),
                    });
                }
                None => {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_INVALID_EDGE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!("cannot observe unknown handle `{handle_id}`"),
                    });
                }
            },
            TransitionOp::DropHandle { handle_id } => match slots.get(handle_id) {
                Some(HandleSlot::Live(_)) => {
                    slots.insert(
                        handle_id.clone(),
                        HandleSlot::Consumed {
                            consumed_at_step: step_index,
                        },
                    );
                }
                Some(HandleSlot::Consumed { consumed_at_step }) => {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_DOUBLE_USE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!(
                            "double drop on handle `{handle_id}` \
                             (already consumed at step {consumed_at_step})"
                        ),
                    });
                }
                None => {
                    diagnostics.push(TypestateDiagnostic {
                        code: ERR_TYPESTATE_INVALID_EDGE.to_string(),
                        step_index,
                        handle_id: handle_id.clone(),
                        message: format!("cannot drop unknown handle `{handle_id}`"),
                    });
                }
            },
        }
    }

    let mut final_live_handles = BTreeMap::new();
    let mut consumed_handles = BTreeSet::new();
    let mut unterminated_handles = BTreeSet::new();

    for (handle_id, slot) in slots {
        match slot {
            HandleSlot::Live(state) => {
                if !machine.terminal_states.is_empty() && !machine.terminal_states.contains(&state)
                {
                    unterminated_handles.insert(handle_id.clone());
                }
                final_live_handles.insert(handle_id, state);
            }
            HandleSlot::Consumed { .. } => {
                consumed_handles.insert(handle_id);
            }
        }
    }

    TypestateVerificationReport {
        machine_name: machine.name.clone(),
        phantom_markers,
        final_live_handles,
        consumed_handles,
        unterminated_handles,
        diagnostics,
    }
}

// ============================================================================
// Dimension #22: Variance Fixed-Point Inference & Workspace RFC-2451 Coherence
// ============================================================================

/// Error code emitted when a trait/effect impl violates RFC-2451 orphan rules.
pub const ERR_COH_ORPHAN: &str = "E-COH-ORPHAN";

/// Error code emitted when two workspace impls overlap under open-world unification.
pub const ERR_COH_OVERLAP: &str = "E-COH-OVERLAP";

/// 4-point subtyping variance lattice:
/// `Bivariant < {Covariant, Contravariant} < Invariant`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Variance {
    /// Subtype-preserving (`T <: U => F<T> <: F<U>`).
    Covariant,
    /// Subtype-reversing (`T <: U => F<U> <: F<T>`).
    Contravariant,
    /// Neither covariant nor contravariant (`F<T> <: F<U> <=> T == U`).
    Invariant,
    /// Unused / unconstrained parameter (lattice bottom).
    Bivariant,
}

impl Variance {
    /// Lattice join (least upper bound) combining two variance constraints on
    /// the same parameter.
    pub fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Bivariant, x) | (x, Self::Bivariant) => x,
            (Self::Covariant, Self::Covariant) => Self::Covariant,
            (Self::Contravariant, Self::Contravariant) => Self::Contravariant,
            (Self::Invariant, _)
            | (_, Self::Invariant)
            | (Self::Covariant, Self::Contravariant)
            | (Self::Contravariant, Self::Covariant) => Self::Invariant,
        }
    }

    /// Composes an ambient outer variance with an inner constructor's variance
    /// (`outer ∘ inner`).
    pub fn compose(self, inner: Self) -> Self {
        match (self, inner) {
            (Self::Bivariant, _) | (_, Self::Bivariant) => Self::Bivariant,
            (Self::Covariant, x) => x,
            (Self::Contravariant, Self::Covariant) => Self::Contravariant,
            (Self::Contravariant, Self::Contravariant) => Self::Covariant,
            (Self::Contravariant, Self::Invariant) | (Self::Invariant, _) => Self::Invariant,
        }
    }
}

impl fmt::Display for Variance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Covariant => write!(f, "covariant"),
            Self::Contravariant => write!(f, "contravariant"),
            Self::Invariant => write!(f, "invariant"),
            Self::Bivariant => write!(f, "bivariant"),
        }
    }
}

/// Type expression tree used by [`infer_type_variances`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VarianceTypeExpr {
    /// Reference to the enclosing nominal type's `idx`-th generic parameter.
    Param(usize),
    /// Ground/concrete type independent of enclosing parameters.
    Concrete(String),
    /// Shared reference `&T` (covariant in `T`).
    SharedRef(Box<VarianceTypeExpr>),
    /// Mutable reference `&mut T` (invariant in `T`).
    MutRef(Box<VarianceTypeExpr>),
    /// Function type `fn(params...) -> ret` (contravariant in params, covariant in ret).
    FnType {
        params: Vec<VarianceTypeExpr>,
        ret: Box<VarianceTypeExpr>,
    },
    /// Application of a declared nominal type `Name<args...>`.
    Named {
        type_name: String,
        args: Vec<VarianceTypeExpr>,
    },
}

/// Nominal generic type declaration supplied to [`infer_type_variances`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VarianceTypeDecl {
    pub name: String,
    pub param_count: usize,
    pub field_types: Vec<VarianceTypeExpr>,
}

/// Result of monotone fixed-point variance inference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VarianceInferenceResult {
    pub variances: BTreeMap<String, Vec<Variance>>,
    pub iterations: usize,
    pub converged: bool,
}

fn collect_expr_variances(
    expr: &VarianceTypeExpr,
    ambient: Variance,
    table: &BTreeMap<String, Vec<Variance>>,
    out: &mut [Variance],
) {
    match expr {
        VarianceTypeExpr::Param(idx) => {
            if let Some(slot) = out.get_mut(*idx) {
                *slot = slot.join(ambient);
            }
        }
        VarianceTypeExpr::Concrete(_) => {}
        VarianceTypeExpr::SharedRef(inner) => {
            collect_expr_variances(inner, ambient.compose(Variance::Covariant), table, out);
        }
        VarianceTypeExpr::MutRef(inner) => {
            collect_expr_variances(inner, ambient.compose(Variance::Invariant), table, out);
        }
        VarianceTypeExpr::FnType { params, ret } => {
            let param_ambient = ambient.compose(Variance::Contravariant);
            for param in params {
                collect_expr_variances(param, param_ambient, table, out);
            }
            collect_expr_variances(ret, ambient.compose(Variance::Covariant), table, out);
        }
        VarianceTypeExpr::Named { type_name, args } => {
            if let Some(target_variances) = table.get(type_name) {
                for (arg_idx, arg) in args.iter().enumerate() {
                    let param_var = target_variances
                        .get(arg_idx)
                        .copied()
                        .unwrap_or(Variance::Invariant);
                    collect_expr_variances(arg, ambient.compose(param_var), table, out);
                }
            } else {
                // Unknown external nominal constructor defaults conservatively to Invariant.
                let inv_ambient = ambient.compose(Variance::Invariant);
                for arg in args {
                    collect_expr_variances(arg, inv_ambient, table, out);
                }
            }
        }
    }
}

/// Solves exact variance for every generic parameter of every declared nominal
/// type via monotone fixed-point iteration over the 4-point variance lattice.
pub fn infer_type_variances(decls: &[VarianceTypeDecl]) -> VarianceInferenceResult {
    let mut decl_map: BTreeMap<String, &VarianceTypeDecl> = BTreeMap::new();
    let mut table: BTreeMap<String, Vec<Variance>> = BTreeMap::new();
    let mut total_params = 0usize;

    for decl in decls {
        decl_map.insert(decl.name.clone(), decl);
        table.insert(
            decl.name.clone(),
            vec![Variance::Bivariant; decl.param_count],
        );
        total_params += decl.param_count;
    }

    // Lattice height is 2 (Bivariant -> Co/Contra -> Invariant), so termination
    // is mathematically guaranteed within `2 * total_params + 2` iterations.
    let max_iterations = total_params.saturating_mul(2).saturating_add(2);
    let mut iterations = 0usize;
    let mut converged = false;

    while iterations < max_iterations {
        iterations += 1;
        let mut changed = false;
        let snapshot = table.clone();

        for (type_name, decl) in &decl_map {
            let mut next_vars = vec![Variance::Bivariant; decl.param_count];
            for field_ty in &decl.field_types {
                collect_expr_variances(field_ty, Variance::Covariant, &snapshot, &mut next_vars);
            }
            if let Some(current) = table.get_mut(type_name)
                && *current != next_vars
            {
                *current = next_vars;
                changed = true;
            }
        }

        if !changed {
            converged = true;
            break;
        }
    }

    VarianceInferenceResult {
        variances: table,
        iterations,
        converged,
    }
}

/// Type argument AST used for RFC-2451 orphan checking and open-world overlap
/// unification.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CoherenceTypeArg {
    /// Unconstrained generic type parameter (e.g., `T`).
    TypeParam(String),
    /// Nominal type constructor owned by `owner_pkg`.
    Nominal {
        owner_pkg: String,
        type_name: String,
        args: Vec<CoherenceTypeArg>,
    },
    /// `@fundamental` wrapper (e.g., `&T`, `&mut T`, `Box<T>` when marked fundamental).
    Fundamental {
        wrapper_name: String,
        inner: Box<CoherenceTypeArg>,
    },
    /// Opaque associated type projection (counts as uncovered under RFC-2451).
    AssociatedOpaque {
        base_param: String,
        assoc_name: String,
    },
}

impl CoherenceTypeArg {
    /// Returns `true` iff this type is local to `impl_pkg` under RFC-2451.
    fn is_local_to(&self, impl_pkg: &str) -> bool {
        match self {
            Self::Nominal { owner_pkg, .. } => owner_pkg == impl_pkg,
            Self::Fundamental { inner, .. } => inner.is_local_to(impl_pkg),
            Self::TypeParam(_) | Self::AssociatedOpaque { .. } => false,
        }
    }

    /// Returns `true` iff this type contains an uncovered type parameter or
    /// opaque associated type under RFC-2451.
    fn has_uncovered_type_param(&self) -> bool {
        match self {
            Self::TypeParam(_) | Self::AssociatedOpaque { .. } => true,
            Self::Fundamental { inner, .. } => inner.has_uncovered_type_param(),
            Self::Nominal { .. } => false,
        }
    }

    /// Alpha-renames type parameters with a namespace prefix so two impls can be
    /// unified without variable capture.
    fn alpha_rename(&self, prefix: &str) -> Self {
        match self {
            Self::TypeParam(name) => Self::TypeParam(format!("{prefix}::{name}")),
            Self::Nominal {
                owner_pkg,
                type_name,
                args,
            } => Self::Nominal {
                owner_pkg: owner_pkg.clone(),
                type_name: type_name.clone(),
                args: args.iter().map(|a| a.alpha_rename(prefix)).collect(),
            },
            Self::Fundamental {
                wrapper_name,
                inner,
            } => Self::Fundamental {
                wrapper_name: wrapper_name.clone(),
                inner: Box::new(inner.alpha_rename(prefix)),
            },
            Self::AssociatedOpaque {
                base_param,
                assoc_name,
            } => Self::AssociatedOpaque {
                base_param: format!("{prefix}::{base_param}"),
                assoc_name: assoc_name.clone(),
            },
        }
    }
}

/// Coherent trait/effect implementation declared in a workspace package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceTraitImpl {
    pub impl_id: String,
    pub impl_pkg: String,
    pub trait_owner_pkg: String,
    pub trait_name: String,
    /// Ordered type arguments `[Self, P1, P2, ...]` scanned by RFC-2451.
    pub type_args: Vec<CoherenceTypeArg>,
}

/// Diagnostic emitted by [`verify_workspace_orphan_coherence`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoherenceDiagnostic {
    pub code: String,
    pub impl_id: String,
    pub impl_pkg: String,
    pub message: String,
}

/// Complete workspace RFC-2451 orphan and open-world overlap coherence report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceCoherenceReport {
    pub checked_impls: usize,
    pub accepted_impls: BTreeSet<String>,
    pub orphan_violations: BTreeSet<String>,
    pub overlap_pairs: Vec<(String, String)>,
    pub diagnostics: Vec<CoherenceDiagnostic>,
}

impl WorkspaceCoherenceReport {
    /// Returns `true` iff zero orphan or overlap violations were detected.
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

/// Evaluates the RFC-2451 ordered covered-type orphan rule for a single impl.
fn satisfies_rfc2451_orphan_rule(item: &WorkspaceTraitImpl) -> bool {
    if item.trait_owner_pkg == item.impl_pkg {
        return true;
    }
    for (idx, arg) in item.type_args.iter().enumerate() {
        if arg.is_local_to(&item.impl_pkg) {
            let preceding_all_covered = item.type_args[..idx]
                .iter()
                .all(|prev| !prev.has_uncovered_type_param());
            if preceding_all_covered {
                return true;
            }
        }
        if arg.has_uncovered_type_param() {
            // Any uncovered parameter at `idx` blocks all later positions `> idx`.
            return false;
        }
    }
    false
}

fn resolve_subst(
    ty: &CoherenceTypeArg,
    subst: &BTreeMap<String, CoherenceTypeArg>,
) -> CoherenceTypeArg {
    let mut current = ty.clone();
    let mut seen = BTreeSet::new();
    while let CoherenceTypeArg::TypeParam(ref var) = current {
        if !seen.insert(var.clone()) {
            break;
        }
        if let Some(bound) = subst.get(var) {
            current = bound.clone();
        } else {
            break;
        }
    }
    current
}

fn occurs_in(var: &str, ty: &CoherenceTypeArg, subst: &BTreeMap<String, CoherenceTypeArg>) -> bool {
    let resolved = resolve_subst(ty, subst);
    match resolved {
        CoherenceTypeArg::TypeParam(name) => name == var,
        CoherenceTypeArg::Nominal { args, .. } => args.iter().any(|arg| occurs_in(var, arg, subst)),
        CoherenceTypeArg::Fundamental { inner, .. } => occurs_in(var, &inner, subst),
        CoherenceTypeArg::AssociatedOpaque { base_param, .. } => base_param == var,
    }
}

fn unify_type_args(
    lhs: &CoherenceTypeArg,
    rhs: &CoherenceTypeArg,
    subst: &mut BTreeMap<String, CoherenceTypeArg>,
) -> bool {
    let a = resolve_subst(lhs, subst);
    let b = resolve_subst(rhs, subst);
    if a == b {
        return true;
    }
    match (a, b) {
        (CoherenceTypeArg::TypeParam(v), other) => {
            if occurs_in(&v, &other, subst) {
                false
            } else {
                subst.insert(v, other);
                true
            }
        }
        (other, CoherenceTypeArg::TypeParam(v)) => {
            if occurs_in(&v, &other, subst) {
                false
            } else {
                subst.insert(v, other);
                true
            }
        }
        (CoherenceTypeArg::AssociatedOpaque { .. }, _)
        | (_, CoherenceTypeArg::AssociatedOpaque { .. }) => true,
        (
            CoherenceTypeArg::Nominal {
                owner_pkg: o1,
                type_name: n1,
                args: a1,
            },
            CoherenceTypeArg::Nominal {
                owner_pkg: o2,
                type_name: n2,
                args: a2,
            },
        ) => {
            if o1 != o2 || n1 != n2 || a1.len() != a2.len() {
                return false;
            }
            for (x, y) in a1.iter().zip(a2.iter()) {
                if !unify_type_args(x, y, subst) {
                    return false;
                }
            }
            true
        }
        (
            CoherenceTypeArg::Fundamental {
                wrapper_name: w1,
                inner: i1,
            },
            CoherenceTypeArg::Fundamental {
                wrapper_name: w2,
                inner: i2,
            },
        ) => w1 == w2 && unify_type_args(&i1, &i2, subst),
        _ => false,
    }
}

fn impls_overlap(lhs: &WorkspaceTraitImpl, rhs: &WorkspaceTraitImpl) -> bool {
    if lhs.trait_owner_pkg != rhs.trait_owner_pkg
        || lhs.trait_name != rhs.trait_name
        || lhs.type_args.len() != rhs.type_args.len()
    {
        return false;
    }
    let mut subst = BTreeMap::new();
    for (a, b) in lhs.type_args.iter().zip(rhs.type_args.iter()) {
        let a_renamed = a.alpha_rename("L");
        let b_renamed = b.alpha_rename("R");
        if !unify_type_args(&a_renamed, &b_renamed, &mut subst) {
            return false;
        }
    }
    true
}

/// Enforces RFC-2451 ordered covered-type orphan rules strictly per package
/// across a multi-package workspace and checks cross-workspace open-world
/// overlap via first-order Robinson unification.
pub fn verify_workspace_orphan_coherence(impls: &[WorkspaceTraitImpl]) -> WorkspaceCoherenceReport {
    let mut orphan_violations = BTreeSet::new();
    let mut accepted_impls = BTreeSet::new();
    let mut overlap_pairs = Vec::new();
    let mut diagnostics = Vec::new();

    // Group impls by `(trait_owner_pkg, trait_name)` for O(group^2) overlap checks.
    let mut by_trait: BTreeMap<(String, String), Vec<&WorkspaceTraitImpl>> = BTreeMap::new();

    for item in impls {
        if !satisfies_rfc2451_orphan_rule(item) {
            orphan_violations.insert(item.impl_id.clone());
            diagnostics.push(CoherenceDiagnostic {
                code: ERR_COH_ORPHAN.to_string(),
                impl_id: item.impl_id.clone(),
                impl_pkg: item.impl_pkg.clone(),
                message: format!(
                    "RFC-2451 orphan violation in package `{}`: foreign trait `{}::{}` \
                     lacks a local type argument preceded only by covered types",
                    item.impl_pkg, item.trait_owner_pkg, item.trait_name
                ),
            });
        } else {
            accepted_impls.insert(item.impl_id.clone());
        }
        by_trait
            .entry((item.trait_owner_pkg.clone(), item.trait_name.clone()))
            .or_default()
            .push(item);
    }

    for ((trait_owner, trait_name), group) in by_trait {
        for i in 0..group.len() {
            for j in (i + 1)..group.len() {
                let lhs = group[i];
                let rhs = group[j];
                if impls_overlap(lhs, rhs) {
                    let mut pair = [lhs.impl_id.clone(), rhs.impl_id.clone()];
                    pair.sort();
                    overlap_pairs.push((pair[0].clone(), pair[1].clone()));
                    accepted_impls.remove(&lhs.impl_id);
                    accepted_impls.remove(&rhs.impl_id);
                    diagnostics.push(CoherenceDiagnostic {
                        code: ERR_COH_OVERLAP.to_string(),
                        impl_id: rhs.impl_id.clone(),
                        impl_pkg: rhs.impl_pkg.clone(),
                        message: format!(
                            "coherence overlap for `{}::{}` between `{}` (pkg `{}`) \
                             and `{}` (pkg `{}`)",
                            trait_owner,
                            trait_name,
                            lhs.impl_id,
                            lhs.impl_pkg,
                            rhs.impl_id,
                            rhs.impl_pkg
                        ),
                    });
                }
            }
        }
    }

    overlap_pairs.sort();

    WorkspaceCoherenceReport {
        checked_impls: impls.len(),
        accepted_impls,
        orphan_violations,
        overlap_pairs,
        diagnostics,
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // ---- #19 Monomorphization Quota & Pointer-Width Sharing ----

    #[test]
    fn test_mono_rejects_polymorphic_recursion_cycle() {
        let mut graph = MonoInstanceGraph::new();
        graph.add_call_edge(MonoCallEdge {
            caller: "nest".to_string(),
            callee: "nest".to_string(),
            param_flows: vec![ParamFlowEdge {
                caller_param: 0,
                callee_param: 0,
                kind: ParamFlowKind::Constructed("Option".to_string()),
            }],
        });

        let report = check_monomorphization_budget(&graph, &MonoQuotaConfig::default());
        assert!(!report.is_ok());
        assert_eq!(report.poly_rec_sccs, vec![vec!["nest".to_string()]]);
        assert_eq!(report.diagnostics[0].code, ERR_TYPE_POLY_REC);
    }

    #[test]
    fn test_mono_allows_identity_and_peeling_recursion() {
        let mut graph = MonoInstanceGraph::new();
        graph.add_call_edge(MonoCallEdge {
            caller: "walk".to_string(),
            callee: "walk".to_string(),
            param_flows: vec![ParamFlowEdge {
                caller_param: 0,
                callee_param: 0,
                kind: ParamFlowKind::Identity,
            }],
        });
        graph.add_call_edge(MonoCallEdge {
            caller: "peel".to_string(),
            callee: "peel".to_string(),
            param_flows: vec![ParamFlowEdge {
                caller_param: 0,
                callee_param: 0,
                kind: ParamFlowKind::StructuralPeel,
            }],
        });

        let report = check_monomorphization_budget(&graph, &MonoQuotaConfig::default());
        assert!(report.is_ok());
        assert!(report.poly_rec_sccs.is_empty());
    }

    #[test]
    fn test_mono_pointer_width_sharing_and_zst_erasure() {
        let mut graph = MonoInstanceGraph::new();
        for pointee in ["Order", "Account", "Invoice"] {
            graph.add_instantiation(MonoInstantiation {
                fn_name: "inspect_ref".to_string(),
                type_args: vec![
                    MonoTypeArg::PointerLike {
                        kind: PointerKind::SharedRef,
                        pointee: pointee.to_string(),
                    },
                    MonoTypeArg::ZeroSized(format!("State_{pointee}")),
                ],
                body_ops: 64,
            });
        }

        let report = check_monomorphization_budget(&graph, &MonoQuotaConfig::default());
        assert!(report.is_ok());
        assert_eq!(report.total_requested_instances, 3);
        assert_eq!(report.total_physical_bodies, 1);
        assert_eq!(report.shared_by_pointer_width, 2);
        assert_eq!(report.erased_zst_args, 3);
    }

    #[test]
    fn test_mono_quota_enforces_budget_and_flags_factoring() {
        let mut graph = MonoInstanceGraph::new();
        for scalar in ["u8", "u16", "u32", "u64"] {
            graph.add_instantiation(MonoInstantiation {
                fn_name: "heavy_sort".to_string(),
                type_args: vec![MonoTypeArg::Scalar(scalar.to_string())],
                body_ops: 120,
            });
        }
        let cfg = MonoQuotaConfig {
            max_instances_per_fn: 2,
            max_total_instances: 3,
            factoring_op_threshold: 40,
            hard_fail_on_quota: true,
        };
        let report = check_monomorphization_budget(&graph, &cfg);
        assert!(!report.is_ok());
        assert!(report.quota_exceeded);
        assert!(report.factoring_candidates.contains("heavy_sort"));
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == WARN_MONO_QUOTA_FN)
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_MONO_QUOTA_TOTAL)
        );
    }

    // ---- #20 Recursive ADT Cycle SCC Detector & Auto-Boxing ----

    #[test]
    fn test_adt_zone_a_rejects_recursive_cycle_with_arena_hint() {
        let mut graph = AdtTypeGraph::new();
        graph.add_field_edge(AdtFieldEdge {
            from_adt: "Expr".to_string(),
            field_name: "lhs".to_string(),
            to_adt: "Expr".to_string(),
            already_indirected: false,
        });

        let plan = plan_recursive_adt_boxing(&graph, ZoneKind::ZoneA);
        assert!(!plan.is_ok());
        assert_eq!(plan.cyclic_sccs, vec![vec!["Expr".to_string()]]);
        assert_eq!(plan.diagnostics[0].code, ERR_ZONEA_RECURSIVE_ADT);
        let hint = plan.diagnostics[0].repair_hint.as_deref().unwrap_or("");
        assert!(hint.contains("ArenaIdx<Expr>"));
    }

    #[test]
    fn test_adt_zone_b_auto_boxes_mutual_cycle_minimally() {
        let mut graph = AdtTypeGraph::new();
        graph.add_field_edge(AdtFieldEdge {
            from_adt: "Expr".to_string(),
            field_name: "block".to_string(),
            to_adt: "Stmt".to_string(),
            already_indirected: false,
        });
        graph.add_field_edge(AdtFieldEdge {
            from_adt: "Stmt".to_string(),
            field_name: "cond".to_string(),
            to_adt: "Expr".to_string(),
            already_indirected: false,
        });

        let plan = plan_recursive_adt_boxing(&graph, ZoneKind::ZoneB);
        assert!(plan.is_ok());
        assert!(plan.acyclic_after_boxing);
        assert_eq!(plan.boxed_edges.len(), 1);
        assert_eq!(plan.boxed_edges[0].from_adt, "Stmt");
        assert_eq!(plan.boxed_edges[0].to_adt, "Expr");
        assert_eq!(plan.boxed_edges[0].lowered_rust_type, "Box<Expr>");
    }

    #[test]
    fn test_adt_already_indirected_cycle_passes_in_zone_a() {
        let mut graph = AdtTypeGraph::new();
        graph.add_field_edge(AdtFieldEdge {
            from_adt: "Node".to_string(),
            field_name: "next".to_string(),
            to_adt: "Node".to_string(),
            already_indirected: true,
        });

        let plan = plan_recursive_adt_boxing(&graph, ZoneKind::ZoneA);
        assert!(plan.is_ok());
        assert!(plan.cyclic_sccs.is_empty());
    }

    // ---- #21 Zero-Keyword Typestate Phantom-ZST & Affine Verifier ----

    #[test]
    fn test_typestate_valid_protocol_lowers_to_zst_markers() {
        let mut machine = TypestateMachine::new("Payment", "Draft");
        machine.add_transition("Draft", "authorize", "Authorized");
        machine.add_transition("Authorized", "settle", "Settled");
        machine.mark_terminal("Settled");

        let ops = vec![
            TransitionOp::Create {
                handle_id: "p0".to_string(),
                initial_state: "Draft".to_string(),
            },
            TransitionOp::Observe {
                handle_id: "p0".to_string(),
                expected_state: "Draft".to_string(),
            },
            TransitionOp::Transition {
                handle_id: "p0".to_string(),
                action: "authorize".to_string(),
                next_handle_id: "p1".to_string(),
            },
            TransitionOp::Transition {
                handle_id: "p1".to_string(),
                action: "settle".to_string(),
                next_handle_id: "p2".to_string(),
            },
        ];

        let report = verify_typestate_protocol(&machine, &ops);
        assert!(report.is_ok());
        assert_eq!(report.phantom_markers.len(), 3);
        assert!(report.phantom_markers.iter().all(|m| m.size_bytes == 0));
        assert_eq!(
            report.final_live_handles.get("p2").map(String::as_str),
            Some("Settled")
        );
        assert!(report.unterminated_handles.is_empty());
    }

    #[test]
    fn test_typestate_rejects_double_use_and_invalid_edge() {
        let mut machine = TypestateMachine::new("Order", "Open");
        machine.add_transition("Open", "close", "Closed");
        machine.mark_terminal("Closed");

        let ops = vec![
            TransitionOp::Create {
                handle_id: "o0".to_string(),
                initial_state: "Open".to_string(),
            },
            TransitionOp::Transition {
                handle_id: "o0".to_string(),
                action: "close".to_string(),
                next_handle_id: "o1".to_string(),
            },
            // Double use of consumed handle o0.
            TransitionOp::Transition {
                handle_id: "o0".to_string(),
                action: "close".to_string(),
                next_handle_id: "o2".to_string(),
            },
            // Invalid edge from Closed.
            TransitionOp::Transition {
                handle_id: "o1".to_string(),
                action: "close".to_string(),
                next_handle_id: "o3".to_string(),
            },
        ];

        let report = verify_typestate_protocol(&machine, &ops);
        assert!(!report.is_ok());
        assert_eq!(report.diagnostics.len(), 2);
        assert_eq!(report.diagnostics[0].code, ERR_TYPESTATE_DOUBLE_USE);
        assert_eq!(report.diagnostics[1].code, ERR_TYPESTATE_INVALID_EDGE);
    }

    // ---- #22 Variance Fixed-Point Inference & RFC-2451 Coherence ----

    #[test]
    fn test_variance_fixed_point_infers_all_four_lattice_points() {
        let decls = vec![
            VarianceTypeDecl {
                name: "Reader".to_string(),
                param_count: 1,
                field_types: vec![VarianceTypeExpr::SharedRef(Box::new(
                    VarianceTypeExpr::Param(0),
                ))],
            },
            VarianceTypeDecl {
                name: "Sink".to_string(),
                param_count: 1,
                field_types: vec![VarianceTypeExpr::FnType {
                    params: vec![VarianceTypeExpr::Param(0)],
                    ret: Box::new(VarianceTypeExpr::Concrete("Unit".to_string())),
                }],
            },
            VarianceTypeDecl {
                name: "Cell".to_string(),
                param_count: 1,
                field_types: vec![VarianceTypeExpr::MutRef(Box::new(VarianceTypeExpr::Param(
                    0,
                )))],
            },
            VarianceTypeDecl {
                name: "Unused".to_string(),
                param_count: 1,
                field_types: vec![VarianceTypeExpr::Concrete("i64".to_string())],
            },
            // Contravariant applied to Contravariant -> Covariant!
            VarianceTypeDecl {
                name: "DoubleNeg".to_string(),
                param_count: 1,
                field_types: vec![VarianceTypeExpr::FnType {
                    params: vec![VarianceTypeExpr::Named {
                        type_name: "Sink".to_string(),
                        args: vec![VarianceTypeExpr::Param(0)],
                    }],
                    ret: Box::new(VarianceTypeExpr::Concrete("Unit".to_string())),
                }],
            },
        ];

        let res = infer_type_variances(&decls);
        assert!(res.converged);
        assert_eq!(
            res.variances.get("Reader"),
            Some(&vec![Variance::Covariant])
        );
        assert_eq!(
            res.variances.get("Sink"),
            Some(&vec![Variance::Contravariant])
        );
        assert_eq!(res.variances.get("Cell"), Some(&vec![Variance::Invariant]));
        assert_eq!(
            res.variances.get("Unused"),
            Some(&vec![Variance::Bivariant])
        );
        assert_eq!(
            res.variances.get("DoubleNeg"),
            Some(&vec![Variance::Covariant])
        );
    }

    #[test]
    fn test_workspace_rfc2451_orphan_and_overlap_coherence() {
        let impls = vec![
            // Valid: foreign trait `std::Into<DepErr, LocalErr>` where T0 is covered (no type param)
            // and T1 is local to `pkg_app`.
            WorkspaceTraitImpl {
                impl_id: "impl_valid_into".to_string(),
                impl_pkg: "pkg_app".to_string(),
                trait_owner_pkg: "std".to_string(),
                trait_name: "Into".to_string(),
                type_args: vec![
                    CoherenceTypeArg::Nominal {
                        owner_pkg: "pkg_dep".to_string(),
                        type_name: "DepErr".to_string(),
                        args: vec![],
                    },
                    CoherenceTypeArg::Nominal {
                        owner_pkg: "pkg_app".to_string(),
                        type_name: "AppErr".to_string(),
                        args: vec![],
                    },
                ],
            },
            // Invalid orphan: `impl<T> std::Into<T, AppErr>` has uncovered `T` before local `AppErr`.
            WorkspaceTraitImpl {
                impl_id: "impl_orphan_blanket".to_string(),
                impl_pkg: "pkg_app".to_string(),
                trait_owner_pkg: "std".to_string(),
                trait_name: "Into".to_string(),
                type_args: vec![
                    CoherenceTypeArg::TypeParam("T".to_string()),
                    CoherenceTypeArg::Nominal {
                        owner_pkg: "pkg_app".to_string(),
                        type_name: "AppErr".to_string(),
                        args: vec![],
                    },
                ],
            },
        ];

        let report = verify_workspace_orphan_coherence(&impls);
        assert!(!report.is_ok());
        assert!(report.orphan_violations.contains("impl_orphan_blanket"));
        assert!(!report.orphan_violations.contains("impl_valid_into"));
        // Also detects open-world overlap between `Into<DepErr, AppErr>` and `Into<T, AppErr>`.
        assert_eq!(
            report.overlap_pairs,
            vec![(
                "impl_orphan_blanket".to_string(),
                "impl_valid_into".to_string()
            )]
        );
    }
}
