// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Automatic Semantic Outlining & Deterministic Mechanical Naming for Gift Rust-0 (`ADR-075` Part 2).
//!
//! Implements SEME-Result (Single-Entry, Multiple-Exit with uniform normal-merge or
//! fallible early-return exits) CFG / dominator-tree cutset outlining over Gift IR
//! functions and `design` transition arms:
//!
//! - Thresholds: `MIN_OUTLINE_STMTS = 12`, `MAX_OUTLINE_PARAMS = 6`,
//!   `MAX_LIVE_OUT_ARITY = 4`, `MAX_IDENT_BYTES = 48`.
//! - Six prioritized semantic [`OutlineRole`] templates with deterministic ASCII
//!   `snake_case` naming, Rust 2024 keyword guard (`_fn`), zero-noise unique stems,
//!   and FNV-1a-64 `_<hex4>` + linear-probe collision disambiguation.
//! - Borrow-first [`ParamPassMode`] (`ByValueCopy`, `BySharedRef`, `ByMutRef`,
//!   `ByValueMove`) with zero `RefCell`, zero `unsafe`, and zero implicit `.clone()`.
//! - Strictly flat single-level outlining (`+1` max stack frame depth delta; never
//!   re-outlines an outlined helper).
//! - Bidirectional `GFTSPAN1` trace annotations (`// @gftspan1(...)`),
//!   [`OutlineSpanRecord`], and [`LocalRemapEntry`] generation.

use crate::ir_core::{
    BinOp, Block, DesignDecl, DesignOnDecl, Expr, FnDecl, Param, Program, Span, Stmt, Type,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Minimum statement count inside a SEME-Result cutset to qualify for outlining.
pub const MIN_OUTLINE_STMTS: usize = 12;

/// Maximum number of live-in parameters permitted on an outlined helper function.
pub const MAX_OUTLINE_PARAMS: usize = 6;

/// Maximum number of live-out return bindings permitted on an outlined helper function.
pub const MAX_LIVE_OUT_ARITY: usize = 4;

/// Maximum UTF-8 byte length for any deterministically synthesized Rust-0 identifier.
pub const MAX_IDENT_BYTES: usize = 48;

/// Canonical bidirectional source-map trace format tag (`GFTSPAN1`).
pub const GFTSPAN1_MAGIC: &str = "GFTSPAN1";

/// Diagnostic code emitted when outlining is invoked on an already-outlined helper.
pub const ERR_OUTLINE_REENTRY_FORBIDDEN: &str = "E-OUTLINE-REENTRY-FORBIDDEN";

/// Diagnostic code emitted when an input CFG is empty or lacks an entry node.
pub const ERR_OUTLINE_EMPTY_CFG: &str = "E-OUTLINE-EMPTY-CFG";

/// Diagnostic code emitted if flat `+1` stack depth bound is violated.
pub const ERR_OUTLINE_STACK_DEPTH_EXCEEDED: &str = "E-OUTLINE-STACK-DEPTH-EXCEEDED";

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;
const COLLISION_SUFFIX_BYTES: usize = 5;

/// Full Rust 2024 strict, reserved, and weak keyword table (explicitly including `gen`).
const RUST_2024_KEYWORDS: [&str; 53] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield", "_",
];

/// Semantic role of an outlined SEME-Result cutset, ordered strictly by priority (1..=6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OutlineRole {
    /// Priority 1: `apply_{design}_{cmd}`
    DesignTransitionArm,
    /// Priority 2: `verify_{type_name}_invariants`
    InvariantCheck,
    /// Priority 3: `validate_{parent}_guards`
    GuardBlock,
    /// Priority 4: `dispatch_{parent}_{scrutinee}`
    MatchDispatch,
    /// Priority 5: `compute_{parent}_{loop_var}_step`
    BoundedLoopKernel,
    /// Priority 6: `{parent}_phase_{label}`
    PurePhase,
}

impl OutlineRole {
    /// Returns the deterministic priority rank (`1` = highest, `6` = lowest).
    #[must_use]
    pub const fn priority(self) -> u8 {
        match self {
            Self::DesignTransitionArm => 1,
            Self::InvariantCheck => 2,
            Self::GuardBlock => 3,
            Self::MatchDispatch => 4,
            Self::BoundedLoopKernel => 5,
            Self::PurePhase => 6,
        }
    }

    /// Returns the canonical kebab/snake tag emitted in `GFTSPAN1` trace metadata.
    #[must_use]
    pub const fn as_tag(self) -> &'static str {
        match self {
            Self::DesignTransitionArm => "design_transition_arm",
            Self::InvariantCheck => "invariant_check",
            Self::GuardBlock => "guard_block",
            Self::MatchDispatch => "match_dispatch",
            Self::BoundedLoopKernel => "bounded_loop_kernel",
            Self::PurePhase => "pure_phase",
        }
    }

    /// Formats the raw mechanical stem according to the role's exact template.
    #[must_use]
    pub fn format_stem(self, meta: &OutlineNamingMeta<'_>) -> String {
        match self {
            Self::DesignTransitionArm => {
                let design = sanitize_segment(meta.design, "design");
                let cmd = sanitize_segment(meta.cmd, "cmd");
                format!("apply_{design}_{cmd}")
            }
            Self::InvariantCheck => {
                let type_name = sanitize_segment(meta.type_name, "state");
                format!("verify_{type_name}_invariants")
            }
            Self::GuardBlock => {
                let parent = sanitize_segment(meta.parent, "step");
                format!("validate_{parent}_guards")
            }
            Self::MatchDispatch => {
                let parent = sanitize_segment(meta.parent, "step");
                let scrutinee = sanitize_segment(meta.scrutinee, "variant");
                format!("dispatch_{parent}_{scrutinee}")
            }
            Self::BoundedLoopKernel => {
                let parent = sanitize_segment(meta.parent, "step");
                let loop_var = sanitize_segment(meta.loop_var, "idx");
                format!("compute_{parent}_{loop_var}_step")
            }
            Self::PurePhase => {
                let parent = sanitize_segment(meta.parent, "step");
                let label = sanitize_segment(meta.label, "main");
                format!("{parent}_phase_{label}")
            }
        }
    }
}

/// Borrowed metadata segments used to render an [`OutlineRole`] naming template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutlineNamingMeta<'a> {
    pub parent: &'a str,
    pub design: &'a str,
    pub cmd: &'a str,
    pub type_name: &'a str,
    pub scrutinee: &'a str,
    pub loop_var: &'a str,
    pub label: &'a str,
}

impl<'a> OutlineNamingMeta<'a> {
    /// Constructs metadata anchored on `parent` with empty optional role slots.
    #[must_use]
    pub const fn for_parent(parent: &'a str) -> Self {
        Self {
            parent,
            design: "",
            cmd: "",
            type_name: "",
            scrutinee: "",
            loop_var: "",
            label: "",
        }
    }
}

/// Parameter passing convention selected for an outlined helper parameter.
/// Enforces zero `RefCell`, zero `unsafe`, and zero implicit `.clone()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParamPassMode {
    /// `Copy` scalar or small copyable record passed by value.
    ByValueCopy,
    /// Read-only non-`Copy` value passed via shared borrow `&T`.
    BySharedRef,
    /// In-place mutated value passed via exclusive borrow `&mut T`.
    ByMutRef,
    /// Last-use moved non-`Copy` value transferred by value without `.clone()`.
    ByValueMove,
}

impl ParamPassMode {
    /// Formats a parameter type declaration in Rust-0 syntax.
    #[must_use]
    pub fn format_rust_param_ty(self, ty: &Type) -> String {
        let base = ty.to_rust_string();
        match self {
            Self::ByValueCopy | Self::ByValueMove => base,
            Self::BySharedRef => format!("&{base}"),
            Self::ByMutRef => format!("&mut {base}"),
        }
    }

    /// Formats a call-site argument expression for this passing mode.
    #[must_use]
    pub fn format_call_arg(self, var_name: &str) -> String {
        match self {
            Self::ByValueCopy | Self::ByValueMove => var_name.to_string(),
            Self::BySharedRef => format!("&{var_name}"),
            Self::ByMutRef => format!("&mut {var_name}"),
        }
    }
}

/// Return ABI selected for an outlined Rust-0 helper function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ReturnAbi {
    /// No live-out values (`()`).
    Unit,
    /// Exactly one live-out value (`T`).
    SingleValue,
    /// `2..=MAX_LIVE_OUT_ARITY` live-out values (`(T0, T1, ...)`).
    Tuple,
    /// Guard or early-return cutset returning `Result<T, i128>` (or fallible unit).
    Fallible,
}

/// Parameter descriptor on an outlined helper function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OutlinedParam {
    pub name: String,
    pub ty: Type,
    pub pass_mode: ParamPassMode,
    pub is_mutated: bool,
    pub is_last_use_move: bool,
}

/// Return specification on an outlined helper function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlinedReturnSpec {
    pub abi: ReturnAbi,
    pub live_out_vars: Vec<(String, Type)>,
}

impl OutlinedReturnSpec {
    /// Formats the Rust-0 return type signature.
    #[must_use]
    pub fn format_rust_ret_ty(&self) -> String {
        let inner = match self.live_out_vars.as_slice() {
            [] => String::from("()"),
            [(_, ty)] => ty.to_rust_string(),
            many => {
                let parts: Vec<String> = many.iter().map(|(_, t)| t.to_rust_string()).collect();
                format!("({})", parts.join(", "))
            }
        };
        match self.abi {
            ReturnAbi::Unit => String::from("()"),
            ReturnAbi::SingleValue | ReturnAbi::Tuple => inner,
            ReturnAbi::Fallible => format!("Result<{inner}, i128>"),
        }
    }
}

/// Bidirectional `GFTSPAN1` trace record linking an outlined helper back to `.gift`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OutlineSpanRecord {
    pub format_tag: String,
    pub span_id: String,
    pub parent_fn: String,
    pub outlined_fn: String,
    pub role: OutlineRole,
    pub origin_span: Span,
    pub emitted_line_hint: usize,
}

/// Bidirectional local variable remap entry between parent scope and outlined helper.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LocalRemapEntry {
    pub span_id: String,
    pub parent_var: String,
    pub helper_fn: String,
    pub helper_binding: String,
    pub pass_mode: ParamPassMode,
    pub is_live_out: bool,
}

/// Kind of CFG edge used to distinguish normal control flow from fallible exits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CfgEdgeKind {
    Normal,
    FallibleExit,
    LoopBack,
}

/// A basic-block vertex in the intra-procedural outlining CFG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgNode {
    pub id: usize,
    pub role_hint: Option<OutlineRole>,
    pub label: String,
    pub stmt_indices: Vec<usize>,
    pub stmt_weight: usize,
    pub reads: BTreeSet<String>,
    pub writes: BTreeSet<String>,
    pub decls: BTreeMap<String, Type>,
    pub has_fallible_exit: bool,
    pub span: Span,
    pub succs: Vec<(usize, CfgEdgeKind)>,
    pub preds: Vec<usize>,
}

/// Intra-procedural Control-Flow Graph built for SEME-Result cutset analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineCfg {
    pub entry: usize,
    pub exit: usize,
    pub nodes: Vec<CfgNode>,
}

/// Validated SEME-Result dominator-tree cutset candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemeCutset {
    pub entry_block: usize,
    pub merge_block: Option<usize>,
    pub blocks: BTreeSet<usize>,
    pub stmt_indices: Vec<usize>,
    pub stmt_count: usize,
    pub role: OutlineRole,
    pub label: String,
    pub origin_span: Span,
    pub has_fallible_exit: bool,
    pub live_in: Vec<(String, Type)>,
    pub mutated_in_cutset: BTreeSet<String>,
    pub live_out: Vec<(String, Type)>,
    pub dead_after_cutset: BTreeSet<String>,
}

/// A materialized flat outlined Rust-0 helper function (`depth == 1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinedHelper {
    pub name: String,
    pub role: OutlineRole,
    pub parent_fn: String,
    pub nesting_depth: u8,
    pub params: Vec<OutlinedParam>,
    pub ret_spec: OutlinedReturnSpec,
    pub stmt_indices: Vec<usize>,
    pub body_stmts: Vec<Stmt>,
    pub span_record: OutlineSpanRecord,
    pub emitted_rust0: String,
}

/// Result of outlining a single Gift `FnDecl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineFnResult {
    pub parent_fn: String,
    pub max_stack_depth_delta: u8,
    pub helpers: Vec<OutlinedHelper>,
    pub rewritten_parent_rust0: String,
    pub span_records: Vec<OutlineSpanRecord>,
    pub local_remaps: Vec<LocalRemapEntry>,
}

/// Program-wide outlining artifact covering both `DesignDecl` transition arms and `FnDecl`s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineProgramResult {
    pub outlined_program: Program,
    pub fn_results: Vec<OutlineFnResult>,
    pub design_helpers: Vec<OutlinedHelper>,
    pub all_span_records: Vec<OutlineSpanRecord>,
    pub all_local_remaps: Vec<LocalRemapEntry>,
    pub max_stack_depth_delta: u8,
    pub post_outline_max_call_depth: usize,
}

/// Encapsulated outlining pass state ensuring `<= 4` parameters on every helper method.
pub struct OutlinePassCtx<'a> {
    pub parent_fn: &'a FnDecl,
    pub copy_types: &'a BTreeSet<String>,
    pub used_idents: BTreeSet<String>,
    pub claimed_stmt_indices: BTreeSet<usize>,
    pub helpers: Vec<OutlinedHelper>,
    pub span_records: Vec<OutlineSpanRecord>,
    pub local_remaps: Vec<LocalRemapEntry>,
    pub already_outlined: bool,
}

impl<'a> OutlinePassCtx<'a> {
    /// Creates a new outlining context for `parent_fn`.
    #[must_use]
    pub fn new(
        parent_fn: &'a FnDecl,
        copy_types: &'a BTreeSet<String>,
        used_idents: BTreeSet<String>,
    ) -> Self {
        Self {
            parent_fn,
            copy_types,
            used_idents,
            claimed_stmt_indices: BTreeSet::new(),
            helpers: Vec::new(),
            span_records: Vec::new(),
            local_remaps: Vec::new(),
            already_outlined: false,
        }
    }

    /// Marks this context as an already-outlined helper (`depth == 1`) so nested outlining is blocked.
    #[must_use]
    pub fn as_outlined_helper(mut self) -> Self {
        self.already_outlined = true;
        self
    }

    /// Runs the complete SEME-Result CFG outlining pass on `self.parent_fn`.
    ///
    /// # Errors
    /// Returns `Err(ERR_OUTLINE_REENTRY_FORBIDDEN)` if invoked on an already-outlined helper,
    /// or `Err(ERR_OUTLINE_EMPTY_CFG)` if the constructed CFG has no entry node.
    pub fn run(&mut self) -> Result<OutlineFnResult, &'static str> {
        if self.already_outlined {
            return Err(ERR_OUTLINE_REENTRY_FORBIDDEN);
        }
        let cfg = build_fn_cfg(self.parent_fn);
        if cfg.nodes.is_empty() {
            return Err(ERR_OUTLINE_EMPTY_CFG);
        }
        let dom = compute_dominators(&cfg);
        let pdom = compute_post_dominators(&cfg);
        let mut candidates = discover_seme_cutsets(&cfg, &dom, &pdom, self.parent_fn);
        candidates.sort_by_key(|c| (c.role.priority(), c.entry_block, c.origin_span));

        for cutset in &candidates {
            self.try_materialize_cutset(cutset);
        }

        let max_depth = u8::from(!self.helpers.is_empty());
        if max_depth > 1 {
            return Err(ERR_OUTLINE_STACK_DEPTH_EXCEEDED);
        }

        let rewritten_parent_rust0 = self.emit_rewritten_parent();
        Ok(OutlineFnResult {
            parent_fn: self.parent_fn.name.clone(),
            max_stack_depth_delta: max_depth,
            helpers: self.helpers.clone(),
            rewritten_parent_rust0,
            span_records: self.span_records.clone(),
            local_remaps: self.local_remaps.clone(),
        })
    }

    fn try_materialize_cutset(&mut self, cutset: &SemeCutset) {
        if cutset.stmt_count < MIN_OUTLINE_STMTS {
            return;
        }
        if cutset.live_in.len() > MAX_OUTLINE_PARAMS || cutset.live_out.len() > MAX_LIVE_OUT_ARITY {
            return;
        }
        if cutset
            .stmt_indices
            .iter()
            .any(|idx| self.claimed_stmt_indices.contains(idx))
        {
            return;
        }

        let helper_name = self.allocate_helper_name(cutset);
        let span_id = format!(
            "{}:{}:{}",
            sanitize_segment(&self.parent_fn.name, "fn"),
            cutset.role.as_tag(),
            cutset.origin_span.start
        );

        let params = self.classify_params(cutset);
        let abi = select_return_abi(cutset);
        let ret_spec = OutlinedReturnSpec {
            abi,
            live_out_vars: cutset.live_out.clone(),
        };

        let body_stmts: Vec<Stmt> = cutset
            .stmt_indices
            .iter()
            .filter_map(|idx| self.parent_fn.body.stmts.get(*idx).cloned())
            .collect();

        let span_record = OutlineSpanRecord {
            format_tag: String::from(GFTSPAN1_MAGIC),
            span_id: span_id.clone(),
            parent_fn: self.parent_fn.name.clone(),
            outlined_fn: helper_name.clone(),
            role: cutset.role,
            origin_span: cutset.origin_span,
            emitted_line_hint: self.helpers.len().saturating_mul(24).saturating_add(1),
        };

        for p in &params {
            self.local_remaps.push(LocalRemapEntry {
                span_id: span_id.clone(),
                parent_var: p.name.clone(),
                helper_fn: helper_name.clone(),
                helper_binding: p.name.clone(),
                pass_mode: p.pass_mode,
                is_live_out: false,
            });
        }
        for (out_var, _) in &ret_spec.live_out_vars {
            self.local_remaps.push(LocalRemapEntry {
                span_id: span_id.clone(),
                parent_var: out_var.clone(),
                helper_fn: helper_name.clone(),
                helper_binding: out_var.clone(),
                pass_mode: ParamPassMode::ByValueMove,
                is_live_out: true,
            });
        }

        let mut helper = OutlinedHelper {
            name: helper_name,
            role: cutset.role,
            parent_fn: self.parent_fn.name.clone(),
            nesting_depth: 1,
            params,
            ret_spec,
            stmt_indices: cutset.stmt_indices.clone(),
            body_stmts,
            span_record: span_record.clone(),
            emitted_rust0: String::new(),
        };
        helper.emitted_rust0 = emit_outlined_helper_rust0(&helper);

        for idx in &cutset.stmt_indices {
            self.claimed_stmt_indices.insert(*idx);
        }
        self.span_records.push(span_record);
        self.helpers.push(helper);
    }

    fn allocate_helper_name(&mut self, cutset: &SemeCutset) -> String {
        let mut meta = OutlineNamingMeta::for_parent(&self.parent_fn.name);
        meta.type_name = &cutset.label;
        meta.scrutinee = &cutset.label;
        meta.loop_var = &cutset.label;
        meta.label = &cutset.label;
        let raw_stem = cutset.role.format_stem(&meta);
        let collision_key = format!(
            "{}:{}:{}:{}",
            cutset.role.as_tag(),
            self.parent_fn.name,
            cutset.origin_span.start,
            raw_stem
        );
        allocate_deterministic_ident(&raw_stem, &collision_key, &mut self.used_idents)
    }

    fn classify_params(&self, cutset: &SemeCutset) -> Vec<OutlinedParam> {
        cutset
            .live_in
            .iter()
            .map(|(name, ty)| {
                let is_mutated = cutset.mutated_in_cutset.contains(name);
                let is_copy = is_copy_gift_type(ty, self.copy_types);
                let is_dead_after = cutset.dead_after_cutset.contains(name);
                let pass_mode = if is_mutated {
                    ParamPassMode::ByMutRef
                } else if is_copy {
                    ParamPassMode::ByValueCopy
                } else if is_dead_after {
                    ParamPassMode::ByValueMove
                } else {
                    ParamPassMode::BySharedRef
                };
                OutlinedParam {
                    name: name.clone(),
                    ty: ty.clone(),
                    pass_mode,
                    is_mutated,
                    is_last_use_move: matches!(pass_mode, ParamPassMode::ByValueMove),
                }
            })
            .collect()
    }

    fn emit_rewritten_parent(&self) -> String {
        let mut out = String::new();
        let mut idx_to_helper: BTreeMap<usize, &OutlinedHelper> = BTreeMap::new();
        for helper in &self.helpers {
            if let Some(&first_idx) = helper.stmt_indices.first() {
                idx_to_helper.insert(first_idx, helper);
            }
        }

        let _ = write!(out, "pub fn {}(", self.parent_fn.name);
        for (i, p) in self.parent_fn.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            let _ = write!(out, "{}: {}", p.name, p.ty.to_rust_string());
        }
        let _ = writeln!(out, ") -> {} {{", self.parent_fn.ret_ty.to_rust_string());

        for (stmt_idx, stmt) in self.parent_fn.body.stmts.iter().enumerate() {
            if let Some(helper) = idx_to_helper.get(&stmt_idx) {
                emit_helper_call_stmt(helper, &mut out);
                continue;
            }
            if self.claimed_stmt_indices.contains(&stmt_idx) {
                continue;
            }
            emit_stmt_rust0(stmt, 1, &mut out);
        }

        if let Some(tail) = &self.parent_fn.body.tail {
            out.push_str("    ");
            emit_expr_rust0(tail, 1, &mut out);
            out.push('\n');
        }
        out.push_str("}\n");

        for helper in &self.helpers {
            out.push('\n');
            out.push_str(&helper.emitted_rust0);
        }
        out
    }
}

/// Runs semantic outlining across an entire Gift [`Program`] (design transition arms + functions).
#[must_use]
pub fn outline_program(prog: &Program) -> OutlineProgramResult {
    let mut copy_types: BTreeSet<String> = BTreeSet::new();
    for en in &prog.enums {
        copy_types.insert(en.name.clone());
    }
    for rec in &prog.records {
        if rec.is_unit
            || rec
                .fields
                .iter()
                .all(|f| is_copy_gift_type(&f.ty, &copy_types))
        {
            copy_types.insert(rec.name.clone());
        }
    }

    let mut used_idents: BTreeSet<String> = BTreeSet::new();
    for f in &prog.functions {
        used_idents.insert(f.name.clone());
    }

    let mut design_helpers = Vec::new();
    let mut all_span_records = Vec::new();
    let mut all_local_remaps = Vec::new();
    let mut max_depth: u8 = 0;

    for design in &prog.designs {
        let mut helpers = outline_design_transitions(design, &copy_types, &mut used_idents);
        for h in &helpers {
            max_depth = max_depth.max(h.nesting_depth);
            all_span_records.push(h.span_record.clone());
        }
        design_helpers.append(&mut helpers);
    }

    let mut fn_results = Vec::new();
    for f in &prog.functions {
        let mut ctx = OutlinePassCtx::new(f, &copy_types, used_idents.clone());
        if let Ok(res) = ctx.run() {
            used_idents = ctx.used_idents;
            max_depth = max_depth.max(res.max_stack_depth_delta);
            all_span_records.extend(res.span_records.iter().cloned());
            all_local_remaps.extend(res.local_remaps.iter().cloned());
            fn_results.push(res);
        }
    }

    let outlined_program = materialize_outlined_program(prog, &fn_results, &design_helpers);
    let post_outline_max_call_depth = compute_program_call_graph_depth(&outlined_program);

    OutlineProgramResult {
        outlined_program,
        fn_results,
        design_helpers,
        all_span_records,
        all_local_remaps,
        max_stack_depth_delta: max_depth,
        post_outline_max_call_depth,
    }
}

fn materialize_outlined_program(
    prog: &Program,
    fn_results: &[OutlineFnResult],
    design_helpers: &[OutlinedHelper],
) -> Program {
    let mut out = prog.clone();
    let mut existing: BTreeSet<String> = out.functions.iter().map(|f| f.name.clone()).collect();
    let mut helpers: Vec<&OutlinedHelper> = Vec::new();
    for res in fn_results {
        for h in &res.helpers {
            helpers.push(h);
        }
    }
    for h in design_helpers {
        helpers.push(h);
    }
    for h in helpers {
        if !existing.insert(h.name.clone()) {
            continue;
        }
        let params = h
            .params
            .iter()
            .map(|p| Param {
                name: p.name.clone(),
                ty: p.ty.clone(),
                span: h.span_record.origin_span,
            })
            .collect();
        let inner_ty = h
            .ret_spec
            .live_out_vars
            .first()
            .map(|(_, ty)| ty.clone())
            .unwrap_or_else(|| Type::Named("Unit".to_owned()));
        let ret_ty = match h.ret_spec.abi {
            ReturnAbi::Unit => Type::Named("Unit".to_owned()),
            ReturnAbi::SingleValue | ReturnAbi::Tuple => inner_ty,
            ReturnAbi::Fallible => Type::Generic {
                name: "Outcome".to_owned(),
                args: vec![inner_ty, Type::Int],
            },
        };
        let body = Block {
            stmts: h.body_stmts.clone(),
            tail: None,
            span: h.span_record.origin_span,
        };
        out.functions.push(FnDecl {
            name: h.name.clone(),
            type_params: Vec::new(),
            params,
            ret_ty,
            effects: BTreeSet::new(),
            body,
            span: h.span_record.origin_span,
        });
    }
    out
}

fn compute_program_call_graph_depth(prog: &Program) -> usize {
    let fn_names: BTreeSet<&str> = prog.functions.iter().map(|f| f.name.as_str()).collect();
    let mut edges: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for f in &prog.functions {
        let mut callees = BTreeSet::new();
        collect_block_callees(&f.body, &fn_names, &mut callees);
        edges.insert(f.name.as_str(), callees);
    }
    let mut memo: BTreeMap<&str, usize> = BTreeMap::new();
    let mut visiting: BTreeSet<&str> = BTreeSet::new();
    let mut max_depth = 0usize;
    for f in &prog.functions {
        let d = dfs_call_depth(f.name.as_str(), &edges, &mut visiting, &mut memo);
        max_depth = max_depth.max(d);
    }
    max_depth
}

fn dfs_call_depth<'a>(
    node: &'a str,
    edges: &BTreeMap<&'a str, BTreeSet<&'a str>>,
    visiting: &mut BTreeSet<&'a str>,
    memo: &mut BTreeMap<&'a str, usize>,
) -> usize {
    if let Some(&cached) = memo.get(node) {
        return cached;
    }
    if !visiting.insert(node) {
        return 1;
    }
    let mut best = 1usize;
    if let Some(callees) = edges.get(node) {
        for &next in callees {
            let child = dfs_call_depth(next, edges, visiting, memo);
            best = best.max(child.saturating_add(1));
        }
    }
    visiting.remove(node);
    memo.insert(node, best);
    best
}

fn collect_block_callees<'a>(
    block: &'a Block,
    known: &BTreeSet<&'a str>,
    out: &mut BTreeSet<&'a str>,
) {
    for stmt in &block.stmts {
        collect_stmt_callees(stmt, known, out);
    }
    if let Some(tail) = &block.tail {
        collect_expr_callees(tail, known, out);
    }
}

fn collect_stmt_callees<'a>(
    stmt: &'a Stmt,
    known: &BTreeSet<&'a str>,
    out: &mut BTreeSet<&'a str>,
) {
    match stmt {
        Stmt::Let { value, .. }
        | Stmt::Var { value, .. }
        | Stmt::Assign { value, .. }
        | Stmt::Return { value, .. }
        | Stmt::Expr { expr: value, .. } => collect_expr_callees(value, known, out),
        Stmt::For {
            start, end, body, ..
        } => {
            collect_expr_callees(start, known, out);
            collect_expr_callees(end, known, out);
            collect_block_callees(body, known, out);
        }
    }
}

fn collect_expr_callees<'a>(
    expr: &'a Expr,
    known: &BTreeSet<&'a str>,
    out: &mut BTreeSet<&'a str>,
) {
    match expr {
        Expr::Call { name, args } => {
            if known.contains(name.as_str()) {
                out.insert(name.as_str());
            }
            for arg in args {
                collect_expr_callees(arg, known, out);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_expr_callees(arg, known, out);
            }
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_callees(lhs, known, out);
            collect_expr_callees(rhs, known, out);
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_expr_callees(inner, known, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_callees(cond, known, out);
            collect_expr_callees(then_expr, known, out);
            collect_expr_callees(else_expr, known, out);
        }
        Expr::Match { scrutinee, arms } => {
            collect_expr_callees(scrutinee, known, out);
            for arm in arms {
                collect_expr_callees(&arm.body, known, out);
            }
        }
        Expr::Block(b) => collect_block_callees(b, known, out),
        Expr::FieldAccess { target, .. } => collect_expr_callees(target, known, out),
        Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                collect_expr_callees(v, known, out);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

/// Outlines eligible `on Cmd(...)` transition arms of a [`DesignDecl`] using Priority-1
/// `apply_{design}_{cmd}` naming.
#[must_use]
pub fn outline_design_transitions(
    design: &DesignDecl,
    copy_types: &BTreeSet<String>,
    used_idents: &mut BTreeSet<String>,
) -> Vec<OutlinedHelper> {
    let mut out = Vec::new();
    for arm in &design.transitions {
        if estimate_design_arm_stmt_weight(arm) < MIN_OUTLINE_STMTS {
            continue;
        }
        let helper = materialize_design_arm_helper(design, arm, copy_types, used_idents);
        out.push(helper);
    }
    out
}

fn estimate_design_arm_stmt_weight(arm: &DesignOnDecl) -> usize {
    let guard_weight = usize::from(arm.guard.is_some());
    let mut update_weight = 0usize;
    for (_, expr) in &arm.updates {
        update_weight = update_weight
            .saturating_add(1)
            .saturating_add(count_expr_stmts(expr));
    }
    guard_weight.saturating_add(update_weight)
}

fn materialize_design_arm_helper(
    design: &DesignDecl,
    arm: &DesignOnDecl,
    copy_types: &BTreeSet<String>,
    used_idents: &mut BTreeSet<String>,
) -> OutlinedHelper {
    let mut meta = OutlineNamingMeta::for_parent(&design.name);
    meta.design = &design.name;
    meta.cmd = &arm.cmd_name;
    let raw_stem = OutlineRole::DesignTransitionArm.format_stem(&meta);
    let collision_key = format!(
        "{}:{}:{}:{}",
        OutlineRole::DesignTransitionArm.as_tag(),
        design.name,
        arm.span.start,
        raw_stem
    );
    let helper_name = allocate_deterministic_ident(&raw_stem, &collision_key, used_idents);
    let span_id = format!(
        "{}:{}:{}",
        sanitize_segment(&design.name, "design"),
        OutlineRole::DesignTransitionArm.as_tag(),
        arm.span.start
    );

    let state_ty = Type::Named(format!("{}State", design.name));
    let param_mode = if is_copy_gift_type(&arm.param_ty, copy_types) {
        ParamPassMode::ByValueCopy
    } else {
        ParamPassMode::BySharedRef
    };

    let params = vec![
        OutlinedParam {
            name: String::from("state"),
            ty: state_ty,
            pass_mode: ParamPassMode::ByMutRef,
            is_mutated: true,
            is_last_use_move: false,
        },
        OutlinedParam {
            name: arm.param_name.clone(),
            ty: arm.param_ty.clone(),
            pass_mode: param_mode,
            is_mutated: false,
            is_last_use_move: false,
        },
    ];

    let abi = if arm.guard.is_some() {
        ReturnAbi::Fallible
    } else {
        ReturnAbi::Unit
    };
    let ret_spec = OutlinedReturnSpec {
        abi,
        live_out_vars: Vec::new(),
    };

    let body_stmts: Vec<Stmt> = arm
        .updates
        .iter()
        .map(|(field, expr)| Stmt::Assign {
            name: format!("state.{field}"),
            value: expr.clone(),
            span: arm.span,
        })
        .collect();

    let span_record = OutlineSpanRecord {
        format_tag: String::from(GFTSPAN1_MAGIC),
        span_id,
        parent_fn: design.name.clone(),
        outlined_fn: helper_name.clone(),
        role: OutlineRole::DesignTransitionArm,
        origin_span: arm.span,
        emitted_line_hint: 1,
    };

    let mut helper = OutlinedHelper {
        name: helper_name,
        role: OutlineRole::DesignTransitionArm,
        parent_fn: design.name.clone(),
        nesting_depth: 1,
        params,
        ret_spec,
        stmt_indices: Vec::new(),
        body_stmts,
        span_record,
        emitted_rust0: String::new(),
    };
    helper.emitted_rust0 = emit_outlined_helper_rust0(&helper);
    helper
}

/// Converts any identifier segment into deterministic ASCII `snake_case` without leading/trailing `_`.
#[must_use]
pub fn sanitize_segment(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_underscore = true;
    let mut prev_was_lower = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if prev_was_lower && !prev_underscore {
                    out.push('_');
                }
                out.push(ch.to_ascii_lowercase());
                prev_was_lower = false;
            } else {
                out.push(ch);
                prev_was_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            }
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
            prev_was_lower = false;
        }
    }

    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        String::from(fallback)
    } else {
        out
    }
}

/// Normalizes a raw identifier stem to ASCII `snake_case`, applies the Rust 2024 keyword guard
/// (`_fn` suffix), enforces `MAX_IDENT_BYTES = 48`, and guarantees zero-noise when unique or
/// deterministic FNV-1a-64 `_<hex4>` + linear probe on collision.
pub fn allocate_deterministic_ident(
    raw_stem: &str,
    collision_key: &str,
    used_idents: &mut BTreeSet<String>,
) -> String {
    let mut base = sanitize_segment(raw_stem, "outlined");
    if base.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        base.insert_str(0, "fn_");
    }

    let guarded = apply_keyword_guard(&base);
    let zero_noise = truncate_ident_ascii(&guarded, MAX_IDENT_BYTES);
    if !used_idents.contains(&zero_noise) {
        used_idents.insert(zero_noise.clone());
        return zero_noise;
    }

    let stem_budget = MAX_IDENT_BYTES.saturating_sub(COLLISION_SUFFIX_BYTES);
    let stem = truncate_ident_ascii(&base, stem_budget);
    let hash = fnv1a_64(collision_key.as_bytes());
    let base_tag = ((hash ^ (hash >> 32)) & 0xffff) as u16;

    for probe in 0..=u16::MAX {
        let tag = base_tag.wrapping_add(probe);
        let candidate = format!("{stem}_{tag:04x}");
        if !used_idents.contains(&candidate) {
            used_idents.insert(candidate.clone());
            return candidate;
        }
    }

    let mut fallback_idx = 0usize;
    loop {
        let suffix = format!("_{fallback_idx}");
        let prefix = truncate_ident_ascii(&base, MAX_IDENT_BYTES.saturating_sub(suffix.len()));
        let candidate = format!("{prefix}{suffix}");
        if !used_idents.contains(&candidate) {
            used_idents.insert(candidate.clone());
            return candidate;
        }
        fallback_idx = fallback_idx.saturating_add(1);
    }
}

/// Returns `true` if `ident` collides with any Rust 2024 strict, reserved, or weak keyword.
#[must_use]
pub fn is_rust_2024_keyword(ident: &str) -> bool {
    RUST_2024_KEYWORDS.contains(&ident)
}

fn apply_keyword_guard(ident: &str) -> String {
    if is_rust_2024_keyword(ident) {
        let suffix = "_fn";
        let max_stem = MAX_IDENT_BYTES.saturating_sub(suffix.len());
        let stem = truncate_ident_ascii(ident, max_stem);
        format!("{stem}{suffix}")
    } else {
        ident.to_string()
    }
}

fn truncate_ident_ascii(ident: &str, max_bytes: usize) -> String {
    if ident.len() <= max_bytes {
        return ident.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !ident.is_char_boundary(end) {
        end -= 1;
    }
    let mut slice = ident[..end].trim_end_matches('_').to_string();
    if slice.is_empty() {
        slice.push_str("fn_item");
    }
    slice
}

/// Computes deterministic 64-bit FNV-1a hash over `bytes`.
#[must_use]
pub const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
        i += 1;
    }
    hash
}

/// Builds an intra-procedural CFG from a Gift [`FnDecl`] body for SEME-Result analysis.
#[must_use]
pub fn build_fn_cfg(f: &FnDecl) -> OutlineCfg {
    let mut nodes: Vec<CfgNode> = Vec::new();
    let entry_id = 0usize;
    nodes.push(make_empty_node(entry_id, "entry", f.span));

    let exit_id = 1usize;
    nodes.push(make_empty_node(exit_id, "exit", f.span));

    let mut cur_tail = entry_id;
    let mut active_phase: Option<usize> = None;

    for (stmt_idx, stmt) in f.body.stmts.iter().enumerate() {
        let role_hint = classify_stmt_role(stmt);
        match role_hint {
            OutlineRole::BoundedLoopKernel
            | OutlineRole::MatchDispatch
            | OutlineRole::GuardBlock => {
                active_phase = None;
                let blk_id = nodes.len();
                let mut node = make_empty_node(blk_id, &stmt_label(stmt), stmt_span(stmt));
                node.role_hint = Some(role_hint);
                node.stmt_indices.push(stmt_idx);
                node.stmt_weight = count_stmt_weight(stmt);
                collect_stmt_effects(stmt, &mut node);
                nodes.push(node);

                connect_cfg(&mut nodes, cur_tail, blk_id, CfgEdgeKind::Normal);
                if matches!(stmt, Stmt::For { .. }) {
                    connect_cfg(&mut nodes, blk_id, blk_id, CfgEdgeKind::LoopBack);
                }
                if nodes[blk_id].has_fallible_exit {
                    connect_cfg(&mut nodes, blk_id, exit_id, CfgEdgeKind::FallibleExit);
                }
                let merge_id = nodes.len();
                nodes.push(make_empty_node(merge_id, "merge", stmt_span(stmt)));
                connect_cfg(&mut nodes, blk_id, merge_id, CfgEdgeKind::Normal);
                cur_tail = merge_id;
            }
            OutlineRole::InvariantCheck
            | OutlineRole::PurePhase
            | OutlineRole::DesignTransitionArm => {
                let target_id = if let Some(phase_id) = active_phase
                    && nodes[phase_id].role_hint == Some(role_hint)
                {
                    phase_id
                } else {
                    let phase_id = nodes.len();
                    let mut node = make_empty_node(phase_id, &stmt_label(stmt), stmt_span(stmt));
                    node.role_hint = Some(role_hint);
                    nodes.push(node);
                    connect_cfg(&mut nodes, cur_tail, phase_id, CfgEdgeKind::Normal);
                    cur_tail = phase_id;
                    active_phase = Some(phase_id);
                    phase_id
                };
                nodes[target_id].stmt_indices.push(stmt_idx);
                nodes[target_id].stmt_weight = nodes[target_id]
                    .stmt_weight
                    .saturating_add(count_stmt_weight(stmt));
                collect_stmt_effects(stmt, &mut nodes[target_id]);
                if nodes[target_id].has_fallible_exit {
                    connect_cfg(&mut nodes, target_id, exit_id, CfgEdgeKind::FallibleExit);
                }
            }
        }
    }

    if let Some(tail) = &f.body.tail {
        collect_expr_reads(tail, &mut nodes[cur_tail].reads);
    }
    connect_cfg(&mut nodes, cur_tail, exit_id, CfgEdgeKind::Normal);

    OutlineCfg {
        entry: entry_id,
        exit: exit_id,
        nodes,
    }
}

/// Computes exact forward dominator sets `dom[node]` using fixed-point dataflow.
#[must_use]
pub fn compute_dominators(cfg: &OutlineCfg) -> BTreeMap<usize, BTreeSet<usize>> {
    let all_nodes: BTreeSet<usize> = cfg.nodes.iter().map(|n| n.id).collect();
    let mut dom: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &id in &all_nodes {
        if id == cfg.entry {
            let mut single = BTreeSet::new();
            single.insert(id);
            dom.insert(id, single);
        } else {
            dom.insert(id, all_nodes.clone());
        }
    }

    let mut changed = true;
    while changed {
        changed = false;
        for node in &cfg.nodes {
            if node.id == cfg.entry || node.preds.is_empty() {
                continue;
            }
            let mut iter = node.preds.iter().filter_map(|p| dom.get(p));
            let Some(first) = iter.next() else {
                continue;
            };
            let mut next_set = first.clone();
            for pred_dom in iter {
                next_set.retain(|d| pred_dom.contains(d));
            }
            next_set.insert(node.id);
            if dom.get(&node.id) != Some(&next_set) {
                dom.insert(node.id, next_set);
                changed = true;
            }
        }
    }
    dom
}

/// Computes exact backward post-dominator sets `pdom[node]` using fixed-point dataflow.
#[must_use]
pub fn compute_post_dominators(cfg: &OutlineCfg) -> BTreeMap<usize, BTreeSet<usize>> {
    let all_nodes: BTreeSet<usize> = cfg.nodes.iter().map(|n| n.id).collect();
    let mut pdom: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &id in &all_nodes {
        if id == cfg.exit {
            let mut single = BTreeSet::new();
            single.insert(id);
            pdom.insert(id, single);
        } else {
            pdom.insert(id, all_nodes.clone());
        }
    }

    let mut changed = true;
    while changed {
        changed = false;
        for node in cfg.nodes.iter().rev() {
            if node.id == cfg.exit || node.succs.is_empty() {
                continue;
            }
            let mut iter = node.succs.iter().filter_map(|(s, _)| pdom.get(s));
            let Some(first) = iter.next() else {
                continue;
            };
            let mut next_set = first.clone();
            for succ_pdom in iter {
                next_set.retain(|d| succ_pdom.contains(d));
            }
            next_set.insert(node.id);
            if pdom.get(&node.id) != Some(&next_set) {
                pdom.insert(node.id, next_set);
                changed = true;
            }
        }
    }
    pdom
}

/// Discovers all valid SEME-Result dominator-tree cutsets in `cfg`.
#[must_use]
pub fn discover_seme_cutsets(
    cfg: &OutlineCfg,
    dom: &BTreeMap<usize, BTreeSet<usize>>,
    pdom: &BTreeMap<usize, BTreeSet<usize>>,
    parent_fn: &FnDecl,
) -> Vec<SemeCutset> {
    let mut out = Vec::new();
    let param_types: BTreeMap<String, Type> = parent_fn
        .params
        .iter()
        .map(|p| (p.name.clone(), p.ty.clone()))
        .collect();

    for node in &cfg.nodes {
        let Some(role) = node.role_hint else {
            continue;
        };
        if node.stmt_indices.is_empty() {
            continue;
        }
        let region_blocks = collect_dominated_region(cfg, dom, node.id);
        let Some((merge_block, has_fallible_exit)) =
            validate_seme_result_boundary(cfg, pdom, node.id, &region_blocks)
        else {
            continue;
        };

        let mut stmt_indices = Vec::new();
        let mut stmt_count = 0usize;
        for &bid in &region_blocks {
            if let Some(bnode) = cfg.nodes.get(bid) {
                stmt_indices.extend(bnode.stmt_indices.iter().copied());
                stmt_count = stmt_count.saturating_add(bnode.stmt_weight);
            }
        }
        stmt_indices.sort_unstable();
        stmt_indices.dedup();

        if stmt_count < MIN_OUTLINE_STMTS {
            continue;
        }

        let Some(liveness) = analyze_cutset_liveness(cfg, &region_blocks, &param_types) else {
            continue;
        };

        if liveness.live_in.len() > MAX_OUTLINE_PARAMS
            || liveness.live_out.len() > MAX_LIVE_OUT_ARITY
        {
            continue;
        }

        out.push(SemeCutset {
            entry_block: node.id,
            merge_block,
            blocks: region_blocks,
            stmt_indices,
            stmt_count,
            role,
            label: node.label.clone(),
            origin_span: node.span,
            has_fallible_exit,
            live_in: liveness.live_in,
            mutated_in_cutset: liveness.mutated_in_cutset,
            live_out: liveness.live_out,
            dead_after_cutset: liveness.dead_after_cutset,
        });
    }
    out
}

fn collect_dominated_region(
    cfg: &OutlineCfg,
    dom: &BTreeMap<usize, BTreeSet<usize>>,
    entry_id: usize,
) -> BTreeSet<usize> {
    let mut region = BTreeSet::new();
    region.insert(entry_id);
    if let Some(entry_node) = cfg.nodes.get(entry_id) {
        let mut worklist: Vec<usize> = entry_node
            .succs
            .iter()
            .filter(|(s, kind)| *kind == CfgEdgeKind::Normal && *s != cfg.exit)
            .map(|(s, _)| *s)
            .collect();
        while let Some(cand) = worklist.pop() {
            if region.contains(&cand) || cand == cfg.exit {
                continue;
            }
            let Some(cand_dom) = dom.get(&cand) else {
                continue;
            };
            if !cand_dom.contains(&entry_id) {
                continue;
            }
            if let Some(cnode) = cfg.nodes.get(cand)
                && cnode.stmt_indices.is_empty()
            {
                continue;
            }
            region.insert(cand);
            if let Some(cnode) = cfg.nodes.get(cand) {
                for (next, kind) in &cnode.succs {
                    if *kind == CfgEdgeKind::Normal && !region.contains(next) {
                        worklist.push(*next);
                    }
                }
            }
        }
    }
    region
}

fn validate_seme_result_boundary(
    cfg: &OutlineCfg,
    pdom: &BTreeMap<usize, BTreeSet<usize>>,
    entry_id: usize,
    region: &BTreeSet<usize>,
) -> Option<(Option<usize>, bool)> {
    // 1. Single-entry invariant: no node in region\{entry_id} has a predecessor outside region.
    for &bid in region {
        if bid == entry_id {
            continue;
        }
        let bnode = cfg.nodes.get(bid)?;
        if bnode.preds.iter().any(|p| !region.contains(p)) {
            return None;
        }
    }

    // 2. Multiple-exit Result-uniformity: external normal edges share one merge block;
    //    any other exit edge must be an explicit FallibleExit targeting cfg.exit.
    let mut normal_exits = BTreeSet::new();
    let mut has_fallible_exit = false;
    for &bid in region {
        let bnode = cfg.nodes.get(bid)?;
        if bnode.has_fallible_exit {
            has_fallible_exit = true;
        }
        for &(succ, kind) in &bnode.succs {
            if region.contains(&succ) {
                continue;
            }
            match kind {
                CfgEdgeKind::Normal => {
                    normal_exits.insert(succ);
                }
                CfgEdgeKind::FallibleExit if succ == cfg.exit => {
                    has_fallible_exit = true;
                }
                CfgEdgeKind::FallibleExit | CfgEdgeKind::LoopBack => return None,
            }
        }
    }

    if normal_exits.len() > 1 {
        return None;
    }
    let merge_block = normal_exits.into_iter().next();
    if let Some(merge) = merge_block
        && let Some(entry_pdom) = pdom.get(&entry_id)
        && !has_fallible_exit
        && !entry_pdom.contains(&merge)
    {
        return None;
    }

    Some((merge_block, has_fallible_exit))
}

struct CutsetLiveness {
    live_in: Vec<(String, Type)>,
    mutated_in_cutset: BTreeSet<String>,
    live_out: Vec<(String, Type)>,
    dead_after_cutset: BTreeSet<String>,
}

fn analyze_cutset_liveness(
    cfg: &OutlineCfg,
    region: &BTreeSet<usize>,
    param_types: &BTreeMap<String, Type>,
) -> Option<CutsetLiveness> {
    let mut env_types = param_types.clone();
    let min_block = *region.iter().next()?;
    let max_block = *region.iter().next_back()?;

    let mut before_decls = BTreeSet::new();
    for node in &cfg.nodes {
        if node.id < min_block {
            for (v, t) in &node.decls {
                before_decls.insert(v.clone());
                env_types.insert(v.clone(), t.clone());
            }
        }
    }
    for pname in param_types.keys() {
        before_decls.insert(pname.clone());
    }

    let mut region_reads = BTreeSet::new();
    let mut region_writes = BTreeSet::new();
    let mut region_decls = BTreeSet::new();
    for &bid in region {
        let node = cfg.nodes.get(bid)?;
        region_reads.extend(node.reads.iter().cloned());
        region_writes.extend(node.writes.iter().cloned());
        for (v, t) in &node.decls {
            region_decls.insert(v.clone());
            env_types.insert(v.clone(), t.clone());
        }
    }

    let mut after_reads = BTreeSet::new();
    for node in &cfg.nodes {
        if node.id > max_block {
            after_reads.extend(node.reads.iter().cloned());
        }
    }

    let mut live_in = Vec::new();
    let mut mutated_in_cutset = BTreeSet::new();
    let mut dead_after_cutset = BTreeSet::new();

    for var in before_decls {
        let used_in_region = region_reads.contains(&var) || region_writes.contains(&var);
        if !used_in_region {
            continue;
        }
        let ty = env_types.get(&var).cloned().unwrap_or(Type::Int);
        if region_writes.contains(&var) {
            mutated_in_cutset.insert(var.clone());
        }
        if !after_reads.contains(&var) {
            dead_after_cutset.insert(var.clone());
        }
        live_in.push((var, ty));
    }

    let mut live_out = Vec::new();
    for var in &region_decls {
        if after_reads.contains(var) {
            let ty = env_types.get(var).cloned().unwrap_or(Type::Int);
            live_out.push((var.clone(), ty));
        }
    }

    Some(CutsetLiveness {
        live_in,
        mutated_in_cutset,
        live_out,
        dead_after_cutset,
    })
}

fn select_return_abi(cutset: &SemeCutset) -> ReturnAbi {
    if cutset.has_fallible_exit {
        ReturnAbi::Fallible
    } else if cutset.live_out.is_empty() {
        ReturnAbi::Unit
    } else if cutset.live_out.len() == 1 {
        ReturnAbi::SingleValue
    } else {
        ReturnAbi::Tuple
    }
}

/// Formats the canonical bidirectional `GFTSPAN1` comment line for an [`OutlineSpanRecord`].
#[must_use]
pub fn format_gftspan1_comment(rec: &OutlineSpanRecord) -> String {
    format!(
        "// @gftspan1(tag={}, id={}, origin={}..{}@{}:{}, role={})",
        GFTSPAN1_MAGIC,
        rec.span_id,
        rec.origin_span.start,
        rec.origin_span.end,
        rec.origin_span.line,
        rec.origin_span.col,
        rec.role.as_tag()
    )
}

/// Emits a self-contained Rust-0 helper function with its `GFTSPAN1` trace header.
#[must_use]
pub fn emit_outlined_helper_rust0(helper: &OutlinedHelper) -> String {
    let mut out = String::new();
    out.push_str(&format_gftspan1_comment(&helper.span_record));
    out.push('\n');
    let _ = write!(out, "fn {}(", helper.name);
    for (idx, param) in helper.params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(
            out,
            "{}: {}",
            param.name,
            param.pass_mode.format_rust_param_ty(&param.ty)
        );
    }
    let _ = writeln!(out, ") -> {} {{", helper.ret_spec.format_rust_ret_ty());
    for stmt in &helper.body_stmts {
        emit_stmt_rust0(stmt, 1, &mut out);
    }
    emit_helper_tail_return(helper, &mut out);
    out.push_str("}\n");
    out
}

fn emit_helper_tail_return(helper: &OutlinedHelper, out: &mut String) {
    let tuple_expr = match helper.ret_spec.live_out_vars.as_slice() {
        [] => String::from("()"),
        [(name, _)] => name.clone(),
        many => {
            let names: Vec<&str> = many.iter().map(|(n, _)| n.as_str()).collect();
            format!("({})", names.join(", "))
        }
    };
    match helper.ret_spec.abi {
        ReturnAbi::Unit => {}
        ReturnAbi::SingleValue | ReturnAbi::Tuple => {
            let _ = writeln!(out, "    {tuple_expr}");
        }
        ReturnAbi::Fallible => {
            let _ = writeln!(out, "    Ok({tuple_expr})");
        }
    }
}

fn emit_helper_call_stmt(helper: &OutlinedHelper, out: &mut String) {
    let args: Vec<String> = helper
        .params
        .iter()
        .map(|p| p.pass_mode.format_call_arg(&p.name))
        .collect();
    let call = format!("{}({})", helper.name, args.join(", "));
    let call_expr = if matches!(helper.ret_spec.abi, ReturnAbi::Fallible) {
        format!("{call}?")
    } else {
        call
    };
    match helper.ret_spec.live_out_vars.as_slice() {
        [] => {
            let _ = writeln!(out, "    let _ = {call_expr};");
        }
        [(name, _)] => {
            let _ = writeln!(out, "    let {name} = {call_expr};");
        }
        many => {
            let names: Vec<&str> = many.iter().map(|(n, _)| n.as_str()).collect();
            let _ = writeln!(out, "    let ({}) = {call_expr};", names.join(", "));
        }
    }
}

/// Looks up the original `.gift` span record from an outlined Rust-0 helper name.
#[must_use]
pub fn lookup_origin_by_helper<'a>(
    records: &'a [OutlineSpanRecord],
    helper_fn: &str,
) -> Option<&'a OutlineSpanRecord> {
    records.iter().find(|r| r.outlined_fn == helper_fn)
}

/// Looks up the outlined helper record matching a `.gift` source 1-based line number.
#[must_use]
pub fn lookup_helper_by_origin_line(
    records: &[OutlineSpanRecord],
    line: usize,
) -> Option<&OutlineSpanRecord> {
    records.iter().find(|r| r.origin_span.line == line)
}

fn is_copy_gift_type(ty: &Type, copy_types: &BTreeSet<String>) -> bool {
    match ty {
        Type::Int | Type::Bool => true,
        Type::Named(name) => {
            matches!(name.as_str(), "i128" | "u64" | "bool" | "usize") || copy_types.contains(name)
        }
        Type::Generic { name, args } if name == "Option" => {
            args.iter().all(|a| is_copy_gift_type(a, copy_types))
        }
        Type::Generic { .. } => false,
        Type::Fn { .. } => true,
    }
}

fn make_empty_node(id: usize, label: &str, span: Span) -> CfgNode {
    CfgNode {
        id,
        role_hint: None,
        label: label.to_string(),
        stmt_indices: Vec::new(),
        stmt_weight: 0,
        reads: BTreeSet::new(),
        writes: BTreeSet::new(),
        decls: BTreeMap::new(),
        has_fallible_exit: false,
        span,
        succs: Vec::new(),
        preds: Vec::new(),
    }
}

fn connect_cfg(nodes: &mut [CfgNode], from: usize, to: usize, kind: CfgEdgeKind) {
    if let Some(src) = nodes.get_mut(from)
        && !src.succs.contains(&(to, kind))
    {
        src.succs.push((to, kind));
    }
    if let Some(dst) = nodes.get_mut(to)
        && !dst.preds.contains(&from)
    {
        dst.preds.push(from);
    }
}

fn classify_stmt_role(stmt: &Stmt) -> OutlineRole {
    match stmt {
        Stmt::For { .. } => OutlineRole::BoundedLoopKernel,
        Stmt::Expr { expr, .. } | Stmt::Let { value: expr, .. } | Stmt::Var { value: expr, .. } => {
            classify_expr_role(expr)
        }
        Stmt::Return { .. } => OutlineRole::GuardBlock,
        Stmt::Assign { .. } => OutlineRole::PurePhase,
    }
}

fn classify_expr_role(expr: &Expr) -> OutlineRole {
    match expr {
        Expr::Match { .. } => OutlineRole::MatchDispatch,
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => {
            if expr_contains_return(then_expr) || expr_contains_return(else_expr) {
                OutlineRole::GuardBlock
            } else {
                OutlineRole::PurePhase
            }
        }
        Expr::Call { name, .. } if name.contains("invariant") || name.contains("verify") => {
            OutlineRole::InvariantCheck
        }
        _ => OutlineRole::PurePhase,
    }
}

fn expr_contains_return(expr: &Expr) -> bool {
    match expr {
        Expr::Block(block) => block
            .stmts
            .iter()
            .any(|s| matches!(s, Stmt::Return { .. }) || stmt_contains_return(s)),
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => expr_contains_return(then_expr) || expr_contains_return(else_expr),
        Expr::Match { arms, .. } => arms.iter().any(|a| expr_contains_return(&a.body)),
        _ => false,
    }
}

fn stmt_contains_return(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Return { .. } => true,
        Stmt::For { body, .. } => body.stmts.iter().any(stmt_contains_return),
        Stmt::Expr { expr, .. } | Stmt::Let { value: expr, .. } | Stmt::Var { value: expr, .. } => {
            expr_contains_return(expr)
        }
        Stmt::Assign { value, .. } => expr_contains_return(value),
    }
}

fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. }
        | Stmt::Var { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::For { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::Expr { span, .. } => *span,
    }
}

fn stmt_label(stmt: &Stmt) -> String {
    match stmt {
        Stmt::For { var, .. } => var.clone(),
        Stmt::Let { name, .. } | Stmt::Var { name, .. } | Stmt::Assign { name, .. } => name.clone(),
        Stmt::Return { .. } => String::from("guard"),
        Stmt::Expr { expr, .. } => match expr {
            Expr::Match { scrutinee, .. } => match scrutinee.as_ref() {
                Expr::Var(v) => v.clone(),
                _ => String::from("scrutinee"),
            },
            Expr::Call { name, .. } => name.clone(),
            _ => String::from("core"),
        },
    }
}

fn count_stmt_weight(stmt: &Stmt) -> usize {
    match stmt {
        Stmt::For { body, .. } => 1usize.saturating_add(count_block_stmts(body)),
        Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Assign { value, .. } => {
            1usize.saturating_add(count_expr_stmts(value))
        }
        Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => {
            1usize.saturating_add(count_expr_stmts(value))
        }
    }
}

fn count_block_stmts(block: &Block) -> usize {
    let mut total = usize::from(block.tail.is_some());
    for s in &block.stmts {
        total = total.saturating_add(count_stmt_weight(s));
    }
    total
}

fn count_expr_stmts(expr: &Expr) -> usize {
    match expr {
        Expr::Block(block) => count_block_stmts(block),
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => count_expr_stmts(then_expr).saturating_add(count_expr_stmts(else_expr)),
        Expr::Match { arms, .. } => arms.iter().fold(0usize, |acc, a| {
            acc.saturating_add(count_expr_stmts(&a.body).max(1))
        }),
        _ => 0,
    }
}

fn collect_stmt_effects(stmt: &Stmt, node: &mut CfgNode) {
    match stmt {
        Stmt::Let {
            name, ty, value, ..
        }
        | Stmt::Var {
            name, ty, value, ..
        } => {
            collect_expr_reads(value, &mut node.reads);
            node.decls
                .insert(name.clone(), ty.clone().unwrap_or(Type::Int));
        }
        Stmt::Assign { name, value, .. } => {
            collect_expr_reads(value, &mut node.reads);
            node.writes.insert(name.clone());
        }
        Stmt::For {
            var,
            start,
            end,
            body,
            ..
        } => {
            collect_expr_reads(start, &mut node.reads);
            collect_expr_reads(end, &mut node.reads);
            let mut inner_decls = BTreeSet::new();
            inner_decls.insert(var.clone());
            collect_block_effects(body, &inner_decls, node);
        }
        Stmt::Return { value, .. } => {
            collect_expr_reads(value, &mut node.reads);
            node.has_fallible_exit = true;
        }
        Stmt::Expr { expr, .. } => {
            collect_expr_reads(expr, &mut node.reads);
            if expr_contains_return(expr) {
                node.has_fallible_exit = true;
            }
        }
    }
}

fn collect_block_effects(block: &Block, scoped: &BTreeSet<String>, node: &mut CfgNode) {
    let mut local_scope = scoped.clone();
    for s in &block.stmts {
        match s {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                collect_expr_reads_scoped(value, &local_scope, &mut node.reads);
                local_scope.insert(name.clone());
            }
            Stmt::Assign { name, value, .. } => {
                collect_expr_reads_scoped(value, &local_scope, &mut node.reads);
                if !local_scope.contains(name) {
                    node.writes.insert(name.clone());
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                collect_expr_reads_scoped(start, &local_scope, &mut node.reads);
                collect_expr_reads_scoped(end, &local_scope, &mut node.reads);
                let mut inner = local_scope.clone();
                inner.insert(var.clone());
                collect_block_effects(body, &inner, node);
            }
            Stmt::Return { value, .. } => {
                collect_expr_reads_scoped(value, &local_scope, &mut node.reads);
                node.has_fallible_exit = true;
            }
            Stmt::Expr { expr, .. } => {
                collect_expr_reads_scoped(expr, &local_scope, &mut node.reads);
                if expr_contains_return(expr) {
                    node.has_fallible_exit = true;
                }
            }
        }
    }
    if let Some(tail) = &block.tail {
        collect_expr_reads_scoped(tail, &local_scope, &mut node.reads);
    }
}

fn collect_expr_reads(expr: &Expr, reads: &mut BTreeSet<String>) {
    collect_expr_reads_scoped(expr, &BTreeSet::new(), reads);
}

fn collect_expr_reads_scoped(expr: &Expr, scoped: &BTreeSet<String>, reads: &mut BTreeSet<String>) {
    match expr {
        Expr::Var(name) => {
            if !scoped.contains(name) {
                reads.insert(name.clone());
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_expr_reads_scoped(inner, scoped, reads);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_reads_scoped(lhs, scoped, reads);
            collect_expr_reads_scoped(rhs, scoped, reads);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_reads_scoped(cond, scoped, reads);
            collect_expr_reads_scoped(then_expr, scoped, reads);
            collect_expr_reads_scoped(else_expr, scoped, reads);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for a in args {
                collect_expr_reads_scoped(a, scoped, reads);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_expr_reads_scoped(fexpr, scoped, reads);
            }
        }
        Expr::FieldAccess { target, .. } => {
            collect_expr_reads_scoped(target, scoped, reads);
        }
        Expr::Match { scrutinee, arms } => {
            collect_expr_reads_scoped(scrutinee, scoped, reads);
            for arm in arms {
                collect_expr_reads_scoped(&arm.body, scoped, reads);
            }
        }
        Expr::Block(block) => {
            let mut inner = scoped.clone();
            for s in &block.stmts {
                match s {
                    Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                        collect_expr_reads_scoped(value, &inner, reads);
                        inner.insert(name.clone());
                    }
                    Stmt::Assign { name, value, .. } => {
                        collect_expr_reads_scoped(value, &inner, reads);
                        if !inner.contains(name) {
                            reads.insert(name.clone());
                        }
                    }
                    Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => {
                        collect_expr_reads_scoped(value, &inner, reads);
                    }
                    Stmt::For {
                        var, start, end, ..
                    } => {
                        collect_expr_reads_scoped(start, &inner, reads);
                        collect_expr_reads_scoped(end, &inner, reads);
                        inner.insert(var.clone());
                    }
                }
            }
            if let Some(tail) = &block.tail {
                collect_expr_reads_scoped(tail, &inner, reads);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
    }
}

fn emit_indent(indent: usize, out: &mut String) {
    for _ in 0..indent {
        out.push_str("    ");
    }
}

fn emit_stmt_rust0(stmt: &Stmt, indent: usize, out: &mut String) {
    emit_indent(indent, out);
    match stmt {
        Stmt::Let {
            name, ty, value, ..
        } => {
            let _ = write!(out, "let {name}");
            if let Some(t) = ty {
                let _ = write!(out, ": {}", t.to_rust_string());
            }
            out.push_str(" = ");
            emit_expr_rust0(value, indent, out);
            out.push_str(";\n");
        }
        Stmt::Var {
            name, ty, value, ..
        } => {
            let _ = write!(out, "let mut {name}");
            if let Some(t) = ty {
                let _ = write!(out, ": {}", t.to_rust_string());
            }
            out.push_str(" = ");
            emit_expr_rust0(value, indent, out);
            out.push_str(";\n");
        }
        Stmt::Assign { name, value, .. } => {
            let _ = write!(out, "{name} = ");
            emit_expr_rust0(value, indent, out);
            out.push_str(";\n");
        }
        Stmt::For {
            var,
            start,
            end,
            body,
            ..
        } => {
            let _ = write!(out, "for {var} in ");
            emit_expr_rust0(start, indent, out);
            out.push_str("..");
            emit_expr_rust0(end, indent, out);
            out.push_str(" {\n");
            for inner in &body.stmts {
                emit_stmt_rust0(inner, indent + 1, out);
            }
            if let Some(tail) = &body.tail {
                emit_indent(indent + 1, out);
                emit_expr_rust0(tail, indent + 1, out);
                out.push('\n');
            }
            emit_indent(indent, out);
            out.push_str("}\n");
        }
        Stmt::Return { value, .. } => {
            out.push_str("return ");
            emit_expr_rust0(value, indent, out);
            out.push_str(";\n");
        }
        Stmt::Expr { expr, .. } => {
            out.push_str("let _ = ");
            emit_expr_rust0(expr, indent, out);
            out.push_str(";\n");
        }
    }
}

fn emit_expr_rust0(expr: &Expr, indent: usize, out: &mut String) {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}_i128");
        }
        Expr::DecimalLit { mantissa, .. } => {
            let _ = write!(out, "{mantissa}_i128");
        }
        Expr::DurationLit { millis, .. } => {
            let _ = write!(out, "{millis}_i128");
        }
        Expr::BoolLit(b) => out.push_str(if *b { "true" } else { "false" }),
        Expr::StrLit(s) => {
            let _ = write!(out, "{s:?}");
        }
        Expr::Var(name) => out.push_str(name),
        Expr::UnaryNeg(inner) => {
            out.push('-');
            emit_expr_rust0(inner, indent, out);
        }
        Expr::UnaryNot(inner) => {
            out.push('!');
            emit_expr_rust0(inner, indent, out);
        }
        Expr::BinOp { op, lhs, rhs } => emit_binop_rust0(*op, (lhs, rhs), indent, out),
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_expr_rust0(cond, indent, out);
            out.push_str(" { ");
            emit_expr_rust0(then_expr, indent, out);
            out.push_str(" } else { ");
            emit_expr_rust0(else_expr, indent, out);
            out.push_str(" }");
        }
        Expr::Call { name, args } => {
            let _ = write!(out, "{name}(");
            for (idx, a) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_expr_rust0(a, indent, out);
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            let _ = write!(out, "/* {effect_name}.{op}({}) */ 0_i128", args.len());
        }
        Expr::RecordLit { type_name, fields } => {
            let _ = write!(out, "{type_name} {{ ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{fname}: ");
                emit_expr_rust0(fexpr, indent, out);
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            emit_expr_rust0(target, indent, out);
            let _ = write!(out, ".{field}");
        }
        Expr::EnumVariant { enum_name, variant } => {
            let _ = write!(out, "{enum_name}::{variant}");
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_expr_rust0(scrutinee, indent, out);
            out.push_str(" {\n");
            for arm in arms {
                emit_indent(indent + 1, out);
                let _ = write!(out, "{}::{} => ", arm.enum_name, arm.variant);
                emit_expr_rust0(&arm.body, indent + 1, out);
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            for s in &block.stmts {
                emit_stmt_rust0(s, indent + 1, out);
            }
            if let Some(tail) = &block.tail {
                emit_indent(indent + 1, out);
                emit_expr_rust0(tail, indent + 1, out);
                out.push('\n');
            }
            emit_indent(indent, out);
            out.push('}');
        }
    }
}

fn emit_binop_rust0(op: BinOp, operands: (&Expr, &Expr), indent: usize, out: &mut String) {
    let (lhs, rhs) = operands;
    match op {
        BinOp::CheckedAdd => {
            emit_expr_rust0(lhs, indent, out);
            out.push_str(".saturating_add(");
            emit_expr_rust0(rhs, indent, out);
            out.push(')');
        }
        BinOp::CheckedSub => {
            emit_expr_rust0(lhs, indent, out);
            out.push_str(".saturating_sub(");
            emit_expr_rust0(rhs, indent, out);
            out.push(')');
        }
        BinOp::CheckedMul => {
            emit_expr_rust0(lhs, indent, out);
            out.push_str(".saturating_mul(");
            emit_expr_rust0(rhs, indent, out);
            out.push(')');
        }
        BinOp::CheckedDiv => {
            emit_expr_rust0(lhs, indent, out);
            out.push_str(".checked_div(");
            emit_expr_rust0(rhs, indent, out);
            out.push_str(").unwrap_or(0_i128)");
        }
        BinOp::CheckedMod => {
            emit_expr_rust0(lhs, indent, out);
            out.push_str(".checked_rem(");
            emit_expr_rust0(rhs, indent, out);
            out.push_str(").unwrap_or(0_i128)");
        }
        _ => {
            let sym = match op {
                BinOp::Add => " + ",
                BinOp::Sub => " - ",
                BinOp::Mul => " * ",
                BinOp::Eq => " == ",
                BinOp::Ne => " != ",
                BinOp::Lt => " < ",
                BinOp::Le => " <= ",
                BinOp::Gt => " > ",
                BinOp::Ge => " >= ",
                BinOp::And => " && ",
                BinOp::Or => " || ",
                _ => " + ",
            };
            emit_expr_rust0(lhs, indent, out);
            out.push_str(sym);
            emit_expr_rust0(rhs, indent, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir_core::{MatchArm, Param};

    fn sp(line: usize) -> Span {
        Span::new(line * 10, line * 10 + 8, line, 1)
    }

    fn make_let_int(name: &str, line: usize) -> Stmt {
        Stmt::Let {
            name: name.to_string(),
            ty: Some(Type::Int),
            value: Expr::IntLit(line as i128),
            span: sp(line),
        }
    }

    fn make_phase_fn(name: &str, stmt_count: usize) -> FnDecl {
        let mut stmts = Vec::new();
        for idx in 0..stmt_count {
            stmts.push(make_let_int(&format!("step_{idx}"), idx + 1));
        }
        FnDecl {
            name: name.to_string(),
            type_params: Vec::new(),
            params: vec![Param {
                name: "seed".to_string(),
                ty: Type::Int,
                span: sp(1),
            }],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts,
                tail: Some(Box::new(Expr::Var("seed".to_string()))),
                span: sp(1),
            },
            span: sp(1),
        }
    }

    #[test]
    fn constants_match_adr075_spec() {
        assert_eq!(MIN_OUTLINE_STMTS, 12);
        assert_eq!(MAX_OUTLINE_PARAMS, 6);
        assert_eq!(MAX_LIVE_OUT_ARITY, 4);
        assert_eq!(MAX_IDENT_BYTES, 48);
        assert_eq!(GFTSPAN1_MAGIC, "GFTSPAN1");
    }

    #[test]
    fn all_six_role_templates_and_priorities_are_exact() {
        let meta = OutlineNamingMeta {
            parent: "settleLedger",
            design: "EscrowMachine",
            cmd: "ReleaseFunds",
            type_name: "AccountBalance",
            scrutinee: "TxKind",
            loop_var: "slotIdx",
            label: "normalize",
        };
        assert_eq!(
            OutlineRole::DesignTransitionArm.format_stem(&meta),
            "apply_escrow_machine_release_funds"
        );
        assert_eq!(
            OutlineRole::InvariantCheck.format_stem(&meta),
            "verify_account_balance_invariants"
        );
        assert_eq!(
            OutlineRole::GuardBlock.format_stem(&meta),
            "validate_settle_ledger_guards"
        );
        assert_eq!(
            OutlineRole::MatchDispatch.format_stem(&meta),
            "dispatch_settle_ledger_tx_kind"
        );
        assert_eq!(
            OutlineRole::BoundedLoopKernel.format_stem(&meta),
            "compute_settle_ledger_slot_idx_step"
        );
        assert_eq!(
            OutlineRole::PurePhase.format_stem(&meta),
            "settle_ledger_phase_normalize"
        );

        assert!(
            OutlineRole::DesignTransitionArm.priority() < OutlineRole::InvariantCheck.priority()
        );
        assert!(OutlineRole::InvariantCheck.priority() < OutlineRole::GuardBlock.priority());
        assert!(OutlineRole::GuardBlock.priority() < OutlineRole::MatchDispatch.priority());
        assert!(OutlineRole::MatchDispatch.priority() < OutlineRole::BoundedLoopKernel.priority());
        assert!(OutlineRole::BoundedLoopKernel.priority() < OutlineRole::PurePhase.priority());
    }

    #[test]
    fn deterministic_naming_keyword_guard_length_cap_and_collision_probe() {
        let mut used = BTreeSet::new();

        // Rust 2024 keyword guard (`gen` -> `gen_fn`)
        let kw = allocate_deterministic_ident("gen", "k_gen", &mut used);
        assert_eq!(kw, "gen_fn");

        let kw_match = allocate_deterministic_ident("match", "k_match", &mut used);
        assert_eq!(kw_match, "match_fn");

        // Zero-noise when unique
        let clean = allocate_deterministic_ident("validate_order_guards", "k_1", &mut used);
        assert_eq!(clean, "validate_order_guards");

        // Collision triggers FNV-1a-64 4-hex suffix and deterministic linear probe
        let coll1 = allocate_deterministic_ident("validate_order_guards", "k_2", &mut used);
        assert!(coll1.starts_with("validate_order_guards_"));
        assert_eq!(coll1.len(), "validate_order_guards_".len() + 4);

        // Same collision key probes linearly to next hex tag
        let coll2 = allocate_deterministic_ident("validate_order_guards", "k_2", &mut used);
        assert_ne!(coll1, coll2);
        assert!(coll2.len() <= MAX_IDENT_BYTES);

        // Hard 48-byte limit even with long stem + collision suffix
        let long = allocate_deterministic_ident(
            "extremely_long_function_phase_identifier_exceeding_forty_eight_bytes",
            "k_long_1",
            &mut used,
        );
        assert!(long.len() <= MAX_IDENT_BYTES);
        let long_coll = allocate_deterministic_ident(
            "extremely_long_function_phase_identifier_exceeding_forty_eight_bytes",
            "k_long_2",
            &mut used,
        );
        assert!(long_coll.len() <= MAX_IDENT_BYTES);
        assert_ne!(long, long_coll);
    }

    #[test]
    fn skips_below_threshold_and_outlines_at_threshold_with_gftspan1() {
        let copy_types = BTreeSet::new();

        let small = make_phase_fn("small_fn", 11);
        let mut ctx_small = OutlinePassCtx::new(&small, &copy_types, BTreeSet::new());
        let res_small = ctx_small.run();
        assert!(
            matches!(res_small, Ok(ref r) if r.helpers.is_empty() && r.max_stack_depth_delta == 0)
        );

        let large = make_phase_fn("large_fn", 12);
        let mut ctx_large = OutlinePassCtx::new(&large, &copy_types, BTreeSet::new());
        let res_large = ctx_large.run();
        assert!(res_large.is_ok());
        if let Ok(r) = res_large {
            assert_eq!(r.helpers.len(), 1);
            assert_eq!(r.max_stack_depth_delta, 1);
            let helper = &r.helpers[0];
            assert_eq!(helper.nesting_depth, 1);
            assert_eq!(helper.role, OutlineRole::PurePhase);
            assert!(helper.emitted_rust0.contains("// @gftspan1(tag=GFTSPAN1"));
            assert_eq!(helper.span_record.format_tag, GFTSPAN1_MAGIC);
            assert!(lookup_origin_by_helper(&r.span_records, &helper.name).is_some());
            assert!(lookup_helper_by_origin_line(&r.span_records, 1).is_some());
        }
    }

    #[test]
    fn enforces_param_pass_modes_without_clone_or_refcell() {
        let copy_types = BTreeSet::new();
        let mut loop_stmts = Vec::new();
        for idx in 0..12 {
            loop_stmts.push(Stmt::Assign {
                name: "mut_buf".to_string(),
                value: Expr::Var(String::from("ro_cfg")),
                span: sp(idx + 5),
            });
        }
        let body_loop = Stmt::For {
            var: "i".to_string(),
            start: Expr::IntLit(0),
            end: Expr::IntLit(10),
            body: Block {
                stmts: loop_stmts,
                tail: None,
                span: sp(4),
            },
            span: sp(4),
        };
        let f = FnDecl {
            name: "process_batch".to_string(),
            type_params: Vec::new(),
            params: vec![
                Param {
                    name: "count".to_string(),
                    ty: Type::Int,
                    span: sp(1),
                },
                Param {
                    name: "ro_cfg".to_string(),
                    ty: Type::Named("Config".to_string()),
                    span: sp(2),
                },
                Param {
                    name: "mut_buf".to_string(),
                    ty: Type::Generic {
                        name: "Vec".to_string(),
                        args: vec![Type::Int],
                    },
                    span: sp(3),
                },
                Param {
                    name: "consumed_doc".to_string(),
                    ty: Type::Named("Document".to_string()),
                    span: sp(3),
                },
            ],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![
                    Stmt::Expr {
                        expr: Expr::Var("count".to_string()),
                        span: sp(1),
                    },
                    body_loop,
                    Stmt::Expr {
                        expr: Expr::Var("ro_cfg".to_string()),
                        span: sp(20),
                    },
                ],
                tail: Some(Box::new(Expr::Var("count".to_string()))),
                span: sp(1),
            },
            span: sp(1),
        };

        let mut ctx = OutlinePassCtx::new(&f, &copy_types, BTreeSet::new());
        let res = ctx.run();
        assert!(res.is_ok());
        if let Ok(r) = res {
            assert_eq!(r.helpers.len(), 1);
            let h = &r.helpers[0];
            assert_eq!(h.role, OutlineRole::BoundedLoopKernel);
            assert_eq!(h.name, "compute_process_batch_i_step");
            assert!(!h.emitted_rust0.contains(".clone()"));
            assert!(!h.emitted_rust0.contains("RefCell"));
            assert!(!h.emitted_rust0.contains("unsafe"));

            let mut modes = BTreeMap::new();
            for p in &h.params {
                modes.insert(p.name.as_str(), p.pass_mode);
            }
            assert_eq!(modes.get("mut_buf"), Some(&ParamPassMode::ByMutRef));
            assert_eq!(modes.get("ro_cfg"), Some(&ParamPassMode::BySharedRef));
            assert!(!r.local_remaps.is_empty());
        }
    }

    #[test]
    fn enforces_max_param_and_live_out_arity_and_forbids_reentry() {
        let copy_types = BTreeSet::new();

        // Exceeds MAX_OUTLINE_PARAMS (7 live-in params used inside loop)
        let params_7: Vec<Param> = (0..7)
            .map(|i| Param {
                name: format!("p{i}"),
                ty: Type::Int,
                span: sp(1),
            })
            .collect();
        let loop_body_7: Vec<Stmt> = (0..12)
            .map(|i| Stmt::Let {
                name: format!("tmp_{i}"),
                ty: Some(Type::Int),
                value: Expr::Var(format!("p{}", i % 7)),
                span: sp(i + 3),
            })
            .collect();
        let fn_7_params = FnDecl {
            name: "too_many_params".to_string(),
            type_params: Vec::new(),
            params: params_7,
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![Stmt::For {
                    var: "k".to_string(),
                    start: Expr::IntLit(0),
                    end: Expr::IntLit(4),
                    body: Block {
                        stmts: loop_body_7,
                        tail: None,
                        span: sp(2),
                    },
                    span: sp(2),
                }],
                tail: Some(Box::new(Expr::IntLit(0))),
                span: sp(1),
            },
            span: sp(1),
        };
        let mut ctx7 = OutlinePassCtx::new(&fn_7_params, &copy_types, BTreeSet::new());
        let res7 = ctx7.run();
        assert!(matches!(res7, Ok(ref r) if r.helpers.is_empty()));

        // Re-outlining an already-outlined helper is strictly forbidden
        let helper_fn = make_phase_fn("already_outlined_helper", 14);
        let mut ctx_reentry =
            OutlinePassCtx::new(&helper_fn, &copy_types, BTreeSet::new()).as_outlined_helper();
        assert_eq!(ctx_reentry.run(), Err(ERR_OUTLINE_REENTRY_FORBIDDEN));
    }

    #[test]
    fn match_dispatch_and_return_abi_variants_work_deterministically() {
        let copy_types = BTreeSet::new();
        let arms: Vec<MatchArm> = (0..12)
            .map(|i| MatchArm {
                enum_name: "State".to_string(),
                variant: format!("V{i}"),
                body: Expr::IntLit(i as i128),
                span: sp(i + 5),
            })
            .collect();
        let f = FnDecl {
            name: "route".to_string(),
            type_params: Vec::new(),
            params: vec![Param {
                name: "kind".to_string(),
                ty: Type::Named("State".to_string()),
                span: sp(1),
            }],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![Stmt::Expr {
                    expr: Expr::Match {
                        scrutinee: Box::new(Expr::Var("kind".to_string())),
                        arms,
                    },
                    span: sp(2),
                }],
                tail: Some(Box::new(Expr::IntLit(1))),
                span: sp(1),
            },
            span: sp(1),
        };
        let mut ctx = OutlinePassCtx::new(&f, &copy_types, BTreeSet::new());
        let res = ctx.run();
        assert!(res.is_ok());
        if let Ok(r) = res {
            assert_eq!(r.helpers.len(), 1);
            assert_eq!(r.helpers[0].role, OutlineRole::MatchDispatch);
            assert_eq!(r.helpers[0].name, "dispatch_route_kind");
            assert_eq!(r.helpers[0].ret_spec.abi, ReturnAbi::Unit);
        }

        let tuple_spec = OutlinedReturnSpec {
            abi: ReturnAbi::Tuple,
            live_out_vars: vec![("a".to_string(), Type::Int), ("b".to_string(), Type::Bool)],
        };
        assert_eq!(tuple_spec.format_rust_ret_ty(), "(i128, bool)");

        let fallible_spec = OutlinedReturnSpec {
            abi: ReturnAbi::Fallible,
            live_out_vars: vec![("ok".to_string(), Type::Int)],
        };
        assert_eq!(fallible_spec.format_rust_ret_ty(), "Result<i128, i128>");
    }

    #[test]
    fn fn_type_is_copy_and_formats_as_rust_fn_pointer() {
        let fn_ty = Type::fn_type(vec![Type::Int, Type::Bool], Type::Int);
        assert!(is_copy_gift_type(&fn_ty, &BTreeSet::new()));
        assert_eq!(
            ParamPassMode::ByValueCopy.format_rust_param_ty(&fn_ty),
            "fn(i128, bool) -> i128"
        );
        let ret_spec = OutlinedReturnSpec {
            abi: ReturnAbi::SingleValue,
            live_out_vars: vec![("cb".to_string(), fn_ty)],
        };
        assert_eq!(ret_spec.format_rust_ret_ty(), "fn(i128, bool) -> i128");
    }
}
