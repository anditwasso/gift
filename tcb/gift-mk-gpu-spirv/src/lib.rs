//! Tier 2 Profile: SPIR-V structured control-flow and barrier uniformity audit micro-kernel.

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 8 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(8) {
    Some(id) => id,
    None => loop {},
};

/// Standard Khronos SPIR-V binary magic number.
pub const SPIRV_MAGIC: u32 = 0x0723_0203;
/// Minimum SPIR-V header length in 32-bit words.
pub const SPIRV_HEADER_WORDS: usize = 5;

const SPIRV_DOMAIN_TAG: &[u8] = b"GIFT-MK-GPU-SPIRV-V1\0";
pub const STORAGE_CLASS_WORKGROUP: u32 = 4;
const MAX_FUNCS: usize = 64;
const MAX_CALL_EDGES: usize = 256;

// Returns (min_wc, max_wc, flags: bit0=need_fn, bit1..3=check inst[1..3], bit4=inst[2]!=0).
const fn op_rule(op: u16) -> Option<(u8, u8, u8)> {
    Some(match op {
        21 | 22 => (3, u8::MAX, 2 | 16),
        23 | 24 | 28 | 32 => (4, 4, 2),
        30 => (2, u8::MAX, 2),
        43 | 59 => (4, u8::MAX, 4),
        54 => (5, 5, 0),
        56 => (1, 1, 0),
        57 => (4, u8::MAX, 1 | 4 | 8),
        246 => (4, 4, 3),
        247 => (3, 3, 3),
        248 | 249 => (2, 2, 3),
        250 => (4, u8::MAX, 1),
        251 => (3, u8::MAX, 1),
        253..=255 => (1, u8::MAX, 1),
        224 => (4, 4, 1),
        _ => return None,
    })
}

/// Resource limits enforced during SPIR-V audit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SpirvLimits {
    pub max_workgroup_bytes: u64,
}

impl SpirvLimits {
    pub const DEFAULT: Self = Self {
        max_workgroup_bytes: 32 * 1024,
    };
}

impl Default for SpirvLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Fail-closed rejection reasons for SPIR-V word-stream verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SpirvError {
    HeaderTooShort {
        len: usize,
    },
    InvalidMagic {
        found: u32,
    },
    InvalidVersion {
        raw: u32,
    },
    InvalidBound,
    NonZeroSchema {
        schema: u32,
    },
    ZeroWordCount {
        word_offset: usize,
    },
    TruncatedInstruction {
        word_offset: usize,
        declared_words: usize,
        remaining_words: usize,
    },
    MalformedInstruction {
        word_offset: usize,
        opcode: u16,
        word_count: usize,
    },
    IdOutOfBound {
        id: u32,
        bound: u32,
    },
    NestedFunction {
        word_offset: usize,
    },
    UnmatchedFunctionEnd {
        word_offset: usize,
    },
    UnclosedFunction {
        func_id: u32,
    },
    InstructionOutsideFunction {
        word_offset: usize,
        opcode: u16,
    },
    UnknownCallee {
        caller: u32,
        callee: u32,
    },
    RecursiveCallDetected {
        caller: u32,
        callee: u32,
    },
    UnknownWorkgroupType {
        var_id: u32,
        type_id: u32,
    },
    WorkgroupMemoryExceeded {
        used_bytes: u64,
        max_bytes: u64,
    },
    UnstructuredDivergentBranch {
        word_offset: usize,
    },
    NonUniformBarrier {
        word_offset: usize,
        merge_depth: usize,
    },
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
    /// Returns the attested [`EvidenceLevel`] for this SPIR-V verdict.
    #[must_use]
    pub const fn evidence(&self) -> EvidenceLevel {
        self.receipt.evidence()
    }
}

#[derive(Copy, Clone)]
enum TypeEntry {
    Sized(u32, u64),
    Ptr(u32, u32, u32),
}

fn push<T: Copy, const N: usize>(b: &mut [T; N], l: &mut usize, v: T) -> Result<(), SpirvError> {
    let next = l.checked_add(1).ok_or(SpirvError::TableCapacityExceeded)?;
    let slot = b.get_mut(*l).ok_or(SpirvError::TableCapacityExceeded)?;
    *slot = v;
    *l = next;
    Ok(())
}

fn word_at(inst: &[u32], idx: usize, off: usize, op: u16) -> Result<u32, SpirvError> {
    inst.get(idx)
        .copied()
        .ok_or(SpirvError::MalformedInstruction {
            word_offset: off,
            opcode: op,
            word_count: inst.len(),
        })
}

fn check_id(id: u32, bound: u32) -> Result<(), SpirvError> {
    if id == 0 || id >= bound {
        Err(SpirvError::IdOutOfBound { id, bound })
    } else {
        Ok(())
    }
}

fn lookup_size(types: &[TypeEntry], id: u32) -> Option<u64> {
    types.iter().find_map(|&e| match e {
        TypeEntry::Sized(tid, b) if tid == id => Some(b),
        _ => None,
    })
}

fn type_entry(
    op: u16,
    off: usize,
    inst: &[u32],
    types: &[TypeEntry],
    consts: &[(u32, u64)],
    ovf: SpirvError,
) -> Result<Option<TypeEntry>, SpirvError> {
    let mut tot = 0u64;
    let id = word_at(inst, 1, off, op)?;
    Ok(Some(match op {
        21 | 22 => TypeEntry::Sized(id, u64::from(word_at(inst, 2, off, op)?).div_ceil(8)),
        23 | 24 | 28 => {
            let (elem_ty, raw_cnt) = (word_at(inst, 2, off, op)?, word_at(inst, 3, off, op)?);
            let cnt = if op == 28 {
                consts
                    .iter()
                    .find_map(|&(i, v)| (i == raw_cnt).then_some(v))
            } else {
                Some(u64::from(raw_cnt))
            };
            let (Some(e), Some(c)) = (lookup_size(types, elem_ty), cnt) else {
                return Ok(None);
            };
            TypeEntry::Sized(id, e.checked_mul(c).ok_or(ovf)?)
        }
        30 => {
            let members = inst.get(2..).ok_or(SpirvError::MalformedInstruction {
                word_offset: off,
                opcode: op,
                word_count: inst.len(),
            })?;
            for &m in members {
                let Some(s) = lookup_size(types, m) else {
                    return Ok(None);
                };
                tot = tot.checked_add(s).ok_or(ovf)?;
            }
            TypeEntry::Sized(id, tot)
        }
        _ => TypeEntry::Ptr(id, word_at(inst, 2, off, op)?, word_at(inst, 3, off, op)?),
    }))
}

fn dfs(n: usize, f: &[u32], e: &[(usize, usize)], c: &mut [u8]) -> Result<(), SpirvError> {
    *c.get_mut(n).ok_or(SpirvError::TableCapacityExceeded)? = 1;
    for &(from, to) in e {
        if from == n {
            let color = c
                .get(to)
                .copied()
                .ok_or(SpirvError::TableCapacityExceeded)?;
            if color == 1 {
                return Err(SpirvError::RecursiveCallDetected {
                    caller: f.get(from).copied().unwrap_or(0),
                    callee: f.get(to).copied().unwrap_or(0),
                });
            }
            if color == 0 {
                dfs(to, f, e, c)?;
            }
        }
    }
    *c.get_mut(n).ok_or(SpirvError::TableCapacityExceeded)? = 2;
    Ok(())
}

fn detect_call_cycle(funcs: &[u32], edges: &[(usize, u32)]) -> Result<(), SpirvError> {
    let mut res = [(0usize, 0usize); MAX_CALL_EDGES];
    let edge_slice = res
        .get_mut(..edges.len())
        .ok_or(SpirvError::TableCapacityExceeded)?;
    for (s, &(c, cid)) in edge_slice.iter_mut().zip(edges) {
        let to = funcs
            .iter()
            .position(|&id| id == cid)
            .ok_or(SpirvError::UnknownCallee {
                caller: funcs.get(c).copied().unwrap_or(0),
                callee: cid,
            })?;
        *s = (c, to);
    }
    let mut col = [0u8; MAX_FUNCS];
    for i in 0..funcs.len() {
        if col
            .get(i)
            .copied()
            .ok_or(SpirvError::TableCapacityExceeded)?
            == 0
        {
            dfs(i, funcs, edge_slice, &mut col)?;
        }
    }
    Ok(())
}

/// Verifies a SPIR-V binary word stream and returns a `CoreReceipt`-attested verdict.
///
/// # Errors
/// Returns [`SpirvError`] if the header, CFG structure, barrier uniformity, or resource limits fail.
pub fn verify_spirv(words: &[u32], limits: SpirvLimits) -> Result<SpirvVerdict, SpirvError> {
    if words.len() < SPIRV_HEADER_WORDS {
        return Err(SpirvError::HeaderTooShort { len: words.len() });
    }
    let (Some(&magic), Some(&version), Some(&bound), Some(&schema)) =
        (words.first(), words.get(1), words.get(3), words.get(4))
    else {
        return Err(SpirvError::HeaderTooShort { len: words.len() });
    };
    if magic != SPIRV_MAGIC {
        return Err(SpirvError::InvalidMagic { found: magic });
    }
    if (version & 0xFF00_00FF) != 0 || ((version >> 16) & 0xFF) == 0 {
        return Err(SpirvError::InvalidVersion { raw: version });
    }
    if bound == 0 {
        return Err(SpirvError::InvalidBound);
    }
    if schema != 0 {
        return Err(SpirvError::NonZeroSchema { schema });
    }

    let (mut types, mut tlen) = ([TypeEntry::Sized(0, 0); 128], 0usize);
    let (mut consts, mut clen) = ([(0u32, 0u64); 64], 0usize);
    let (mut funcs, mut flen) = ([0u32; MAX_FUNCS], 0usize);
    let (mut edges, mut elen) = ([(0usize, 0u32); MAX_CALL_EDGES], 0usize);
    let (mut ms, mut mlen) = ([0u32; 32], 0usize);
    let (mut mt, mut mtlen) = ([(0usize, 0u32); 128], 0usize);
    let (mut cur_fn, mut pm, mut wg, mut insts, mut bars) =
        (None::<usize>, None::<u32>, 0u64, 0usize, 0usize);
    let ovf = SpirvError::WorkgroupMemoryExceeded {
        used_bytes: u64::MAX,
        max_bytes: limits.max_workgroup_bytes,
    };

    let mut off = SPIRV_HEADER_WORDS;
    while let Some(&head) = words.get(off) {
        let (wc, op) = ((head >> 16) as usize, (head & 0xFFFF) as u16);
        if wc == 0 {
            return Err(SpirvError::ZeroWordCount { word_offset: off });
        }
        let remaining = words.len().saturating_sub(off);
        let Some(end) = off.checked_add(wc) else {
            return Err(SpirvError::TruncatedInstruction {
                word_offset: off,
                declared_words: wc,
                remaining_words: remaining,
            });
        };
        let Some(inst) = words.get(off..end) else {
            return Err(SpirvError::TruncatedInstruction {
                word_offset: off,
                declared_words: wc,
                remaining_words: remaining,
            });
        };
        insts = insts
            .checked_add(1)
            .ok_or(SpirvError::TableCapacityExceeded)?;
        if let Some((min, max, f)) = op_rule(op) {
            if wc < min as usize
                || wc > max as usize
                || ((f & 16) != 0 && inst.get(2).copied().unwrap_or(0) == 0)
            {
                return Err(SpirvError::MalformedInstruction {
                    word_offset: off,
                    opcode: op,
                    word_count: wc,
                });
            }
            if (f & 1) != 0 && cur_fn.is_none() {
                return Err(SpirvError::InstructionOutsideFunction {
                    word_offset: off,
                    opcode: op,
                });
            }
            for (b, &word) in inst.iter().enumerate().take(4).skip(1) {
                if (f & (1 << b)) != 0 {
                    check_id(word, bound)?;
                }
            }
        }
        match op {
            21..=24 | 28 | 30 | 32 => {
                let ts = types.get(..tlen).ok_or(SpirvError::TableCapacityExceeded)?;
                let cs = consts
                    .get(..clen)
                    .ok_or(SpirvError::TableCapacityExceeded)?;
                if let Some(te) = type_entry(op, off, inst, ts, cs, ovf)? {
                    push(&mut types, &mut tlen, te)?;
                }
            }
            43 => {
                let id = word_at(inst, 2, off, op)?;
                let lo = u64::from(word_at(inst, 3, off, op)?);
                let hi = inst.get(4).map_or(0u64, |&w| u64::from(w) << 32);
                push(&mut consts, &mut clen, (id, lo | hi))?;
            }
            59 if inst.get(3).copied() == Some(STORAGE_CLASS_WORKGROUP) => {
                let ts = types.get(..tlen).ok_or(SpirvError::TableCapacityExceeded)?;
                let (ty_id, var_id) = (word_at(inst, 1, off, op)?, word_at(inst, 2, off, op)?);
                let pt = ts.iter().find_map(|&e| match e {
                    TypeEntry::Ptr(id, STORAGE_CLASS_WORKGROUP, pt) if id == ty_id => Some(pt),
                    _ => None,
                });
                let sz = pt.and_then(|p| lookup_size(ts, p)).ok_or(
                    SpirvError::UnknownWorkgroupType {
                        var_id,
                        type_id: pt.unwrap_or(ty_id),
                    },
                )?;
                wg = wg.checked_add(sz).ok_or(ovf)?;
                if wg > limits.max_workgroup_bytes {
                    return Err(SpirvError::WorkgroupMemoryExceeded {
                        used_bytes: wg,
                        max_bytes: limits.max_workgroup_bytes,
                    });
                }
            }
            54 => {
                if cur_fn.is_some() {
                    return Err(SpirvError::NestedFunction { word_offset: off });
                }
                let fn_id = word_at(inst, 2, off, op)?;
                check_id(fn_id, bound)?;
                cur_fn = Some(flen);
                push(&mut funcs, &mut flen, fn_id)?;
                (mlen, mtlen, pm) = (0, 0, None);
            }
            56 => {
                if cur_fn.is_none() {
                    return Err(SpirvError::UnmatchedFunctionEnd { word_offset: off });
                }
                (cur_fn, mlen, mtlen, pm) = (None, 0, 0, None);
            }
            57 => {
                let callee = word_at(inst, 3, off, op)?;
                push(&mut edges, &mut elen, (cur_fn.unwrap_or(0), callee))?;
            }
            248 => {
                let lbl = word_at(inst, 1, off, op)?;
                let mut w = 0usize;
                for r in 0..mtlen {
                    if let Some(&entry) = mt.get(r)
                        && entry.1 != lbl
                    {
                        if let Some(dst) = mt.get_mut(w) {
                            *dst = entry;
                        }
                        w = w.checked_add(1).ok_or(SpirvError::TableCapacityExceeded)?;
                    }
                }
                mtlen = w;
                if let Some(top) = mlen.checked_sub(1)
                    && ms.get(top).copied() == Some(lbl)
                    && !mt.get(..w).unwrap_or(&[]).iter().any(|&(d, _)| d >= top)
                {
                    mlen = top;
                }
            }
            246 | 247 => pm = Some(word_at(inst, 1, off, op)?),
            249 => {
                if let Some(m) = pm.take() {
                    let target = word_at(inst, 1, off, op)?;
                    if target != m {
                        push(&mut mt, &mut mtlen, (mlen, target))?;
                    }
                    push(&mut ms, &mut mlen, m)?;
                }
            }
            250 | 251 => {
                let m = pm
                    .take()
                    .ok_or(SpirvError::UnstructuredDivergentBranch { word_offset: off })?;
                let mut tgt = |t: u32| -> Result<(), SpirvError> {
                    check_id(t, bound)?;
                    if t != m {
                        push(&mut mt, &mut mtlen, (mlen, t))?;
                    }
                    Ok(())
                };
                tgt(word_at(inst, 2, off, op)?)?;
                if op == 250 {
                    tgt(word_at(inst, 3, off, op)?)?;
                } else {
                    for i in (4..wc).step_by(2) {
                        tgt(word_at(inst, i, off, op)?)?;
                    }
                }
                push(&mut ms, &mut mlen, m)?;
            }
            253..=255 => pm = None,
            224 => {
                if mlen > 0 {
                    return Err(SpirvError::NonUniformBarrier {
                        word_offset: off,
                        merge_depth: mlen,
                    });
                }
                bars = bars
                    .checked_add(1)
                    .ok_or(SpirvError::TableCapacityExceeded)?;
            }
            _ => {}
        }
        off = end;
    }
    if let Some(idx) = cur_fn {
        return Err(SpirvError::UnclosedFunction {
            func_id: funcs.get(idx).copied().unwrap_or(0),
        });
    }
    let fn_slice = funcs.get(..flen).ok_or(SpirvError::TableCapacityExceeded)?;
    let edge_slice = edges.get(..elen).ok_or(SpirvError::TableCapacityExceeded)?;
    detect_call_cycle(fn_slice, edge_slice)?;

    let mut h = Sha256::new();
    h.update(SPIRV_DOMAIN_TAG);
    h.update(&limits.max_workgroup_bytes.to_le_bytes());
    h.update(&(words.len() as u64).to_le_bytes());
    words.iter().for_each(|w| h.update(&w.to_le_bytes()));
    Ok(SpirvVerdict {
        receipt: CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, &h.finalize()),
        version,
        bound,
        instruction_count: insts,
        function_count: flen,
        workgroup_bytes: wg,
        barrier_count: bars,
    })
}

/// Legacy Baseline fail-closed stub retained for compatibility.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}
