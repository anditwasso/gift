//! Interprocedural Optimization (IPO) over [`UpqModule`]:
//!
//! 1. **Deterministic Call-Graph & Tarjan SCC Analysis** ([`CallGraph`],
//!    [`CallScc`], [`CallGraph::compute_call_sccs`]): builds a deterministic
//!    module call graph over [`UpqModule::functions`] and partitions it into
//!    strongly connected components in bottom-up (reverse topological) order to
//!    detect direct and mutual recursion.
//! 2. **32 KiB L1i Budget Function Inliner** ([`inline_small_callees`]):
//!    inlines small, single-block, pure, non-recursive callees into caller
//!    blocks with exact SSA [`NodeId`] and [`OpCode::Param`] argument remapping
//!    while enforcing the 32 KiB L1 instruction-cache budget (`HIR-07`).
//! 3. **Reachability & Dead Function Elimination (DFE)**
//!    ([`eliminate_dead_functions`]): computes reachability from
//!    [`UpqModule::entry_fn_id`] and public exported signatures to prune
//!    unreachable private functions.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec`/`VecDeque` only, zero randomized hash tables).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::module::UpqModule;
use crate::upq::{
    BlockSpan, CovHook, NodeId, OpCode, OperandEnc, ProofObl, QuantWeight, ResCons, UnwindEdge,
    UpqFunctionArena, UpqNode,
};

/// Default L1 instruction-cache code-size budget in bytes (32 KiB, `HIR-07`).
pub const L1I_BUDGET_BYTES: usize = 32_768;

/// Conservative estimated machine-code footprint per `UpqNode` in bytes.
pub const BYTES_PER_UPQ_NODE: usize = 12;

/// Strongly connected component in the module [`CallGraph`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CallScc {
    /// Sorted `fn_def_id`s belonging to this component.
    pub members: Vec<u64>,
    /// `true` if `members.len() > 1` (mutual recursion) or the single member
    /// has a self-edge (direct recursion).
    pub is_cyclic: bool,
}

/// Deterministic module call graph built from [`UpqModule::functions`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct CallGraph {
    /// All defined `fn_def_id`s in deterministic ascending order.
    pub nodes: BTreeSet<u64>,
    /// Directed caller -> callee edges (for `OpCode::Call` and `OpCode::TailCall`).
    pub edges: BTreeMap<u64, BTreeSet<u64>>,
    /// Deterministic count of call sites per `(caller_id, callee_id)` pair.
    pub call_site_counts: BTreeMap<(u64, u64), usize>,
}

impl CallGraph {
    /// Builds a deterministic [`CallGraph`] from all function arenas in `module`.
    #[must_use]
    pub fn build(module: &UpqModule) -> Self {
        let mut nodes = BTreeSet::new();
        let mut edges: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
        let mut call_site_counts: BTreeMap<(u64, u64), usize> = BTreeMap::new();

        for func in &module.functions {
            let caller_id = func.fn_def_id;
            nodes.insert(caller_id);
            let callees = edges.entry(caller_id).or_default();

            for node in &func.nodes {
                if matches!(node.opcode(), Some(OpCode::Call | OpCode::TailCall)) {
                    let callee_id = u64::from(node.a);
                    callees.insert(callee_id);
                    *call_site_counts.entry((caller_id, callee_id)).or_insert(0) += 1;
                }
            }
        }

        Self {
            nodes,
            edges,
            call_site_counts,
        }
    }

    /// Returns `true` if a direct call edge `caller -> callee` exists.
    #[must_use]
    pub fn has_edge(&self, caller: u64, callee: u64) -> bool {
        self.edges
            .get(&caller)
            .is_some_and(|targets| targets.contains(&callee))
    }

    /// Computes exact strongly connected components using iterative Tarjan's
    /// algorithm in deterministic bottom-up (callees-before-callers) order.
    #[must_use]
    pub fn compute_call_sccs(&self) -> Vec<CallScc> {
        let mut index_counter: usize = 0;
        let mut indices: BTreeMap<u64, usize> = BTreeMap::new();
        let mut lowlink: BTreeMap<u64, usize> = BTreeMap::new();
        let mut on_stack: BTreeSet<u64> = BTreeSet::new();
        let mut tarjan_stack: Vec<u64> = Vec::new();
        let mut sccs: Vec<CallScc> = Vec::new();

        for &start in &self.nodes {
            if indices.contains_key(&start) {
                continue;
            }

            indices.insert(start, index_counter);
            lowlink.insert(start, index_counter);
            index_counter += 1;
            tarjan_stack.push(start);
            on_stack.insert(start);

            let mut dfs_stack: Vec<(u64, Vec<u64>, usize)> =
                vec![(start, self.defined_neighbors(start), 0)];

            while let Some((v, neighbors, next_idx)) = dfs_stack.last_mut() {
                if *next_idx < neighbors.len() {
                    let w = neighbors[*next_idx];
                    *next_idx += 1;

                    if let std::collections::btree_map::Entry::Vacant(e) = indices.entry(w) {
                        e.insert(index_counter);
                        lowlink.insert(w, index_counter);
                        index_counter += 1;
                        tarjan_stack.push(w);
                        on_stack.insert(w);

                        let w_neighbors = self.defined_neighbors(w);
                        dfs_stack.push((w, w_neighbors, 0));
                    } else if on_stack.contains(&w)
                        && let Some(&w_idx) = indices.get(&w)
                        && let Some(lv) = lowlink.get_mut(v)
                        && w_idx < *lv
                    {
                        *lv = w_idx;
                    }
                } else {
                    let Some((finished_v, _, _)) = dfs_stack.pop() else {
                        break;
                    };

                    if let Some((parent, _, _)) = dfs_stack.last()
                        && let Some(&lv) = lowlink.get(&finished_v)
                        && let Some(lp) = lowlink.get_mut(parent)
                        && lv < *lp
                    {
                        *lp = lv;
                    }

                    if lowlink.get(&finished_v) == indices.get(&finished_v) {
                        let mut members = Vec::new();
                        while let Some(w) = tarjan_stack.pop() {
                            on_stack.remove(&w);
                            members.push(w);
                            if w == finished_v {
                                break;
                            }
                        }
                        members.sort_unstable();
                        let is_cyclic = members.len() > 1
                            || (members.len() == 1 && self.has_edge(members[0], members[0]));
                        sccs.push(CallScc { members, is_cyclic });
                    }
                }
            }
        }

        sccs
    }

    /// Returns the set of all `fn_def_id`s participating in direct or mutual recursion.
    #[must_use]
    pub fn recursive_functions(&self) -> BTreeSet<u64> {
        let mut recursive = BTreeSet::new();
        for scc in self.compute_call_sccs() {
            if scc.is_cyclic {
                recursive.extend(scc.members);
            }
        }
        recursive
    }

    /// Computes all defined `fn_def_id`s reachable from `roots` via deterministic BFS.
    #[must_use]
    pub fn reachable_from(&self, roots: &BTreeSet<u64>) -> BTreeSet<u64> {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();

        for &root in roots {
            if self.nodes.contains(&root) && visited.insert(root) {
                queue.push_back(root);
            }
        }

        while let Some(cur) = queue.pop_front() {
            if let Some(callees) = self.edges.get(&cur) {
                for &callee in callees {
                    if self.nodes.contains(&callee) && visited.insert(callee) {
                        queue.push_back(callee);
                    }
                }
            }
        }

        visited
    }

    fn defined_neighbors(&self, fn_def_id: u64) -> Vec<u64> {
        self.edges
            .get(&fn_def_id)
            .map(|targets| {
                targets
                    .iter()
                    .copied()
                    .filter(|callee| self.nodes.contains(callee))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Configuration for [`inline_small_callees`].
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct IpoConfig {
    /// Maximum node count for a single-block callee to be eligible for inlining.
    pub max_callee_nodes: usize,
    /// Maximum cumulative estimated code bytes across all module functions (`HIR-07`).
    pub l1i_budget_bytes: usize,
    /// Whether to run Dead Function Elimination after inlining.
    pub eliminate_dead_fns: bool,
}

impl Default for IpoConfig {
    fn default() -> Self {
        Self {
            max_callee_nodes: 16,
            l1i_budget_bytes: L1I_BUDGET_BYTES,
            eliminate_dead_fns: true,
        }
    }
}

/// Summary metrics returned by [`inline_small_callees`].
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub struct IpoStats {
    /// Number of call sites successfully inlined.
    pub inlined_calls: usize,
    /// Number of call sites skipped because the callee lies in a cyclic SCC.
    pub skipped_recursive_calls: usize,
    /// Number of call sites skipped because inlining would exceed `l1i_budget_bytes`.
    pub skipped_budget_calls: usize,
    /// Number of unreachable private functions removed by Dead Function Elimination.
    pub dead_fns_removed: usize,
    /// Final estimated module code footprint in bytes (`total_nodes * BYTES_PER_UPQ_NODE`).
    pub final_estimated_bytes: usize,
}

/// Estimates total module code footprint in bytes using [`BYTES_PER_UPQ_NODE`].
#[must_use]
pub fn estimate_module_code_bytes(module: &UpqModule) -> usize {
    module
        .functions
        .iter()
        .map(|f| f.nodes.len().saturating_mul(BYTES_PER_UPQ_NODE))
        .fold(0usize, usize::saturating_add)
}

/// Runs Tarjan SCC cycle detection, L1i-budget-capped single-block function
/// inlining, and optional Dead Function Elimination on `module`.
pub fn inline_small_callees(module: &mut UpqModule, cfg: IpoConfig) -> IpoStats {
    let mut stats = IpoStats::default();
    if module.functions.is_empty() {
        return stats;
    }

    let call_graph = CallGraph::build(module);
    let sccs = call_graph.compute_call_sccs();

    let mut recursive_fns = BTreeSet::new();
    let mut bottom_up_order = Vec::with_capacity(module.functions.len());
    for scc in &sccs {
        if scc.is_cyclic {
            recursive_fns.extend(scc.members.iter().copied());
        }
        bottom_up_order.extend(scc.members.iter().copied());
    }

    let mut current_bytes = estimate_module_code_bytes(module);

    // Map `fn_def_id -> index in module.functions` for O(log N) lookup.
    let mut id_to_pos: BTreeMap<u64, usize> = BTreeMap::new();
    for (idx, func) in module.functions.iter().enumerate() {
        id_to_pos.insert(func.fn_def_id, idx);
    }

    // Process callers in bottom-up SCC order so leaf helpers are inlined first.
    for caller_id in bottom_up_order {
        let Some(&caller_pos) = id_to_pos.get(&caller_id) else {
            continue;
        };

        // Snapshot eligible single-block callees referenced by this caller.
        let mut callee_snapshots: BTreeMap<u64, UpqFunctionArena> = BTreeMap::new();
        {
            let caller = &module.functions[caller_pos];
            for node in &caller.nodes {
                if node.opcode() == Some(OpCode::Call) {
                    let callee_id = u64::from(node.a);
                    if callee_id == caller_id
                        || recursive_fns.contains(&callee_id)
                        || callee_snapshots.contains_key(&callee_id)
                    {
                        continue;
                    }
                    if let Some(&callee_pos) = id_to_pos.get(&callee_id) {
                        let callee = &module.functions[callee_pos];
                        if is_inlineable_callee(callee, cfg.max_callee_nodes) {
                            callee_snapshots.insert(callee_id, callee.clone());
                        }
                    }
                }
            }
        }

        let caller_ref = &module.functions[caller_pos];
        let outcome = inline_into_caller(
            caller_ref,
            &callee_snapshots,
            &recursive_fns,
            cfg.l1i_budget_bytes,
            &mut current_bytes,
            &mut stats,
        );

        if let Some(rebuilt) = outcome {
            module.functions[caller_pos] = rebuilt;
        }
    }

    if cfg.eliminate_dead_fns {
        let empty_extra = BTreeSet::new();
        stats.dead_fns_removed = eliminate_dead_functions(module, &empty_extra);
    }

    stats.final_estimated_bytes = estimate_module_code_bytes(module);
    stats
}

/// Removes functions unreachable from [`UpqModule::entry_fn_id`], public
/// exported signatures, and `extra_roots`.
///
/// If no roots are present at all, no functions are removed (fail-closed).
pub fn eliminate_dead_functions(module: &mut UpqModule, extra_roots: &BTreeSet<u64>) -> usize {
    let mut roots: BTreeSet<u64> = extra_roots.clone();
    if let Some(entry_id) = module.entry_fn_id {
        roots.insert(entry_id);
    }
    for sig in &module.fn_sigs {
        if is_public_exported_name(&sig.name) {
            roots.insert(sig.fn_def_id);
        }
    }

    if roots.is_empty() {
        return 0;
    }

    let cg = CallGraph::build(module);
    let reachable = cg.reachable_from(&roots);

    let mut removed_ids = BTreeSet::new();
    for func in &module.functions {
        if !reachable.contains(&func.fn_def_id) {
            removed_ids.insert(func.fn_def_id);
        }
    }

    if removed_ids.is_empty() {
        return 0;
    }

    module
        .functions
        .retain(|f| !removed_ids.contains(&f.fn_def_id));
    module
        .fn_sigs
        .retain(|s| !removed_ids.contains(&s.fn_def_id));

    removed_ids.len()
}

fn is_public_exported_name(name: &str) -> bool {
    name.starts_with("pub_") || name.starts_with("export_") || name.starts_with("__gift_")
}

/// Checks whether `callee` is a single-block, pure, small function safe for inlining.
fn is_inlineable_callee(callee: &UpqFunctionArena, max_callee_nodes: usize) -> bool {
    if callee.nodes.is_empty() || callee.nodes.len() > max_callee_nodes {
        return false;
    }
    if !callee.validate() || !callee.unwind_edges.is_empty() {
        return false;
    }
    if callee.block_spans.len() != 1 {
        return false;
    }

    let blk = callee.block_spans[0];
    if blk.node_start != 0 || blk.node_len as usize != callee.nodes.len() {
        return false;
    }

    let last_idx = callee.nodes.len() - 1;
    let mut saw_return = false;

    for (idx, node) in callee.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else {
            return false;
        };
        if matches!(
            op,
            OpCode::Branch
                | OpCode::Jump
                | OpCode::Switch
                | OpCode::Phi
                | OpCode::TailCall
                | OpCode::CallIndirect
                | OpCode::Trap
                | OpCode::Unreachable
                | OpCode::EffPerform
                | OpCode::EffHandle
                | OpCode::EffResume
                | OpCode::EffAbort
        ) {
            return false;
        }
        if op == OpCode::Return {
            if idx != last_idx || saw_return {
                return false;
            }
            saw_return = true;
            continue;
        }
        if !op.is_pure() {
            return false;
        }
    }

    saw_return
}

/// Counts body nodes that will actually be cloned from `callee` (excluding `Param` and `Return`).
fn count_clonable_body_nodes(callee: &UpqFunctionArena) -> usize {
    callee
        .nodes
        .iter()
        .filter(|n| !matches!(n.opcode(), Some(OpCode::Param | OpCode::Return)))
        .count()
}

/// Extracts caller argument [`NodeId`]s for a `Call` node given the callee's required param count.
fn extract_call_args(
    caller: &UpqFunctionArena,
    call_node: &UpqNode,
    callee: &UpqFunctionArena,
) -> Option<Vec<NodeId>> {
    let mut max_param_idx: Option<usize> = None;
    for node in &callee.nodes {
        if node.opcode() == Some(OpCode::Param) {
            let idx = node.a as usize;
            max_param_idx = Some(match max_param_idx {
                Some(prev) => prev.max(idx),
                None => idx,
            });
        }
    }

    let needed = match max_param_idx {
        Some(m) => m.checked_add(1)?,
        None => 0,
    };

    if needed == 0 {
        return Some(Vec::new());
    }

    match call_node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            let slice = caller.ext_slice(call_node.b, call_node.c)?;
            if slice.len() < needed {
                return None;
            }
            let mut args = Vec::with_capacity(needed);
            for &raw in &slice[..needed] {
                if raw == NodeId::NONE.raw() || (raw as usize) >= caller.nodes.len() {
                    return None;
                }
                args.push(NodeId(raw));
            }
            Some(args)
        }
        OperandEnc::Inline3 => {
            if needed > 2 {
                return None;
            }
            let mut args = Vec::with_capacity(needed);
            let raw0 = call_node.b;
            if raw0 == NodeId::NONE.raw() || (raw0 as usize) >= caller.nodes.len() {
                return None;
            }
            args.push(NodeId(raw0));
            if needed == 2 {
                let raw1 = call_node.c;
                if raw1 == NodeId::NONE.raw() || (raw1 as usize) >= caller.nodes.len() {
                    return None;
                }
                args.push(NodeId(raw1));
            }
            Some(args)
        }
        OperandEnc::Imm64 | OperandEnc::VecDesc => None,
    }
}

/// Rebuilds `caller` by inlining eligible `Call` sites within `l1i_budget_bytes`.
/// Returns `Some(new_arena)` if at least one call site was inlined, or `None` if unchanged.
fn inline_into_caller(
    caller: &UpqFunctionArena,
    callees: &BTreeMap<u64, UpqFunctionArena>,
    recursive_fns: &BTreeSet<u64>,
    l1i_budget_bytes: usize,
    current_bytes: &mut usize,
    stats: &mut IpoStats,
) -> Option<UpqFunctionArena> {
    if caller.nodes.is_empty() || caller.block_spans.is_empty() {
        return None;
    }

    // Quick scan: count skipped recursive calls and check if any eligible call exists.
    let mut has_candidate = false;
    for node in &caller.nodes {
        if node.opcode() == Some(OpCode::Call) {
            let callee_id = u64::from(node.a);
            if recursive_fns.contains(&callee_id) {
                stats.skipped_recursive_calls += 1;
            } else if callees.contains_key(&callee_id) {
                has_candidate = true;
            }
        }
    }

    if !has_candidate {
        return None;
    }

    let mut new_arena =
        UpqFunctionArena::new(caller.fn_def_id, caller.spine_epoch.saturating_add(1));
    let mut old_to_new: Vec<NodeId> = vec![NodeId::NONE; caller.nodes.len()];
    let mut needs_caller_remap: Vec<bool> = Vec::with_capacity(caller.nodes.len());
    let mut inlined_old_nodes: BTreeSet<u32> = BTreeSet::new();
    let mut local_inlined_count: usize = 0;

    for blk in &caller.block_spans {
        let new_node_start =
            u32::try_from(new_arena.nodes.len()).expect("inlined arena node_start overflow");
        let start = blk.node_start as usize;
        let end = start.saturating_add(blk.node_len as usize);

        for old_idx in start..end {
            let old_node = caller.nodes[old_idx];
            let old_ty = caller.types[old_idx];
            let old_span = caller.debug_spans[old_idx];

            if old_node.opcode() == Some(OpCode::Call)
                && let Some(callee) = callees.get(&u64::from(old_node.a))
                && let Some(old_args) = extract_call_args(caller, &old_node, callee)
            {
                // Verify all call arguments have already been emitted in dominating blocks.
                let mut resolved_args = Vec::with_capacity(old_args.len());
                let mut all_resolved = true;
                for arg in old_args {
                    let mapped = old_to_new[arg.index()];
                    if mapped.is_none() {
                        all_resolved = false;
                        break;
                    }
                    resolved_args.push(mapped);
                }

                if all_resolved {
                    let body_nodes = count_clonable_body_nodes(callee);
                    let added_nodes = body_nodes.saturating_sub(1);
                    let added_bytes = added_nodes.saturating_mul(BYTES_PER_UPQ_NODE);
                    let projected_bytes = current_bytes.saturating_add(added_bytes);

                    if projected_bytes > l1i_budget_bytes {
                        stats.skipped_budget_calls += 1;
                    } else if let Some(ret_new_id) = clone_callee_body(
                        &mut new_arena,
                        &mut needs_caller_remap,
                        callee,
                        &resolved_args,
                    ) {
                        old_to_new[old_idx] = ret_new_id;
                        if let Ok(raw_old) = u32::try_from(old_idx) {
                            inlined_old_nodes.insert(raw_old);
                        }
                        if body_nodes >= 1 {
                            *current_bytes = projected_bytes;
                        } else {
                            *current_bytes = current_bytes.saturating_sub(BYTES_PER_UPQ_NODE);
                        }
                        local_inlined_count += 1;
                        stats.inlined_calls += 1;
                        continue;
                    }
                }
            }

            // Emit non-inlined caller node (copying any ExtSlice operands into `new_arena`).
            let copied = copy_node_with_ext(&mut new_arena, caller, old_node);
            let new_id = new_arena.push_node(copied, old_ty, old_span);
            old_to_new[old_idx] = new_id;
            needs_caller_remap.push(true);
        }

        let new_node_len = u32::try_from(new_arena.nodes.len() - new_node_start as usize)
            .expect("inlined arena block node_len overflow");

        let (pred_start, pred_len) = if blk.pred_len > 0
            && let Some(preds) = caller.ext_slice(blk.pred_start, blk.pred_len)
        {
            new_arena.push_ext_operands(preds)
        } else {
            (0, 0)
        };

        let (succ_start, succ_len) = if blk.succ_len > 0
            && let Some(succs) = caller.ext_slice(blk.succ_start, blk.succ_len)
        {
            new_arena.push_ext_operands(succs)
        } else {
            (0, 0)
        };

        new_arena.push_block(BlockSpan {
            node_start: new_node_start,
            node_len: new_node_len,
            pred_start,
            pred_len,
            succ_start,
            succ_len,
            idom: blk.idom,
            loop_depth_and_flags: blk.loop_depth_and_flags,
        });
    }

    if local_inlined_count == 0 {
        return None;
    }

    // Post-pass: remap all caller-originated node operands using `old_to_new`.
    remap_arena_operands(&mut new_arena, &old_to_new, &needs_caller_remap);

    // Remap sparse side tables from `caller`.
    remap_sparse_tables(&mut new_arena, caller, &old_to_new, &inlined_old_nodes);

    Some(new_arena)
}

/// Clones a single-block `callee` into `dst`, remapping `Param`s to `arg_new_ids`
/// and returning the new [`NodeId`] of the callee's `Return` value.
fn clone_callee_body(
    dst: &mut UpqFunctionArena,
    needs_caller_remap: &mut Vec<bool>,
    callee: &UpqFunctionArena,
    arg_new_ids: &[NodeId],
) -> Option<NodeId> {
    let mut callee_map: Vec<NodeId> = vec![NodeId::NONE; callee.nodes.len()];
    let mut ret_val_new = NodeId::NONE;

    for (ci, &cnode) in callee.nodes.iter().enumerate() {
        let op = cnode.opcode()?;
        match op {
            OpCode::Param => {
                let arg = *arg_new_ids.get(cnode.a as usize)?;
                callee_map[ci] = arg;
            }
            OpCode::Return => {
                let raw_ret = cnode.a;
                if raw_ret == NodeId::NONE.raw() {
                    ret_val_new = NodeId::NONE;
                } else {
                    let mapped = *callee_map.get(raw_ret as usize)?;
                    ret_val_new = mapped;
                }
            }
            _ => {
                let mut cloned = copy_node_with_ext(dst, callee, cnode);
                remap_single_node_operands(&mut cloned, &mut dst.ext_operands, &callee_map);
                let new_id = dst.push_node(cloned, callee.types[ci], callee.debug_spans[ci]);
                callee_map[ci] = new_id;
                needs_caller_remap.push(false);
            }
        }
    }

    Some(ret_val_new)
}

/// Copies `node` from `src` and duplicates any `OperandEnc::ExtSlice` payload into `dst.ext_operands`.
fn copy_node_with_ext(
    dst: &mut UpqFunctionArena,
    src: &UpqFunctionArena,
    mut node: UpqNode,
) -> UpqNode {
    if node.meta_decoded().operand_enc() != OperandEnc::ExtSlice {
        return node;
    }
    let Some(op) = node.opcode() else {
        return node;
    };
    match op {
        OpCode::Call
        | OpCode::TailCall
        | OpCode::CallIndirect
        | OpCode::EffPerform
        | OpCode::EffHandle => {
            if node.c > 0
                && let Some(slice) = src.ext_slice(node.b, node.c)
            {
                let (off, len) = dst.push_ext_operands(slice);
                node.b = off;
                node.c = len;
            }
        }
        OpCode::Phi
        | OpCode::TupleNew
        | OpCode::StructNew
        | OpCode::ArrayNew
        | OpCode::ClosureNew
        | OpCode::EnumNew => {
            if node.b > 0
                && let Some(slice) = src.ext_slice(node.a, node.b)
            {
                let (off, len) = dst.push_ext_operands(slice);
                node.a = off;
                node.b = len;
            }
        }
        _ => {}
    }
    node
}

fn remap_raw(raw: u32, map: &[NodeId]) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    match map.get(raw as usize).copied() {
        Some(mapped) if mapped.is_some() => mapped.raw(),
        _ => raw,
    }
}

/// Remaps all SSA node operands of a single `UpqNode` (and its `ExtSlice` in `ext_operands`).
fn remap_single_node_operands(node: &mut UpqNode, ext_operands: &mut [u32], map: &[NodeId]) {
    let Some(op) = node.opcode() else {
        return;
    };
    let enc = node.meta_decoded().operand_enc();

    match op {
        OpCode::Nop
        | OpCode::Param
        | OpCode::Jump
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::ConstInt
        | OpCode::ConstFloat
        | OpCode::ConstBool
        | OpCode::ConstSym
        | OpCode::ConstUnit
        | OpCode::ZeroInit
        | OpCode::StackSlot
        | OpCode::Fence
        | OpCode::EvidenceGet
        | OpCode::EvidencePop
        | OpCode::EpochBarrier
        | OpCode::CostTick
        | OpCode::PotentialShift => {}

        OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt
        | OpCode::INeg
        | OpCode::FNeg
        | OpCode::BitNot
        | OpCode::Load
        | OpCode::FieldAddr
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::EndLoan
        | OpCode::Alloc
        | OpCode::Dup
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::CowCheck
        | OpCode::TupleProj
        | OpCode::StructProj
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::EffResume
        | OpCode::EffAbort
        | OpCode::ClosureEnv
        | OpCode::Assert
        | OpCode::Assume
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CtDeclassify
        | OpCode::ZoneBridge
        | OpCode::VecSplat
        | OpCode::VecLoad
        | OpCode::VecReduce => {
            node.a = remap_raw(node.a, map);
        }

        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::FAdd
        | OpCode::FSub
        | OpCode::FMul
        | OpCode::FDiv
        | OpCode::FRem
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrU
        | OpCode::ShrS
        | OpCode::ICmp
        | OpCode::FCmp
        | OpCode::Store
        | OpCode::IndexAddr
        | OpCode::SliceNew
        | OpCode::SliceGet
        | OpCode::EvidencePush
        | OpCode::VecStore
        | OpCode::VecBinOp
        | OpCode::VecShuffle => {
            node.a = remap_raw(node.a, map);
            node.b = remap_raw(node.b, map);
        }

        OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            node.a = remap_raw(node.a, map);
            node.b = remap_raw(node.b, map);
            node.c = remap_raw(node.c, map);
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
            if enc == OperandEnc::ExtSlice {
                remap_ext_all(ext_operands, node.b, node.c, map);
            } else {
                node.b = remap_raw(node.b, map);
                node.c = remap_raw(node.c, map);
            }
        }

        OpCode::CallIndirect => {
            node.a = remap_raw(node.a, map);
            if enc == OperandEnc::ExtSlice {
                remap_ext_all(ext_operands, node.b, node.c, map);
            } else {
                node.b = remap_raw(node.b, map);
                node.c = remap_raw(node.c, map);
            }
        }

        OpCode::Phi => {
            if enc == OperandEnc::ExtSlice {
                remap_ext_phi_pairs(ext_operands, node.a, node.b, map);
            } else {
                node.a = remap_raw(node.a, map);
                node.b = remap_raw(node.b, map);
                node.c = remap_raw(node.c, map);
            }
        }

        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                remap_ext_all(ext_operands, node.a, node.b, map);
            } else {
                node.a = remap_raw(node.a, map);
                node.b = remap_raw(node.b, map);
                node.c = remap_raw(node.c, map);
            }
        }

        OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                remap_ext_all(ext_operands, node.a, node.b, map);
            } else {
                node.b = remap_raw(node.b, map);
            }
        }
    }
}

fn remap_ext_all(ext_operands: &mut [u32], offset: u32, len: u32, map: &[NodeId]) {
    let start = offset as usize;
    if let Some(end) = start.checked_add(len as usize)
        && let Some(slice) = ext_operands.get_mut(start..end)
    {
        for slot in slice {
            *slot = remap_raw(*slot, map);
        }
    }
}

fn remap_ext_phi_pairs(ext_operands: &mut [u32], offset: u32, len: u32, map: &[NodeId]) {
    let start = offset as usize;
    if let Some(end) = start.checked_add(len as usize)
        && let Some(slice) = ext_operands.get_mut(start..end)
    {
        for pair in slice.as_chunks_mut::<2>().0 {
            pair[1] = remap_raw(pair[1], map);
        }
    }
}

fn remap_arena_operands(
    arena: &mut UpqFunctionArena,
    old_to_new: &[NodeId],
    needs_caller_remap: &[bool],
) {
    for (idx, &should_remap) in needs_caller_remap.iter().enumerate() {
        if !should_remap {
            continue;
        }
        let mut node = arena.nodes[idx];
        remap_single_node_operands(&mut node, &mut arena.ext_operands, old_to_new);
        arena.nodes[idx] = node;
    }
}

fn remap_sparse_tables(
    dst: &mut UpqFunctionArena,
    src: &UpqFunctionArena,
    old_to_new: &[NodeId],
    inlined_old_nodes: &BTreeSet<u32>,
) {
    for &w in &src.quant_weights {
        if !inlined_old_nodes.contains(&w.node.raw())
            && let Some(&mapped) = old_to_new.get(w.node.index())
            && mapped.is_some()
        {
            dst.quant_weights.push(QuantWeight { node: mapped, ..w });
        }
    }
    for &rc in &src.res_cons {
        if !inlined_old_nodes.contains(&rc.node.raw())
            && let Some(&mapped) = old_to_new.get(rc.node.index())
            && mapped.is_some()
        {
            dst.res_cons.push(ResCons { node: mapped, ..rc });
        }
    }
    for &obl in &src.proof_obls {
        if !inlined_old_nodes.contains(&obl.node.raw())
            && let Some(&mapped) = old_to_new.get(obl.node.index())
            && mapped.is_some()
        {
            dst.proof_obls.push(ProofObl { node: mapped, ..obl });
        }
    }
    for &edge in &src.unwind_edges {
        if !inlined_old_nodes.contains(&edge.node.raw())
            && let Some(&mapped) = old_to_new.get(edge.node.index())
            && mapped.is_some()
        {
            let mapped_handler = if edge.handler_node.is_none() {
                NodeId::NONE
            } else {
                old_to_new
                    .get(edge.handler_node.index())
                    .copied()
                    .unwrap_or(NodeId::NONE)
            };
            dst.unwind_edges.push(UnwindEdge {
                node: mapped,
                handler_node: mapped_handler,
                ..edge
            });
        }
    }
    for &hook in &src.cov_hooks {
        if !inlined_old_nodes.contains(&hook.node.raw())
            && let Some(&mapped) = old_to_new.get(hook.node.index())
            && mapped.is_some()
        {
            dst.cov_hooks.push(CovHook { node: mapped, ..hook });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeFlags, NodeMeta, TypeId, UnwindTier, ZoneTag};

    fn make_sig(fn_def_id: u64, name: &str, param_count: u32, ret_type: TypeId) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count,
            param_types: vec![TY_I64; param_count as usize],
            ret_type,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: false,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
    }

    fn param_node(idx: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Param,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            0,
            0,
        )
    }

    fn pure_binop(op: OpCode, a: NodeId, b: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            a.raw(),
            b.raw(),
            0,
        )
    }

    fn call_inline(callee_id: u32, arg0: NodeId, arg1: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Call,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY,
            callee_id,
            arg0.raw(),
            arg1.raw(),
        )
    }

    fn call_ext(callee_id: u32, offset: u32, len: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Call,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::ExtSlice,
            ),
            NodeFlags::EMPTY,
            callee_id,
            offset,
            len,
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
        )
    }

    fn build_add_pair(fn_def_id: u64) -> UpqFunctionArena {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let p0 = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = b.emit(param_node(1), TY_I64, DebugSpan::DUMMY);
        let sum = b.emit(pure_binop(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        let _ret = b.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);
        b.finish(fn_def_id, 0)
    }

    fn count_calls(arena: &UpqFunctionArena) -> usize {
        arena
            .nodes
            .iter()
            .filter(|n| n.opcode() == Some(OpCode::Call))
            .count()
    }

    #[test]
    fn inlines_small_add_pair_and_drops_call_count() {
        let mut module = UpqModule::new("ipo_add_pair");
        module.intern_default_types();
        module.entry_fn_id = Some(1);

        // Callee: add_pair(a, b) = a + b
        module.fn_sigs.push(make_sig(2, "add_pair", 2, TY_I64));
        module.functions.push(build_add_pair(2));

        // Callee: sum_triple(a, b, c) = (a + b) + c (tests ExtSlice argument remapping)
        let sum_triple = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let p0 = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            let p1 = b.emit(param_node(1), TY_I64, DebugSpan::DUMMY);
            let p2 = b.emit(param_node(2), TY_I64, DebugSpan::DUMMY);
            let s01 = b.emit(pure_binop(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
            let s012 = b.emit(pure_binop(OpCode::IAdd, s01, p2), TY_I64, DebugSpan::DUMMY);
            let _ret = b.emit(ret_node(s012), TY_UNIT, DebugSpan::DUMMY);
            b.finish(3, 0)
        };
        module.fn_sigs.push(make_sig(3, "sum_triple", 3, TY_I64));
        module.functions.push(sum_triple);

        // Caller: main() -> add_pair(10, 32) + sum_triple(1, 2, 3)
        let caller = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let c10 = b.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
            let c32 = b.emit(const_i64(32), TY_I64, DebugSpan::DUMMY);
            let call_pair = b.emit(call_inline(2, c10, c32), TY_I64, DebugSpan::DUMMY);

            let c1 = b.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
            let c2 = b.emit(const_i64(2), TY_I64, DebugSpan::DUMMY);
            let c3 = b.emit(const_i64(3), TY_I64, DebugSpan::DUMMY);
            let (off, len) = b.push_ext_operands(&[c1.raw(), c2.raw(), c3.raw()]);
            let call_triple = b.emit(call_ext(3, off, len), TY_I64, DebugSpan::DUMMY);

            let total = b.emit(
                pure_binop(OpCode::IAdd, call_pair, call_triple),
                TY_I64,
                DebugSpan::DUMMY,
            );
            let _ret = b.emit(ret_node(total), TY_UNIT, DebugSpan::DUMMY);
            b.finish(1, 0)
        };
        module.fn_sigs.push(make_sig(1, "main", 0, TY_I64));
        module.functions.push(caller);

        assert_eq!(count_calls(module.find_fn_by_id(1).expect("main")), 2);

        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 16,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: false,
            },
        );

        assert_eq!(stats.inlined_calls, 2);
        assert_eq!(stats.skipped_recursive_calls, 0);
        assert_eq!(stats.skipped_budget_calls, 0);

        let main_fn = module.find_fn_by_id(1).expect("main preserved");
        assert!(main_fn.validate());
        assert_eq!(count_calls(main_fn), 0);

        // Verify the final Return points to the outer IAdd, whose operands are the two inlined results.
        let ret = main_fn.nodes.last().expect("return node");
        assert_eq!(ret.opcode(), Some(OpCode::Return));
        let total_node = main_fn.nodes[ret.a as usize];
        assert_eq!(total_node.opcode(), Some(OpCode::IAdd));

        let lhs_inlined = main_fn.nodes[total_node.a as usize];
        let rhs_inlined = main_fn.nodes[total_node.b as usize];
        assert_eq!(lhs_inlined.opcode(), Some(OpCode::IAdd));
        assert_eq!(rhs_inlined.opcode(), Some(OpCode::IAdd));
        // `add_pair(10, 32)` remapped directly to `c10` (0) and `c32` (1).
        assert_eq!(lhs_inlined.a, 0);
        assert_eq!(lhs_inlined.b, 1);
    }

    #[test]
    fn recursive_fib_and_mutual_recursion_detected_in_cyclic_scc_and_not_inlined() {
        let mut module = UpqModule::new("ipo_recursive");
        module.intern_default_types();
        module.entry_fn_id = Some(1);

        // Direct self-recursive `fib(n)` (fn_def_id = 10)
        let fib = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let n = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            let c1 = b.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
            let n_minus_1 = b.emit(pure_binop(OpCode::ISub, n, c1), TY_I64, DebugSpan::DUMMY);
            let rec = b.emit(
                call_inline(10, n_minus_1, NodeId::NONE),
                TY_I64,
                DebugSpan::DUMMY,
            );
            let _ret = b.emit(ret_node(rec), TY_UNIT, DebugSpan::DUMMY);
            b.finish(10, 0)
        };
        module.fn_sigs.push(make_sig(10, "fib", 1, TY_I64));
        module.functions.push(fib);

        // Mutually recursive pair: `is_even` (20) <-> `is_odd` (21)
        let is_even = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let n = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            let res = b.emit(call_inline(21, n, NodeId::NONE), TY_I64, DebugSpan::DUMMY);
            let _ret = b.emit(ret_node(res), TY_UNIT, DebugSpan::DUMMY);
            b.finish(20, 0)
        };
        let is_odd = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let n = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            let res = b.emit(call_inline(20, n, NodeId::NONE), TY_I64, DebugSpan::DUMMY);
            let _ret = b.emit(ret_node(res), TY_UNIT, DebugSpan::DUMMY);
            b.finish(21, 0)
        };
        module.fn_sigs.push(make_sig(20, "is_even", 1, TY_I64));
        module.functions.push(is_even);
        module.fn_sigs.push(make_sig(21, "is_odd", 1, TY_I64));
        module.functions.push(is_odd);

        // Caller `main` (1) calls `fib(5)` and `is_even(4)`
        let main_fn = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let c5 = b.emit(const_i64(5), TY_I64, DebugSpan::DUMMY);
            let r1 = b.emit(call_inline(10, c5, NodeId::NONE), TY_I64, DebugSpan::DUMMY);
            let c4 = b.emit(const_i64(4), TY_I64, DebugSpan::DUMMY);
            let r2 = b.emit(call_inline(20, c4, NodeId::NONE), TY_I64, DebugSpan::DUMMY);
            let sum = b.emit(pure_binop(OpCode::IAdd, r1, r2), TY_I64, DebugSpan::DUMMY);
            let _ret = b.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);
            b.finish(1, 0)
        };
        module.fn_sigs.push(make_sig(1, "main", 0, TY_I64));
        module.functions.push(main_fn);

        let cg = CallGraph::build(&module);
        let sccs = cg.compute_call_sccs();
        assert!(sccs.iter().any(|s| s.is_cyclic && s.members == [10]));
        assert!(sccs.iter().any(|s| s.is_cyclic && s.members == [20, 21]));
        assert!(sccs.iter().any(|s| !s.is_cyclic && s.members == [1]));

        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 16,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: true,
            },
        );

        assert_eq!(stats.inlined_calls, 0);
        assert_eq!(stats.skipped_recursive_calls, 5);
        assert_eq!(stats.dead_fns_removed, 0);
        assert_eq!(count_calls(module.find_fn_by_id(1).expect("main")), 2);
        assert_eq!(count_calls(module.find_fn_by_id(10).expect("fib")), 1);
    }

    #[test]
    fn l1i_32kib_budget_cap_stops_inlining_cleanly() {
        let mut module = UpqModule::new("ipo_l1i_budget");
        module.intern_default_types();
        module.entry_fn_id = Some(1);

        // Helper `mix10(x)` with 10 pure body ops -> net growth per inline = (10 - 1) * 12 = 108 B.
        let mix10 = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let mut acc = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            for _ in 0..10 {
                acc = b.emit(pure_binop(OpCode::IAdd, acc, acc), TY_I64, DebugSpan::DUMMY);
            }
            let _ret = b.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);
            b.finish(2, 0)
        };
        module.fn_sigs.push(make_sig(2, "mix10", 1, TY_I64));
        module.functions.push(mix10);

        // Caller with 400 sequential calls to `mix10`:
        // Initial bytes = (402 + 12) * 12 = 4,968 B.
        // Inlining all 400 calls would add 400 * 108 = 43,200 B (> 32,768 B L1i budget).
        let caller = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let mut cur = b.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
            for _ in 0..400 {
                cur = b.emit(call_inline(2, cur, NodeId::NONE), TY_I64, DebugSpan::DUMMY);
            }
            let _ret = b.emit(ret_node(cur), TY_UNIT, DebugSpan::DUMMY);
            b.finish(1, 0)
        };
        module.fn_sigs.push(make_sig(1, "main", 0, TY_I64));
        module.functions.push(caller);

        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 16,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: false,
            },
        );

        assert!(stats.inlined_calls > 0);
        assert!(stats.skipped_budget_calls > 0);
        assert_eq!(stats.inlined_calls + stats.skipped_budget_calls, 400);
        assert!(stats.final_estimated_bytes <= L1I_BUDGET_BYTES);

        let main_fn = module.find_fn_by_id(1).expect("main");
        assert!(main_fn.validate());
        assert_eq!(count_calls(main_fn), stats.skipped_budget_calls);
    }

    #[test]
    fn dfe_removes_unreachable_private_helpers_and_keeps_exported_roots() {
        let mut module = UpqModule::new("ipo_dfe");
        module.intern_default_types();
        module.entry_fn_id = Some(1);

        // 2: small `add_pair` (inlined into `main`, then pruned by DFE as unreachable).
        module.fn_sigs.push(make_sig(2, "add_pair", 2, TY_I64));
        module.functions.push(build_add_pair(2));

        // 3: larger helper `live_big_helper` (> max_callee_nodes, stays called by `main`).
        let live_big = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let mut acc = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            for _ in 0..10 {
                acc = b.emit(pure_binop(OpCode::IAdd, acc, acc), TY_I64, DebugSpan::DUMMY);
            }
            let _ret = b.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);
            b.finish(3, 0)
        };
        module
            .fn_sigs
            .push(make_sig(3, "live_big_helper", 1, TY_I64));
        module.functions.push(live_big);

        // 4 & 5: unreachable private helper chain `dead_a -> dead_b`.
        let dead_b = build_add_pair(5);
        let dead_a = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let p0 = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            let res = b.emit(call_inline(5, p0, p0), TY_I64, DebugSpan::DUMMY);
            let _ret = b.emit(ret_node(res), TY_UNIT, DebugSpan::DUMMY);
            b.finish(4, 0)
        };
        module.fn_sigs.push(make_sig(4, "dead_private_a", 1, TY_I64));
        module.functions.push(dead_a);
        module.fn_sigs.push(make_sig(5, "dead_private_b", 2, TY_I64));
        module.functions.push(dead_b);

        // 6 & 7: public exported function `pub_exported_api` calling `export_dep` (large).
        let export_dep = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let mut acc = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            for _ in 0..10 {
                acc = b.emit(pure_binop(OpCode::IAdd, acc, acc), TY_I64, DebugSpan::DUMMY);
            }
            let _ret = b.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);
            b.finish(7, 0)
        };
        let pub_api = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let p0 = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
            let res = b.emit(call_inline(7, p0, NodeId::NONE), TY_I64, DebugSpan::DUMMY);
            let _ret = b.emit(ret_node(res), TY_UNIT, DebugSpan::DUMMY);
            b.finish(6, 0)
        };
        module
            .fn_sigs
            .push(make_sig(6, "pub_exported_api", 1, TY_I64));
        module.functions.push(pub_api);
        module.fn_sigs.push(make_sig(7, "export_dep", 1, TY_I64));
        module.functions.push(export_dep);

        // 1: `main` calls `add_pair(2, 3)` and `live_big_helper(...)`.
        let main_fn = {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            let c2 = b.emit(const_i64(2), TY_I64, DebugSpan::DUMMY);
            let c3 = b.emit(const_i64(3), TY_I64, DebugSpan::DUMMY);
            let sum = b.emit(call_inline(2, c2, c3), TY_I64, DebugSpan::DUMMY);
            let big = b.emit(call_inline(3, sum, NodeId::NONE), TY_I64, DebugSpan::DUMMY);
            let _ret = b.emit(ret_node(big), TY_UNIT, DebugSpan::DUMMY);
            b.finish(1, 0)
        };
        module.fn_sigs.push(make_sig(1, "main", 0, TY_I64));
        module.functions.push(main_fn);

        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 6,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: true,
            },
        );

        // Inlined: `add_pair` (2) into `main` (1), and `dead_private_b` (5) into `dead_private_a` (4).
        assert_eq!(stats.inlined_calls, 2);
        // Removed: `add_pair` (2), `dead_private_a` (4), `dead_private_b` (5).
        assert_eq!(stats.dead_fns_removed, 3);

        assert!(module.find_fn_by_id(1).is_some());
        assert!(module.find_fn_by_id(3).is_some());
        assert!(module.find_fn_by_id(6).is_some());
        assert!(module.find_fn_by_id(7).is_some());

        assert!(module.find_fn_by_id(2).is_none());
        assert!(module.find_fn_by_id(4).is_none());
        assert!(module.find_fn_by_id(5).is_none());
        assert_eq!(module.functions.len(), 4);
        assert_eq!(module.fn_sigs.len(), 4);
    }
}
