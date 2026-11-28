//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use super::{
    ERR_MEM_STACK_CYCLE, ERR_MEM_STACK_EXCEEDED, ExtractedModel, MAX_PTR4_STACK_BYTES,
    PTR4_BYTES, ParsedDesign, ParsedField, WasiCapabilitySpec,
};

// ============================================================================
// Zero-WASI 5-Capability Resolution & Deterministic Schema Fingerprint
// ============================================================================

pub(super) fn resolve_zero_wasi_capabilities(model: &ExtractedModel) -> [WasiCapabilitySpec; 5] {
    let mut lower_signals = BTreeSet::new();
    for eff in &model.effects {
        lower_signals.insert(eff.to_ascii_lowercase());
    }
    for u in &model.uses {
        lower_signals.insert(u.to_ascii_lowercase());
    }

    let has_http = lower_signals
        .iter()
        .any(|s| s.contains("http") || s.contains("rpc") || s.contains("api") || s.contains("web"));
    let has_net_out = has_http
        || lower_signals
            .iter()
            .any(|s| s.contains("net") || s.contains("fetch") || s.contains("webhook"));
    let has_wall_clock = lower_signals
        .iter()
        .any(|s| s.contains("clock") || s.contains("time") || s.contains("wall"));
    let has_kv = lower_signals.iter().any(|s| {
        s.contains("db")
            || s.contains("kv")
            || s.contains("keyvalue")
            || s.contains("storage")
            || s.contains("store")
            || s.contains("ledger")
    });

    [
        WasiCapabilitySpec {
            id: "http_incoming",
            wasi_interface: "wasi:http/incoming-handler@0.2.0",
            mode: "export",
            enabled: has_http || !model.designs.is_empty(),
            reason: "Edge HTTP ingress handler for Gift core_m0 dispatch",
        },
        WasiCapabilitySpec {
            id: "http_outgoing",
            wasi_interface: "wasi:http/outgoing-handler@0.2.0",
            mode: "import",
            enabled: has_net_out,
            reason: "Capability-gated outbound HTTP effect execution",
        },
        WasiCapabilitySpec {
            id: "clock_monotonic",
            wasi_interface: "wasi:clocks/monotonic-clock@0.2.0",
            mode: "import",
            enabled: true,
            reason: "Deterministic logical monotonic clock feeding StepCtx",
        },
        WasiCapabilitySpec {
            id: "clock_wall",
            wasi_interface: "wasi:clocks/wall-clock@0.2.0",
            mode: "import",
            enabled: has_wall_clock,
            reason: "Read-only wall-clock timestamps when Clock effect is declared",
        },
        WasiCapabilitySpec {
            id: "keyvalue_store",
            wasi_interface: "wasi:keyvalue/store@0.2.0",
            mode: "import",
            enabled: has_kv,
            reason: "Bounded key-value persistence for state snapshots",
        },
    ]
}

pub(super) fn compute_schema_fingerprint(
    project_name: &str,
    model: &ExtractedModel,
    primary_design: &ParsedDesign,
) -> u64 {
    // Deterministic 64-bit FNV-1a over normalized schema structure.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let feed = |h: &mut u64, s: &str| {
        for &b in s.as_bytes() {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        *h ^= 0xff;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };

    feed(&mut hash, "GFI1-MULTITARGET-V1");
    feed(&mut hash, project_name);
    for module_path in &model.modules {
        feed(&mut hash, module_path);
    }
    feed(&mut hash, &primary_design.name);
    for st in &primary_design.states {
        feed(&mut hash, &st.name);
        feed(&mut hash, &st.ty);
    }
    for tr in &primary_design.transitions {
        feed(&mut hash, &tr.cmd_name);
        if let Some(ty) = &tr.param_ty {
            feed(&mut hash, ty);
        }
        if let Some(guard) = &tr.guard_raw {
            feed(&mut hash, guard);
        }
        for (target, rhs) in &tr.updates {
            feed(&mut hash, target);
            feed(&mut hash, rhs);
        }
    }
    for rec in &model.records {
        feed(&mut hash, &rec.name);
        for f in &rec.fields {
            feed(&mut hash, &f.name);
            feed(&mut hash, &f.ty);
        }
    }
    for f in &model.functions {
        feed(&mut hash, &f.name);
        for (pn, pt) in &f.params {
            feed(&mut hash, pn);
            feed(&mut hash, pt);
        }
    }
    hash
}

// ============================================================================
// 32-bit (PTR=4) Stack Budget Proof (<= 16_384 bytes)
// ============================================================================

fn type_size_align_ptr4(raw_ty: &str) -> (usize, usize) {
    let trimmed = raw_ty.trim();
    // Fixed-size array `[Elem; Count]`
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Some((elem_str, count_str)) = inner.split_once(';') {
            let (elem_sz, elem_align) = type_size_align_ptr4(elem_str);
            let count = count_str
                .trim()
                .replace('_', "")
                .parse::<usize>()
                .unwrap_or(1);
            return (elem_sz.saturating_mul(count), elem_align);
        }
    }

    match trimmed {
        "Bool" | "bool" | "u8" | "i8" => (1, 1),
        "u16" | "i16" => (2, 2),
        "u32" | "i32" | "usize" | "isize" => (PTR4_BYTES, PTR4_BYTES),
        "Int" | "i64" | "u64" | "Decimal" | "Duration" | "Timestamp" => (8, 8),
        "i128" | "u128" => (16, 8),
        "String" | "Str" | "str" => (PTR4_BYTES * 2, PTR4_BYTES),
        _ if trimmed.starts_with("Option<") => (12, 8),
        _ if trimmed.starts_with("Vec<") => (PTR4_BYTES * 3, PTR4_BYTES),
        _ => (8, 8),
    }
}

fn repr_c_struct_size_ptr4(fields: &[ParsedField]) -> usize {
    let mut offset: usize = 0;
    let mut max_align: usize = 1;

    for field in fields {
        let (sz, align) = type_size_align_ptr4(&field.ty);
        let eff_align = align.max(1);
        max_align = max_align.max(eff_align);
        let rem = offset % eff_align;
        if rem != 0 {
            offset = offset.saturating_add(eff_align - rem);
        }
        offset = offset.saturating_add(sz);
    }

    // Account for implicit `step_count: u64` field if not already declared.
    let has_step_count = fields.iter().any(|f| f.name == "step_count");
    if !has_step_count {
        let rem = offset % 8;
        if rem != 0 {
            offset = offset.saturating_add(8 - rem);
        }
        offset = offset.saturating_add(8);
        max_align = max_align.max(8);
    }

    let tail_rem = offset % max_align;
    if tail_rem != 0 {
        offset = offset.saturating_add(max_align - tail_rem);
    }
    offset
}

pub(super) fn compute_and_verify_ptr4_stack_bytes(
    model: &ExtractedModel,
    primary_design: &ParsedDesign,
) -> Result<usize, String> {
    // 1. Detect direct recursion in parsed functions (disallowed in core_m0).
    let fn_names: BTreeSet<String> = model.functions.iter().map(|f| f.name.clone()).collect();
    for func in &model.functions {
        for idx in 0..func.body_tokens.len() {
            if func.body_tokens[idx] == func.name
                && idx + 1 < func.body_tokens.len()
                && func.body_tokens[idx + 1] == "("
            {
                return Err(format!(
                    "{ERR_MEM_STACK_CYCLE}: direct recursion detected in `{}` (forbidden for PTR=4 bounded stack)",
                    func.name
                ));
            }
        }
    }

    // 2. Compute `step_in_place` frame on 32-bit target (PTR=4):
    //    - ABI prologue/epilogue & callee-saved registers: 64 bytes
    //    - 4 pointer-sized reference args (`&mut State`, `&Event`, `&StepCtx`, `&mut FixedOutbox`): 4 * PTR4_BYTES
    //    - Return value `StepDecision`: 8 bytes
    //    - Phase-1 read-only staging copy of state fields (0-byte mutation on reject): `state_size`
    //    - Guard + transition update scratch temporaries
    let state_size = repr_c_struct_size_ptr4(&primary_design.states);
    let max_event_payload = primary_design
        .transitions
        .iter()
        .filter_map(|t| t.param_ty.as_deref())
        .map(|ty| type_size_align_ptr4(ty).0)
        .max()
        .unwrap_or(0);
    let event_size = align_up(PTR4_BYTES.saturating_add(max_event_payload), 8);

    let transition_scratch: usize = primary_design
        .transitions
        .iter()
        .map(|tr| {
            let guard_cost = if tr.guard_raw.is_some() { 16 } else { 0 };
            let update_cost = tr.updates.len().saturating_mul(8);
            16usize
                .saturating_add(guard_cost)
                .saturating_add(update_cost)
        })
        .sum();

    let step_frame: usize = 64usize
        .saturating_add(4 * PTR4_BYTES)
        .saturating_add(8)
        .saturating_add(state_size)
        .saturating_add(event_size)
        .saturating_add(transition_scratch)
        .saturating_add(primary_design.invariants.len().saturating_mul(16));

    // 3. Conservative worst-case callee stack depth across parsed functions (DAG DP).
    let mut fn_frames: BTreeMap<String, usize> = BTreeMap::new();
    let mut fn_callees: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for func in &model.functions {
        let param_bytes: usize = func
            .params
            .iter()
            .map(|(_, ty)| type_size_align_ptr4(ty).0)
            .sum();
        let local_estimate = func
            .body_tokens
            .iter()
            .filter(|t| t.as_str() == "let" || t.as_str() == "var")
            .count()
            .saturating_mul(16);
        let frame = align_up(
            48usize
                .saturating_add(param_bytes)
                .saturating_add(local_estimate),
            16,
        );
        fn_frames.insert(func.name.clone(), frame);

        let mut callees = BTreeSet::new();
        for idx in 0..func.body_tokens.len() {
            if fn_names.contains(&func.body_tokens[idx])
                && idx + 1 < func.body_tokens.len()
                && func.body_tokens[idx + 1] == "("
            {
                callees.insert(func.body_tokens[idx].clone());
            }
        }
        fn_callees.insert(func.name.clone(), callees);
    }

    let mut memo: BTreeMap<String, usize> = BTreeMap::new();
    let mut visiting: BTreeSet<String> = BTreeSet::new();
    let mut max_fn_depth: usize = 0;
    for name in &fn_names {
        let depth = compute_fn_dag_stack(name, &fn_frames, &fn_callees, &mut visiting, &mut memo)?;
        if depth > max_fn_depth {
            max_fn_depth = depth;
        }
    }

    let total = align_up(step_frame.saturating_add(max_fn_depth), 16);
    if total > MAX_PTR4_STACK_BYTES {
        return Err(format!(
            "{ERR_MEM_STACK_EXCEEDED}: estimated PTR=4 stack usage {total} bytes exceeds {MAX_PTR4_STACK_BYTES}-byte limit"
        ));
    }

    Ok(total)
}

fn compute_fn_dag_stack(
    name: &str,
    frames: &BTreeMap<String, usize>,
    callees: &BTreeMap<String, BTreeSet<String>>,
    visiting: &mut BTreeSet<String>,
    memo: &mut BTreeMap<String, usize>,
) -> Result<usize, String> {
    if let Some(&cached) = memo.get(name) {
        return Ok(cached);
    }
    if !visiting.insert(name.to_owned()) {
        return Err(format!(
            "{ERR_MEM_STACK_CYCLE}: mutual recursion cycle detected involving `{name}`"
        ));
    }

    let self_frame = frames.get(name).copied().unwrap_or(48);
    let mut max_child: usize = 0;
    if let Some(children) = callees.get(name) {
        for child in children {
            let child_depth = compute_fn_dag_stack(child, frames, callees, visiting, memo)?;
            if child_depth > max_child {
                max_child = child_depth;
            }
        }
    }

    visiting.remove(name);
    let total = self_frame.saturating_add(max_child);
    memo.insert(name.to_owned(), total);
    Ok(total)
}

const fn align_up(val: usize, align: usize) -> usize {
    if align <= 1 {
        return val;
    }
    let rem = val % align;
    if rem == 0 {
        val
    } else {
        val.saturating_add(align - rem)
    }
}
