// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Real CFG fixed-point dataflow analysis for definite initialization,
//! move-in-loop detection, partial move tracking, and exact last-use
//! move-eligibility sites for zero-clone Rust codegen.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Diagnostic code for reading, borrowing, or moving an uninitialized or
/// maybe-uninitialized variable.
pub const ERR_OWN_UNINIT: &str = "E-OWN-UNINIT";
/// Diagnostic code for using a variable after it has already been moved.
pub const ERR_OWN_USE_AFTER_MOVE: &str = "E-OWN-USE-AFTER-MOVE";
/// Diagnostic code for moving a variable inside a loop without re-initializing
/// it before the next iteration.
pub const ERR_OWN_MOVE_IN_LOOP: &str = "E-OWN-MOVE-IN-LOOP";
/// Diagnostic code for using a whole variable after one or more of its fields
/// have been moved out.
pub const ERR_OWN_PARTIAL_MOVE: &str = "E-OWN-PARTIAL-MOVE";

/// Abstract ownership/initialization lattice state of a single variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarState {
    Uninit,
    Initialized,
    Moved,
    PartiallyMoved(BTreeSet<String>),
    MaybeUninit,
}

/// Ownership-relevant operations within a CFG basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgOp {
    Declare(String),
    Init(String),
    Read(String),
    Move(String),
    MoveField(String, String),
    BorrowShared(String),
    BorrowMut(String),
}

/// Control-flow graph basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgNode {
    pub id: usize,
    pub ops: Vec<CfgOp>,
    pub succs: Vec<usize>,
    pub is_loop_header: bool,
}

/// Ownership violation diagnostic emitted at a specific CFG node and variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnershipDiagnostic {
    pub code: String,
    pub node_id: usize,
    pub var: String,
    pub message: String,
}

/// Result of forward ownership fixed-point analysis and backward liveness analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataflowResult {
    pub passed: bool,
    pub diagnostics: Vec<OwnershipDiagnostic>,
    pub last_use_move_eligible: BTreeSet<(usize, String)>,
}

type StateMap = BTreeMap<String, VarState>;

/// Lattice meet over two variable states from converging control-flow paths.
///
/// The lattice is commutative, associative, idempotent, and of finite height
/// over any finite set of field names, guaranteeing fixed-point termination:
/// `Initialized > PartiallyMoved(F) > MaybeUninit > Moved`, and
/// `Uninit > MaybeUninit > Moved`.
fn meet_var_state(a: &VarState, b: &VarState) -> VarState {
    match (a, b) {
        (VarState::Moved, _) | (_, VarState::Moved) => VarState::Moved,
        (VarState::MaybeUninit, _) | (_, VarState::MaybeUninit) => VarState::MaybeUninit,
        (VarState::Uninit, VarState::Uninit) => VarState::Uninit,
        (VarState::Uninit, VarState::Initialized)
        | (VarState::Initialized, VarState::Uninit)
        | (VarState::Uninit, VarState::PartiallyMoved(_))
        | (VarState::PartiallyMoved(_), VarState::Uninit) => VarState::MaybeUninit,
        (VarState::Initialized, VarState::Initialized) => VarState::Initialized,
        (VarState::Initialized, VarState::PartiallyMoved(fields))
        | (VarState::PartiallyMoved(fields), VarState::Initialized) => {
            VarState::PartiallyMoved(fields.clone())
        }
        (VarState::PartiallyMoved(f1), VarState::PartiallyMoved(f2)) => {
            let mut merged = f1.clone();
            for field in f2 {
                merged.insert(field.clone());
            }
            VarState::PartiallyMoved(merged)
        }
    }
}

/// Pointwise meet of two variable-state maps; absent variables default to `Uninit`.
fn meet_state_maps(a: &StateMap, b: &StateMap) -> StateMap {
    let mut merged = BTreeMap::new();
    for (var, st_a) in a {
        let st_b = b.get(var).unwrap_or(&VarState::Uninit);
        merged.insert(var.clone(), meet_var_state(st_a, st_b));
    }
    for (var, st_b) in b {
        if !a.contains_key(var) {
            merged.insert(var.clone(), meet_var_state(&VarState::Uninit, st_b));
        }
    }
    merged
}

/// Applies a single `CfgOp` to the abstract state map (pure forward transfer).
fn transfer_op(state: &mut StateMap, op: &CfgOp) {
    match op {
        CfgOp::Declare(var) => {
            state.insert(var.clone(), VarState::Uninit);
        }
        CfgOp::Init(var) => {
            state.insert(var.clone(), VarState::Initialized);
        }
        CfgOp::Read(_) | CfgOp::BorrowShared(_) | CfgOp::BorrowMut(_) => {}
        CfgOp::Move(var) => {
            let current = state.get(var).cloned().unwrap_or(VarState::Uninit);
            match current {
                VarState::Initialized | VarState::PartiallyMoved(_) | VarState::Moved => {
                    state.insert(var.clone(), VarState::Moved);
                }
                VarState::Uninit | VarState::MaybeUninit => {}
            }
        }
        CfgOp::MoveField(var, field) => {
            let current = state.get(var).cloned().unwrap_or(VarState::Uninit);
            match current {
                VarState::Initialized => {
                    let mut moved_fields = BTreeSet::new();
                    moved_fields.insert(field.clone());
                    state.insert(var.clone(), VarState::PartiallyMoved(moved_fields));
                }
                VarState::PartiallyMoved(mut moved_fields) => {
                    moved_fields.insert(field.clone());
                    state.insert(var.clone(), VarState::PartiallyMoved(moved_fields));
                }
                VarState::Moved | VarState::Uninit | VarState::MaybeUninit => {}
            }
        }
    }
}

/// Applies all operations in a CFG node sequentially.
fn transfer_block(in_state: &StateMap, ops: &[CfgOp]) -> StateMap {
    let mut state = in_state.clone();
    for op in ops {
        transfer_op(&mut state, op);
    }
    state
}

/// Computes all nodes reachable from `start` via one or more edges.
fn reachable_from_strict(start: usize, succ_map: &BTreeMap<usize, Vec<usize>>) -> BTreeSet<usize> {
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    if let Some(succs) = succ_map.get(&start) {
        for &s in succs {
            if visited.insert(s) {
                queue.push_back(s);
            }
        }
    }
    while let Some(curr) = queue.pop_front() {
        if let Some(succs) = succ_map.get(&curr) {
            for &s in succs {
                if visited.insert(s) {
                    queue.push_back(s);
                }
            }
        }
    }
    visited
}

/// Runs forward meet-over-paths fixed-point ownership analysis and backward
/// liveness analysis on a CFG starting at `entry`.
pub fn analyze_cfg_ownership(nodes: &[CfgNode], entry: usize) -> DataflowResult {
    let mut node_map: BTreeMap<usize, &CfgNode> = BTreeMap::new();
    for node in nodes {
        node_map.insert(node.id, node);
    }

    if !node_map.contains_key(&entry) {
        return DataflowResult {
            passed: true,
            diagnostics: Vec::new(),
            last_use_move_eligible: BTreeSet::new(),
        };
    }

    // 1. Discover reachable nodes in deterministic BFS order.
    let mut reachable_order: Vec<usize> = Vec::new();
    let mut reachable_set: BTreeSet<usize> = BTreeSet::new();
    let mut bfs = VecDeque::new();
    reachable_set.insert(entry);
    bfs.push_back(entry);

    while let Some(id) = bfs.pop_front() {
        reachable_order.push(id);
        if let Some(node) = node_map.get(&id) {
            for &succ in &node.succs {
                if node_map.contains_key(&succ) && reachable_set.insert(succ) {
                    bfs.push_back(succ);
                }
            }
        }
    }

    // Build filtered successor and predecessor maps over reachable nodes.
    let mut succ_map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut pred_map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &id in &reachable_order {
        succ_map.insert(id, Vec::new());
        pred_map.insert(id, Vec::new());
    }
    for &id in &reachable_order {
        if let Some(node) = node_map.get(&id) {
            for &succ in &node.succs {
                if reachable_set.contains(&succ) {
                    if let Some(s_list) = succ_map.get_mut(&id) {
                        s_list.push(succ);
                    }
                    if let Some(p_list) = pred_map.get_mut(&succ) {
                        p_list.push(id);
                    }
                }
            }
        }
    }

    // 2. Forward meet-over-paths fixed-point iteration.
    let mut in_states: BTreeMap<usize, StateMap> = BTreeMap::new();
    let mut out_states: BTreeMap<usize, StateMap> = BTreeMap::new();
    let mut worklist: VecDeque<usize> = VecDeque::new();
    let mut in_worklist: BTreeSet<usize> = BTreeSet::new();

    worklist.push_back(entry);
    in_worklist.insert(entry);

    while let Some(id) = worklist.pop_front() {
        in_worklist.remove(&id);

        let preds = pred_map.get(&id).map(Vec::as_slice).unwrap_or(&[]);
        let computed_in: Option<StateMap> = if id == entry {
            let mut acc = BTreeMap::new();
            for &p in preds {
                if let Some(p_out) = out_states.get(&p) {
                    acc = meet_state_maps(&acc, p_out);
                }
            }
            Some(acc)
        } else {
            let mut acc: Option<StateMap> = None;
            for &p in preds {
                if let Some(p_out) = out_states.get(&p) {
                    acc = Some(match acc {
                        None => p_out.clone(),
                        Some(prev) => meet_state_maps(&prev, p_out),
                    });
                }
            }
            acc
        };

        let Some(new_in) = computed_in else {
            continue;
        };

        in_states.insert(id, new_in.clone());
        let ops = node_map.get(&id).map(|n| n.ops.as_slice()).unwrap_or(&[]);
        let new_out = transfer_block(&new_in, ops);

        let changed = out_states.get(&id) != Some(&new_out);
        if changed {
            out_states.insert(id, new_out);
            if let Some(succs) = succ_map.get(&id) {
                for &succ in succs {
                    if in_worklist.insert(succ) {
                        worklist.push_back(succ);
                    }
                }
            }
        }
    }

    // 3. Identify cycle membership (SCCs) for accurate move-in-loop classification.
    let mut reach_strict: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &id in &reachable_order {
        reach_strict.insert(id, reachable_from_strict(id, &succ_map));
    }

    let mut cycle_scc: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &id in &reachable_order {
        let in_cycle = reach_strict
            .get(&id)
            .map(|r| r.contains(&id))
            .unwrap_or(false);
        if in_cycle {
            let mut scc = BTreeSet::new();
            scc.insert(id);
            if let Some(from_id) = reach_strict.get(&id) {
                for &other in from_id {
                    if reach_strict
                        .get(&other)
                        .map(|r| r.contains(&id))
                        .unwrap_or(false)
                    {
                        scc.insert(other);
                    }
                }
            }
            cycle_scc.insert(id, scc);
        }
    }

    // Helper: determines if a variable became moved due to a loop back-edge
    // rather than already being moved prior to entering the loop.
    let is_loop_induced_move = |node_id: usize, var: &str, field: Option<&str>| -> bool {
        let Some(scc) = cycle_scc.get(&node_id) else {
            return false;
        };

        let mut pre_loop_preds: BTreeSet<usize> = BTreeSet::new();
        let mut scc_has_header = false;
        for &member in scc {
            if node_map
                .get(&member)
                .map(|n| n.is_loop_header)
                .unwrap_or(false)
            {
                scc_has_header = true;
            }
            if let Some(preds) = pred_map.get(&member) {
                for &p in preds {
                    if !scc.contains(&p) {
                        pre_loop_preds.insert(p);
                    }
                }
            }
        }

        if pre_loop_preds.is_empty() {
            return scc_has_header || scc.contains(&entry);
        }

        for p in pre_loop_preds {
            if let Some(p_out) = out_states.get(&p) {
                match p_out.get(var) {
                    Some(VarState::Initialized) => return true,
                    Some(VarState::PartiallyMoved(moved_fields)) => {
                        if let Some(f) = field
                            && !moved_fields.contains(f)
                        {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
        }
        false
    };

    // 4. Backward liveness fixed-point analysis.
    let mut live_in: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut live_out: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for &id in &reachable_order {
        live_in.insert(id, BTreeSet::new());
        live_out.insert(id, BTreeSet::new());
    }

    let mut liveness_changed = true;
    while liveness_changed {
        liveness_changed = false;
        for &id in reachable_order.iter().rev() {
            let mut new_out = BTreeSet::new();
            if let Some(succs) = succ_map.get(&id) {
                for &succ in succs {
                    if let Some(succ_in) = live_in.get(&succ) {
                        for var in succ_in {
                            new_out.insert(var.clone());
                        }
                    }
                }
            }

            let mut live = new_out.clone();
            if let Some(node) = node_map.get(&id) {
                for op in node.ops.iter().rev() {
                    match op {
                        CfgOp::Declare(var) | CfgOp::Init(var) => {
                            live.remove(var);
                        }
                        CfgOp::Read(var)
                        | CfgOp::Move(var)
                        | CfgOp::MoveField(var, _)
                        | CfgOp::BorrowShared(var)
                        | CfgOp::BorrowMut(var) => {
                            live.insert(var.clone());
                        }
                    }
                }
            }

            if live_out.get(&id) != Some(&new_out) || live_in.get(&id) != Some(&live) {
                live_out.insert(id, new_out);
                live_in.insert(id, live);
                liveness_changed = true;
            }
        }
    }

    // 5. Diagnostic verification pass + exact last-use move-eligibility pass.
    let mut diagnostics: Vec<OwnershipDiagnostic> = Vec::new();
    let mut last_use_move_eligible: BTreeSet<(usize, String)> = BTreeSet::new();

    for &id in &reachable_order {
        let Some(node) = node_map.get(&id) else {
            continue;
        };

        let mut state = in_states.get(&id).cloned().unwrap_or_default();
        let mut op_pre_states: Vec<StateMap> = Vec::with_capacity(node.ops.len());
        let mut locally_reinitialized: BTreeSet<String> = BTreeSet::new();

        for op in &node.ops {
            op_pre_states.push(state.clone());

            match op {
                CfgOp::Declare(var) => {
                    locally_reinitialized.insert(var.clone());
                }
                CfgOp::Init(var) => {
                    locally_reinitialized.insert(var.clone());
                }
                CfgOp::Read(var) | CfgOp::BorrowShared(var) | CfgOp::BorrowMut(var) => {
                    let current = state.get(var).unwrap_or(&VarState::Uninit);
                    match current {
                        VarState::Initialized => {}
                        VarState::Uninit | VarState::MaybeUninit => {
                            diagnostics.push(OwnershipDiagnostic {
                                code: ERR_OWN_UNINIT.to_string(),
                                node_id: id,
                                var: var.clone(),
                                message: format!(
                                    "variable `{var}` may be uninitialized at node {id}"
                                ),
                            });
                        }
                        VarState::Moved => {
                            diagnostics.push(OwnershipDiagnostic {
                                code: ERR_OWN_USE_AFTER_MOVE.to_string(),
                                node_id: id,
                                var: var.clone(),
                                message: format!("use of moved variable `{var}` at node {id}"),
                            });
                        }
                        VarState::PartiallyMoved(fields) => {
                            let moved_list: Vec<&str> = fields.iter().map(String::as_str).collect();
                            diagnostics.push(OwnershipDiagnostic {
                                code: ERR_OWN_PARTIAL_MOVE.to_string(),
                                node_id: id,
                                var: var.clone(),
                                message: format!(
                                    "use of partially moved variable `{var}` (moved fields: {}) at node {id}",
                                    moved_list.join(", ")
                                ),
                            });
                        }
                    }
                }
                CfgOp::Move(var) => {
                    let current = state.get(var).unwrap_or(&VarState::Uninit);
                    match current {
                        VarState::Initialized => {}
                        VarState::Uninit | VarState::MaybeUninit => {
                            diagnostics.push(OwnershipDiagnostic {
                                code: ERR_OWN_UNINIT.to_string(),
                                node_id: id,
                                var: var.clone(),
                                message: format!(
                                    "move of uninitialized or maybe-uninitialized variable `{var}` at node {id}"
                                ),
                            });
                        }
                        VarState::Moved => {
                            let loop_carried = !locally_reinitialized.contains(var)
                                && is_loop_induced_move(id, var, None);
                            if loop_carried {
                                diagnostics.push(OwnershipDiagnostic {
                                    code: ERR_OWN_MOVE_IN_LOOP.to_string(),
                                    node_id: id,
                                    var: var.clone(),
                                    message: format!(
                                        "variable `{var}` moved inside loop at node {id} without re-initialization"
                                    ),
                                });
                            } else {
                                diagnostics.push(OwnershipDiagnostic {
                                    code: ERR_OWN_USE_AFTER_MOVE.to_string(),
                                    node_id: id,
                                    var: var.clone(),
                                    message: format!(
                                        "move of already moved variable `{var}` at node {id}"
                                    ),
                                });
                            }
                        }
                        VarState::PartiallyMoved(fields) => {
                            let moved_list: Vec<&str> = fields.iter().map(String::as_str).collect();
                            diagnostics.push(OwnershipDiagnostic {
                                code: ERR_OWN_PARTIAL_MOVE.to_string(),
                                node_id: id,
                                var: var.clone(),
                                message: format!(
                                    "move of partially moved variable `{var}` (moved fields: {}) at node {id}",
                                    moved_list.join(", ")
                                ),
                            });
                        }
                    }
                }
                CfgOp::MoveField(var, field) => {
                    let current = state.get(var).unwrap_or(&VarState::Uninit);
                    match current {
                        VarState::Initialized => {}
                        VarState::Uninit | VarState::MaybeUninit => {
                            diagnostics.push(OwnershipDiagnostic {
                                code: ERR_OWN_UNINIT.to_string(),
                                node_id: id,
                                var: var.clone(),
                                message: format!(
                                    "move of field `{var}.{field}` from uninitialized variable at node {id}"
                                ),
                            });
                        }
                        VarState::Moved => {
                            let loop_carried = !locally_reinitialized.contains(var)
                                && is_loop_induced_move(id, var, Some(field));
                            if loop_carried {
                                diagnostics.push(OwnershipDiagnostic {
                                    code: ERR_OWN_MOVE_IN_LOOP.to_string(),
                                    node_id: id,
                                    var: var.clone(),
                                    message: format!(
                                        "field `{var}.{field}` moved inside loop at node {id} after variable was moved"
                                    ),
                                });
                            } else {
                                diagnostics.push(OwnershipDiagnostic {
                                    code: ERR_OWN_USE_AFTER_MOVE.to_string(),
                                    node_id: id,
                                    var: var.clone(),
                                    message: format!(
                                        "move of field `{var}.{field}` from already moved variable at node {id}"
                                    ),
                                });
                            }
                        }
                        VarState::PartiallyMoved(fields) => {
                            if fields.contains(field) {
                                let loop_carried = !locally_reinitialized.contains(var)
                                    && is_loop_induced_move(id, var, Some(field));
                                if loop_carried {
                                    diagnostics.push(OwnershipDiagnostic {
                                        code: ERR_OWN_MOVE_IN_LOOP.to_string(),
                                        node_id: id,
                                        var: var.clone(),
                                        message: format!(
                                            "field `{var}.{field}` moved inside loop at node {id} without re-initialization"
                                        ),
                                    });
                                } else {
                                    diagnostics.push(OwnershipDiagnostic {
                                        code: ERR_OWN_USE_AFTER_MOVE.to_string(),
                                        node_id: id,
                                        var: var.clone(),
                                        message: format!(
                                            "move of already moved field `{var}.{field}` at node {id}"
                                        ),
                                    });
                                }
                            }
                        }
                    }
                }
            }

            transfer_op(&mut state, op);
        }

        // Walk ops in reverse from `live_out[id]` to locate exact last-use sites.
        let mut live_after = live_out.get(&id).cloned().unwrap_or_default();
        for (idx, op) in node.ops.iter().enumerate().rev() {
            let pre_state = &op_pre_states[idx];
            match op {
                CfgOp::Declare(var) | CfgOp::Init(var) => {
                    live_after.remove(var);
                }
                CfgOp::Read(var)
                | CfgOp::Move(var)
                | CfgOp::BorrowShared(var)
                | CfgOp::BorrowMut(var) => {
                    if !live_after.contains(var)
                        && pre_state.get(var) == Some(&VarState::Initialized)
                    {
                        last_use_move_eligible.insert((id, var.clone()));
                    }
                    live_after.insert(var.clone());
                }
                CfgOp::MoveField(var, _) => {
                    live_after.insert(var.clone());
                }
            }
        }
    }

    DataflowResult {
        passed: diagnostics.is_empty(),
        diagnostics,
        last_use_move_eligible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_branch_uninit_rejection() {
        // x is declared in entry, initialized only in the `then` branch,
        // and read after the branches merge -> must emit E-OWN-UNINIT.
        let nodes = vec![
            CfgNode {
                id: 0,
                ops: vec![CfgOp::Declare("x".to_string())],
                succs: vec![1, 2],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![CfgOp::Init("x".to_string())],
                succs: vec![3],
                is_loop_header: false,
            },
            CfgNode {
                id: 2,
                ops: vec![],
                succs: vec![3],
                is_loop_header: false,
            },
            CfgNode {
                id: 3,
                ops: vec![CfgOp::Read("x".to_string())],
                succs: vec![],
                is_loop_header: false,
            },
        ];

        let result = analyze_cfg_ownership(&nodes, 0);
        assert!(!result.passed);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].code, ERR_OWN_UNINIT);
        assert_eq!(result.diagnostics[0].node_id, 3);
        assert_eq!(result.diagnostics[0].var, "x");
        assert!(
            !result
                .last_use_move_eligible
                .contains(&(3, "x".to_string()))
        );
    }

    #[test]
    fn test_branch_both_initialized_passes() {
        let nodes = vec![
            CfgNode {
                id: 0,
                ops: vec![CfgOp::Declare("x".to_string())],
                succs: vec![1, 2],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![CfgOp::Init("x".to_string())],
                succs: vec![3],
                is_loop_header: false,
            },
            CfgNode {
                id: 2,
                ops: vec![CfgOp::Init("x".to_string())],
                succs: vec![3],
                is_loop_header: false,
            },
            CfgNode {
                id: 3,
                ops: vec![CfgOp::Read("x".to_string())],
                succs: vec![],
                is_loop_header: false,
            },
        ];

        let result = analyze_cfg_ownership(&nodes, 0);
        assert!(result.passed);
        assert!(result.diagnostics.is_empty());
        assert!(
            result
                .last_use_move_eligible
                .contains(&(3, "x".to_string()))
        );
    }

    #[test]
    fn test_move_in_loop_rejection() {
        // x is initialized before the loop and moved inside the loop body
        // without re-initialization before looping back to header.
        let nodes = vec![
            CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("x".to_string()),
                    CfgOp::Init("x".to_string()),
                ],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![],
                succs: vec![2, 3],
                is_loop_header: true,
            },
            CfgNode {
                id: 2,
                ops: vec![CfgOp::Move("x".to_string())],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 3,
                ops: vec![],
                succs: vec![],
                is_loop_header: false,
            },
        ];

        let result = analyze_cfg_ownership(&nodes, 0);
        assert!(!result.passed);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_OWN_MOVE_IN_LOOP && d.node_id == 2 && d.var == "x")
        );
    }

    #[test]
    fn test_move_in_loop_with_reinit_passes() {
        // Moving x in a loop and re-initializing it before the back-edge is valid.
        let nodes = vec![
            CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("x".to_string()),
                    CfgOp::Init("x".to_string()),
                ],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![],
                succs: vec![2, 3],
                is_loop_header: true,
            },
            CfgNode {
                id: 2,
                ops: vec![CfgOp::Move("x".to_string()), CfgOp::Init("x".to_string())],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 3,
                ops: vec![CfgOp::Read("x".to_string())],
                succs: vec![],
                is_loop_header: false,
            },
        ];

        let result = analyze_cfg_ownership(&nodes, 0);
        assert!(result.passed);
        assert!(result.diagnostics.is_empty());
        assert!(
            result
                .last_use_move_eligible
                .contains(&(2, "x".to_string()))
        );
        assert!(
            result
                .last_use_move_eligible
                .contains(&(3, "x".to_string()))
        );
    }

    #[test]
    fn test_partial_move_rejection_and_disjoint_fields() {
        // Moving disjoint fields is allowed, but using the whole struct afterward
        // must be rejected with E-OWN-PARTIAL-MOVE.
        let nodes = vec![
            CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("pair".to_string()),
                    CfgOp::Init("pair".to_string()),
                    CfgOp::MoveField("pair".to_string(), "left".to_string()),
                    CfgOp::MoveField("pair".to_string(), "right".to_string()),
                ],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![CfgOp::Read("pair".to_string())],
                succs: vec![],
                is_loop_header: false,
            },
        ];

        let result = analyze_cfg_ownership(&nodes, 0);
        assert!(!result.passed);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].code, ERR_OWN_PARTIAL_MOVE);
        assert_eq!(result.diagnostics[0].node_id, 1);
        assert_eq!(result.diagnostics[0].var, "pair");
    }

    #[test]
    fn test_use_after_move_across_branch() {
        let nodes = vec![
            CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("buf".to_string()),
                    CfgOp::Init("buf".to_string()),
                ],
                succs: vec![1, 2],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![CfgOp::Move("buf".to_string())],
                succs: vec![3],
                is_loop_header: false,
            },
            CfgNode {
                id: 2,
                ops: vec![CfgOp::BorrowShared("buf".to_string())],
                succs: vec![3],
                is_loop_header: false,
            },
            CfgNode {
                id: 3,
                ops: vec![CfgOp::BorrowMut("buf".to_string())],
                succs: vec![],
                is_loop_header: false,
            },
        ];

        let result = analyze_cfg_ownership(&nodes, 0);
        assert!(!result.passed);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].code, ERR_OWN_USE_AFTER_MOVE);
        assert_eq!(result.diagnostics[0].node_id, 3);
        assert_eq!(result.diagnostics[0].var, "buf");
    }

    #[test]
    fn test_last_use_move_eligibility_linear_branch_and_loop() {
        // Linear chain: a is read in node 0 and node 1 -> only node 1 is last-use eligible.
        let linear = vec![
            CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("a".to_string()),
                    CfgOp::Init("a".to_string()),
                    CfgOp::Read("a".to_string()),
                ],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![CfgOp::Read("a".to_string())],
                succs: vec![],
                is_loop_header: false,
            },
        ];
        let linear_res = analyze_cfg_ownership(&linear, 0);
        assert!(linear_res.passed);
        assert!(
            !linear_res
                .last_use_move_eligible
                .contains(&(0, "a".to_string()))
        );
        assert!(
            linear_res
                .last_use_move_eligible
                .contains(&(1, "a".to_string()))
        );

        // Loop: outer `v` read in loop body is live across back-edge (NOT eligible),
        // while loop-local `tmp` is dead after its read (IS eligible).
        let loop_cfg = vec![
            CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("v".to_string()),
                    CfgOp::Init("v".to_string()),
                ],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 1,
                ops: vec![],
                succs: vec![2, 3],
                is_loop_header: true,
            },
            CfgNode {
                id: 2,
                ops: vec![
                    CfgOp::Read("v".to_string()),
                    CfgOp::Declare("tmp".to_string()),
                    CfgOp::Init("tmp".to_string()),
                    CfgOp::Read("tmp".to_string()),
                ],
                succs: vec![1],
                is_loop_header: false,
            },
            CfgNode {
                id: 3,
                ops: vec![],
                succs: vec![],
                is_loop_header: false,
            },
        ];
        let loop_res = analyze_cfg_ownership(&loop_cfg, 0);
        assert!(loop_res.passed);
        assert!(
            !loop_res
                .last_use_move_eligible
                .contains(&(2, "v".to_string()))
        );
        assert!(
            loop_res
                .last_use_move_eligible
                .contains(&(2, "tmp".to_string()))
        );
    }

    #[test]
    fn test_empty_or_missing_entry() {
        let res = analyze_cfg_ownership(&[], 0);
        assert!(res.passed);
        assert!(res.diagnostics.is_empty());
        assert!(res.last_use_move_eligible.is_empty());
    }
}
