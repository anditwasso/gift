// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1 **Target-Derived Acyclic Call-Graph Stack Bound Analyzer** (`core_m0`).
//!
//! Aligned 1:1 with Lean 4 `Gift03` and Pure Unified Gift Vol. 2 §4:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Class 1 physical stack law: `1 <= max_step_stack_bytes <= thread_stack_bytes / 4`
//!   (embedded 64 KiB target default: `MAX_COREM0_STACK_BYTES = 16_384` bytes)
//!
//!   Iterative O(|V| + |E|) 3-color DFS cycle detection + memoized DAG dynamic programming
//!   computing exact worst-case stack depth `frame_bytes + max(callee_stack)`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Default worst-case stack budget for embedded 64 KiB `core_m0` targets (`65_536 / 4 = 16_384`).
pub const MAX_COREM0_STACK_BYTES: usize = 16_384;

/// Default embedded thread stack size in bytes (64 KiB).
pub const DEFAULT_EMBEDDED_THREAD_STACK_BYTES: usize = 65_536;

/// Diagnostic code emitted when a direct or mutual recursion cycle is detected.
pub const ERR_MEM_STACK_CYCLE: &str = "E-MEM-STACK-CYCLE";

/// Diagnostic code emitted when worst-case stack depth exceeds the configured stack budget.
pub const ERR_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";

/// Diagnostic code emitted when a `StackBudget` violates Class 1 law `<= thread_stack_bytes / 4`.
pub const ERR_MEM_STACK_BUDGET_LAW: &str = "E-LIMIT-STACK-LAW";

/// Diagnostic code emitted when the requested entry function is not present in the call graph.
pub const ERR_MEM_STACK_MISSING_ENTRY: &str = "E-MEM-STACK-MISSING-ENTRY";

/// Diagnostic code emitted when duplicate function definitions appear in the call graph.
pub const ERR_MEM_STACK_DUPLICATE_FN: &str = "E-MEM-STACK-DUPLICATE-FN";

/// Diagnostic code emitted when a reachable function invokes an undefined callee.
pub const ERR_MEM_STACK_UNKNOWN_CALLEE: &str = "E-MEM-STACK-UNKNOWN-CALLEE";

/// Target-derived Class 1 stack budget for `core_m0` call-graph verification.
///
/// Enforces the Class 1 physical stack law:
/// `thread_stack_bytes > 0` and `1 <= max_step_stack_bytes <= thread_stack_bytes / 4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StackBudget {
    /// Total OS or runtime thread stack size for the target profile in bytes.
    pub thread_stack_bytes: usize,
    /// Maximum permitted worst-case `core_m0` step stack depth in bytes.
    pub max_step_stack_bytes: usize,
}

impl StackBudget {
    /// Returns the conservative embedded target default (64 KiB thread stack -> 16 KiB step budget).
    pub const fn embedded_default() -> Self {
        Self {
            thread_stack_bytes: DEFAULT_EMBEDDED_THREAD_STACK_BYTES,
            max_step_stack_bytes: MAX_COREM0_STACK_BYTES,
        }
    }

    /// Derives the maximum Class 1 step stack budget (`thread_stack_bytes / 4`) for a target stack.
    pub const fn from_thread_stack(thread_stack_bytes: usize) -> Self {
        Self {
            thread_stack_bytes,
            max_step_stack_bytes: thread_stack_bytes / 4,
        }
    }

    /// Constructs a validated `StackBudget`, rejecting any violation of the Class 1 stack law.
    pub fn new(thread_stack_bytes: usize, max_step_stack_bytes: usize) -> Result<Self, StackDiag> {
        let budget = Self {
            thread_stack_bytes,
            max_step_stack_bytes,
        };
        budget.validate_class1_law()?;
        Ok(budget)
    }

    /// Validates the Class 1 physical stack law:
    /// `thread_stack_bytes > 0` and `1 <= max_step_stack_bytes <= thread_stack_bytes / 4`.
    pub fn validate_class1_law(&self) -> Result<(), StackDiag> {
        let law_ceiling = self.thread_stack_bytes / 4;
        if self.thread_stack_bytes == 0
            || self.max_step_stack_bytes == 0
            || self.max_step_stack_bytes > law_ceiling
        {
            return Err(StackDiag::budget_law_violation(*self));
        }
        Ok(())
    }
}

impl Default for StackBudget {
    fn default() -> Self {
        Self::embedded_default()
    }
}

/// Static stack-frame model for a single `core_m0` function node in the call graph.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FnFrame {
    /// Canonical function identifier.
    pub name: String,
    /// Conservative static stack frame size for this function in bytes.
    pub frame_bytes: usize,
    /// Direct callees invoked by this function.
    pub callees: Vec<String>,
}

/// Structured diagnostic produced by the stack-bound analyzer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StackDiag {
    /// Deterministic Gift error code (e.g. `"E-MEM-STACK-CYCLE"`, `"E-MEM-STACK-EXCEEDED"`).
    pub code: &'static str,
    /// Human-readable explanation of the failure.
    pub message: String,
    /// Deterministic call path witnessing the cycle or worst-case stack overflow.
    pub call_path: Vec<String>,
    /// Observed worst-case stack usage in bytes (0 for structural/cycle diagnostics).
    pub observed_bytes: usize,
    /// Configured `core_m0` stack limit in bytes for the active target budget.
    pub limit_bytes: usize,
}

impl StackDiag {
    fn budget_law_violation(budget: StackBudget) -> Self {
        let law_ceiling = budget.thread_stack_bytes / 4;
        Self {
            code: ERR_MEM_STACK_BUDGET_LAW,
            message: format!(
                "stack budget violates Class 1 law: max_step_stack_bytes={} must satisfy 1..={} (thread_stack_bytes={}/4)",
                budget.max_step_stack_bytes, law_ceiling, budget.thread_stack_bytes
            ),
            call_path: Vec::new(),
            observed_bytes: budget.max_step_stack_bytes,
            limit_bytes: law_ceiling,
        }
    }

    fn cycle(cycle_path: Vec<String>, limit_bytes: usize) -> Self {
        let formatted = cycle_path.join(" -> ");
        Self {
            code: ERR_MEM_STACK_CYCLE,
            message: format!("recursion cycle detected in core_m0 call graph: {formatted}"),
            call_path: cycle_path,
            observed_bytes: 0,
            limit_bytes,
        }
    }

    fn exceeded(observed_bytes: usize, heaviest_path: Vec<String>, limit_bytes: usize) -> Self {
        let formatted = heaviest_path.join(" -> ");
        Self {
            code: ERR_MEM_STACK_EXCEEDED,
            message: format!(
                "worst-case core_m0 stack usage {observed_bytes} bytes exceeds limit of {limit_bytes} bytes along call path: {formatted}"
            ),
            call_path: heaviest_path,
            observed_bytes,
            limit_bytes,
        }
    }

    fn missing_entry(entry: &str, limit_bytes: usize) -> Self {
        Self {
            code: ERR_MEM_STACK_MISSING_ENTRY,
            message: format!("entry function `{entry}` not found in call graph"),
            call_path: vec![entry.to_string()],
            observed_bytes: 0,
            limit_bytes,
        }
    }

    fn duplicate_fn(name: &str, limit_bytes: usize) -> Self {
        Self {
            code: ERR_MEM_STACK_DUPLICATE_FN,
            message: format!("duplicate function definition `{name}` in call graph"),
            call_path: vec![name.to_string()],
            observed_bytes: 0,
            limit_bytes,
        }
    }

    fn unknown_callee(
        caller: &str,
        callee: &str,
        mut path: Vec<String>,
        limit_bytes: usize,
    ) -> Self {
        path.push(callee.to_string());
        Self {
            code: ERR_MEM_STACK_UNKNOWN_CALLEE,
            message: format!(
                "function `{caller}` calls undefined callee `{callee}` in core_m0 call graph"
            ),
            call_path: path,
            observed_bytes: 0,
            limit_bytes,
        }
    }
}

impl fmt::Display for StackDiag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for StackDiag {}

/// Verified stack-bound summary for a `core_m0` entrypoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackBoundReport {
    /// Entry function analyzed.
    pub entry: String,
    /// Exact worst-case stack depth in bytes from `entry`.
    pub worst_case_bytes: usize,
    /// Deterministic heaviest call path realizing `worst_case_bytes`.
    pub heaviest_path: Vec<String>,
    /// Memoized worst-case stack depth for every reachable function.
    pub per_fn_bytes: BTreeMap<String, usize>,
}

/// Internal iterative DFS frame for O(|V| + |E|) cycle detection and DAG DP.
struct DfsFrame<'a> {
    name: &'a str,
    callees: Vec<&'a str>,
    next_idx: usize,
    best_callee: Option<(usize, Vec<String>)>,
}

/// Verifies that the call graph rooted at `entry` is strictly acyclic and that its
/// exact worst-case stack depth `frame_bytes + max(callee_stack)` does not exceed
/// [`StackBudget::embedded_default()`] (`16_384` bytes).
///
/// Compatibility wrapper delegating to [`verify_stack_bound_with_budget`].
pub fn verify_stack_bound(fns: &[FnFrame], entry: &str) -> Result<usize, StackDiag> {
    verify_stack_bound_with_budget(fns, entry, StackBudget::embedded_default())
}

/// Parameterized stack-bound verifier enforcing a target-derived [`StackBudget`].
///
/// Validates Class 1 law `1 <= budget.max_step_stack_bytes <= budget.thread_stack_bytes / 4`
/// before analyzing the call graph.
pub fn verify_stack_bound_with_budget(
    fns: &[FnFrame],
    entry: &str,
    budget: StackBudget,
) -> Result<usize, StackDiag> {
    let report = analyze_stack_bound_with_budget(fns, entry, budget)?;
    Ok(report.worst_case_bytes)
}

/// Full stack-bound analysis using [`StackBudget::embedded_default()`].
///
/// Compatibility wrapper delegating to [`analyze_stack_bound_with_budget`].
pub fn analyze_stack_bound(fns: &[FnFrame], entry: &str) -> Result<StackBoundReport, StackDiag> {
    analyze_stack_bound_with_budget(fns, entry, StackBudget::embedded_default())
}

/// Parameterized full stack-bound analysis returning the worst-case byte count,
/// heaviest call path, and per-function memoized stack bounds under `budget`.
pub fn analyze_stack_bound_with_budget(
    fns: &[FnFrame],
    entry: &str,
    budget: StackBudget,
) -> Result<StackBoundReport, StackDiag> {
    budget.validate_class1_law()?;
    let limit_bytes = budget.max_step_stack_bytes;

    let mut fn_map: BTreeMap<&str, &FnFrame> = BTreeMap::new();
    for frame in fns {
        if fn_map.insert(frame.name.as_str(), frame).is_some() {
            return Err(StackDiag::duplicate_fn(&frame.name, limit_bytes));
        }
    }

    if !fn_map.contains_key(entry) {
        return Err(StackDiag::missing_entry(entry, limit_bytes));
    }

    // Memoized results: fn_name -> (worst_case_bytes, heaviest_path_from_fn).
    let mut memo: BTreeMap<&str, (usize, Vec<String>)> = BTreeMap::new();

    // 1. Verify acyclicity and compute exact worst-case stack depth from `entry`.
    dfs_compute(&fn_map, entry, true, limit_bytes, &mut memo)?;

    // 2. Verify no recursion cycles exist anywhere else in the provided call graph.
    let all_names: Vec<&str> = fn_map.keys().copied().collect();
    for name in all_names {
        if !memo.contains_key(name) {
            dfs_compute(&fn_map, name, false, limit_bytes, &mut memo)?;
        }
    }

    let (worst_case_bytes, heaviest_path) = memo
        .get(entry)
        .cloned()
        .ok_or_else(|| StackDiag::missing_entry(entry, limit_bytes))?;

    if worst_case_bytes > limit_bytes {
        return Err(StackDiag::exceeded(
            worst_case_bytes,
            heaviest_path,
            limit_bytes,
        ));
    }

    // Collect only functions reachable from `entry` for `per_fn_bytes`.
    let reachable = collect_reachable(&fn_map, entry);
    let mut per_fn_bytes = BTreeMap::new();
    for name in reachable {
        if let Some((bytes, _)) = memo.get(name) {
            per_fn_bytes.insert(name.to_string(), *bytes);
        }
    }

    Ok(StackBoundReport {
        entry: entry.to_string(),
        worst_case_bytes,
        heaviest_path,
        per_fn_bytes,
    })
}

/// Iterative 3-color DFS with memoized DAG DP.
///
/// When `require_known_callees` is `true`, any callee absent from `fn_map` returns
/// `E-MEM-STACK-UNKNOWN-CALLEE`.
fn dfs_compute<'a>(
    fn_map: &BTreeMap<&'a str, &'a FnFrame>,
    root: &'a str,
    require_known_callees: bool,
    limit_bytes: usize,
    memo: &mut BTreeMap<&'a str, (usize, Vec<String>)>,
) -> Result<(), StackDiag> {
    if memo.contains_key(root) {
        return Ok(());
    }

    let mut visiting: BTreeSet<&'a str> = BTreeSet::new();
    let mut work_stack: Vec<DfsFrame<'a>> = Vec::new();

    push_frame(fn_map, root, &mut visiting, &mut work_stack);

    while let Some(top) = work_stack.last_mut() {
        if top.next_idx < top.callees.len() {
            let callee = top.callees[top.next_idx];
            top.next_idx += 1;

            if visiting.contains(callee) {
                let cycle_start = work_stack
                    .iter()
                    .position(|f| f.name == callee)
                    .unwrap_or(0);
                let mut cycle_path: Vec<String> = work_stack[cycle_start..]
                    .iter()
                    .map(|f| f.name.to_string())
                    .collect();
                cycle_path.push(callee.to_string());
                return Err(StackDiag::cycle(cycle_path, limit_bytes));
            }

            if let Some((callee_bytes, callee_path)) = memo.get(callee) {
                update_best(&mut top.best_callee, *callee_bytes, callee_path);
                continue;
            }

            if !fn_map.contains_key(callee) {
                if require_known_callees {
                    let caller = top.name;
                    let active_path: Vec<String> =
                        work_stack.iter().map(|f| f.name.to_string()).collect();
                    return Err(StackDiag::unknown_callee(
                        caller,
                        callee,
                        active_path,
                        limit_bytes,
                    ));
                }
                continue;
            }

            push_frame(fn_map, callee, &mut visiting, &mut work_stack);
        } else {
            let finished = match work_stack.pop() {
                Some(frame) => frame,
                None => break,
            };
            visiting.remove(finished.name);

            let self_bytes = fn_map
                .get(finished.name)
                .map(|f| f.frame_bytes)
                .unwrap_or(0);

            let (callee_max_bytes, callee_tail_path) = match finished.best_callee {
                Some((bytes, path)) => (bytes, path),
                None => (0, Vec::new()),
            };

            // Saturating addition guarantees usize overflow never wraps below the configured limit.
            let total_bytes = self_bytes.saturating_add(callee_max_bytes);
            let mut full_path = Vec::with_capacity(1 + callee_tail_path.len());
            full_path.push(finished.name.to_string());
            full_path.extend(callee_tail_path);

            if let Some(parent) = work_stack.last_mut() {
                update_best(&mut parent.best_callee, total_bytes, &full_path);
            }

            memo.insert(finished.name, (total_bytes, full_path));
        }
    }

    Ok(())
}

fn push_frame<'a>(
    fn_map: &BTreeMap<&'a str, &'a FnFrame>,
    name: &'a str,
    visiting: &mut BTreeSet<&'a str>,
    work_stack: &mut Vec<DfsFrame<'a>>,
) {
    let unique_sorted_callees: Vec<&'a str> = fn_map
        .get(name)
        .map(|f| {
            let set: BTreeSet<&'a str> = f.callees.iter().map(|s| s.as_str()).collect();
            set.into_iter().collect()
        })
        .unwrap_or_default();

    visiting.insert(name);
    work_stack.push(DfsFrame {
        name,
        callees: unique_sorted_callees,
        next_idx: 0,
        best_callee: None,
    });
}

fn update_best(
    best: &mut Option<(usize, Vec<String>)>,
    candidate_bytes: usize,
    candidate_path: &[String],
) {
    let replace = match best {
        None => true,
        Some((current_bytes, current_path)) => {
            candidate_bytes > *current_bytes
                || (candidate_bytes == *current_bytes && candidate_path < current_path.as_slice())
        }
    };
    if replace {
        *best = Some((candidate_bytes, candidate_path.to_vec()));
    }
}

fn collect_reachable<'a>(
    fn_map: &BTreeMap<&'a str, &'a FnFrame>,
    entry: &'a str,
) -> BTreeSet<&'a str> {
    let mut visited = BTreeSet::new();
    let mut stack = vec![entry];
    while let Some(curr) = stack.pop() {
        if !visited.insert(curr) {
            continue;
        }
        if let Some(frame) = fn_map.get(curr) {
            for callee in &frame.callees {
                if fn_map.contains_key(callee.as_str()) && !visited.contains(callee.as_str()) {
                    stack.push(callee.as_str());
                }
            }
        }
    }
    visited
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(name: &str, frame_bytes: usize, callees: &[&str]) -> FnFrame {
        FnFrame {
            name: name.to_string(),
            frame_bytes,
            callees: callees.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    #[test]
    fn accepts_leaf_at_exact_16kb_limit() {
        let fns = vec![frame("step", MAX_COREM0_STACK_BYTES, &[])];
        let used = verify_stack_bound(&fns, "step").expect("exact 16 KiB must pass");
        assert_eq!(used, 16_384);
    }

    #[test]
    fn rejects_leaf_exceeding_16kb_limit() {
        let fns = vec![frame("step", MAX_COREM0_STACK_BYTES + 1, &[])];
        let err = verify_stack_bound(&fns, "step").expect_err("16385 bytes must fail");
        assert_eq!(err.code, ERR_MEM_STACK_EXCEEDED);
        assert_eq!(err.observed_bytes, 16_385);
        assert_eq!(err.limit_bytes, 16_384);
        assert_eq!(err.call_path, vec!["step".to_string()]);
    }

    #[test]
    fn computes_exact_worst_case_over_diamond_dag() {
        // step (1000) -> a (2000) -> shared (500)  => 3500
        // step (1000) -> b (4000) -> shared (500)  => 5500 (worst)
        let fns = vec![
            frame("step", 1_000, &["a", "b"]),
            frame("a", 2_000, &["shared"]),
            frame("b", 4_000, &["shared"]),
            frame("shared", 500, &[]),
        ];
        let report = analyze_stack_bound(&fns, "step").expect("diamond DAG must pass");
        assert_eq!(report.worst_case_bytes, 5_500);
        assert_eq!(
            report.heaviest_path,
            vec!["step".to_string(), "b".to_string(), "shared".to_string()]
        );
        assert_eq!(verify_stack_bound(&fns, "step").unwrap(), 5_500);
    }

    #[test]
    fn rejects_direct_self_recursion_cycle() {
        let fns = vec![frame("step", 128, &["step"])];
        let err = verify_stack_bound(&fns, "step").expect_err("self cycle must fail");
        assert_eq!(err.code, ERR_MEM_STACK_CYCLE);
        assert_eq!(err.call_path, vec!["step".to_string(), "step".to_string()]);
    }

    #[test]
    fn rejects_mutual_recursion_cycle() {
        let fns = vec![
            frame("step", 256, &["a"]),
            frame("a", 256, &["b"]),
            frame("b", 256, &["a"]),
        ];
        let err = verify_stack_bound(&fns, "step").expect_err("mutual cycle must fail");
        assert_eq!(err.code, ERR_MEM_STACK_CYCLE);
        assert_eq!(
            err.call_path,
            vec!["a".to_string(), "b".to_string(), "a".to_string()]
        );
    }

    #[test]
    fn rejects_call_chain_exceeding_16kb() {
        let fns = vec![
            frame("step", 4_096, &["mid"]),
            frame("mid", 8_192, &["leaf"]),
            frame("leaf", 4_097, &[]),
        ];
        let err = verify_stack_bound(&fns, "step").expect_err("16385 total must fail");
        assert_eq!(err.code, ERR_MEM_STACK_EXCEEDED);
        assert_eq!(err.observed_bytes, 16_385);
        assert_eq!(
            err.call_path,
            vec!["step".to_string(), "mid".to_string(), "leaf".to_string()]
        );
    }

    #[test]
    fn prevents_usize_overflow_wraparound() {
        let fns = vec![frame("step", usize::MAX, &["leaf"]), frame("leaf", 64, &[])];
        let err = verify_stack_bound(&fns, "step").expect_err("overflow must be rejected");
        assert_eq!(err.code, ERR_MEM_STACK_EXCEEDED);
        assert_eq!(err.observed_bytes, usize::MAX);
    }

    #[test]
    fn rejects_missing_entry_and_unknown_callee() {
        let fns = vec![frame("other", 64, &[])];
        let missing = verify_stack_bound(&fns, "step").expect_err("missing entry must fail");
        assert_eq!(missing.code, ERR_MEM_STACK_MISSING_ENTRY);

        let broken = vec![frame("step", 64, &["nonexistent"])];
        let unknown = verify_stack_bound(&broken, "step").expect_err("unknown callee must fail");
        assert_eq!(unknown.code, ERR_MEM_STACK_UNKNOWN_CALLEE);
    }

    #[test]
    fn embedded_default_matches_64k_thread_and_16k_step() {
        let budget = StackBudget::embedded_default();
        assert_eq!(budget.thread_stack_bytes, 65_536);
        assert_eq!(budget.max_step_stack_bytes, 16_384);
        assert!(budget.validate_class1_law().is_ok());
    }

    #[test]
    fn accepts_target_derived_server_and_musl_budgets_above_16kb() {
        let server_budget = StackBudget::from_thread_stack(2_097_152);
        assert_eq!(server_budget.max_step_stack_bytes, 524_288);
        let fns = vec![frame("step", 65_536, &["leaf"]), frame("leaf", 32_768, &[])];
        let used = verify_stack_bound_with_budget(&fns, "step", server_budget)
            .expect("98304 bytes must pass under 2 MiB server thread stack");
        assert_eq!(used, 98_304);

        let musl_budget = StackBudget::from_thread_stack(131_072);
        assert_eq!(musl_budget.max_step_stack_bytes, 32_768);
        let musl_ok = vec![frame("step", 32_768, &[])];
        assert_eq!(
            verify_stack_bound_with_budget(&musl_ok, "step", musl_budget).unwrap(),
            32_768
        );

        let musl_over = vec![frame("step", 32_769, &[])];
        let err = verify_stack_bound_with_budget(&musl_over, "step", musl_budget)
            .expect_err("32769 bytes must fail under 128 KiB musl stack");
        assert_eq!(err.code, ERR_MEM_STACK_EXCEEDED);
        assert_eq!(err.observed_bytes, 32_769);
        assert_eq!(err.limit_bytes, 32_768);
    }

    #[test]
    fn rejects_stack_budget_violating_class1_quarter_law() {
        let bad_budget = StackBudget {
            thread_stack_bytes: 65_536,
            max_step_stack_bytes: 16_385,
        };
        let err = StackBudget::new(65_536, 16_385).expect_err("must reject > thread_stack / 4");
        assert_eq!(err.code, ERR_MEM_STACK_BUDGET_LAW);
        assert_eq!(err.observed_bytes, 16_385);
        assert_eq!(err.limit_bytes, 16_384);

        let fns = vec![frame("step", 128, &[])];
        let analysis_err = analyze_stack_bound_with_budget(&fns, "step", bad_budget)
            .expect_err("analyzer must reject invalid Class 1 budget");
        assert_eq!(analysis_err.code, ERR_MEM_STACK_BUDGET_LAW);

        let zero_thread = StackBudget::new(0, 16_384).expect_err("zero thread stack must fail");
        assert_eq!(zero_thread.code, ERR_MEM_STACK_BUDGET_LAW);

        let zero_step = StackBudget::new(65_536, 0).expect_err("zero step budget must fail");
        assert_eq!(zero_step.code, ERR_MEM_STACK_BUDGET_LAW);
    }
}
