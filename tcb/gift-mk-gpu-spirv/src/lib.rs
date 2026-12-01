#![no_std]
#![forbid(unsafe_code)]

//! Tier 2 Profile: SPIR-V structured control-flow and barrier uniformity audit micro-kernel.

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 8 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(8) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Standard Khronos SPIR-V binary magic number.
pub const SPIRV_MAGIC: u32 = 0x0723_0203;
/// Minimum SPIR-V header length in 32-bit words.
pub const SPIRV_HEADER_WORDS: usize = 5;

const SPIRV_DOMAIN_TAG: &[u8] = b"GIFT-MK-GPU-SPIRV-V1\0";
const STORAGE_CLASS_WORKGROUP: u32 = 4;

const OP_TYPE_INT: u16 = 21;
const OP_TYPE_FLOAT: u16 = 22;
const OP_TYPE_VECTOR: u16 = 23;
const OP_TYPE_MATRIX: u16 = 24;
const OP_TYPE_ARRAY: u16 = 28;
const OP_TYPE_STRUCT: u16 = 30;
const OP_TYPE_POINTER: u16 = 32;
const OP_CONSTANT: u16 = 43;
const OP_FUNCTION: u16 = 54;
const OP_FUNCTION_END: u16 = 56;
const OP_FUNCTION_CALL: u16 = 57;
const OP_VARIABLE: u16 = 59;
const OP_CONTROL_BARRIER: u16 = 224;
const OP_LOOP_MERGE: u16 = 246;
const OP_SELECTION_MERGE: u16 = 247;
const OP_LABEL: u16 = 248;
const OP_BRANCH: u16 = 249;
const OP_BRANCH_CONDITIONAL: u16 = 250;
const OP_SWITCH: u16 = 251;
const OP_RETURN: u16 = 253;
const OP_RETURN_VALUE: u16 = 254;
const OP_UNREACHABLE: u16 = 255;

const MAX_TYPES: usize = 128;
const MAX_CONSTS: usize = 64;
const MAX_FUNCS: usize = 64;
const MAX_CALL_EDGES: usize = 256;
const MAX_MERGE_DEPTH: usize = 32;
const MAX_MERGE_TARGETS: usize = 128;

/// Resource limits enforced during SPIR-V audit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SpirvLimits {
    pub max_workgroup_bytes: u64,
}

impl SpirvLimits {
    pub const DEFAULT: Self = Self { max_workgroup_bytes: 32 * 1024 };
}

impl Default for SpirvLimits {
    fn default() -> Self { Self::DEFAULT }
}

/// Fail-closed rejection reasons for SPIR-V word-stream verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SpirvError {
    HeaderTooShort { len: usize },
    InvalidMagic { found: u32 },
    InvalidVersion { raw: u32 },
    InvalidBound,
    NonZeroSchema { schema: u32 },
    ZeroWordCount { word_offset: usize },
    TruncatedInstruction { word_offset: usize, declared_words: usize, remaining_words: usize },
    MalformedInstruction { word_offset: usize, opcode: u16, word_count: usize },
    IdOutOfBound { id: u32, bound: u32 },
    NestedFunction { word_offset: usize },
    UnmatchedFunctionEnd { word_offset: usize },
    UnclosedFunction { func_id: u32 },
    InstructionOutsideFunction { word_offset: usize, opcode: u16 },
    UnknownCallee { caller: u32, callee: u32 },
    RecursiveCallDetected { caller: u32, callee: u32 },
    UnknownWorkgroupType { var_id: u32, type_id: u32 },
    WorkgroupMemoryExceeded { used_bytes: u64, max_bytes: u64 },
    UnstructuredDivergentBranch { word_offset: usize },
    NonUniformBarrier { word_offset: usize, merge_depth: usize },
    TableCapacityExceeded,
}

/// Attested SPIR-V verification verdict sealed with a `gift_tcb_core::CoreReceipt`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpirvVerdict {
    pub receipt: CoreReceipt,
    pub version: u32,
    pub bound: u32,
    pub instruction_count: usize,
    pub function_count: usize,
    pub workgroup_bytes: u64,
    pub barrier_count: usize,
}

impl SpirvVerdict {
    #[must_use]
    pub const fn evidence(&self) -> EvidenceLevel { self.receipt.evidence() }
}

#[derive(Copy, Clone)]
enum TypeEntry {
    Sized { id: u32, bytes: u64 },
    Pointer { id: u32, storage_class: u32, pointee_id: u32 },
}

impl TypeEntry {
    const EMPTY: Self = Self::Sized { id: 0, bytes: 0 };
}

fn check_id(id: u32, bound: u32) -> Result<(), SpirvError> {
    if id == 0 || id >= bound { Err(SpirvError::IdOutOfBound { id, bound }) } else { Ok(()) }
}

fn require_len(ok: bool, offset: usize, opcode: u16, word_count: usize) -> Result<(), SpirvError> {
    if ok { Ok(()) } else { Err(SpirvError::MalformedInstruction { word_offset: offset, opcode, word_count }) }
}

fn require_fn(cur: Option<usize>, offset: usize, opcode: u16) -> Result<usize, SpirvError> {
    cur.ok_or(SpirvError::InstructionOutsideFunction { word_offset: offset, opcode })
}

fn push<T: Copy, const N: usize>(buf: &mut [T; N], len: &mut usize, val: T) -> Result<(), SpirvError> {
    if *len >= N { return Err(SpirvError::TableCapacityExceeded); }
    buf[*len] = val;
    *len += 1;
    Ok(())
}

fn lookup_size(types: &[TypeEntry], len: usize, id: u32) -> Option<u64> {
    types[..len].iter().find_map(|&e| match e {
        TypeEntry::Sized { id: tid, bytes } if tid == id => Some(bytes),
        _ => None,
    })
}

fn detect_call_cycle(funcs: &[u32], fn_len: usize, edges: &[(usize, u32)], e_len: usize) -> Result<(), SpirvError> {
    let mut resolved = [(0usize, 0usize); MAX_CALL_EDGES];
    for (slot, &(caller_idx, callee_id)) in resolved.iter_mut().zip(edges.iter()).take(e_len) {
        let Some(callee_idx) = funcs[..fn_len].iter().position(|&id| id == callee_id) else {
            return Err(SpirvError::UnknownCallee { caller: funcs[caller_idx], callee: callee_id });
        };
        *slot = (caller_idx, callee_idx);
    }
    let (mut color, mut stack) = ([0u8; MAX_FUNCS], [(0usize, 0usize); MAX_FUNCS]);
    for start in 0..fn_len {
        if color[start] != 0 { continue; }
        (color[start], stack[0]) = (1, (start, 0));
        let mut sp = 1usize;
        while sp > 0 {
            let (node, mut next) = stack[sp - 1];
            let mut descended = false;
            while next < e_len {
                let (from, to) = resolved[next];
                next += 1;
                if from != node { continue; }
                if color[to] == 1 {
                    return Err(SpirvError::RecursiveCallDetected { caller: funcs[from], callee: funcs[to] });
                }
                if color[to] == 0 {
                    stack[sp - 1].1 = next;
                    if sp >= MAX_FUNCS { return Err(SpirvError::TableCapacityExceeded); }
                    (color[to], stack[sp]) = (1, (to, 0));
                    sp += 1;
                    descended = true;
                    break;
                }
            }
            if !descended { color[node] = 2; sp -= 1; }
        }
    }
    Ok(())
}

/// Verifies a SPIR-V binary word stream and returns a `CoreReceipt`-attested verdict.
pub fn verify_spirv(words: &[u32], limits: SpirvLimits) -> Result<SpirvVerdict, SpirvError> {
    if words.len() < SPIRV_HEADER_WORDS { return Err(SpirvError::HeaderTooShort { len: words.len() }); }
    if words[0] != SPIRV_MAGIC { return Err(SpirvError::InvalidMagic { found: words[0] }); }
    let version = words[1];
    if (version & 0xFF00_00FF) != 0 || ((version >> 16) & 0xFF) == 0 { return Err(SpirvError::InvalidVersion { raw: version }); }
    let bound = words[3];
    if bound == 0 { return Err(SpirvError::InvalidBound); }
    if words[4] != 0 { return Err(SpirvError::NonZeroSchema { schema: words[4] }); }

    let (mut types, mut type_len) = ([TypeEntry::EMPTY; MAX_TYPES], 0usize);
    let (mut consts, mut const_len) = ([(0u32, 0u64); MAX_CONSTS], 0usize);
    let (mut funcs, mut func_len) = ([0u32; MAX_FUNCS], 0usize);
    let (mut edges, mut edge_len) = ([(0usize, 0u32); MAX_CALL_EDGES], 0usize);
    let (mut merge_stack, mut merge_depth, mut pending_merge) = ([0u32; MAX_MERGE_DEPTH], 0usize, None::<u32>);
    let (mut merge_targets, mut mt_len) = ([(0usize, 0u32); MAX_MERGE_TARGETS], 0usize);
    let (mut cur_fn, mut wg_bytes, mut inst_cnt, mut barrier_cnt) = (None::<usize>, 0u64, 0usize, 0usize);
    let wg_ovf = SpirvError::WorkgroupMemoryExceeded { used_bytes: u64::MAX, max_bytes: limits.max_workgroup_bytes };

    let mut off = SPIRV_HEADER_WORDS;
    while off < words.len() {
        let (wc, op) = ((words[off] >> 16) as usize, (words[off] & 0xFFFF) as u16);
        if wc == 0 { return Err(SpirvError::ZeroWordCount { word_offset: off }); }
        if wc > words.len() - off {
            return Err(SpirvError::TruncatedInstruction { word_offset: off, declared_words: wc, remaining_words: words.len() - off });
        }
        let inst = &words[off..off + wc];
        inst_cnt += 1;
        match op {
            OP_TYPE_INT | OP_TYPE_FLOAT => {
                require_len(wc >= 3 && inst[2] > 0, off, op, wc)?;
                check_id(inst[1], bound)?;
                push(&mut types, &mut type_len, TypeEntry::Sized { id: inst[1], bytes: u64::from(inst[2]).div_ceil(8) })?;
            }
            OP_TYPE_VECTOR | OP_TYPE_MATRIX => {
                require_len(wc == 4, off, op, wc)?;
                check_id(inst[1], bound)?;
                if let Some(elem) = lookup_size(&types, type_len, inst[2]) {
                    push(&mut types, &mut type_len, TypeEntry::Sized { id: inst[1], bytes: elem.checked_mul(u64::from(inst[3])).ok_or(wg_ovf)? })?;
                }
            }
            OP_TYPE_ARRAY => {
                require_len(wc == 4, off, op, wc)?;
                check_id(inst[1], bound)?;
                let cnt = consts[..const_len].iter().find_map(|&(c, v)| (c == inst[3]).then_some(v));
                if let (Some(elem), Some(cnt)) = (lookup_size(&types, type_len, inst[2]), cnt) {
                    push(&mut types, &mut type_len, TypeEntry::Sized { id: inst[1], bytes: elem.checked_mul(cnt).ok_or(wg_ovf)? })?;
                }
            }
            OP_TYPE_STRUCT => {
                require_len(wc >= 2, off, op, wc)?;
                check_id(inst[1], bound)?;
                let mut total = Some(0u64);
                for &m in &inst[2..] {
                    match (total, lookup_size(&types, type_len, m)) {
                        (Some(acc), Some(sz)) => total = Some(acc.checked_add(sz).ok_or(wg_ovf)?),
                        _ => { total = None; break; }
                    }
                }
                if let Some(bytes) = total { push(&mut types, &mut type_len, TypeEntry::Sized { id: inst[1], bytes })?; }
            }
            OP_TYPE_POINTER => {
                require_len(wc == 4, off, op, wc)?;
                check_id(inst[1], bound)?;
                push(&mut types, &mut type_len, TypeEntry::Pointer { id: inst[1], storage_class: inst[2], pointee_id: inst[3] })?;
            }
            OP_CONSTANT => {
                require_len(wc >= 4, off, op, wc)?;
                check_id(inst[2], bound)?;
                let val = if wc >= 5 { u64::from(inst[3]) | (u64::from(inst[4]) << 32) } else { u64::from(inst[3]) };
                push(&mut consts, &mut const_len, (inst[2], val))?;
            }
            OP_VARIABLE => {
                require_len(wc >= 4, off, op, wc)?;
                check_id(inst[2], bound)?;
                if inst[3] == STORAGE_CLASS_WORKGROUP {
                    let pt = types[..type_len].iter().find_map(|&e| match e {
                        TypeEntry::Pointer { id, storage_class: STORAGE_CLASS_WORKGROUP, pointee_id } if id == inst[1] => Some(pointee_id),
                        _ => None,
                    }).ok_or(SpirvError::UnknownWorkgroupType { var_id: inst[2], type_id: inst[1] })?;
                    let sz = lookup_size(&types, type_len, pt).ok_or(SpirvError::UnknownWorkgroupType { var_id: inst[2], type_id: pt })?;
                    wg_bytes = wg_bytes.checked_add(sz).ok_or(wg_ovf)?;
                    if wg_bytes > limits.max_workgroup_bytes {
                        return Err(SpirvError::WorkgroupMemoryExceeded { used_bytes: wg_bytes, max_bytes: limits.max_workgroup_bytes });
                    }
                }
            }
            OP_FUNCTION => {
                require_len(wc == 5, off, op, wc)?;
                if cur_fn.is_some() { return Err(SpirvError::NestedFunction { word_offset: off }); }
                check_id(inst[2], bound)?;
                let idx = func_len;
                push(&mut funcs, &mut func_len, inst[2])?;
                (cur_fn, merge_depth, pending_merge, mt_len) = (Some(idx), 0, None, 0);
            }
            OP_FUNCTION_END => {
                require_len(wc == 1, off, op, wc)?;
                if cur_fn.is_none() { return Err(SpirvError::UnmatchedFunctionEnd { word_offset: off }); }
                (cur_fn, merge_depth, pending_merge, mt_len) = (None, 0, None, 0);
            }
            OP_FUNCTION_CALL => {
                require_len(wc >= 4, off, op, wc)?;
                let caller = require_fn(cur_fn, off, op)?;
                check_id(inst[2], bound)?;
                check_id(inst[3], bound)?;
                push(&mut edges, &mut edge_len, (caller, inst[3]))?;
            }
            OP_LABEL => {
                require_len(wc == 2, off, op, wc)?;
                require_fn(cur_fn, off, op)?;
                check_id(inst[1], bound)?;
                let mut w = 0usize;
                for r in 0..mt_len {
                    if merge_targets[r].1 != inst[1] { merge_targets[w] = merge_targets[r]; w += 1; }
                }
                mt_len = w;
                if merge_depth > 0
                    && merge_stack[merge_depth - 1] == inst[1]
                    && !merge_targets[..mt_len].iter().any(|&(d, _)| d >= merge_depth - 1)
                {
                    merge_depth -= 1;
                }
            }
            OP_SELECTION_MERGE | OP_LOOP_MERGE => {
                require_len(wc == if op == OP_SELECTION_MERGE { 3 } else { 4 }, off, op, wc)?;
                require_fn(cur_fn, off, op)?;
                check_id(inst[1], bound)?;
                pending_merge = Some(inst[1]);
            }
            OP_BRANCH_CONDITIONAL => {
                require_len(wc >= 4, off, op, wc)?;
                require_fn(cur_fn, off, op)?;
                let m = pending_merge.take().ok_or(SpirvError::UnstructuredDivergentBranch { word_offset: off })?;
                for &tgt in &[inst[2], inst[3]] {
                    check_id(tgt, bound)?;
                    if tgt != m { push(&mut merge_targets, &mut mt_len, (merge_depth, tgt))?; }
                }
                push(&mut merge_stack, &mut merge_depth, m)?;
            }
            OP_SWITCH => {
                require_len(wc >= 3, off, op, wc)?;
                require_fn(cur_fn, off, op)?;
                let m = pending_merge.take().ok_or(SpirvError::UnstructuredDivergentBranch { word_offset: off })?;
                check_id(inst[2], bound)?;
                if inst[2] != m { push(&mut merge_targets, &mut mt_len, (merge_depth, inst[2]))?; }
                for idx in (4..wc).step_by(2) {
                    check_id(inst[idx], bound)?;
                    if inst[idx] != m { push(&mut merge_targets, &mut mt_len, (merge_depth, inst[idx]))?; }
                }
                push(&mut merge_stack, &mut merge_depth, m)?;
            }
            OP_BRANCH => {
                require_len(wc == 2, off, op, wc)?;
                require_fn(cur_fn, off, op)?;
                check_id(inst[1], bound)?;
                if let Some(m) = pending_merge.take() {
                    if inst[1] != m { push(&mut merge_targets, &mut mt_len, (merge_depth, inst[1]))?; }
                    push(&mut merge_stack, &mut merge_depth, m)?;
                }
            }
            OP_RETURN | OP_RETURN_VALUE | OP_UNREACHABLE => { require_fn(cur_fn, off, op)?; pending_merge = None; }
            OP_CONTROL_BARRIER => {
                require_len(wc == 4, off, op, wc)?;
                require_fn(cur_fn, off, op)?;
                if merge_depth > 0 { return Err(SpirvError::NonUniformBarrier { word_offset: off, merge_depth }); }
                barrier_cnt += 1;
            }
            _ => {}
        }
        off += wc;
    }

    if let Some(idx) = cur_fn { return Err(SpirvError::UnclosedFunction { func_id: funcs[idx] }); }
    detect_call_cycle(&funcs, func_len, &edges, edge_len)?;

    let mut h = Sha256::new();
    h.update(SPIRV_DOMAIN_TAG);
    h.update(&limits.max_workgroup_bytes.to_le_bytes());
    h.update(&(words.len() as u64).to_le_bytes());
    for &w in words { h.update(&w.to_le_bytes()); }
    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, &h.finalize());
    Ok(SpirvVerdict {
        receipt, version, bound, instruction_count: inst_cnt,
        function_count: func_len, workgroup_bytes: wg_bytes, barrier_count: barrier_cnt,
    })
}

/// Legacy Wave 0 fail-closed stub retained for compatibility.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel { EvidenceLevel::Trust }

#[cfg(test)]
mod tests {
    use super::*;

    const fn op(opcode: u16, wc: u16) -> u32 { ((wc as u32) << 16) | (opcode as u32) }

    #[test]
    fn valid_spirv_module_passes_with_proven_receipt() {
        #[rustfmt::skip]
        let words: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 20, 0,
            op(OP_TYPE_INT, 4), 1, 32, 0, op(OP_CONSTANT, 4), 1, 2, 16,
            op(OP_TYPE_ARRAY, 4), 3, 1, 2, op(OP_TYPE_POINTER, 4), 4, STORAGE_CLASS_WORKGROUP, 3,
            op(OP_VARIABLE, 4), 4, 5, STORAGE_CLASS_WORKGROUP,
            op(OP_FUNCTION, 5), 1, 10, 0, 1, op(OP_LABEL, 2), 11,
            op(OP_CONTROL_BARRIER, 4), 2, 2, 0x108, op(OP_RETURN, 1), op(OP_FUNCTION_END, 1),
        ];
        let v = verify_spirv(words, SpirvLimits::DEFAULT).expect("valid SPIR-V");
        assert_eq!((v.receipt.mk_id(), v.evidence(), v.function_count, v.workgroup_bytes, v.barrier_count), (MK_ID, EvidenceLevel::Proven, 1, 64, 1));
    }

    #[test]
    fn rejects_bad_magic_and_truncated_instruction() {
        assert_eq!(verify_spirv(&[0xDEAD_BEEF, 0x0001_0500, 0, 4, 0], SpirvLimits::DEFAULT), Err(SpirvError::InvalidMagic { found: 0xDEAD_BEEF }));
        let trunc = [SPIRV_MAGIC, 0x0001_0500, 0, 10, 0, op(OP_FUNCTION, 5), 1, 2];
        assert_eq!(verify_spirv(&trunc, SpirvLimits::DEFAULT), Err(SpirvError::TruncatedInstruction { word_offset: 5, declared_words: 5, remaining_words: 3 }));
    }

    #[test]
    fn rejects_recursive_call_and_non_uniform_barrier() {
        #[rustfmt::skip]
        let rec: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 16, 0,
            op(OP_FUNCTION, 5), 1, 2, 0, 1, op(OP_LABEL, 2), 3,
            op(OP_FUNCTION_CALL, 4), 1, 4, 5, op(OP_RETURN, 1), op(OP_FUNCTION_END, 1),
            op(OP_FUNCTION, 5), 1, 5, 0, 1, op(OP_LABEL, 2), 6,
            op(OP_FUNCTION_CALL, 4), 1, 7, 2, op(OP_RETURN, 1), op(OP_FUNCTION_END, 1),
        ];
        assert_eq!(verify_spirv(rec, SpirvLimits::DEFAULT), Err(SpirvError::RecursiveCallDetected { caller: 5, callee: 2 }));

        #[rustfmt::skip]
        let non_unif: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 16, 0,
            op(OP_FUNCTION, 5), 1, 2, 0, 1, op(OP_LABEL, 2), 3,
            op(OP_SELECTION_MERGE, 3), 6, 0, op(OP_BRANCH_CONDITIONAL, 4), 1, 4, 5,
            op(OP_LABEL, 2), 4, op(OP_CONTROL_BARRIER, 4), 2, 2, 0x108,
            op(OP_BRANCH, 2), 6, op(OP_LABEL, 2), 6, op(OP_RETURN, 1), op(OP_FUNCTION_END, 1),
        ];
        assert_eq!(verify_spirv(non_unif, SpirvLimits::DEFAULT), Err(SpirvError::NonUniformBarrier { word_offset: 21, merge_depth: 1 }));

        // Out-of-order merge OpLabel %6 before branch target %4 must NOT pop merge_depth.
        #[rustfmt::skip]
        let ooo_bypass: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 16, 0,
            op(OP_FUNCTION, 5), 1, 2, 0, 1, op(OP_LABEL, 2), 3,
            op(OP_SELECTION_MERGE, 3), 6, 0, op(OP_BRANCH_CONDITIONAL, 4), 1, 4, 5,
            op(OP_LABEL, 2), 6, op(OP_RETURN, 1),
            op(OP_LABEL, 2), 4, op(OP_CONTROL_BARRIER, 4), 2, 2, 0x108, op(OP_BRANCH, 2), 6,
            op(OP_LABEL, 2), 5, op(OP_BRANCH, 2), 6, op(OP_FUNCTION_END, 1),
        ];
        assert_eq!(verify_spirv(ooo_bypass, SpirvLimits::DEFAULT), Err(SpirvError::NonUniformBarrier { word_offset: 24, merge_depth: 1 }));
    }
}
