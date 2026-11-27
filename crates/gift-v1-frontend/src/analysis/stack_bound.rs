// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1 **16 KB Acyclic Call-Graph Stack Bound Analyzer** (`core_m0`).
//!
//! Aligned 1:1 with Lean 4 `Gift03` and Pure Unified Gift Vol. 2 §4:
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//! - Hard budget `MAX_COREM0_STACK_BYTES = 16_384` (16 KiB) for 128 KiB musl / Wasm / embedded safety
//! - Iterative O(|V| + |E|) 3-color DFS cycle detection + memoized DAG dynamic programming
//!   computing exact worst-case stack depth `frame_bytes + max(callee_stack)`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Hard worst-case stack budget for `core_m0` entrypoints (16 KiB).
pub const MAX_COREM0_STACK_BYTES: usize = 16_384;

/// Diagnostic code emitted when a direct or mutual recursion cycle is detected.
pub const ERR_MEM_STACK_CYCLE: &str = "E-MEM-STACK-CYCLE";

/// Diagnostic code emitted when worst-case stack depth exceeds `MAX_COREM0_STACK_BYTES`.
pub const ERR_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";

/// Diagnostic code emitted when the requested entry function is not present in the call graph.
pub const ERR_MEM_STACK_MISSING_ENTRY: &str = "E-MEM-STACK-MISSING-ENTRY";

/// Diagnostic code emitted when duplicate function definitions appear in the call graph.
pub const ERR_MEM_STACK_DUPLICATE_FN: &str = "E-MEM-STACK-DUPLICATE-FN";

/// Diagnostic code emitted when a reachable function invokes an undefined callee.
pub const ERR_MEM_STACK_UNKNOWN_CALLEE: &str = "E-MEM-STACK-UNKNOWN-CALLEE";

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
    /// Configured `core_m0` stack limit in bytes (`MAX_COREM0_STACK_BYTES`).
    pub limit_bytes: usize,
}

impl StackDiag {
    fn cycle(cycle_path: Vec<String>) -> Self {
        let formatted = cycle_path.join(" -> ");
        Self {
            code: ERR_MEM_STACK_CYCLE,
            message: format!("recursion cycle detected in core_m0 call graph: {formatted}"),
            call_path: cycle_path,
            observed_bytes: 0,
            limit_bytes: MAX_COREM0_STACK_BYTES,
        }
    }

    fn exceeded(observed_bytes: usize, heaviest_path: Vec<String>) -> Self {
        let formatted = heaviest_path.join(" -> ");
        Self {
            code: ERR_MEM_STACK_EXCEEDED,
            message: format!(
                "worst-case core_m0 stack usage {observed_bytes} bytes exceeds limit of {MAX_COREM0_STACK_BYTES} bytes along call path: {formatted}"
            ),
            call_path: heaviest_path,
            observed_bytes,
            limit_bytes: MAX_COREM0_STACK_BYTES,
        }
    }

    fn missing_entry(entry: &str) -> Self {
        Self {
            code: ERR_MEM_STACK_MISSING_ENTRY,
            message: format!("entry function `{entry}` not found in call graph"),
            call_path: vec![entry.to_string()],
            observed_bytes: 0,
            limit_bytes: MAX_COREM0_STACK_BYTES,
        }
    }

    fn duplicate_fn(name: &str) -> Self {
        Self {
            code: ERR_MEM_STACK_DUPLICATE_FN,
            message: format!("duplicate function definition `{name}` in call graph"),
            call_path: vec![name.to_string()],
            observed_bytes: 0,
            limit_bytes: MAX_COREM0_STACK_BYTES,
        }
    }

    fn unknown_callee(caller: &str, callee: &str, mut path: Vec<String>) -> Self {
        path.push(callee.to_string());
        Self {
            code: ERR_MEM_STACK_UNKNOWN_CALLEE,
            message: format!(
                "function `{caller}` calls undefined callee `{callee}` in core_m0 call graph"
            ),
            call_path: path,
            observed_bytes: 0,
            limit_bytes: MAX_COREM0_STACK_BYTES,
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
/// [`MAX_COREM0_STACK_BYTES`] (`16_384` bytes).
///
/// Returns the exact worst-case stack usage in bytes on success, or a deterministic
/// [`StackDiag`] on failure:
/// - `E-MEM-STACK-CYCLE` if any recursion cycle exists.
/// - `E-MEM-STACK-EXCEEDED` if worst-case stack depth is `> 16_384`.
/// - `E-MEM-STACK-MISSING-ENTRY` / `E-MEM-STACK-DUPLICATE-FN` / `E-MEM-STACK-UNKNOWN-CALLEE`
///   for malformed call graphs.
pub fn verify_stack_bound(fns: &[FnFrame], entry: &str) -> Result<usize, StackDiag> {
    let report = analyze_stack_bound(fns, entry)?;
    Ok(report.worst_case_bytes)
}

/// Full stack-bound analysis returning the worst-case byte count, heaviest call path,
/// and per-function memoized stack bounds.
pub fn analyze_stack_bound(fns: &[FnFrame], entry: &str) -> Result<StackBoundReport, StackDiag> {
    let mut fn_map: BTreeMap<&str, &FnFrame> = BTreeMap::new();
    for frame in fns {
        if fn_map.insert(frame.name.as_str(), frame).is_some() {
            return Err(StackDiag::duplicate_fn(&frame.name));
        }
    }

    if !fn_map.contains_key(entry) {
        return Err(StackDiag::missing_entry(entry));
    }

    // Memoized results: fn_name -> (worst_case_bytes, heaviest_path_from_fn).
    let mut memo: BTreeMap<&str, (usize, Vec<String>)> = BTreeMap::new();

    // 1. Verify acyclicity and compute exact worst-case stack depth from `entry`.
    dfs_compute(&fn_map, entry, true, &mut memo)?;

    // 2. Verify no recursion cycles exist anywhere else in the provided call graph.
    let all_names: Vec<&str> = fn_map.keys().copied().collect();
    for name in all_names {
        if !memo.contains_key(name) {
            dfs_compute(&fn_map, name, false, &mut memo)?;
        }
    }

    let (worst_case_bytes, heaviest_path) = memo
        .get(entry)
        .cloned()
        .ok_or_else(|| StackDiag::missing_entry(entry))?;

    if worst_case_bytes > MAX_COREM0_STACK_BYTES {
        return Err(StackDiag::exceeded(worst_case_bytes, heaviest_path));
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
                return Err(StackDiag::cycle(cycle_path));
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
                    return Err(StackDiag::unknown_callee(caller, callee, active_path));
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

            // Saturating addition guarantees usize overflow never wraps below the 16 KiB limit.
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
        let fns = vec![
            frame("step", usize::MAX, &["leaf"]),
            frame("leaf", 64, &[]),
        ];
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
}
