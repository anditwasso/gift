//! Interprocedural Optimization (IPO) over [`UpqModule`]:
//!
//! 1. **Deterministic Call-Graph & Tarjan SCC Analysis** ([`CallGraph`], [`CallScc`],
//!    [`CallGraph::compute_call_sccs`]): partitions [`UpqModule::functions`] into bottom-up
//!    strongly connected components to detect direct and mutual recursion.
//! 2. **32 KiB L1i Budget Function Inliner** ([`inline_small_callees`]): inlines small,
//!    single-block, pure, non-recursive callees with exact SSA [`NodeId`] and [`OpCode::Param`]
//!    remapping within the `HIR-07` 32 KiB L1i budget.
//! 3. **Reachability & Dead Function Elimination (DFE)** ([`eliminate_dead_functions`]):
//!    prunes unreachable private functions from [`UpqModule::entry_fn_id`] and exported roots.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec`/`VecDeque` only, zero randomized hash tables).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::module::UpqModule;
use crate::span::DebugSpan;
use crate::upq::{
    BlockSpan, CovHook, NodeId, OpCode, OperandEnc, ProofObl, QuantWeight, ResCons, TypeId,
    UnwindEdge, UpqFunctionArena, UpqNode,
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
    /// `true` if `members.len() > 1` (mutual recursion) or the single member has a self-edge.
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
        let (mut nodes, mut edges, mut call_site_counts) = (
            BTreeSet::new(),
            BTreeMap::<u64, BTreeSet<u64>>::new(),
            BTreeMap::<(u64, u64), usize>::new(),
        );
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
        let (mut next_index, mut sccs) = (0usize, Vec::new());
        let (mut meta, mut on_stack) = (BTreeMap::<u64, (usize, usize)>::new(), BTreeSet::new());
        let (mut stack, mut dfs) = (Vec::new(), Vec::<(u64, Vec<u64>, usize)>::new());

        macro_rules! enter {
            ($v:expr) => {{
                let (v, idx) = ($v, next_index);
                next_index += 1;
                meta.insert(v, (idx, idx));
                stack.push(v);
                on_stack.insert(v);
                dfs.push((v, self.defined_neighbors(v), 0));
            }};
        }

        for &start in &self.nodes {
            if meta.contains_key(&start) {
                continue;
            }
            enter!(start);
            while let Some((v, next_w)) = dfs.last_mut().map(|(v, nbrs, i)| {
                let w = nbrs.get(*i).copied();
                if w.is_some() {
                    *i += 1;
                }
                (*v, w)
            }) {
                if let Some(w) = next_w {
                    if !meta.contains_key(&w) {
                        enter!(w);
                    } else if on_stack.contains(&w)
                        && let Some(&(w_idx, _)) = meta.get(&w)
                        && let Some((_, lv)) = meta.get_mut(&v)
                    {
                        *lv = (*lv).min(w_idx);
                    }
                } else {
                    dfs.pop();
                    if let Some((parent, _, _)) = dfs.last()
                        && let Some(&(_, lv)) = meta.get(&v)
                        && let Some((_, lp)) = meta.get_mut(parent)
                    {
                        *lp = (*lp).min(lv);
                    }
                    if let Some(&(v_idx, v_low)) = meta.get(&v)
                        && v_idx == v_low
                    {
                        let mut members = Vec::new();
                        while let Some(w) = stack.pop() {
                            on_stack.remove(&w);
                            members.push(w);
                            if w == v {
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
        self.compute_call_sccs()
            .into_iter()
            .filter(|scc| scc.is_cyclic)
            .flat_map(|scc| scc.members)
            .collect()
    }

    /// Computes all defined `fn_def_id`s reachable from `roots` via deterministic BFS.
    #[must_use]
    pub fn reachable_from(&self, roots: &BTreeSet<u64>) -> BTreeSet<u64> {
        let (mut visited, mut queue) = (BTreeSet::new(), VecDeque::new());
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
        self.edges.get(&fn_def_id).map_or_else(Vec::new, |targets| {
            targets
                .iter()
                .copied()
                .filter(|c| self.nodes.contains(c))
                .collect()
        })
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

    let sccs = CallGraph::build(module).compute_call_sccs();
    let mut recursive_fns = BTreeSet::new();
    let mut bottom_up_order = Vec::with_capacity(module.functions.len());
    for scc in &sccs {
        if scc.is_cyclic {
            recursive_fns.extend(scc.members.iter().copied());
        }
        bottom_up_order.extend(scc.members.iter().copied());
    }

    let mut current_bytes = estimate_module_code_bytes(module);
    let id_to_pos: BTreeMap<u64, usize> = module
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| (f.fn_def_id, i))
        .collect();

    for caller_id in bottom_up_order {
        let Some(&caller_pos) = id_to_pos.get(&caller_id) else {
            continue;
        };
        let mut callee_snapshots: BTreeMap<u64, UpqFunctionArena> = BTreeMap::new();
        for node in &module.functions[caller_pos].nodes {
            if node.opcode() == Some(OpCode::Call) {
                let callee_id = u64::from(node.a);
                if callee_id != caller_id
                    && !recursive_fns.contains(&callee_id)
                    && !callee_snapshots.contains_key(&callee_id)
                    && let Some(&callee_pos) = id_to_pos.get(&callee_id)
                {
                    let callee = &module.functions[callee_pos];
                    if is_inlineable_callee(callee, cfg.max_callee_nodes) {
                        callee_snapshots.insert(callee_id, callee.clone());
                    }
                }
            }
        }
        if let Some(rebuilt) = inline_into_caller(
            &module.functions[caller_pos],
            &callee_snapshots,
            &recursive_fns,
            cfg.l1i_budget_bytes,
            &mut current_bytes,
            &mut stats,
        ) {
            module.functions[caller_pos] = rebuilt;
        }
    }

    if cfg.eliminate_dead_fns {
        stats.dead_fns_removed = eliminate_dead_functions(module, &BTreeSet::new());
    }
    stats.final_estimated_bytes = estimate_module_code_bytes(module);
    stats
}

/// Removes functions unreachable from [`UpqModule::entry_fn_id`], public
/// exported signatures, and `extra_roots`. Fail-closed: preserves all functions
/// when `module.entry_fn_id` is `None`.
pub fn eliminate_dead_functions(module: &mut UpqModule, extra_roots: &BTreeSet<u64>) -> usize {
    let Some(entry_id) = module.entry_fn_id else {
        return 0;
    };
    let mut roots = extra_roots.clone();
    roots.insert(entry_id);
    roots.extend(
        module
            .fn_sigs
            .iter()
            .filter(|s| {
                s.name == "main"
                    || s.name.starts_with("pub_")
                    || s.name.starts_with("export_")
                    || s.name.starts_with("__gift_")
                    || s.name.starts_with("api_")
                    || s.name.contains("::pub_")
            })
            .map(|s| s.fn_def_id),
    );
    let defined_ids: BTreeSet<u64> = module.functions.iter().map(|f| f.fn_def_id).collect();
    for func in &module.functions {
        for node in &func.nodes {
            if node.opcode() == Some(OpCode::ConstSym) {
                let sym_id = u64::from(node.a);
                if defined_ids.contains(&sym_id) {
                    roots.insert(sym_id);
                }
            }
        }
    }

    let reachable = CallGraph::build(module).reachable_from(&roots);
    let removed_ids: BTreeSet<u64> = module
        .functions
        .iter()
        .map(|f| f.fn_def_id)
        .filter(|id| !reachable.contains(id))
        .collect();
    if !removed_ids.is_empty() {
        module
            .functions
            .retain(|f| !removed_ids.contains(&f.fn_def_id));
        module
            .fn_sigs
            .retain(|s| !removed_ids.contains(&s.fn_def_id));
    }
    removed_ids.len()
}

fn is_inlineable_callee(callee: &UpqFunctionArena, max_callee_nodes: usize) -> bool {
    use OpCode as O;
    if callee.nodes.len() > max_callee_nodes
        || !callee.validate()
        || !callee.unwind_edges.is_empty()
        || callee.block_spans.len() != 1
    {
        return false;
    }
    let blk = callee.block_spans[0];
    if blk.node_start != 0 || blk.node_len as usize != callee.nodes.len() {
        return false;
    }
    let Some((last, init)) = callee.nodes.split_last() else {
        return false;
    };
    last.opcode() == Some(O::Return)
        && init.iter().all(|node| {
            node.opcode().is_some_and(|op| {
                op != O::Return
                    && op.is_pure()
                    && !matches!(
                        op,
                        O::Branch
                            | O::Jump
                            | O::Switch
                            | O::Phi
                            | O::TailCall
                            | O::CallIndirect
                            | O::Trap
                            | O::Unreachable
                            | O::EffPerform
                            | O::EffHandle
                            | O::EffResume
                            | O::EffAbort
                    )
            })
        })
}

fn try_charge_l1i_budget(
    current_bytes: usize,
    callee: &UpqFunctionArena,
    budget: usize,
) -> Option<usize> {
    let body_nodes = callee
        .nodes
        .iter()
        .filter(|n| !matches!(n.opcode(), Some(OpCode::Param | OpCode::Return)))
        .count();
    let projected = current_bytes.saturating_add(
        body_nodes
            .saturating_sub(1)
            .saturating_mul(BYTES_PER_UPQ_NODE),
    );
    (projected <= budget).then(|| {
        if body_nodes >= 1 {
            projected
        } else {
            current_bytes.saturating_sub(BYTES_PER_UPQ_NODE)
        }
    })
}

fn extract_call_args(
    caller: &UpqFunctionArena,
    call_node: &UpqNode,
    callee: &UpqFunctionArena,
) -> Option<Vec<NodeId>> {
    let needed = callee
        .nodes
        .iter()
        .filter(|n| n.opcode() == Some(OpCode::Param))
        .map(|n| n.a as usize)
        .max()
        .map_or(Some(0), |m| m.checked_add(1))?;
    if needed == 0 {
        return Some(Vec::new());
    }
    let inline = [call_node.b, call_node.c];
    let raw_args: &[u32] = match call_node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => caller.ext_slice(call_node.b, call_node.c)?,
        OperandEnc::Inline3 => &inline,
        OperandEnc::Imm64 | OperandEnc::VecDesc => return None,
    };
    raw_args
        .get(..needed)?
        .iter()
        .map(|&raw| {
            (raw != NodeId::NONE.raw() && (raw as usize) < caller.nodes.len())
                .then_some(NodeId(raw))
        })
        .collect()
}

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
    let mut old_to_new = vec![NodeId::NONE; caller.nodes.len()];
    let mut needs_caller_remap = Vec::with_capacity(caller.nodes.len());
    let mut inlined_old_nodes = BTreeSet::new();
    let mut void_inlined_nodes = BTreeSet::new();
    let mut local_inlined_count = 0usize;

    for blk in &caller.block_spans {
        let new_node_start =
            u32::try_from(new_arena.nodes.len()).expect("inlined arena node_start overflow");
        let start = blk.node_start as usize;
        let end = start.saturating_add(blk.node_len as usize);

        for old_idx in start..end {
            let old_node = caller.nodes[old_idx];
            if old_node.opcode() == Some(OpCode::Call)
                && let Some(callee) = callees.get(&u64::from(old_node.a))
                && let Some(old_args) = extract_call_args(caller, &old_node, callee)
                && let Some(resolved_args) = old_args
                    .into_iter()
                    .map(|a| {
                        let m = old_to_new[a.index()];
                        m.is_some().then_some(m)
                    })
                    .collect::<Option<Vec<_>>>()
            {
                match try_charge_l1i_budget(*current_bytes, callee, l1i_budget_bytes) {
                    None => stats.skipped_budget_calls += 1,
                    Some(next_bytes) => {
                        if let Some(ret_new_id) = clone_callee_body(
                            &mut new_arena,
                            &mut needs_caller_remap,
                            callee,
                            &resolved_args,
                        ) {
                            old_to_new[old_idx] = ret_new_id;
                            if let Ok(raw_old) = u32::try_from(old_idx) {
                                inlined_old_nodes.insert(raw_old);
                                if ret_new_id.is_none() {
                                    void_inlined_nodes.insert(raw_old);
                                }
                            }
                            *current_bytes = next_bytes;
                            local_inlined_count += 1;
                            stats.inlined_calls += 1;
                            continue;
                        }
                    }
                }
            }
            let copied = copy_node_with_ext(&mut new_arena, caller, old_node);
            old_to_new[old_idx] =
                new_arena.push_node(copied, caller.types[old_idx], caller.debug_spans[old_idx]);
            needs_caller_remap.push(true);
        }

        let new_node_len = u32::try_from(new_arena.nodes.len() - new_node_start as usize)
            .expect("inlined arena block node_len overflow");
        let (pred_start, pred_len) =
            copy_ext_slice(&mut new_arena, caller, blk.pred_start, blk.pred_len);
        let (succ_start, succ_len) =
            copy_ext_slice(&mut new_arena, caller, blk.succ_start, blk.succ_len);
        new_arena.push_block(BlockSpan {
            node_start: new_node_start,
            node_len: new_node_len,
            pred_start,
            pred_len,
            succ_start,
            succ_len,
            ..*blk
        });
    }

    if local_inlined_count == 0 {
        return None;
    }

    for (idx, &should_remap) in needs_caller_remap.iter().enumerate() {
        if should_remap {
            let mut node = new_arena.nodes[idx];
            remap_single_node_operands(
                &mut node,
                &mut new_arena.ext_operands,
                &old_to_new,
                &void_inlined_nodes,
            );
            new_arena.nodes[idx] = node;
        }
    }
    remap_sparse_tables(&mut new_arena, caller, &old_to_new, &inlined_old_nodes);
    Some(new_arena)
}

fn copy_node_with_ext_staged(
    staged_ext: &mut Vec<u32>,
    base_ext_len: usize,
    src: &UpqFunctionArena,
    mut node: UpqNode,
) -> Option<(UpqNode, Option<(usize, usize)>)> {
    use OpCode as O;
    if node.meta_decoded().operand_enc() != OperandEnc::ExtSlice {
        return Some((node, None));
    }
    let op = node.opcode()?;
    let (off, len) = match op {
        O::Call | O::TailCall | O::CallIndirect | O::EffPerform | O::EffHandle => {
            (&mut node.b, &mut node.c)
        }
        O::Phi | O::TupleNew | O::StructNew | O::ArrayNew | O::ClosureNew | O::EnumNew => {
            (&mut node.a, &mut node.b)
        }
        _ => return Some((node, None)),
    };
    if *len > 0 {
        let slice = src.ext_slice(*off, *len)?;
        let local_off = staged_ext.len();
        let abs_off = u32::try_from(base_ext_len.checked_add(local_off)?).ok()?;
        let slice_len = u32::try_from(slice.len()).ok()?;
        staged_ext.extend_from_slice(slice);
        *off = abs_off;
        *len = slice_len;
        return Some((node, Some((local_off, slice.len()))));
    }
    Some((node, None))
}

fn clone_callee_body(
    dst: &mut UpqFunctionArena,
    needs_caller_remap: &mut Vec<bool>,
    callee: &UpqFunctionArena,
    arg_new_ids: &[NodeId],
) -> Option<NodeId> {
    let base_node_len = dst.nodes.len();
    let base_ext_len = dst.ext_operands.len();
    let mut staged_nodes: Vec<(UpqNode, TypeId, DebugSpan)> =
        Vec::with_capacity(callee.nodes.len());
    let mut staged_ext: Vec<u32> = Vec::new();
    let mut callee_map = vec![NodeId::NONE; callee.nodes.len()];
    let mut ret_val_new = NodeId::NONE;
    let empty_void = BTreeSet::new();

    for (ci, &cnode) in callee.nodes.iter().enumerate() {
        match cnode.opcode()? {
            OpCode::Param => callee_map[ci] = *arg_new_ids.get(cnode.a as usize)?,
            OpCode::Return => {
                ret_val_new = if cnode.a == NodeId::NONE.raw() {
                    NodeId::NONE
                } else {
                    *callee_map.get(cnode.a as usize)?
                };
            }
            _ => {
                let ty = *callee.types.get(ci)?;
                let span = *callee.debug_spans.get(ci)?;
                let (mut cloned, ext_range) =
                    copy_node_with_ext_staged(&mut staged_ext, base_ext_len, callee, cnode)?;
                if let Some((local_off, len)) = ext_range {
                    let is_phi = cloned.opcode() == Some(OpCode::Phi);
                    remap_ext_slice(
                        &mut staged_ext,
                        u32::try_from(local_off).ok()?,
                        u32::try_from(len).ok()?,
                        &callee_map,
                        &empty_void,
                        is_phi,
                    );
                    if cloned.opcode() == Some(OpCode::CallIndirect) {
                        cloned.a = remap_raw(cloned.a, &callee_map, &empty_void);
                    }
                } else {
                    remap_single_node_operands(&mut cloned, &mut [], &callee_map, &empty_void);
                }
                let future_raw =
                    u32::try_from(base_node_len.checked_add(staged_nodes.len())?).ok()?;
                staged_nodes.push((cloned, ty, span));
                callee_map[ci] = NodeId(future_raw);
            }
        }
    }

    // Atomic commit: only mutate `dst` and `needs_caller_remap` after full validation.
    dst.ext_operands.extend_from_slice(&staged_ext);
    for (node, ty, span) in staged_nodes {
        let _ = dst.push_node(node, ty, span);
        needs_caller_remap.push(false);
    }
    Some(ret_val_new)
}

fn copy_ext_slice(
    dst: &mut UpqFunctionArena,
    src: &UpqFunctionArena,
    off: u32,
    len: u32,
) -> (u32, u32) {
    if len > 0
        && let Some(slice) = src.ext_slice(off, len)
    {
        dst.push_ext_operands(slice)
    } else {
        (0, 0)
    }
}

fn copy_node_with_ext(
    dst: &mut UpqFunctionArena,
    src: &UpqFunctionArena,
    mut node: UpqNode,
) -> UpqNode {
    use OpCode as O;
    if node.meta_decoded().operand_enc() != OperandEnc::ExtSlice {
        return node;
    }
    let Some(op) = node.opcode() else {
        return node;
    };
    let (off, len) = match op {
        O::Call | O::TailCall | O::CallIndirect | O::EffPerform | O::EffHandle => {
            (&mut node.b, &mut node.c)
        }
        O::Phi | O::TupleNew | O::StructNew | O::ArrayNew | O::ClosureNew | O::EnumNew => {
            (&mut node.a, &mut node.b)
        }
        _ => return node,
    };
    if *len > 0
        && let Some(slice) = src.ext_slice(*off, *len)
    {
        (*off, *len) = dst.push_ext_operands(slice);
    }
    node
}

fn remap_raw(raw: u32, map: &[NodeId], void_nodes: &BTreeSet<u32>) -> u32 {
    if raw == NodeId::NONE.raw() || void_nodes.contains(&raw) {
        return NodeId::NONE.raw();
    }
    map.get(raw as usize)
        .copied()
        .and_then(|m| m.is_some().then_some(m.raw()))
        .unwrap_or(raw)
}

fn remap_ext_slice(
    ext: &mut [u32],
    offset: u32,
    len: u32,
    map: &[NodeId],
    void_nodes: &BTreeSet<u32>,
    phi_pairs: bool,
) {
    let start = offset as usize;
    if let Some(end) = start.checked_add(len as usize)
        && let Some(slice) = ext.get_mut(start..end)
    {
        if phi_pairs {
            for pair in slice.as_chunks_mut::<2>().0 {
                pair[1] = remap_raw(pair[1], map, void_nodes);
            }
        } else {
            for slot in slice {
                *slot = remap_raw(*slot, map, void_nodes);
            }
        }
    }
}

fn remap_single_node_operands(
    node: &mut UpqNode,
    ext_operands: &mut [u32],
    map: &[NodeId],
    void_nodes: &BTreeSet<u32>,
) {
    use OpCode as O;
    let Some(op) = node.opcode() else {
        return;
    };
    let is_ext = node.meta_decoded().operand_enc() == OperandEnc::ExtSlice;
    match op {
        O::Nop
        | O::Param
        | O::Jump
        | O::Trap
        | O::Unreachable
        | O::ConstInt
        | O::ConstFloat
        | O::ConstBool
        | O::ConstSym
        | O::ConstUnit
        | O::ZeroInit
        | O::StackSlot
        | O::Fence
        | O::EvidenceGet
        | O::EvidencePop
        | O::EpochBarrier
        | O::CostTick
        | O::PotentialShift => {}

        O::Branch
        | O::Switch
        | O::Return
        | O::SExt
        | O::ZExt
        | O::Trunc
        | O::BitCast
        | O::IntToFloat
        | O::FloatToInt
        | O::INeg
        | O::FNeg
        | O::BitNot
        | O::Load
        | O::FieldAddr
        | O::BorrowShared
        | O::BorrowMut
        | O::EndLoan
        | O::Alloc
        | O::Dup
        | O::Drop
        | O::DropReuse
        | O::CowCheck
        | O::TupleProj
        | O::StructProj
        | O::EnumTag
        | O::EnumPayload
        | O::SliceLen
        | O::EffResume
        | O::EffAbort
        | O::ClosureEnv
        | O::Assert
        | O::Assume
        | O::ProofWitness
        | O::GhostEval
        | O::CtDeclassify
        | O::ZoneBridge
        | O::VecSplat
        | O::VecLoad
        | O::VecReduce => node.a = remap_raw(node.a, map, void_nodes),

        O::IAdd
        | O::ISub
        | O::IMul
        | O::IDivS
        | O::IDivU
        | O::IRemS
        | O::IRemU
        | O::FAdd
        | O::FSub
        | O::FMul
        | O::FDiv
        | O::FRem
        | O::BitAnd
        | O::BitOr
        | O::BitXor
        | O::Shl
        | O::ShrU
        | O::ShrS
        | O::ICmp
        | O::FCmp
        | O::Store
        | O::IndexAddr
        | O::SliceNew
        | O::SliceGet
        | O::EvidencePush
        | O::VecStore
        | O::VecBinOp
        | O::VecShuffle => {
            node.a = remap_raw(node.a, map, void_nodes);
            node.b = remap_raw(node.b, map, void_nodes);
        }

        O::Select | O::CtSelect | O::MemCopy | O::ReuseConstruct | O::SliceSet => {
            node.a = remap_raw(node.a, map, void_nodes);
            node.b = remap_raw(node.b, map, void_nodes);
            node.c = remap_raw(node.c, map, void_nodes);
        }

        O::Call | O::TailCall | O::EffPerform | O::EffHandle | O::CallIndirect => {
            if op == O::CallIndirect {
                node.a = remap_raw(node.a, map, void_nodes);
            }
            if is_ext {
                remap_ext_slice(ext_operands, node.b, node.c, map, void_nodes, false);
            } else {
                node.b = remap_raw(node.b, map, void_nodes);
                node.c = remap_raw(node.c, map, void_nodes);
            }
        }

        O::Phi | O::TupleNew | O::StructNew | O::ArrayNew | O::ClosureNew => {
            if is_ext {
                remap_ext_slice(ext_operands, node.a, node.b, map, void_nodes, op == O::Phi);
            } else {
                node.a = remap_raw(node.a, map, void_nodes);
                node.b = remap_raw(node.b, map, void_nodes);
                node.c = remap_raw(node.c, map, void_nodes);
            }
        }

        O::EnumNew => {
            if is_ext {
                remap_ext_slice(ext_operands, node.a, node.b, map, void_nodes, false);
            } else {
                node.b = remap_raw(node.b, map, void_nodes);
            }
        }
    }
}

fn remap_sparse_tables(
    dst: &mut UpqFunctionArena,
    src: &UpqFunctionArena,
    old_to_new: &[NodeId],
    inlined_old_nodes: &BTreeSet<u32>,
) {
    let map_live = |id: NodeId| {
        (!inlined_old_nodes.contains(&id.raw()))
            .then(|| old_to_new.get(id.index()).copied())
            .flatten()
            .and_then(|m| m.is_some().then_some(m))
    };
    macro_rules! remap_table {
        ($field:ident, $ty:ident) => {
            dst.$field.extend(
                src.$field
                    .iter()
                    .filter_map(|&item| map_live(item.node).map(|node| $ty { node, ..item })),
            );
        };
    }
    remap_table!(quant_weights, QuantWeight);
    remap_table!(res_cons, ResCons);
    remap_table!(proof_obls, ProofObl);
    remap_table!(cov_hooks, CovHook);
    dst.unwind_edges
        .extend(src.unwind_edges.iter().filter_map(|&edge| {
            map_live(edge.node).map(|node| {
                let handler_node = if edge.handler_node.is_none() {
                    NodeId::NONE
                } else {
                    old_to_new
                        .get(edge.handler_node.index())
                        .copied()
                        .unwrap_or(NodeId::NONE)
                };
                UnwindEdge {
                    node,
                    handler_node,
                    ..edge
                }
            })
        }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

    fn meta(grade: MultGrade, enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, grade, enc)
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
    fn pure_node(op: OpCode, a: u32, b: u32) -> UpqNode {
        UpqNode::new(
            op,
            meta(MultGrade::Unrestricted, OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            a,
            b,
            0,
        )
    }
    fn call_node(enc: OperandEnc, callee_id: u32, b: u32, c: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Call,
            meta(MultGrade::Unrestricted, enc),
            NodeFlags::EMPTY,
            callee_id,
            b,
            c,
        )
    }
    fn call_inline(callee_id: u32, arg0: NodeId, arg1: NodeId) -> UpqNode {
        call_node(OperandEnc::Inline3, callee_id, arg0.raw(), arg1.raw())
    }
    fn emit(b: &mut CfgBuilder, node: UpqNode) -> NodeId {
        b.emit(node, TY_I64, DebugSpan::DUMMY)
    }
    fn new_module(name: &str) -> UpqModule {
        let mut m = UpqModule::new(name);
        m.intern_default_types();
        m.entry_fn_id = Some(1);
        m
    }
    fn add_fn(
        module: &mut UpqModule,
        fn_def_id: u64,
        name: &str,
        param_count: u32,
        build: impl FnOnce(&mut CfgBuilder) -> NodeId,
    ) {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let ret_val = build(&mut b);
        let ret = UpqNode::new(
            OpCode::Return,
            meta(MultGrade::Zero, OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            ret_val.raw(),
            0,
            0,
        );
        let _ = b.emit(ret, TY_UNIT, DebugSpan::DUMMY);
        module.fn_sigs.push(IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count,
            param_types: vec![TY_I64; param_count as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: false,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(b.finish(fn_def_id, 0));
    }
    fn add_pair_fn(module: &mut UpqModule, id: u64, name: &str) {
        add_fn(module, id, name, 2, |b| {
            let (p0, p1) = (
                emit(b, pure_node(OpCode::Param, 0, 0)),
                emit(b, pure_node(OpCode::Param, 1, 0)),
            );
            emit(b, pure_node(OpCode::IAdd, p0.raw(), p1.raw()))
        });
    }
    fn add_chain_fn(module: &mut UpqModule, id: u64, name: &str, ops: usize) {
        add_fn(module, id, name, 1, |b| {
            let mut acc = emit(b, pure_node(OpCode::Param, 0, 0));
            for _ in 0..ops {
                acc = emit(b, pure_node(OpCode::IAdd, acc.raw(), acc.raw()));
            }
            acc
        });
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
        let mut module = new_module("ipo_add_pair");
        add_pair_fn(&mut module, 2, "add_pair");
        add_fn(&mut module, 3, "sum_triple", 3, |b| {
            let (p0, p1, p2) = (
                emit(b, pure_node(OpCode::Param, 0, 0)),
                emit(b, pure_node(OpCode::Param, 1, 0)),
                emit(b, pure_node(OpCode::Param, 2, 0)),
            );
            let s01 = emit(b, pure_node(OpCode::IAdd, p0.raw(), p1.raw()));
            emit(b, pure_node(OpCode::IAdd, s01.raw(), p2.raw()))
        });
        add_fn(&mut module, 1, "main", 0, |b| {
            let (c10, c32) = (emit(b, const_i64(10)), emit(b, const_i64(32)));
            let call_pair = emit(b, call_inline(2, c10, c32));
            let (c1, c2, c3) = (
                emit(b, const_i64(1)),
                emit(b, const_i64(2)),
                emit(b, const_i64(3)),
            );
            let (off, len) = b.push_ext_operands(&[c1.raw(), c2.raw(), c3.raw()]);
            let call_triple = emit(b, call_node(OperandEnc::ExtSlice, 3, off, len));
            emit(
                b,
                pure_node(OpCode::IAdd, call_pair.raw(), call_triple.raw()),
            )
        });

        assert_eq!(count_calls(module.find_fn_by_id(1).expect("main")), 2);
        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 16,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: false,
            },
        );
        assert_eq!(
            (
                stats.inlined_calls,
                stats.skipped_recursive_calls,
                stats.skipped_budget_calls
            ),
            (2, 0, 0)
        );

        let main_fn = module.find_fn_by_id(1).expect("main preserved");
        assert!(main_fn.validate());
        assert_eq!(count_calls(main_fn), 0);
        let ret = main_fn.nodes.last().expect("return node");
        assert_eq!(ret.opcode(), Some(OpCode::Return));
        let total_node = main_fn.nodes[ret.a as usize];
        assert_eq!(total_node.opcode(), Some(OpCode::IAdd));
        let (lhs, rhs) = (
            main_fn.nodes[total_node.a as usize],
            main_fn.nodes[total_node.b as usize],
        );
        assert_eq!(
            (lhs.opcode(), rhs.opcode()),
            (Some(OpCode::IAdd), Some(OpCode::IAdd))
        );
        assert_eq!((lhs.a, lhs.b), (0, 1));
    }

    #[test]
    fn recursive_fib_and_mutual_recursion_detected_in_cyclic_scc_and_not_inlined() {
        let mut module = new_module("ipo_recursive");
        add_fn(&mut module, 10, "fib", 1, |b| {
            let (n, c1) = (
                emit(b, pure_node(OpCode::Param, 0, 0)),
                emit(b, const_i64(1)),
            );
            let n_minus_1 = emit(b, pure_node(OpCode::ISub, n.raw(), c1.raw()));
            emit(b, call_inline(10, n_minus_1, NodeId::NONE))
        });
        add_fn(&mut module, 20, "is_even", 1, |b| {
            let n = emit(b, pure_node(OpCode::Param, 0, 0));
            emit(b, call_inline(21, n, NodeId::NONE))
        });
        add_fn(&mut module, 21, "is_odd", 1, |b| {
            let n = emit(b, pure_node(OpCode::Param, 0, 0));
            emit(b, call_inline(20, n, NodeId::NONE))
        });
        add_fn(&mut module, 1, "main", 0, |b| {
            let (c5, c4) = (emit(b, const_i64(5)), emit(b, const_i64(4)));
            let r1 = emit(b, call_inline(10, c5, NodeId::NONE));
            let r2 = emit(b, call_inline(20, c4, NodeId::NONE));
            emit(b, pure_node(OpCode::IAdd, r1.raw(), r2.raw()))
        });

        let sccs = CallGraph::build(&module).compute_call_sccs();
        assert!(sccs.iter().any(|s| s.is_cyclic && s.members == [10]));
        assert!(sccs.iter().any(|s| s.is_cyclic && s.members == [20, 21]));
        assert!(sccs.iter().any(|s| !s.is_cyclic && s.members == [1]));

        let stats = inline_small_callees(&mut module, IpoConfig::default());
        assert_eq!(
            (
                stats.inlined_calls,
                stats.skipped_recursive_calls,
                stats.dead_fns_removed
            ),
            (0, 5, 0)
        );
        assert_eq!(count_calls(module.find_fn_by_id(1).expect("main")), 2);
        assert_eq!(count_calls(module.find_fn_by_id(10).expect("fib")), 1);
    }

    #[test]
    fn l1i_32kib_budget_cap_stops_inlining_cleanly() {
        let mut module = new_module("ipo_l1i_budget");
        add_chain_fn(&mut module, 2, "mix10", 10);
        add_fn(&mut module, 1, "main", 0, |b| {
            let mut cur = emit(b, const_i64(1));
            for _ in 0..400 {
                cur = emit(b, call_inline(2, cur, NodeId::NONE));
            }
            cur
        });

        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 16,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: false,
            },
        );
        assert!(stats.inlined_calls > 0 && stats.skipped_budget_calls > 0);
        assert_eq!(stats.inlined_calls + stats.skipped_budget_calls, 400);
        assert!(stats.final_estimated_bytes <= L1I_BUDGET_BYTES);
        let main_fn = module.find_fn_by_id(1).expect("main");
        assert!(main_fn.validate());
        assert_eq!(count_calls(main_fn), stats.skipped_budget_calls);
    }

    #[test]
    fn dfe_removes_unreachable_private_helpers_and_keeps_exported_roots() {
        let mut module = new_module("ipo_dfe");
        add_pair_fn(&mut module, 2, "add_pair");
        add_chain_fn(&mut module, 3, "live_big_helper", 10);
        add_fn(&mut module, 4, "dead_private_a", 1, |b| {
            let p0 = emit(b, pure_node(OpCode::Param, 0, 0));
            emit(b, call_inline(5, p0, p0))
        });
        add_pair_fn(&mut module, 5, "dead_private_b");
        add_fn(&mut module, 6, "pub_exported_api", 1, |b| {
            let p0 = emit(b, pure_node(OpCode::Param, 0, 0));
            emit(b, call_inline(7, p0, NodeId::NONE))
        });
        add_chain_fn(&mut module, 7, "export_dep", 10);
        add_fn(&mut module, 1, "main", 0, |b| {
            let (c2, c3) = (emit(b, const_i64(2)), emit(b, const_i64(3)));
            let sum = emit(b, call_inline(2, c2, c3));
            emit(b, call_inline(3, sum, NodeId::NONE))
        });

        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 6,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: true,
            },
        );
        assert_eq!((stats.inlined_calls, stats.dead_fns_removed), (2, 3));
        for live in [1, 3, 6, 7] {
            assert!(module.find_fn_by_id(live).is_some());
        }
        for dead in [2, 4, 5] {
            assert!(module.find_fn_by_id(dead).is_none());
        }
        assert_eq!((module.functions.len(), module.fn_sigs.len()), (4, 4));
    }

    #[test]
    fn clone_callee_body_is_atomic_on_partial_failure() {
        let mut dst = UpqFunctionArena::new(1, 0);
        let c0 = dst.push_node(const_i64(42), TY_I64, DebugSpan::DUMMY);
        let mut needs_remap = vec![true];

        // Malformed callee: valid node 0 followed by out-of-bounds Return(NodeId(99)).
        let mut bad_callee = UpqFunctionArena::new(2, 0);
        let _ = bad_callee.push_node(const_i64(7), TY_I64, DebugSpan::DUMMY);
        let _ = bad_callee.push_node(
            UpqNode::new(
                OpCode::Return,
                meta(MultGrade::Zero, OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                99,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let before_nodes = dst.nodes.clone();
        let before_ext = dst.ext_operands.clone();
        let res = clone_callee_body(&mut dst, &mut needs_remap, &bad_callee, &[c0]);
        assert!(res.is_none());
        assert_eq!(dst.nodes, before_nodes);
        assert_eq!(dst.ext_operands, before_ext);
        assert_eq!(needs_remap, vec![true]);
    }

    #[test]
    fn void_callee_return_remaps_to_node_id_none_not_stale_id() {
        let mut module = new_module("ipo_void_callee");
        // Void callee (id 2): does a pure op and returns NodeId::NONE.
        add_fn(&mut module, 2, "void_noop", 0, |b| {
            let _ = emit(b, const_i64(1));
            NodeId::NONE
        });
        // Caller (id 1): calls void_noop and returns the call's NodeId.
        add_fn(&mut module, 1, "main", 0, |b| {
            emit(b, call_inline(2, NodeId::NONE, NodeId::NONE))
        });

        let stats = inline_small_callees(
            &mut module,
            IpoConfig {
                max_callee_nodes: 16,
                l1i_budget_bytes: L1I_BUDGET_BYTES,
                eliminate_dead_fns: false,
            },
        );
        assert_eq!(stats.inlined_calls, 1);
        let main_fn = module.find_fn_by_id(1).expect("main");
        assert!(main_fn.validate());
        let ret = main_fn.nodes.last().expect("return");
        assert_eq!(ret.opcode(), Some(OpCode::Return));
        assert_eq!(
            ret.a,
            NodeId::NONE.raw(),
            "void callee return must remap to NodeId::NONE"
        );
    }

    #[test]
    fn dfe_preserves_all_functions_when_entry_fn_id_is_none() {
        let mut module = UpqModule::new("ipo_lib_no_entry");
        module.intern_default_types();
        module.entry_fn_id = None;
        add_pair_fn(&mut module, 1, "pub_api");
        add_pair_fn(&mut module, 2, "internal_helper");

        let removed = eliminate_dead_functions(&mut module, &BTreeSet::new());
        assert_eq!(removed, 0);
        assert_eq!(module.functions.len(), 2);
        assert_eq!(module.fn_sigs.len(), 2);
    }
}
