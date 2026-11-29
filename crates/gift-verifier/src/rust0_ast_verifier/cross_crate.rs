// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
// @spec(SPEC-WALL2)

//! Cross-crate call-graph reconstruction, visibility boundary enforcement,
//! method receiver type resolution, target ABI layout calculation, standard
//! Tarjan SCC cycle detection, and reverse-topological stack-bound evidence
//! generation for Wall 2 (`GIFT-GAP-WALL2`).

use super::{
    AstViolation, LayoutCtx, Rust0Config, TypeDef, extract_field_types, module_file_candidates,
    module_tree_violation, parent_virtual_path, parse_usize_const, path_key, push_violation,
    resolve_external_modules, tree_stack, validate_virtual_rust_path,
};
use crate::error_codes::{
    ERR_LIMIT_STACK_LAW, ERR_W2_CALL_CYCLE, ERR_W2_PARSE, ERR_W2_RECURSION, ERR_W2_STACK_OVERFLOW,
    ERR_W2_UNKNOWN_TYPE_SIZE, ERR_W2_VISIBILITY,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use syn::visit::Visit;
use syn::{Expr, Fields, FnArg, Item, Pat, ReceiverKind, ReturnType, Signature, Stmt, Type};

const DOMAIN_STACK_BOUND_EVIDENCE_V1: &[u8] = b"GIFT:WALL2:STACK_EVIDENCE:V1\0";

/// Target platform ABI specification governing pointer width, alignment,
/// return-address slot size, and stack-frame alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TargetAbi {
    /// 64-bit System V / AArch64 LP64 ABI (8B pointers/return addr, 16B frame align).
    #[default]
    Lp64,
    /// 32-bit embedded ARM/RISC-V ILP32 ABI (4B pointers/return addr, 8B frame align).
    Ilp32,
    /// 32-bit WebAssembly shadow-stack ABI (4B pointers/link slot, 16B frame align).
    Wasm32,
}

/// Concrete target-ABI sizing and alignment parameters used by the Wall 2 layout
/// and call-overhead calculator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbiMetrics {
    pub pointer_bytes: usize,
    pub pointer_align: usize,
    pub return_address_bytes: usize,
    pub stack_slot_align: usize,
    pub frame_align: usize,
    pub prologue_saved_regs_bytes: usize,
    pub i128_align: usize,
}

impl TargetAbi {
    /// Returns the deterministic ABI metrics table for this target platform.
    #[inline]
    pub const fn metrics(self) -> AbiMetrics {
        match self {
            Self::Lp64 => AbiMetrics {
                pointer_bytes: 8,
                pointer_align: 8,
                return_address_bytes: 8,
                stack_slot_align: 8,
                frame_align: 16,
                prologue_saved_regs_bytes: 64,
                i128_align: 16,
            },
            Self::Ilp32 => AbiMetrics {
                pointer_bytes: 4,
                pointer_align: 4,
                return_address_bytes: 4,
                stack_slot_align: 4,
                frame_align: 8,
                prologue_saved_regs_bytes: 32,
                i128_align: 8,
            },
            Self::Wasm32 => AbiMetrics {
                pointer_bytes: 4,
                pointer_align: 4,
                return_address_bytes: 4,
                stack_slot_align: 4,
                frame_align: 16,
                prologue_saved_regs_bytes: 32,
                i128_align: 16,
            },
        }
    }

    #[inline]
    const fn tag_byte(self) -> u8 {
        match self {
            Self::Lp64 => 1,
            Self::Ilp32 => 2,
            Self::Wasm32 => 3,
        }
    }
}

/// Computed size and alignment (in bytes) of a Rust-0 type under a [`TargetAbi`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeLayout {
    pub size: usize,
    pub align: usize,
}

/// Rounds `value` up to the next multiple of `align` (saturating on overflow).
#[inline]
pub const fn align_up(value: usize, align: usize) -> usize {
    if value == 0 || align <= 1 {
        value
    } else {
        let rem = value % align;
        if rem == 0 {
            value
        } else {
            value.saturating_add(align - rem)
        }
    }
}

/// Computes a conservative tagged-enum layout from its variant payload layouts.
#[inline]
pub(super) fn enum_tagged_layout(variants: &[TypeLayout]) -> TypeLayout {
    let mut max_payload_size = 0usize;
    let mut max_align = 1usize;
    for variant in variants {
        if variant.size > max_payload_size {
            max_payload_size = variant.size;
        }
        if variant.align > max_align {
            max_align = variant.align;
        }
    }
    if max_payload_size == 0 {
        TypeLayout { size: 1, align: 1 }
    } else {
        let tag_padded = align_up(1, max_align);
        let total = align_up(tag_padded.saturating_add(max_payload_size), max_align);
        TypeLayout {
            size: total,
            align: max_align,
        }
    }
}

/// Computes a conservative sequential struct/tuple layout from field layouts.
#[inline]
pub(super) fn fields_layout(fields: &[TypeLayout]) -> TypeLayout {
    let mut offset = 0usize;
    let mut max_align = 1usize;
    for field in fields {
        let fa = if field.align == 0 { 1 } else { field.align };
        offset = align_up(offset, fa);
        offset = offset.saturating_add(field.size);
        if fa > max_align {
            max_align = fa;
        }
    }
    TypeLayout {
        size: align_up(offset, max_align),
        align: max_align,
    }
}

/// Visibility level of a module, type, function, or inherent method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemVisibility {
    Public,
    PubCrate,
    PubSuper,
    Private,
}

impl ItemVisibility {
    #[inline]
    const fn tag_byte(self) -> u8 {
        match self {
            Self::Public => 1,
            Self::PubCrate => 2,
            Self::PubSuper => 3,
            Self::Private => 4,
        }
    }
}

/// Descriptor for a single crate root within a multi-crate workspace verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateRootSpec {
    /// Canonical Rust crate identifier (e.g., `"core_domain"`, `"ledger_app"`).
    pub crate_name: String,
    /// Normalized relative virtual path to the crate root (e.g., `"crates/core_domain/src/lib.rs"`).
    pub root_path: String,
}

/// Auditable per-edge call overhead record (return address + ABI-aligned parameter slots).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallEdgeEvidence {
    pub caller: String,
    pub callee: String,
    pub is_cross_crate: bool,
    pub return_address_bytes: usize,
    pub arg_slots_bytes: usize,
    pub total_call_overhead_bytes: usize,
}

/// Auditable per-function stack frame and reverse-topological cumulative bound record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionStackEvidence {
    pub symbol: String,
    pub crate_name: String,
    pub visibility: ItemVisibility,
    pub local_frame_bytes: usize,
    pub max_callee_overhead_bytes: usize,
    pub max_callee_cumulative_bytes: usize,
    pub cumulative_stack_bytes: usize,
    pub critical_callee: Option<String>,
}

/// Auditable, deterministic Wall 2 stack-bound evidence across one or more crates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackBoundEvidence {
    pub target_abi: TargetAbi,
    pub abi_metrics: AbiMetrics,
    pub effective_stack_limit_bytes: usize,
    pub crate_names: Vec<String>,
    pub function_count: usize,
    pub scc_count: usize,
    pub acyclic_verified: bool,
    /// Functions in reverse topological order (callees before callers).
    pub reverse_topological_order: Vec<String>,
    pub functions: BTreeMap<String, FunctionStackEvidence>,
    pub call_edges: Vec<CallEdgeEvidence>,
    pub cross_crate_edge_count: usize,
    pub max_cumulative_stack_bytes: usize,
    pub critical_root: Option<String>,
    pub verified_index_calls: usize,
    /// Deterministic SHA-256 commitment over ABI, DAG topology, and stack bounds.
    pub evidence_digest_sha256: [u8; 32],
}

/// Iterative Tarjan's Strongly Connected Components algorithm.
///
/// Returns SCCs in reverse topological order (sink/leaf components first,
/// callers last) without using host call-stack recursion or unchecked indexing.
pub(super) fn tarjan_scc(node_count: usize, adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut next_index = 0usize;
    let mut indices: Vec<Option<usize>> = vec![None; node_count];
    let mut lowlink: Vec<usize> = vec![0; node_count];
    let mut on_stack: Vec<bool> = vec![false; node_count];
    let mut tarjan_stack: Vec<usize> = Vec::new();
    let mut sccs: Vec<Vec<usize>> = Vec::new();
    let mut dfs_stack: Vec<(usize, usize)> = Vec::new();

    for start in 0..node_count {
        if indices.get(start).copied().flatten().is_some() {
            continue;
        }
        if let Some(slot) = indices.get_mut(start) {
            *slot = Some(next_index);
        }
        if let Some(slot) = lowlink.get_mut(start) {
            *slot = next_index;
        }
        next_index = next_index.saturating_add(1);
        tarjan_stack.push(start);
        if let Some(slot) = on_stack.get_mut(start) {
            *slot = true;
        }
        dfs_stack.push((start, 0));

        while let Some((v, edge_pos)) = dfs_stack.pop() {
            let neighbors = adj.get(v).map(Vec::as_slice).unwrap_or(&[]);
            if let Some(&w) = neighbors.get(edge_pos) {
                dfs_stack.push((v, edge_pos.saturating_add(1)));
                if indices.get(w).copied().flatten().is_none() {
                    if let Some(slot) = indices.get_mut(w) {
                        *slot = Some(next_index);
                    }
                    if let Some(slot) = lowlink.get_mut(w) {
                        *slot = next_index;
                    }
                    next_index = next_index.saturating_add(1);
                    tarjan_stack.push(w);
                    if let Some(slot) = on_stack.get_mut(w) {
                        *slot = true;
                    }
                    dfs_stack.push((w, 0));
                } else if on_stack.get(w).copied().unwrap_or(false) {
                    let w_idx = indices.get(w).copied().flatten().unwrap_or(0);
                    if let Some(v_low) = lowlink.get_mut(v) {
                        *v_low = (*v_low).min(w_idx);
                    }
                }
            } else {
                let v_low = lowlink.get(v).copied().unwrap_or(0);
                if let Some(&(parent, _)) = dfs_stack.last()
                    && let Some(p_low) = lowlink.get_mut(parent)
                {
                    *p_low = (*p_low).min(v_low);
                }
                let v_idx = indices.get(v).copied().flatten().unwrap_or(usize::MAX);
                if v_low == v_idx {
                    let mut comp = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        if let Some(slot) = on_stack.get_mut(w) {
                            *slot = false;
                        }
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(comp);
                }
            }
        }
    }

    sccs
}

/// Checks a call graph for cycles using Tarjan SCC, emitting `ERR_W2_RECURSION`
/// and `ERR_W2_CALL_CYCLE` on any cycle (self-loop or mutual SCC), and returns
/// `(sccs_count, reverse_topological_nodes)` when acyclic.
pub(super) fn verify_acyclic_tarjan(
    nodes: &[String],
    adj: &[Vec<usize>],
    violations: &mut Vec<AstViolation>,
) -> Option<(usize, Vec<usize>)> {
    let sccs = tarjan_scc(nodes.len(), adj);
    let mut has_cycle = false;
    let mut rev_topo = Vec::with_capacity(nodes.len());

    for comp in &sccs {
        if comp.len() > 1 {
            has_cycle = true;
            let mut members = comp
                .iter()
                .filter_map(|&idx| nodes.get(idx).cloned())
                .collect::<Vec<_>>();
            members.sort();
            let cycle_desc = members.join(" -> ");
            let context = members.first().cloned().unwrap_or_default();
            let detail = format!(
                "recursive call cycle detected by Tarjan SCC involving [{cycle_desc}] (unbounded stack)"
            );
            push_violation(violations, &context, ERR_W2_RECURSION, detail.clone());
            push_violation(violations, &context, ERR_W2_CALL_CYCLE, detail);
        } else if let Some(&u) = comp.first() {
            let is_self_loop = adj.get(u).is_some_and(|edges| edges.contains(&u));
            if is_self_loop {
                has_cycle = true;
                let name = nodes.get(u).map(String::as_str).unwrap_or("<unknown>");
                let detail = format!(
                    "direct recursive call cycle detected involving `{name}` (unbounded stack)"
                );
                push_violation(violations, name, ERR_W2_RECURSION, detail.clone());
                push_violation(violations, name, ERR_W2_CALL_CYCLE, detail);
            } else {
                rev_topo.push(u);
            }
        }
    }

    if has_cycle {
        None
    } else {
        Some((sccs.len(), rev_topo))
    }
}

/// Attempts to infer distinct [`CrateRootSpec`] entries from normalized virtual
/// crate root paths (e.g., `crates/alpha/src/lib.rs` -> `alpha`).
pub(super) fn infer_crate_specs(crate_roots: &[String]) -> Option<Vec<CrateRootSpec>> {
    let mut specs = Vec::with_capacity(crate_roots.len());
    let mut used_names = BTreeSet::new();
    for root in crate_roots {
        let inferred = infer_crate_name_from_root(root);
        if inferred.is_empty() || !used_names.insert(inferred.clone()) {
            return None;
        }
        specs.push(CrateRootSpec {
            crate_name: inferred,
            root_path: root.clone(),
        });
    }
    Some(specs)
}

fn infer_crate_name_from_root(root: &str) -> String {
    let parts = root.split('/').collect::<Vec<_>>();
    if let Some(src_pos) = parts.iter().rposition(|&seg| seg == "src")
        && src_pos > 0
        && let Some(&dir_name) = parts.get(src_pos - 1)
    {
        let base = dir_name.replace('-', "_");
        let stem = parts
            .last()
            .and_then(|file| file.strip_suffix(".rs"))
            .unwrap_or("lib");
        if stem == "main" {
            return format!("{base}_bin");
        }
        return base;
    }
    parts
        .last()
        .and_then(|file| file.strip_suffix(".rs"))
        .unwrap_or("crate_root")
        .replace('-', "_")
}

#[derive(Debug, Clone)]
struct ImportBinding {
    target: String,
    visibility: ItemVisibility,
}

#[derive(Debug, Clone)]
struct WorkspaceModule {
    crate_name: String,
    visibility: ItemVisibility,
    items: Vec<Item>,
    imports: BTreeMap<String, ImportBinding>,
}

#[derive(Debug, Clone)]
struct WorkspaceTypeEntry {
    scope: String,
    visibility: ItemVisibility,
    definition: TypeDef,
    named_fields: BTreeMap<String, Type>,
}

#[derive(Clone, Copy)]
struct WorkspaceIndex<'a> {
    modules: &'a BTreeMap<String, WorkspaceModule>,
    known_crates: &'a BTreeSet<String>,
    type_entries: &'a BTreeMap<String, WorkspaceTypeEntry>,
    type_names: &'a BTreeSet<String>,
}

#[derive(Debug, Clone)]
enum CallSite {
    Path {
        raw_path: String,
        is_self_assoc: bool,
    },
    Method {
        receiver_type: Option<String>,
        method_name: String,
    },
}

#[derive(Debug, Clone)]
struct WorkspaceFnEntry {
    crate_name: String,
    scope: String,
    owner_type: Option<String>,
    visibility: ItemVisibility,
    local_frame_bytes: usize,
    arg_slots_bytes: usize,
    call_sites: Vec<CallSite>,
}

struct FnAnalysisEnv<'a> {
    index: WorkspaceIndex<'a>,
    abi: TargetAbi,
    limit: usize,
    scope_type_defs: &'a BTreeMap<String, TypeDef>,
    qualified_struct_fields: &'a BTreeMap<String, BTreeMap<String, String>>,
    fn_names: &'a BTreeSet<String>,
    fn_return_types: &'a BTreeMap<String, String>,
}

struct FnTargetMeta<'a> {
    symbol: &'a str,
    crate_name: &'a str,
    scope: &'a str,
    owner_type: Option<&'a str>,
    current_self_ty: Option<&'a Type>,
    visibility: ItemVisibility,
}

/// Verifies a multi-crate Rust-0 workspace, reconstructing the full cross-crate
/// call graph (with `pub` / `pub(crate)` visibility enforcement, method receiver
/// type resolution, and target-ABI layout), detecting any cross-module or
/// cross-crate cycles via Tarjan SCC, and accumulating exact reverse-topological
/// local-frame + call-overhead bounds into an auditable [`StackBoundEvidence`].
pub fn verify_rust0_workspace(
    sources: &BTreeMap<String, String>,
    crate_specs: &[CrateRootSpec],
    cfg: Rust0Config,
) -> Result<StackBoundEvidence, Vec<AstViolation>> {
    let rust_sources = sources
        .iter()
        .filter(|(path, _)| path.ends_with(".rs"))
        .map(|(path, source)| (path.clone(), source.as_str()))
        .collect::<BTreeMap<_, _>>();

    let mut parsed_sources = BTreeMap::new();
    for (path, source) in &rust_sources {
        validate_virtual_rust_path(path)?;
        let file = syn::parse_file(source).map_err(|err| {
            vec![AstViolation {
                code: ERR_W2_PARSE,
                context: path.clone(),
                detail: format!("syn::parse_file failed: {err}"),
            }]
        })?;
        parsed_sources.insert(path.clone(), file);
    }

    verify_rust0_workspace_parsed(&parsed_sources, crate_specs, cfg)
}

pub(super) fn verify_rust0_workspace_parsed(
    parsed_sources: &BTreeMap<String, syn::File>,
    crate_specs: &[CrateRootSpec],
    cfg: Rust0Config,
) -> Result<StackBoundEvidence, Vec<AstViolation>> {
    let limit = cfg.effective_max_stack_bytes().map_err(|msg| {
        vec![AstViolation {
            code: ERR_LIMIT_STACK_LAW,
            context: "<policy>".to_owned(),
            detail: msg.to_owned(),
        }]
    })?;
    let abi = cfg.target_abi;
    let metrics = abi.metrics();

    if crate_specs.is_empty() {
        return Err(vec![module_tree_violation(
            "<workspace>",
            "workspace verification requires at least one declared crate root",
        )]);
    }

    let mut seen_roots = BTreeSet::new();
    let mut seen_crates = BTreeSet::new();
    let mut known_crates = BTreeSet::new();
    let mut reachable_files = BTreeSet::new();
    let mut verified_index_calls = 0usize;
    let mut modules: BTreeMap<String, WorkspaceModule> = BTreeMap::new();

    for spec in crate_specs {
        if spec.crate_name.is_empty() || spec.crate_name.contains("::") {
            return Err(vec![module_tree_violation(
                &spec.root_path,
                format!("invalid crate name `{}`", spec.crate_name),
            )]);
        }
        if !seen_crates.insert(spec.crate_name.as_str()) {
            return Err(vec![module_tree_violation(
                &spec.crate_name,
                "duplicate crate name in workspace specification",
            )]);
        }
        validate_virtual_rust_path(&spec.root_path)?;
        if !seen_roots.insert(spec.root_path.as_str()) {
            return Err(vec![module_tree_violation(
                &spec.root_path,
                "the crate root was declared more than once",
            )]);
        }
        let root_file = parsed_sources.get(&spec.root_path).ok_or_else(|| {
            vec![module_tree_violation(
                &spec.root_path,
                "the declared crate root is missing from the generated source tree",
            )]
        })?;
        let mut visited_for_root = BTreeSet::new();
        visited_for_root.insert(spec.root_path.clone());
        let module_dir = parent_virtual_path(&spec.root_path);
        resolve_external_modules(
            &root_file.items,
            &module_dir,
            &spec.root_path,
            parsed_sources,
            &mut visited_for_root,
        )?;

        for source_path in &visited_for_root {
            let file = parsed_sources.get(source_path).ok_or_else(|| {
                vec![module_tree_violation(
                    source_path,
                    "resolved Rust source disappeared from the parsed tree",
                )]
            })?;
            let is_host_main =
                source_path == &spec.root_path && source_path.rsplit('/').next() == Some("main.rs");
            let mut visitor = tree_stack::rule_visitor(cfg, is_host_main)?;
            visitor.visit_file(file);
            if !visitor.violations.is_empty() {
                for violation in &mut visitor.violations {
                    violation.context = format!("{source_path}: {}", violation.context);
                }
                return Err(visitor.violations);
            }
            verified_index_calls =
                verified_index_calls.saturating_add(visitor.verified_index_calls);
        }

        collect_workspace_modules(
            &root_file.items,
            &spec.crate_name,
            &spec.crate_name,
            ItemVisibility::Public,
            &module_dir,
            parsed_sources,
            &mut modules,
        )?;
        known_crates.insert(spec.crate_name.clone());
        reachable_files.extend(visited_for_root);
    }

    let orphan_paths = parsed_sources
        .keys()
        .filter(|path| !reachable_files.contains(*path))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if !orphan_paths.is_empty() {
        return Err(vec![module_tree_violation(
            "<workspace>",
            format!(
                "Rust source files are not reachable from any crate root: {}",
                orphan_paths.join(", ")
            ),
        )]);
    }

    // Pass 1: Collect all type definitions across all crates with visibility and named fields.
    let mut type_entries: BTreeMap<String, WorkspaceTypeEntry> = BTreeMap::new();
    for (scope, module) in &modules {
        let mut local_seen = BTreeSet::new();
        for item in &module.items {
            let extracted = match item {
                Item::Struct(st) => Some((
                    st.ident.to_string(),
                    parse_visibility(&st.vis),
                    TypeDef::Struct(extract_field_types(&st.fields)),
                    extract_named_field_types(&st.fields),
                )),
                Item::Enum(en) => Some((
                    en.ident.to_string(),
                    parse_visibility(&en.vis),
                    TypeDef::Enum(
                        en.variants
                            .iter()
                            .map(|v| extract_field_types(&v.fields))
                            .collect(),
                    ),
                    BTreeMap::new(),
                )),
                Item::Type(ta) => Some((
                    ta.ident.to_string(),
                    parse_visibility(&ta.vis),
                    TypeDef::Alias((*ta.ty).clone()),
                    BTreeMap::new(),
                )),
                _ => None,
            };
            if let Some((ident, visibility, definition, named_fields)) = extracted {
                if !local_seen.insert(ident.clone()) {
                    return Err(vec![module_tree_violation(
                        scope,
                        format!("duplicate type declaration `{ident}`"),
                    )]);
                }
                let canonical = format!("{scope}::{ident}");
                type_entries.insert(
                    canonical,
                    WorkspaceTypeEntry {
                        scope: scope.clone(),
                        visibility,
                        definition,
                        named_fields,
                    },
                );
            }
        }
    }

    let type_names = type_entries.keys().cloned().collect::<BTreeSet<_>>();
    let index = WorkspaceIndex {
        modules: &modules,
        known_crates: &known_crates,
        type_entries: &type_entries,
        type_names: &type_names,
    };
    let mut violations: Vec<AstViolation> = Vec::new();

    // Qualify nested type references in every type definition across crates & check visibility.
    let mut qualified_type_defs: BTreeMap<String, TypeDef> = BTreeMap::new();
    let mut qualified_struct_fields: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (canonical_name, entry) in &type_entries {
        let mut def_copy = entry.definition.clone();
        qualify_workspace_typedef(
            &mut def_copy,
            &entry.scope,
            index,
            canonical_name,
            &mut violations,
        );
        qualified_type_defs.insert(canonical_name.clone(), def_copy);

        if !entry.named_fields.is_empty() {
            let mut field_map = BTreeMap::new();
            for (fname, fty) in &entry.named_fields {
                if let Some(resolved_ty) =
                    resolve_type_key_in_scope(fty, &entry.scope, None, index)
                {
                    field_map.insert(fname.clone(), resolved_ty);
                }
            }
            qualified_struct_fields.insert(canonical_name.clone(), field_map);
        }
    }

    // Pass 2a: Collect function & impl method headers, visibilities, and return types.
    let mut fn_return_types: BTreeMap<String, String> = BTreeMap::new();
    let mut fn_visibility_map: BTreeMap<String, (String, ItemVisibility)> = BTreeMap::new();
    let mut impl_method_index: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (scope, module) in &modules {
        for item in &module.items {
            match item {
                Item::Fn(func) => {
                    let symbol = format!("{scope}::{}", func.sig.ident);
                    if fn_visibility_map.contains_key(&symbol) {
                        return Err(vec![module_tree_violation(
                            &symbol,
                            "duplicate function identity",
                        )]);
                    }
                    let vis = parse_visibility(&func.vis);
                    fn_visibility_map.insert(symbol.clone(), (scope.clone(), vis));
                    if let ReturnType::Type(_, ret_ty) = &func.sig.output
                        && let Some(ret_key) = resolve_type_key_in_scope(ret_ty, scope, None, index)
                    {
                        fn_return_types.insert(symbol, ret_key);
                    }
                }
                Item::Impl(imp) => {
                    let Type::Path(owner_path) = imp.self_ty.as_ref() else {
                        return Err(vec![module_tree_violation(
                            scope,
                            "unsupported impl owner type",
                        )]);
                    };
                    let owner_res = resolve_workspace_symbol(
                        scope,
                        &path_key(&owner_path.path),
                        index.modules,
                        index.known_crates,
                        index.type_names,
                    );
                    let owner_key = match owner_res {
                        ResolveOutcome::Found {
                            target,
                            visible: true,
                        } => target,
                        ResolveOutcome::Found {
                            target,
                            visible: false,
                        } => {
                            push_violation(
                                &mut violations,
                                scope,
                                ERR_W2_VISIBILITY,
                                format!("impl owner type `{target}` is not visible from `{scope}`"),
                            );
                            continue;
                        }
                        ResolveOutcome::NotFound => {
                            return Err(vec![module_tree_violation(
                                scope,
                                "unresolved impl owner type",
                            )]);
                        }
                    };
                    for entry in &imp.items {
                        if let syn::ImplItem::Fn(method) = entry {
                            let symbol = format!("{owner_key}::{}", method.sig.ident);
                            if fn_visibility_map.contains_key(&symbol) {
                                return Err(vec![module_tree_violation(
                                    &symbol,
                                    "ambiguous impl method identity",
                                )]);
                            }
                            let vis = parse_visibility(&method.vis);
                            fn_visibility_map.insert(symbol.clone(), (scope.clone(), vis));
                            impl_method_index
                                .entry(method.sig.ident.to_string())
                                .or_default()
                                .push(symbol.clone());
                            if let ReturnType::Type(_, ret_ty) = &method.sig.output
                                && let Some(ret_key) = resolve_type_key_in_scope(
                                    ret_ty,
                                    scope,
                                    Some(&owner_key),
                                    index,
                                )
                            {
                                fn_return_types.insert(symbol, ret_key);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let fn_names = fn_visibility_map.keys().cloned().collect::<BTreeSet<_>>();

    // Pass 2b: Estimate ABI-accurate local frames, parameter slot sizes, and typed call sites.
    let mut fn_entries: BTreeMap<String, WorkspaceFnEntry> = BTreeMap::new();
    for (scope, module) in &modules {
        let scope_type_defs =
            build_scope_type_defs(scope, module, index, &qualified_type_defs, &mut violations);
        let env = FnAnalysisEnv {
            index,
            abi,
            limit,
            scope_type_defs: &scope_type_defs,
            qualified_struct_fields: &qualified_struct_fields,
            fn_names: &fn_names,
            fn_return_types: &fn_return_types,
        };

        for item in &module.items {
            match item {
                Item::Fn(func) => {
                    let symbol = format!("{scope}::{}", func.sig.ident);
                    let meta = FnTargetMeta {
                        symbol: &symbol,
                        crate_name: &module.crate_name,
                        scope,
                        owner_type: None,
                        current_self_ty: None,
                        visibility: parse_visibility(&func.vis),
                    };
                    let entry = analyze_workspace_function(
                        &env,
                        &meta,
                        &func.sig,
                        &func.block.stmts,
                        &mut violations,
                    );
                    fn_entries.insert(symbol, entry);
                }
                Item::Impl(imp) => {
                    let Type::Path(owner_path) = imp.self_ty.as_ref() else {
                        continue;
                    };
                    let ResolveOutcome::Found {
                        target: owner_key,
                        visible: true,
                    } = resolve_workspace_symbol(
                        scope,
                        &path_key(&owner_path.path),
                        index.modules,
                        index.known_crates,
                        index.type_names,
                    )
                    else {
                        continue;
                    };
                    for impl_item in &imp.items {
                        if let syn::ImplItem::Fn(method) = impl_item {
                            let symbol = format!("{owner_key}::{}", method.sig.ident);
                            let meta = FnTargetMeta {
                                symbol: &symbol,
                                crate_name: &module.crate_name,
                                scope,
                                owner_type: Some(&owner_key),
                                current_self_ty: Some(imp.self_ty.as_ref()),
                                visibility: parse_visibility(&method.vis),
                            };
                            let entry = analyze_workspace_function(
                                &env,
                                &meta,
                                &method.sig,
                                &method.block.stmts,
                                &mut violations,
                            );
                            fn_entries.insert(symbol, entry);
                        }
                    }
                }
                Item::Const(c) => {
                    let ctx = format!("{scope}::const::{}", c.ident);
                    let ty_layout = super::estimate_type_layout_inner(
                        LayoutCtx {
                            type_defs: &scope_type_defs,
                            current_self_ty: None,
                            current_fn: &ctx,
                            max_stack_limit: limit,
                            abi,
                        },
                        &mut violations,
                        &c.ty,
                        0,
                    );
                    let total = align_up(ty_layout.size, metrics.stack_slot_align);
                    if total > limit {
                        push_violation(
                            &mut violations,
                            &ctx,
                            ERR_W2_STACK_OVERFLOW,
                            format!(
                                "const `{}` estimated size {total} B exceeds target stack policy limit {limit} B",
                                c.ident
                            ),
                        );
                    }
                }
                Item::Static(s) => {
                    let ctx = format!("{scope}::static::{}", s.ident);
                    let ty_layout = super::estimate_type_layout_inner(
                        LayoutCtx {
                            type_defs: &scope_type_defs,
                            current_self_ty: None,
                            current_fn: &ctx,
                            max_stack_limit: limit,
                            abi,
                        },
                        &mut violations,
                        &s.ty,
                        0,
                    );
                    let total = align_up(ty_layout.size, metrics.stack_slot_align);
                    if total > limit {
                        push_violation(
                            &mut violations,
                            &ctx,
                            ERR_W2_STACK_OVERFLOW,
                            format!(
                                "static `{}` estimated size {total} B exceeds target stack policy limit {limit} B",
                                s.ident
                            ),
                        );
                    }
                }
                _ => {}
            }
        }
    }

    // Pass 3: Reconstruct the full cross-crate call graph with visibility enforcement.
    let sorted_nodes: Vec<String> = fn_entries.keys().cloned().collect();
    let node_index: BTreeMap<String, usize> = sorted_nodes
        .iter()
        .enumerate()
        .map(|(i, name)| (name.clone(), i))
        .collect();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); sorted_nodes.len()];
    let mut resolved_edges_set: BTreeSet<(usize, usize)> = BTreeSet::new();

    for (caller_idx, caller_sym) in sorted_nodes.iter().enumerate() {
        let Some(caller_entry) = fn_entries.get(caller_sym) else {
            continue;
        };
        for site in &caller_entry.call_sites {
            match site {
                CallSite::Path {
                    raw_path,
                    is_self_assoc,
                } => {
                    if *is_self_assoc {
                        if let Some(owner) = &caller_entry.owner_type {
                            let target = format!("{owner}::{raw_path}");
                            if let Some(&callee_idx) = node_index.get(&target) {
                                resolved_edges_set.insert((caller_idx, callee_idx));
                            }
                        }
                        continue;
                    }
                    match resolve_workspace_symbol(
                        &caller_entry.scope,
                        raw_path,
                        index.modules,
                        index.known_crates,
                        &fn_names,
                    ) {
                        ResolveOutcome::Found {
                            target,
                            visible: path_visible,
                        } => {
                            let target_visible = path_visible
                                && check_item_visibility(
                                    &caller_entry.scope,
                                    &target,
                                    &fn_visibility_map,
                                );
                            if !target_visible {
                                push_violation(
                                    &mut violations,
                                    caller_sym,
                                    ERR_W2_VISIBILITY,
                                    format!(
                                        "call to `{target}` from `{caller_sym}` violates visibility boundary"
                                    ),
                                );
                            } else if let Some(&callee_idx) = node_index.get(&target) {
                                resolved_edges_set.insert((caller_idx, callee_idx));
                            }
                        }
                        ResolveOutcome::NotFound => {
                            if let Some((type_prefix, method_ident)) = raw_path.rsplit_once("::")
                                && let ResolveOutcome::Found {
                                    target: owner_ty,
                                    visible: ty_visible,
                                } = resolve_workspace_symbol(
                                    &caller_entry.scope,
                                    type_prefix,
                                    index.modules,
                                    index.known_crates,
                                    index.type_names,
                                )
                            {
                                let assoc_sym = format!("{owner_ty}::{method_ident}");
                                if fn_names.contains(&assoc_sym) {
                                    let method_visible = ty_visible
                                        && check_item_visibility(
                                            &caller_entry.scope,
                                            &assoc_sym,
                                            &fn_visibility_map,
                                        );
                                    if !method_visible {
                                        push_violation(
                                            &mut violations,
                                            caller_sym,
                                            ERR_W2_VISIBILITY,
                                            format!(
                                                "associated call to `{assoc_sym}` from `{caller_sym}` violates visibility boundary"
                                            ),
                                        );
                                    } else if let Some(&callee_idx) = node_index.get(&assoc_sym) {
                                        resolved_edges_set.insert((caller_idx, callee_idx));
                                    }
                                }
                            }
                        }
                    }
                }
                CallSite::Method {
                    receiver_type,
                    method_name,
                } => {
                    if let Some(recv_ty) = receiver_type {
                        let candidate = format!("{recv_ty}::{method_name}");
                        if fn_names.contains(&candidate) {
                            let visible = check_item_visibility(
                                &caller_entry.scope,
                                &candidate,
                                &fn_visibility_map,
                            );
                            if !visible {
                                push_violation(
                                    &mut violations,
                                    caller_sym,
                                    ERR_W2_VISIBILITY,
                                    format!(
                                        "method call `{candidate}` from `{caller_sym}` violates visibility boundary"
                                    ),
                                );
                            } else if let Some(&callee_idx) = node_index.get(&candidate) {
                                resolved_edges_set.insert((caller_idx, callee_idx));
                            }
                        }
                    } else if let Some(candidates) = impl_method_index.get(method_name) {
                        for cand in candidates {
                            if check_item_visibility(
                                &caller_entry.scope,
                                cand,
                                &fn_visibility_map,
                            ) && let Some(&callee_idx) = node_index.get(cand)
                            {
                                resolved_edges_set.insert((caller_idx, callee_idx));
                            }
                        }
                    }
                }
            }
        }
    }

    for &(u, v) in &resolved_edges_set {
        if let Some(list) = adj.get_mut(u) {
            list.push(v);
        }
    }

    // Pass 4: Standard Tarjan SCC cycle detection (fail-closed on any cycle).
    let tarjan_result = verify_acyclic_tarjan(&sorted_nodes, &adj, &mut violations);
    if !violations.is_empty() {
        return Err(violations);
    }
    let Some((scc_count, rev_topo_indices)) = tarjan_result else {
        return Err(violations);
    };

    // Pass 5: Reverse-topological accumulation of local frame + call overhead.
    let mut cumulative_by_idx: Vec<usize> = vec![0; sorted_nodes.len()];
    let mut functions_evidence: BTreeMap<String, FunctionStackEvidence> = BTreeMap::new();
    let mut call_edges: Vec<CallEdgeEvidence> = Vec::new();
    let mut cross_crate_edge_count = 0usize;
    let mut max_cumulative_stack_bytes = 0usize;
    let mut critical_root: Option<String> = None;

    for &(u, v) in &resolved_edges_set {
        if let (Some(u_sym), Some(v_sym)) = (sorted_nodes.get(u), sorted_nodes.get(v))
            && let (Some(u_entry), Some(v_entry)) =
                (fn_entries.get(u_sym), fn_entries.get(v_sym))
        {
            let is_cross_crate = u_entry.crate_name != v_entry.crate_name;
            if is_cross_crate {
                cross_crate_edge_count = cross_crate_edge_count.saturating_add(1);
            }
            let ret_bytes = metrics.return_address_bytes;
            let arg_bytes = v_entry.arg_slots_bytes;
            let overhead = align_up(ret_bytes.saturating_add(arg_bytes), metrics.frame_align);
            call_edges.push(CallEdgeEvidence {
                caller: u_sym.clone(),
                callee: v_sym.clone(),
                is_cross_crate,
                return_address_bytes: ret_bytes,
                arg_slots_bytes: arg_bytes,
                total_call_overhead_bytes: overhead,
            });
        }
    }

    let mut reverse_topological_order = Vec::with_capacity(rev_topo_indices.len());
    for &u in &rev_topo_indices {
        let Some(u_sym) = sorted_nodes.get(u) else {
            continue;
        };
        let Some(u_entry) = fn_entries.get(u_sym) else {
            continue;
        };
        reverse_topological_order.push(u_sym.clone());

        let mut best_callee_total = 0usize;
        let mut best_overhead = 0usize;
        let mut best_callee_cum = 0usize;
        let mut best_callee_name: Option<String> = None;

        if let Some(callees) = adj.get(u) {
            for &v in callees {
                if let Some(v_sym) = sorted_nodes.get(v)
                    && let Some(v_entry) = fn_entries.get(v_sym)
                {
                    let overhead = align_up(
                        metrics
                            .return_address_bytes
                            .saturating_add(v_entry.arg_slots_bytes),
                        metrics.frame_align,
                    );
                    let v_cum = cumulative_by_idx.get(v).copied().unwrap_or(0);
                    let edge_plus_callee = overhead.saturating_add(v_cum);
                    if edge_plus_callee > best_callee_total
                        || (edge_plus_callee == best_callee_total && best_callee_name.is_none())
                    {
                        best_callee_total = edge_plus_callee;
                        best_overhead = overhead;
                        best_callee_cum = v_cum;
                        best_callee_name = Some(v_sym.clone());
                    }
                }
            }
        }

        let total = u_entry.local_frame_bytes.saturating_add(best_callee_total);
        if let Some(slot) = cumulative_by_idx.get_mut(u) {
            *slot = total;
        }
        if total > limit {
            push_violation(
                &mut violations,
                u_sym,
                ERR_W2_STACK_OVERFLOW,
                format!(
                    "reverse-topological stack bound {total} B (local {} B + call overhead {best_overhead} B + callee {best_callee_cum} B) exceeds target stack policy limit {limit} B",
                    u_entry.local_frame_bytes
                ),
            );
        }
        if total > max_cumulative_stack_bytes {
            max_cumulative_stack_bytes = total;
            critical_root = Some(u_sym.clone());
        }

        functions_evidence.insert(
            u_sym.clone(),
            FunctionStackEvidence {
                symbol: u_sym.clone(),
                crate_name: u_entry.crate_name.clone(),
                visibility: u_entry.visibility,
                local_frame_bytes: u_entry.local_frame_bytes,
                max_callee_overhead_bytes: best_overhead,
                max_callee_cumulative_bytes: best_callee_cum,
                cumulative_stack_bytes: total,
                critical_callee: best_callee_name,
            },
        );
    }

    if !violations.is_empty() {
        return Err(violations);
    }

    let crate_names = crate_specs
        .iter()
        .map(|s| s.crate_name.clone())
        .collect::<Vec<_>>();
    let mut evidence = StackBoundEvidence {
        target_abi: abi,
        abi_metrics: metrics,
        effective_stack_limit_bytes: limit,
        crate_names,
        function_count: functions_evidence.len(),
        scc_count,
        acyclic_verified: true,
        reverse_topological_order,
        functions: functions_evidence,
        call_edges,
        cross_crate_edge_count,
        max_cumulative_stack_bytes,
        critical_root,
        verified_index_calls,
        evidence_digest_sha256: [0u8; 32],
    };
    evidence.evidence_digest_sha256 = compute_evidence_digest(&evidence);
    Ok(evidence)
}

fn parse_visibility(vis: &syn::Visibility) -> ItemVisibility {
    match vis {
        syn::Visibility::Public(_) => ItemVisibility::Public,
        syn::Visibility::Inherited => ItemVisibility::Private,
        syn::Visibility::Restricted(restricted) => {
            if restricted.path.is_ident("crate") {
                ItemVisibility::PubCrate
            } else if restricted.path.is_ident("super") {
                ItemVisibility::PubSuper
            } else if restricted.path.is_ident("self") {
                ItemVisibility::Private
            } else {
                ItemVisibility::PubCrate
            }
        }
    }
}

fn crate_of_scope(scope: &str) -> &str {
    scope.split("::").next().unwrap_or(scope)
}

fn is_scope_descendant_or_eq(child: &str, ancestor: &str) -> bool {
    child == ancestor
        || child
            .strip_prefix(ancestor)
            .is_some_and(|rest| rest.starts_with("::"))
}

fn is_visible_from(caller_scope: &str, target_scope: &str, vis: ItemVisibility) -> bool {
    match vis {
        ItemVisibility::Public => true,
        ItemVisibility::PubCrate => crate_of_scope(caller_scope) == crate_of_scope(target_scope),
        ItemVisibility::PubSuper => {
            if crate_of_scope(caller_scope) != crate_of_scope(target_scope) {
                return false;
            }
            let parent = target_scope
                .rsplit_once("::")
                .map_or(target_scope, |(p, _)| p);
            is_scope_descendant_or_eq(caller_scope, parent)
        }
        ItemVisibility::Private => is_scope_descendant_or_eq(caller_scope, target_scope),
    }
}

fn check_item_visibility(
    caller_scope: &str,
    target_symbol: &str,
    fn_visibility_map: &BTreeMap<String, (String, ItemVisibility)>,
) -> bool {
    let Some((target_scope, vis)) = fn_visibility_map.get(target_symbol) else {
        return false;
    };
    is_visible_from(caller_scope, target_scope, *vis)
}

fn collect_workspace_modules(
    items: &[Item],
    crate_name: &str,
    scope: &str,
    visibility: ItemVisibility,
    directory: &str,
    sources: &BTreeMap<String, syn::File>,
    modules: &mut BTreeMap<String, WorkspaceModule>,
) -> Result<(), Vec<AstViolation>> {
    let mut imports = BTreeMap::new();
    for item in items {
        if let Item::Use(import) = item {
            let vis = parse_visibility(&import.vis);
            collect_workspace_imports(&import.tree, "", vis, &mut imports)?;
        }
        if let Item::Mod(module) = item {
            let mod_vis = parse_visibility(&module.vis);
            let (flat, nested, child_dir) = module_file_candidates(directory, &module.ident);
            let child_items = match &module.content {
                Some((_, child)) => child,
                None => {
                    &sources
                        .get(&flat)
                        .or_else(|| sources.get(&nested))
                        .ok_or_else(|| {
                            vec![module_tree_violation(scope, "unresolved external module")]
                        })?
                        .items
                }
            };
            collect_workspace_modules(
                child_items,
                crate_name,
                &format!("{scope}::{}", module.ident),
                mod_vis,
                &child_dir,
                sources,
                modules,
            )?;
        }
    }
    if modules
        .insert(
            scope.to_owned(),
            WorkspaceModule {
                crate_name: crate_name.to_owned(),
                visibility,
                items: items.to_vec(),
                imports,
            },
        )
        .is_some()
    {
        return Err(vec![module_tree_violation(
            scope,
            "duplicate module identity",
        )]);
    }
    Ok(())
}

fn collect_workspace_imports(
    tree: &syn::UseTree,
    prefix: &str,
    visibility: ItemVisibility,
    imports: &mut BTreeMap<String, ImportBinding>,
) -> Result<(), Vec<AstViolation>> {
    let (alias, target) = match tree {
        syn::UseTree::Path(path) => {
            let next_prefix = if prefix.is_empty() {
                path.ident.to_string()
            } else {
                format!("{prefix}::{}", path.ident)
            };
            return collect_workspace_imports(&path.tree, &next_prefix, visibility, imports);
        }
        syn::UseTree::Group(group) => {
            for entry in &group.items {
                collect_workspace_imports(entry, prefix, visibility, imports)?;
            }
            return Ok(());
        }
        syn::UseTree::Name(name) if name.ident == "self" => (
            prefix.rsplit("::").next().unwrap_or(prefix).to_owned(),
            prefix.to_owned(),
        ),
        syn::UseTree::Name(name) => (
            name.ident.to_string(),
            if prefix.is_empty() {
                name.ident.to_string()
            } else {
                format!("{prefix}::{}", name.ident)
            },
        ),
        syn::UseTree::Rename(rename) => (
            rename.rename.to_string(),
            if prefix.is_empty() {
                rename.ident.to_string()
            } else {
                format!("{prefix}::{}", rename.ident)
            },
        ),
        syn::UseTree::Glob(_) => {
            return Err(vec![module_tree_violation(
                prefix,
                "wildcard imports have no closed binding set",
            )]);
        }
    };
    if imports
        .insert(alias.clone(), ImportBinding { target, visibility })
        .is_some()
    {
        return Err(vec![module_tree_violation(
            &alias,
            "ambiguous imported binding",
        )]);
    }
    Ok(())
}

enum ResolveOutcome {
    Found { target: String, visible: bool },
    NotFound,
}

fn resolve_workspace_symbol(
    scope: &str,
    raw_path: &str,
    modules: &BTreeMap<String, WorkspaceModule>,
    known_crates: &BTreeSet<String>,
    definitions: &BTreeSet<String>,
) -> ResolveOutcome {
    resolve_workspace_inner(
        scope,
        scope,
        raw_path,
        modules,
        known_crates,
        definitions,
        &mut BTreeSet::new(),
    )
}

fn check_module_chain_visibility(
    caller_scope: &str,
    owner_module: &str,
    modules: &BTreeMap<String, WorkspaceModule>,
) -> bool {
    let mut parts = owner_module.split("::");
    let Some(first) = parts.next() else {
        return true;
    };
    let mut current = first.to_owned();
    for seg in parts {
        current.push_str("::");
        current.push_str(seg);
        if let Some(m) = modules.get(&current) {
            let parent = current.rsplit_once("::").map_or(first, |(p, _)| p);
            if !is_visible_from(caller_scope, parent, m.visibility) {
                return false;
            }
        }
    }
    true
}

fn resolve_workspace_inner(
    origin_caller: &str,
    scope: &str,
    raw_path: &str,
    modules: &BTreeMap<String, WorkspaceModule>,
    known_crates: &BTreeSet<String>,
    definitions: &BTreeSet<String>,
    active: &mut BTreeSet<String>,
) -> ResolveOutcome {
    let path = raw_path.strip_prefix("::").unwrap_or(raw_path);
    let key = format!("{scope}|{path}");
    if !active.insert(key.clone()) {
        return ResolveOutcome::NotFound;
    }

    let scope_crate = crate_of_scope(scope);
    let (first, rest) = path.split_once("::").unwrap_or((path, ""));

    let candidate = match first {
        "crate" => {
            if rest.is_empty() {
                scope_crate.to_owned()
            } else {
                format!("{scope_crate}::{rest}")
            }
        }
        "self" => {
            if rest.is_empty() {
                scope.to_owned()
            } else {
                format!("{scope}::{rest}")
            }
        }
        "super" => {
            let Some((parent, _)) = scope.rsplit_once("::") else {
                active.remove(&key);
                return ResolveOutcome::NotFound;
            };
            let res = resolve_workspace_inner(
                origin_caller,
                parent,
                rest,
                modules,
                known_crates,
                definitions,
                active,
            );
            active.remove(&key);
            return res;
        }
        other if known_crates.contains(other) => path.to_owned(),
        _ => {
            if let Some(binding) = modules.get(scope).and_then(|m| m.imports.get(first)) {
                let import_path = if rest.is_empty() {
                    binding.target.clone()
                } else {
                    format!("{}::{rest}", binding.target)
                };
                let binding_visible = is_visible_from(origin_caller, scope, binding.visibility);
                let inner = resolve_workspace_inner(
                    scope,
                    scope,
                    &import_path,
                    modules,
                    known_crates,
                    definitions,
                    active,
                );
                active.remove(&key);
                return match inner {
                    ResolveOutcome::Found { target, visible } => ResolveOutcome::Found {
                        target,
                        visible: visible && binding_visible,
                    },
                    ResolveOutcome::NotFound => ResolveOutcome::NotFound,
                };
            }
            format!("{scope}::{path}")
        }
    };

    let outcome = if definitions.contains(&candidate) {
        let owner_mod = candidate.rsplit_once("::").map_or(scope, |(m, _)| m);
        let chain_ok = check_module_chain_visibility(origin_caller, owner_mod, modules);
        ResolveOutcome::Found {
            target: candidate,
            visible: chain_ok,
        }
    } else if let Some((owner, tail)) = candidate.rsplit_once("::")
        && let Some(owner_mod) = modules.get(owner)
        && let Some(reexport) = owner_mod.imports.get(tail)
    {
        let chain_ok = check_module_chain_visibility(origin_caller, owner, modules);
        let reexport_vis = is_visible_from(origin_caller, owner, reexport.visibility);
        match resolve_workspace_inner(
            owner,
            owner,
            &reexport.target,
            modules,
            known_crates,
            definitions,
            active,
        ) {
            ResolveOutcome::Found { target, visible } => ResolveOutcome::Found {
                target,
                visible: visible && chain_ok && reexport_vis,
            },
            ResolveOutcome::NotFound => ResolveOutcome::NotFound,
        }
    } else {
        ResolveOutcome::NotFound
    };

    active.remove(&key);
    outcome
}

fn extract_named_field_types(fields: &Fields) -> BTreeMap<String, Type> {
    let mut map = BTreeMap::new();
    if let Fields::Named(named) = fields {
        for f in &named.named {
            if let Some(ident) = &f.ident {
                map.insert(ident.to_string(), f.ty.clone());
            }
        }
    }
    map
}

fn qualify_workspace_typedef(
    definition: &mut TypeDef,
    scope: &str,
    index: WorkspaceIndex<'_>,
    context: &str,
    violations: &mut Vec<AstViolation>,
) {
    match definition {
        TypeDef::Struct(fields) => {
            for f in fields {
                qualify_workspace_type(f, scope, index, context, violations);
            }
        }
        TypeDef::Enum(variants) => {
            for v in variants {
                for f in v {
                    qualify_workspace_type(f, scope, index, context, violations);
                }
            }
        }
        TypeDef::Alias(ty) => {
            qualify_workspace_type(ty, scope, index, context, violations);
        }
    }
}

fn qualify_workspace_type(
    ty: &mut Type,
    scope: &str,
    index: WorkspaceIndex<'_>,
    context: &str,
    violations: &mut Vec<AstViolation>,
) {
    match ty {
        Type::Path(tp) => {
            if let Some(last) = tp.path.segments.last_mut()
                && let syn::PathArguments::AngleBracketed(ab) = &mut last.arguments
            {
                for arg in &mut ab.args {
                    if let syn::GenericArgument::Type(inner) = arg {
                        qualify_workspace_type(inner, scope, index, context, violations);
                    }
                }
            }
            let spelling = path_key(&tp.path);
            if let ResolveOutcome::Found { target, visible } = resolve_workspace_symbol(
                scope,
                &spelling,
                index.modules,
                index.known_crates,
                index.type_names,
            ) {
                let item_ok = index
                    .type_entries
                    .get(&target)
                    .is_some_and(|e| is_visible_from(scope, &e.scope, e.visibility));
                if !(visible && item_ok) {
                    push_violation(
                        violations,
                        context,
                        ERR_W2_VISIBILITY,
                        format!(
                            "type `{target}` referenced in `{context}` is not visible from `{scope}`"
                        ),
                    );
                }
                let args = tp.path.segments.last().map(|s| s.arguments.clone());
                if let Ok(mut replacement) = syn::parse_str::<syn::Path>(&target) {
                    if let Some(seg) = replacement.segments.last_mut()
                        && let Some(a) = args
                    {
                        seg.arguments = a;
                    }
                    tp.path = replacement;
                }
            }
        }
        Type::Array(arr) => qualify_workspace_type(&mut arr.elem, scope, index, context, violations),
        Type::Tuple(tup) => {
            for elem in &mut tup.elems {
                qualify_workspace_type(elem, scope, index, context, violations);
            }
        }
        Type::Reference(r) => {
            qualify_workspace_type(&mut r.elem, scope, index, context, violations);
        }
        Type::Paren(p) => qualify_workspace_type(&mut p.elem, scope, index, context, violations),
        Type::Group(g) => qualify_workspace_type(&mut g.elem, scope, index, context, violations),
        _ => {}
    }
}

fn build_scope_type_defs(
    scope: &str,
    module: &WorkspaceModule,
    index: WorkspaceIndex<'_>,
    qualified_type_defs: &BTreeMap<String, TypeDef>,
    violations: &mut Vec<AstViolation>,
) -> BTreeMap<String, TypeDef> {
    let mut defs = qualified_type_defs.clone();
    let prefix = format!("{scope}::");
    for (canonical, td) in qualified_type_defs {
        if let Some(local) = canonical.strip_prefix(&prefix)
            && !local.contains("::")
        {
            defs.insert(local.to_owned(), td.clone());
        }
    }
    for alias in module.imports.keys() {
        if let ResolveOutcome::Found { target, visible } = resolve_workspace_symbol(
            scope,
            alias,
            index.modules,
            index.known_crates,
            index.type_names,
        ) && let Some(td) = qualified_type_defs.get(&target)
        {
            let item_ok = index
                .type_entries
                .get(&target)
                .is_some_and(|e| is_visible_from(scope, &e.scope, e.visibility));
            if visible && item_ok {
                defs.insert(alias.clone(), td.clone());
            } else {
                push_violation(
                    violations,
                    scope,
                    ERR_W2_VISIBILITY,
                    format!("imported type `{target}` in `{scope}` violates visibility boundary"),
                );
            }
        }
    }

    struct PathBinder<'a> {
        scope: &'a str,
        index: WorkspaceIndex<'a>,
        qualified_type_defs: &'a BTreeMap<String, TypeDef>,
        bindings: &'a mut BTreeMap<String, TypeDef>,
        violations: &'a mut Vec<AstViolation>,
    }
    impl<'ast> Visit<'ast> for PathBinder<'_> {
        fn visit_item_mod(&mut self, _: &'ast syn::ItemMod) {}
        fn visit_path(&mut self, path: &'ast syn::Path) {
            let spelling = path_key(path);
            if !self.bindings.contains_key(&spelling)
                && let ResolveOutcome::Found { target, visible } = resolve_workspace_symbol(
                    self.scope,
                    &spelling,
                    self.index.modules,
                    self.index.known_crates,
                    self.index.type_names,
                )
                && let Some(td) = self.qualified_type_defs.get(&target)
            {
                let item_ok = self
                    .index
                    .type_entries
                    .get(&target)
                    .is_some_and(|e| is_visible_from(self.scope, &e.scope, e.visibility));
                if visible && item_ok {
                    self.bindings.insert(spelling, td.clone());
                } else {
                    push_violation(
                        self.violations,
                        self.scope,
                        ERR_W2_VISIBILITY,
                        format!(
                            "type `{target}` referenced as `{spelling}` in `{}` violates visibility boundary",
                            self.scope
                        ),
                    );
                }
            }
            syn::visit::visit_path(self, path);
        }
    }

    let mut binder = PathBinder {
        scope,
        index,
        qualified_type_defs,
        bindings: &mut defs,
        violations,
    };
    for item in &module.items {
        binder.visit_item(item);
    }
    defs
}

fn resolve_type_key_in_scope(
    ty: &Type,
    scope: &str,
    owner_type: Option<&str>,
    index: WorkspaceIndex<'_>,
) -> Option<String> {
    match ty {
        Type::Reference(r) => resolve_type_key_in_scope(&r.elem, scope, owner_type, index),
        Type::Paren(p) => resolve_type_key_in_scope(&p.elem, scope, owner_type, index),
        Type::Group(g) => resolve_type_key_in_scope(&g.elem, scope, owner_type, index),
        Type::Path(tp) => {
            let key = path_key(&tp.path);
            if key == "Self" {
                return owner_type.map(ToOwned::to_owned);
            }
            if let ResolveOutcome::Found { target, visible } = resolve_workspace_symbol(
                scope,
                &key,
                index.modules,
                index.known_crates,
                index.type_names,
            ) {
                let item_ok = index
                    .type_entries
                    .get(&target)
                    .is_some_and(|e| is_visible_from(scope, &e.scope, e.visibility));
                if visible && item_ok {
                    return Some(target);
                }
            }
            None
        }
        _ => None,
    }
}

fn bind_pat_ident(pat: &Pat) -> Option<String> {
    match pat {
        Pat::Ident(pi) => Some(pi.ident.to_string()),
        Pat::Type(pt) => bind_pat_ident(&pt.pat),
        Pat::Reference(pr) => bind_pat_ident(&pr.pat),
        Pat::Paren(pp) => bind_pat_ident(&pp.pat),
        _ => None,
    }
}

struct FnBodyScanner<'a> {
    env: &'a FnAnalysisEnv<'a>,
    meta: &'a FnTargetMeta<'a>,
    var_types: BTreeMap<String, String>,
    call_sites: Vec<CallSite>,
    violations: &'a mut Vec<AstViolation>,
}

impl FnBodyScanner<'_> {
    fn infer_expr_type(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Path(ep) => {
                if ep.path.segments.len() == 1
                    && let Some(seg) = ep.path.segments.first()
                {
                    let name = seg.ident.to_string();
                    if name == "self" {
                        return self.meta.owner_type.map(ToOwned::to_owned);
                    }
                    return self.var_types.get(&name).cloned();
                }
                None
            }
            Expr::Reference(r) => self.infer_expr_type(&r.expr),
            Expr::Unary(u) => self.infer_expr_type(&u.expr),
            Expr::Paren(p) => self.infer_expr_type(&p.expr),
            Expr::Group(g) => self.infer_expr_type(&g.expr),
            Expr::Try(t) => self.infer_expr_type(&t.expr),
            Expr::Struct(st) => {
                let spelling = path_key(&st.path);
                if spelling == "Self" {
                    return self.meta.owner_type.map(ToOwned::to_owned);
                }
                if let ResolveOutcome::Found { target, visible } = resolve_workspace_symbol(
                    self.meta.scope,
                    &spelling,
                    self.env.index.modules,
                    self.env.index.known_crates,
                    self.env.index.type_names,
                ) && visible
                {
                    return Some(target);
                }
                None
            }
            Expr::Field(ef) => {
                let base_ty = self.infer_expr_type(&ef.base)?;
                let syn::Member::Named(ident) = &ef.member else {
                    return None;
                };
                self.env
                    .qualified_struct_fields
                    .get(&base_ty)
                    .and_then(|fields| fields.get(&ident.to_string()))
                    .cloned()
            }
            Expr::Call(ec) => {
                let Expr::Path(ep) = ec.func.as_ref() else {
                    return None;
                };
                let spelling = path_key(&ep.path);
                if ep
                    .path
                    .segments
                    .first()
                    .is_some_and(|s| s.ident == "Self")
                    && let Some(last) = ep.path.segments.last()
                    && let Some(owner) = self.meta.owner_type
                {
                    let sym = format!("{owner}::{}", last.ident);
                    return self.env.fn_return_types.get(&sym).cloned();
                }
                if let ResolveOutcome::Found { target, .. } = resolve_workspace_symbol(
                    self.meta.scope,
                    &spelling,
                    self.env.index.modules,
                    self.env.index.known_crates,
                    self.env.fn_names,
                ) {
                    return self.env.fn_return_types.get(&target).cloned();
                }
                if let Some((ty_prefix, method_ident)) = spelling.rsplit_once("::")
                    && let ResolveOutcome::Found { target: owner, .. } = resolve_workspace_symbol(
                        self.meta.scope,
                        ty_prefix,
                        self.env.index.modules,
                        self.env.index.known_crates,
                        self.env.index.type_names,
                    )
                {
                    let sym = format!("{owner}::{method_ident}");
                    return self.env.fn_return_types.get(&sym).cloned();
                }
                None
            }
            Expr::MethodCall(mc) => {
                let recv_ty = self.infer_expr_type(&mc.receiver)?;
                let sym = format!("{recv_ty}::{}", mc.method);
                self.env.fn_return_types.get(&sym).cloned()
            }
            _ => None,
        }
    }

    fn scan_stmts(&mut self, stmts: &[Stmt], acc: &mut usize) {
        let slot_align = self.env.abi.metrics().stack_slot_align;
        for stmt in stmts {
            match stmt {
                Stmt::Local(local) => {
                    let annotated = match &local.pat {
                        Pat::Type(pt) => {
                            if let Some(var_name) = bind_pat_ident(&pt.pat)
                                && let Some(ty_key) = resolve_type_key_in_scope(
                                    &pt.ty,
                                    self.meta.scope,
                                    self.meta.owner_type,
                                    self.env.index,
                                )
                            {
                                self.var_types.insert(var_name, ty_key);
                            }
                            Some(
                                super::estimate_type_layout_inner(
                                    LayoutCtx {
                                        type_defs: self.env.scope_type_defs,
                                        current_self_ty: self.meta.current_self_ty,
                                        current_fn: self.meta.symbol,
                                        max_stack_limit: self.env.limit,
                                        abi: self.env.abi,
                                    },
                                    self.violations,
                                    &pt.ty,
                                    0,
                                )
                                .size,
                            )
                        }
                        _ => None,
                    };
                    let init_sz = local.init.as_ref().map(|init| {
                        if let Some(var_name) = bind_pat_ident(&local.pat)
                            && !self.var_types.contains_key(&var_name)
                            && let Some(inferred) = self.infer_expr_type(&init.expr)
                        {
                            self.var_types.insert(var_name, inferred);
                        }
                        self.scan_expr(&init.expr)
                    });
                    let slot = match (annotated, init_sz) {
                        (Some(a), Some(b)) => a.max(b),
                        (Some(a), None) => a,
                        (None, Some(b)) => b,
                        (None, None) => self.env.abi.metrics().pointer_bytes.saturating_mul(2),
                    };
                    *acc = acc.saturating_add(align_up(slot, slot_align));
                }
                Stmt::Expr(expr, _) => {
                    let temp = self.scan_expr(expr);
                    if temp > 64 {
                        *acc = acc.saturating_add(align_up(temp, slot_align));
                    }
                }
                Stmt::Item(_) | Stmt::Macro(_) => {}
            }
        }
    }

    fn scan_expr(&mut self, expr: &Expr) -> usize {
        let slot_align = self.env.abi.metrics().stack_slot_align;
        let ptr_sz = self.env.abi.metrics().pointer_bytes;
        match expr {
            Expr::Repeat(rep) => {
                let elem_sz = self.scan_expr(&rep.expr).max(1);
                match parse_usize_const(&rep.len) {
                    Some(n) => elem_sz.saturating_mul(n),
                    None => {
                        push_violation(
                            self.violations,
                            self.meta.symbol,
                            ERR_W2_STACK_OVERFLOW,
                            "non-literal array repeat length cannot be statically bounded",
                        );
                        self.env.limit.saturating_add(1)
                    }
                }
            }
            Expr::Array(arr) => {
                let mut sum = 0usize;
                for elem in &arr.elems {
                    sum = sum.saturating_add(self.scan_expr(elem).max(1));
                }
                sum
            }
            Expr::Tuple(t) => {
                let mut sum = 0usize;
                for elem in &t.elems {
                    sum = sum.saturating_add(align_up(self.scan_expr(elem), slot_align));
                }
                sum
            }
            Expr::Struct(st) => {
                let mut sum = 0usize;
                for f in &st.fields {
                    sum = sum.saturating_add(align_up(self.scan_expr(&f.expr), slot_align));
                }
                if !st.path.segments.is_empty() {
                    let named = super::estimate_named_type_layout_inner(
                        LayoutCtx {
                            type_defs: self.env.scope_type_defs,
                            current_self_ty: self.meta.current_self_ty,
                            current_fn: self.meta.symbol,
                            max_stack_limit: self.env.limit,
                            abi: self.env.abi,
                        },
                        self.violations,
                        &path_key(&st.path),
                        0,
                    )
                    .size;
                    sum.max(named)
                } else {
                    sum
                }
            }
            Expr::Call(ec) => {
                if let Expr::Path(ep) = ec.func.as_ref()
                    && let Some(last) = ep.path.segments.last()
                {
                    let is_self_assoc = ep
                        .path
                        .segments
                        .first()
                        .is_some_and(|first| first.ident == "Self");
                    let raw_path = if is_self_assoc {
                        last.ident.to_string()
                    } else {
                        path_key(&ep.path)
                    };
                    self.call_sites.push(CallSite::Path {
                        raw_path,
                        is_self_assoc,
                    });
                }
                for a in &ec.args {
                    self.scan_expr(a);
                }
                ptr_sz.saturating_mul(2)
            }
            Expr::MethodCall(mc) => {
                let recv_ty = self.infer_expr_type(&mc.receiver);
                self.call_sites.push(CallSite::Method {
                    receiver_type: recv_ty,
                    method_name: mc.method.to_string(),
                });
                self.scan_expr(&mc.receiver);
                for a in &mc.args {
                    self.scan_expr(a);
                }
                ptr_sz.saturating_mul(2)
            }
            Expr::Block(b) => {
                let mut sub = 0usize;
                self.scan_stmts(&b.block.stmts, &mut sub);
                sub
            }
            Expr::ForLoop(fl) => {
                self.scan_expr(&fl.expr);
                let mut body = 0usize;
                self.scan_stmts(&fl.body.stmts, &mut body);
                body
            }
            Expr::If(ei) => {
                self.scan_expr(&ei.cond);
                let mut then_b = 0usize;
                self.scan_stmts(&ei.then_branch.stmts, &mut then_b);
                let else_b = ei
                    .else_branch
                    .as_ref()
                    .map(|(_, e)| self.scan_expr(e))
                    .unwrap_or(0);
                then_b.max(else_b)
            }
            Expr::Match(em) => {
                self.scan_expr(&em.expr);
                let mut max_arm = 0usize;
                for arm in &em.arms {
                    let arm_sz = self.scan_expr(&arm.body);
                    max_arm = max_arm.max(arm_sz);
                }
                max_arm
            }
            Expr::Binary(b) => {
                self.scan_expr(&b.left);
                self.scan_expr(&b.right);
                ptr_sz.saturating_mul(2)
            }
            Expr::Assign(a) => {
                self.scan_expr(&a.left);
                self.scan_expr(&a.right)
            }
            Expr::Unary(u) => self.scan_expr(&u.expr),
            Expr::Reference(r) => self.scan_expr(&r.expr),
            Expr::Paren(p) => self.scan_expr(&p.expr),
            Expr::Group(g) => self.scan_expr(&g.expr),
            Expr::Try(t) => self.scan_expr(&t.expr),
            Expr::Cast(c) => self.scan_expr(&c.expr),
            Expr::Field(f) => self.scan_expr(&f.base),
            Expr::Return(r) => r.expr.as_ref().map(|e| self.scan_expr(e)).unwrap_or(0),
            Expr::Lit(l) => match &l.lit {
                syn::Lit::Bool(_) | syn::Lit::Byte(_) => 1,
                syn::Lit::Char(_) => 4,
                syn::Lit::Int(li) => match li.suffix() {
                    "u8" | "i8" => 1,
                    "u16" | "i16" => 2,
                    "u32" | "i32" => 4,
                    "u128" | "i128" => 16,
                    _ => 8,
                },
                syn::Lit::Float(_) => 8,
                syn::Lit::Str(_) => ptr_sz.saturating_mul(2),
                syn::Lit::ByteStr(bs) => bs.value().len(),
                _ => ptr_sz,
            },
            _ => ptr_sz,
        }
    }
}

fn analyze_workspace_function(
    env: &FnAnalysisEnv<'_>,
    meta: &FnTargetMeta<'_>,
    sig: &Signature,
    stmts: &[Stmt],
    violations: &mut Vec<AstViolation>,
) -> WorkspaceFnEntry {
    let metrics = env.abi.metrics();
    let mut local_total = metrics.prologue_saved_regs_bytes;
    let mut arg_slots_bytes = 0usize;
    let mut var_types = BTreeMap::new();

    for arg in &sig.inputs {
        let sz = match arg {
            FnArg::Receiver(r) => {
                if let Some(owner) = meta.owner_type {
                    var_types.insert("self".to_owned(), owner.to_owned());
                }
                if matches!(r.kind, ReceiverKind::Reference(..)) {
                    metrics.pointer_bytes
                } else if let Some(self_ty) = meta.current_self_ty {
                    super::estimate_type_layout_inner(
                        LayoutCtx {
                            type_defs: env.scope_type_defs,
                            current_self_ty: meta.current_self_ty,
                            current_fn: meta.symbol,
                            max_stack_limit: env.limit,
                            abi: env.abi,
                        },
                        violations,
                        self_ty,
                        0,
                    )
                    .size
                } else {
                    push_violation(
                        violations,
                        meta.symbol,
                        ERR_W2_UNKNOWN_TYPE_SIZE,
                        "by-value `self` receiver has unknown stack size in Rust-0 (Wall 2 C-16 fail-closed)",
                    );
                    0
                }
            }
            FnArg::Typed(pt) => {
                if let Some(var_name) = bind_pat_ident(&pt.pat)
                    && let Some(ty_key) = resolve_type_key_in_scope(
                        &pt.ty,
                        meta.scope,
                        meta.owner_type,
                        env.index,
                    )
                {
                    var_types.insert(var_name, ty_key);
                }
                super::estimate_type_layout_inner(
                    LayoutCtx {
                        type_defs: env.scope_type_defs,
                        current_self_ty: meta.current_self_ty,
                        current_fn: meta.symbol,
                        max_stack_limit: env.limit,
                        abi: env.abi,
                    },
                    violations,
                    &pt.ty,
                    0,
                )
                .size
            }
        };
        let aligned_slot = align_up(sz, metrics.stack_slot_align);
        arg_slots_bytes = arg_slots_bytes.saturating_add(aligned_slot);
        local_total = local_total.saturating_add(aligned_slot);
    }

    if let ReturnType::Type(_, ret_ty) = &sig.output {
        let ret_sz = super::estimate_type_layout_inner(
            LayoutCtx {
                type_defs: env.scope_type_defs,
                current_self_ty: meta.current_self_ty,
                current_fn: meta.symbol,
                max_stack_limit: env.limit,
                abi: env.abi,
            },
            violations,
            ret_ty,
            0,
        )
        .size;
        local_total = local_total.saturating_add(align_up(ret_sz, metrics.stack_slot_align));
    }

    let mut scanner = FnBodyScanner {
        env,
        meta,
        var_types,
        call_sites: Vec::new(),
        violations,
    };
    let mut body_bytes = 0usize;
    scanner.scan_stmts(stmts, &mut body_bytes);
    let call_sites = scanner.call_sites;

    local_total = align_up(local_total.saturating_add(body_bytes), metrics.frame_align);
    if local_total > env.limit {
        push_violation(
            violations,
            meta.symbol,
            ERR_W2_STACK_OVERFLOW,
            format!(
                "function `{}` estimated local frame {local_total} B exceeds target stack policy limit {} B",
                meta.symbol, env.limit
            ),
        );
    }

    WorkspaceFnEntry {
        crate_name: meta.crate_name.to_owned(),
        scope: meta.scope.to_owned(),
        owner_type: meta.owner_type.map(ToOwned::to_owned),
        visibility: meta.visibility,
        local_frame_bytes: local_total,
        arg_slots_bytes,
        call_sites,
    }
}

fn compute_evidence_digest(evidence: &StackBoundEvidence) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update((DOMAIN_STACK_BOUND_EVIDENCE_V1.len() as u16).to_le_bytes());
    h.update(DOMAIN_STACK_BOUND_EVIDENCE_V1);
    h.update([evidence.target_abi.tag_byte()]);
    h.update((evidence.effective_stack_limit_bytes as u64).to_le_bytes());
    h.update((evidence.crate_names.len() as u32).to_le_bytes());
    for name in &evidence.crate_names {
        h.update((name.len() as u32).to_le_bytes());
        h.update(name.as_bytes());
    }
    h.update((evidence.reverse_topological_order.len() as u32).to_le_bytes());
    for sym in &evidence.reverse_topological_order {
        h.update((sym.len() as u32).to_le_bytes());
        h.update(sym.as_bytes());
    }
    h.update((evidence.functions.len() as u32).to_le_bytes());
    for (sym, f) in &evidence.functions {
        h.update((sym.len() as u32).to_le_bytes());
        h.update(sym.as_bytes());
        h.update([f.visibility.tag_byte()]);
        h.update((f.local_frame_bytes as u64).to_le_bytes());
        h.update((f.max_callee_overhead_bytes as u64).to_le_bytes());
        h.update((f.max_callee_cumulative_bytes as u64).to_le_bytes());
        h.update((f.cumulative_stack_bytes as u64).to_le_bytes());
    }
    h.update((evidence.call_edges.len() as u32).to_le_bytes());
    for edge in &evidence.call_edges {
        h.update((edge.caller.len() as u32).to_le_bytes());
        h.update(edge.caller.as_bytes());
        h.update((edge.callee.len() as u32).to_le_bytes());
        h.update(edge.callee.as_bytes());
        h.update([u8::from(edge.is_cross_crate)]);
        h.update((edge.return_address_bytes as u64).to_le_bytes());
        h.update((edge.arg_slots_bytes as u64).to_le_bytes());
        h.update((edge.total_call_overhead_bytes as u64).to_le_bytes());
    }
    h.update((evidence.max_cumulative_stack_bytes as u64).to_le_bytes());
    h.finalize().into()
}

#[cfg(test)]
mod cross_crate_wall2_tests {
    use super::{
        CrateRootSpec, ItemVisibility, Rust0Config, TargetAbi, verify_rust0_workspace,
    };
    use crate::error_codes::{
        ERR_W2_CALL_CYCLE, ERR_W2_RECURSION, ERR_W2_STACK_OVERFLOW, ERR_W2_VISIBILITY,
    };
    use std::collections::BTreeMap;

    fn tree(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn spec(crate_name: &str, root_path: &str) -> CrateRootSpec {
        CrateRootSpec {
            crate_name: crate_name.to_owned(),
            root_path: root_path.to_owned(),
        }
    }

    #[test]
    fn rejects_cross_crate_mutual_and_three_hop_tarjan_scc_cycles() {
        let two_crate_cycle = tree(&[
            (
                "crates/alpha/src/lib.rs",
                "pub fn ping(n: u64) -> u64 { if n == 0 { 0 } else { beta::pong(n.saturating_sub(1)) } }",
            ),
            (
                "crates/beta/src/lib.rs",
                "pub fn pong(n: u64) -> u64 { if n == 0 { 0 } else { alpha::ping(n.saturating_sub(1)) } }",
            ),
        ]);
        let specs = vec![
            spec("alpha", "crates/alpha/src/lib.rs"),
            spec("beta", "crates/beta/src/lib.rs"),
        ];
        let errs = verify_rust0_workspace(&two_crate_cycle, &specs, Rust0Config::strict_core_m0())
            .expect_err("2-crate mutual recursion must be rejected by Tarjan SCC");
        assert!(errs.iter().any(|v| v.code == ERR_W2_RECURSION));
        assert!(errs.iter().any(|v| v.code == ERR_W2_CALL_CYCLE));

        let three_crate_cycle = tree(&[
            (
                "crates/c1/src/lib.rs",
                "pub fn f1(x: u64) -> Result<u64, GiftFailure<u8>> { c2::f2(x) }",
            ),
            (
                "crates/c2/src/lib.rs",
                "pub fn f2(x: u64) -> Result<u64, GiftFailure<u8>> { let v = c3::f3(x)?; Ok(v) }",
            ),
            (
                "crates/c3/src/lib.rs",
                "pub fn f3(x: u64) -> Result<u64, GiftFailure<u8>> { c1::f1(x) }",
            ),
        ]);
        let specs3 = vec![
            spec("c1", "crates/c1/src/lib.rs"),
            spec("c2", "crates/c2/src/lib.rs"),
            spec("c3", "crates/c3/src/lib.rs"),
        ];
        let errs3 =
            verify_rust0_workspace(&three_crate_cycle, &specs3, Rust0Config::strict_core_m0())
                .expect_err("3-crate cycle through `?` propagation must be rejected by Tarjan SCC");
        assert!(errs3.iter().any(|v| v.code == ERR_W2_RECURSION));
        assert!(errs3.iter().any(|v| v.code == ERR_W2_CALL_CYCLE));
    }

    #[test]
    fn accumulates_reverse_topological_frame_and_call_overhead_with_auditable_evidence() {
        let files = tree(&[
            (
                "crates/math_core/src/lib.rs",
                "pub fn leaf(a: u64, b: u64) -> u64 { a.saturating_add(b) }",
            ),
            (
                "crates/app_host/src/lib.rs",
                r#"
                pub fn entry(x: u64) -> u64 {
                    let buf: [u8; 64] = [0u8; 64];
                    let _ = buf;
                    math_core::leaf(x, 1)
                }
                "#,
            ),
        ]);
        let specs = vec![
            spec("math_core", "crates/math_core/src/lib.rs"),
            spec("app_host", "crates/app_host/src/lib.rs"),
        ];

        let ev_lp64 = verify_rust0_workspace(&files, &specs, Rust0Config::strict_core_m0())
            .expect("acyclic cross-crate DAG must produce StackBoundEvidence");
        assert!(ev_lp64.acyclic_verified);
        assert_eq!(ev_lp64.function_count, 2);
        assert_eq!(ev_lp64.scc_count, 2);
        assert_eq!(ev_lp64.cross_crate_edge_count, 1);
        assert_eq!(ev_lp64.call_edges.len(), 1);
        assert_eq!(ev_lp64.critical_root.as_deref(), Some("app_host::entry"));

        let leaf_pos = ev_lp64
            .reverse_topological_order
            .iter()
            .position(|s| s == "math_core::leaf")
            .expect("leaf present in reverse topological order");
        let entry_pos = ev_lp64
            .reverse_topological_order
            .iter()
            .position(|s| s == "app_host::entry")
            .expect("entry present in reverse topological order");
        assert!(
            leaf_pos < entry_pos,
            "callee must precede caller in reverse topological order"
        );

        let leaf_ev = &ev_lp64.functions["math_core::leaf"];
        let entry_ev = &ev_lp64.functions["app_host::entry"];
        let edge_ev = &ev_lp64.call_edges[0];
        assert_eq!(leaf_ev.local_frame_bytes, 96);
        assert_eq!(leaf_ev.cumulative_stack_bytes, 96);
        assert_eq!(edge_ev.return_address_bytes, 8);
        assert_eq!(edge_ev.arg_slots_bytes, 16);
        assert_eq!(edge_ev.total_call_overhead_bytes, 32);
        assert_eq!(entry_ev.local_frame_bytes, 160);
        assert_eq!(entry_ev.max_callee_overhead_bytes, 32);
        assert_eq!(entry_ev.max_callee_cumulative_bytes, 96);
        assert_eq!(entry_ev.cumulative_stack_bytes, 288);
        assert_eq!(ev_lp64.max_cumulative_stack_bytes, 288);
        assert_eq!(entry_ev.critical_callee.as_deref(), Some("math_core::leaf"));
        assert_eq!(leaf_ev.visibility, ItemVisibility::Public);

        // Digest must be deterministic across identical runs.
        let ev_repeat = verify_rust0_workspace(&files, &specs, Rust0Config::strict_core_m0())
            .expect("repeated run must succeed");
        assert_eq!(
            ev_lp64.evidence_digest_sha256,
            ev_repeat.evidence_digest_sha256
        );

        // Tight budget below 288 B must fail closed with ERR_W2_STACK_OVERFLOW.
        let tight_cfg = Rust0Config {
            max_stack_bytes: 256,
            ..Rust0Config::strict_core_m0()
        };
        let overflow_errs = verify_rust0_workspace(&files, &specs, tight_cfg)
            .expect_err("cumulative frame + call overhead exceeding budget must fail closed");
        assert!(
            overflow_errs
                .iter()
                .any(|v| v.code == ERR_W2_STACK_OVERFLOW && v.context == "app_host::entry")
        );

        // TargetAbi::Ilp32 yields smaller ABI-aligned frame & call overhead than LP64.
        let ev_ilp32 = verify_rust0_workspace(
            &files,
            &specs,
            Rust0Config::strict_core_m0().with_target_abi(TargetAbi::Ilp32),
        )
        .expect("ILP32 ABI verification must succeed");
        assert_eq!(ev_ilp32.target_abi, TargetAbi::Ilp32);
        assert_eq!(ev_ilp32.call_edges[0].return_address_bytes, 4);
        assert!(ev_ilp32.max_cumulative_stack_bytes < ev_lp64.max_cumulative_stack_bytes);
    }

    #[test]
    fn enforces_cross_crate_visibility_boundaries_for_pub_crate_and_private_modules() {
        let illegal_pub_crate = tree(&[
            (
                "crates/core_lib/src/lib.rs",
                "pub(crate) fn internal_secret(x: u64) -> u64 { x }",
            ),
            (
                "crates/app/src/lib.rs",
                "pub fn caller(x: u64) -> u64 { core_lib::internal_secret(x) }",
            ),
        ]);
        let specs = vec![
            spec("core_lib", "crates/core_lib/src/lib.rs"),
            spec("app", "crates/app/src/lib.rs"),
        ];
        let errs =
            verify_rust0_workspace(&illegal_pub_crate, &specs, Rust0Config::strict_core_m0())
                .expect_err("cross-crate call to pub(crate) fn must fail with E-W2-VISIBILITY");
        assert!(errs.iter().any(|v| v.code == ERR_W2_VISIBILITY));

        // Same-crate pub(crate) call and pub use re-export across crates must both pass.
        let valid_reexport = tree(&[
            (
                "crates/core_lib/src/lib.rs",
                r#"
                mod hidden {
                    pub(crate) fn inner_work(x: u64) -> u64 { x.saturating_add(1) }
                    pub fn public_api(x: u64) -> u64 { inner_work(x) }
                }
                pub use hidden::public_api;
                "#,
            ),
            (
                "crates/app/src/lib.rs",
                "pub fn caller(x: u64) -> u64 { core_lib::public_api(x) }",
            ),
        ]);
        let ev = verify_rust0_workspace(&valid_reexport, &specs, Rust0Config::strict_core_m0())
            .expect("pub use re-export and intra-crate pub(crate) call must pass");
        assert_eq!(ev.cross_crate_edge_count, 1);
        assert_eq!(ev.function_count, 3);
    }

    #[test]
    fn resolves_method_receiver_types_across_crates_without_false_cycles() {
        // Both Counter and Timer define `.step(&self)`; Timer::step calls Counter::step.
        // Accurate receiver-type resolution avoids false self-cycle on `step`.
        let files = tree(&[
            (
                "crates/core_types/src/lib.rs",
                r#"
                pub struct Counter { pub value: u64 }
                impl Counter {
                    pub fn step(&self) -> u64 { self.value.saturating_add(1) }
                }
                "#,
            ),
            (
                "crates/runner/src/lib.rs",
                r#"
                use core_types::Counter;
                pub struct Timer { pub counter: Counter }
                impl Timer {
                    pub fn step(&self) -> u64 { self.counter.step() }
                }
                "#,
            ),
        ]);
        let specs = vec![
            spec("core_types", "crates/core_types/src/lib.rs"),
            spec("runner", "crates/runner/src/lib.rs"),
        ];
        let ev = verify_rust0_workspace(&files, &specs, Rust0Config::strict_core_m0())
            .expect("distinct receiver types with identical method names must not form a false cycle");
        assert_eq!(ev.cross_crate_edge_count, 1);
        assert_eq!(ev.call_edges.len(), 1);
        assert_eq!(ev.call_edges[0].caller, "runner::Timer::step");
        assert_eq!(ev.call_edges[0].callee, "core_types::Counter::step");
    }
}
