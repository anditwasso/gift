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
    if *l >= N {
        return Err(SpirvError::TableCapacityExceeded);
    }
    b[*l] = v;
    *l += 1;
    Ok(())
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
    inst: &[u32],
    types: &[TypeEntry],
    consts: &[(u32, u64)],
    ovf: SpirvError,
) -> Result<Option<TypeEntry>, SpirvError> {
    let mut tot = 0u64;
    Ok(Some(match op {
        21 | 22 => TypeEntry::Sized(inst[1], u64::from(inst[2]).div_ceil(8)),
        23 | 24 | 28 => {
            let cnt = if op == 28 {
                consts
                    .iter()
                    .find_map(|&(i, v)| (i == inst[3]).then_some(v))
            } else {
                Some(u64::from(inst[3]))
            };
            let (Some(e), Some(c)) = (lookup_size(types, inst[2]), cnt) else {
                return Ok(None);
            };
            TypeEntry::Sized(inst[1], e.checked_mul(c).ok_or(ovf)?)
        }
        30 => {
            for &m in &inst[2..] {
                let Some(s) = lookup_size(types, m) else {
                    return Ok(None);
                };
                tot = tot.checked_add(s).ok_or(ovf)?;
            }
            TypeEntry::Sized(inst[1], tot)
        }
        _ => TypeEntry::Ptr(inst[1], inst[2], inst[3]),
    }))
}

fn dfs(n: usize, f: &[u32], e: &[(usize, usize)], c: &mut [u8]) -> Result<(), SpirvError> {
    c[n] = 1;
    for &(from, to) in e {
        if from == n && c[to] == 1 {
            return Err(SpirvError::RecursiveCallDetected {
                caller: f[from],
                callee: f[to],
            });
        }
        if from == n && c[to] == 0 {
            dfs(to, f, e, c)?;
        }
    }
    c[n] = 2;
    Ok(())
}

fn detect_call_cycle(funcs: &[u32], edges: &[(usize, u32)]) -> Result<(), SpirvError> {
    let mut res = [(0usize, 0usize); MAX_CALL_EDGES];
    for (s, &(c, cid)) in res.iter_mut().zip(edges) {
        let to = funcs
            .iter()
            .position(|&id| id == cid)
            .ok_or(SpirvError::UnknownCallee {
                caller: funcs[c],
                callee: cid,
            })?;
        *s = (c, to);
    }
    let mut col = [0u8; MAX_FUNCS];
    for i in 0..funcs.len() {
        if col[i] == 0 {
            dfs(i, funcs, &res[..edges.len()], &mut col)?;
        }
    }
    Ok(())
}

/// Verifies a SPIR-V binary word stream and returns a `CoreReceipt`-attested verdict.
pub fn verify_spirv(words: &[u32], limits: SpirvLimits) -> Result<SpirvVerdict, SpirvError> {
    if words.len() < SPIRV_HEADER_WORDS {
        return Err(SpirvError::HeaderTooShort { len: words.len() });
    }
    let (version, bound) = (words[1], words[3]);
    if words[0] != SPIRV_MAGIC {
        return Err(SpirvError::InvalidMagic { found: words[0] });
    }
    if (version & 0xFF00_00FF) != 0 || ((version >> 16) & 0xFF) == 0 {
        return Err(SpirvError::InvalidVersion { raw: version });
    }
    if bound == 0 {
        return Err(SpirvError::InvalidBound);
    }
    if words[4] != 0 {
        return Err(SpirvError::NonZeroSchema { schema: words[4] });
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
    while off < words.len() {
        let (wc, op) = ((words[off] >> 16) as usize, (words[off] & 0xFFFF) as u16);
        if wc == 0 {
            return Err(SpirvError::ZeroWordCount { word_offset: off });
        }
        if wc > words.len() - off {
            return Err(SpirvError::TruncatedInstruction {
                word_offset: off,
                declared_words: wc,
                remaining_words: words.len() - off,
            });
        }
        let inst = &words[off..off + wc];
        insts += 1;
        if let Some((min, max, f)) = op_rule(op) {
            if wc < min as usize || wc > max as usize || ((f & 16) != 0 && inst[2] == 0) {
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
                if let Some(te) = type_entry(op, inst, &types[..tlen], &consts[..clen], ovf)? {
                    push(&mut types, &mut tlen, te)?;
                }
            }
            43 => push(
                &mut consts,
                &mut clen,
                (
                    inst[2],
                    u64::from(inst[3]) | if wc >= 5 { u64::from(inst[4]) << 32 } else { 0 },
                ),
            )?,
            59 if inst[3] == STORAGE_CLASS_WORKGROUP => {
                let pt = types[..tlen].iter().find_map(|&e| match e {
                    TypeEntry::Ptr(id, STORAGE_CLASS_WORKGROUP, pt) if id == inst[1] => Some(pt),
                    _ => None,
                });
                let sz = pt.and_then(|p| lookup_size(&types[..tlen], p)).ok_or(
                    SpirvError::UnknownWorkgroupType {
                        var_id: inst[2],
                        type_id: pt.unwrap_or(inst[1]),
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
                check_id(inst[2], bound)?;
                cur_fn = Some(flen);
                push(&mut funcs, &mut flen, inst[2])?;
                (mlen, mtlen, pm) = (0, 0, None);
            }
            56 => {
                if cur_fn.is_none() {
                    return Err(SpirvError::UnmatchedFunctionEnd { word_offset: off });
                }
                (cur_fn, mlen, mtlen, pm) = (None, 0, 0, None);
            }
            57 => push(&mut edges, &mut elen, (cur_fn.unwrap_or(0), inst[3]))?,
            248 => {
                let mut w = 0;
                for r in 0..mtlen {
                    if mt[r].1 != inst[1] {
                        (mt[w], w) = (mt[r], w + 1);
                    }
                }
                mtlen = w;
                if mlen > 0
                    && ms[mlen - 1] == inst[1]
                    && !mt[..w].iter().any(|&(d, _)| d >= mlen - 1)
                {
                    mlen -= 1;
                }
            }
            246 | 247 => pm = Some(inst[1]),
            249 => {
                if let Some(m) = pm.take() {
                    if inst[1] != m {
                        push(&mut mt, &mut mtlen, (mlen, inst[1]))?;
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
                tgt(inst[2])?;
                if op == 250 {
                    tgt(inst[3])?;
                } else {
                    for i in (4..wc).step_by(2) {
                        tgt(inst[i])?;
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
                bars += 1;
            }
            _ => {}
        }
        off += wc;
    }
    if let Some(idx) = cur_fn {
        return Err(SpirvError::UnclosedFunction {
            func_id: funcs[idx],
        });
    }
    detect_call_cycle(&funcs[..flen], &edges[..elen])?;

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

/// Legacy Wave 0 fail-closed stub retained for compatibility.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn op(opcode: u16, wc: u16) -> u32 {
        ((wc as u32) << 16) | (opcode as u32)
    }

    #[test]
    fn valid_spirv_module_passes_with_proven_receipt() {
        #[rustfmt::skip]
        let words: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 20, 0,
            op(21, 4), 1, 32, 0, op(43, 4), 1, 2, 16, op(28, 4), 3, 1, 2, op(32, 4), 4, STORAGE_CLASS_WORKGROUP, 3,
            op(59, 4), 4, 5, STORAGE_CLASS_WORKGROUP, op(54, 5), 1, 10, 0, 1, op(248, 2), 11,
            op(224, 4), 2, 2, 0x108, op(253, 1), op(56, 1),
        ];
        let v = verify_spirv(words, SpirvLimits::DEFAULT).expect("valid SPIR-V");
        assert_eq!(
            (v.receipt.mk_id(), v.evidence()),
            (MK_ID, EvidenceLevel::Proven)
        );
        assert_eq!(
            (v.function_count, v.workgroup_bytes, v.barrier_count),
            (1, 64, 1)
        );
    }

    #[test]
    fn rejects_bad_magic_and_truncated_instruction() {
        let err = |w| verify_spirv(w, SpirvLimits::DEFAULT).unwrap_err();
        assert_eq!(
            err(&[0xDEAD_BEEF, 0x0001_0500, 0, 4, 0]),
            SpirvError::InvalidMagic { found: 0xDEAD_BEEF }
        );
        let trunc = [SPIRV_MAGIC, 0x0001_0500, 0, 10, 0, op(54, 5), 1, 2];
        assert_eq!(
            err(&trunc),
            SpirvError::TruncatedInstruction {
                word_offset: 5,
                declared_words: 5,
                remaining_words: 3
            }
        );
    }

    #[test]
    fn rejects_recursive_call_and_non_uniform_barrier() {
        let err = |w| verify_spirv(w, SpirvLimits::DEFAULT).unwrap_err();
        #[rustfmt::skip]
        let rec: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 16, 0,
            op(54, 5), 1, 2, 0, 1, op(248, 2), 3, op(57, 4), 1, 4, 5, op(253, 1), op(56, 1),
            op(54, 5), 1, 5, 0, 1, op(248, 2), 6, op(57, 4), 1, 7, 2, op(253, 1), op(56, 1),
        ];
        assert_eq!(
            err(rec),
            SpirvError::RecursiveCallDetected {
                caller: 5,
                callee: 2
            }
        );

        #[rustfmt::skip]
        let non_unif: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 16, 0,
            op(54, 5), 1, 2, 0, 1, op(248, 2), 3, op(247, 3), 6, 0, op(250, 4), 1, 4, 5,
            op(248, 2), 4, op(224, 4), 2, 2, 0x108, op(249, 2), 6, op(248, 2), 6, op(253, 1), op(56, 1),
        ];
        assert_eq!(
            err(non_unif),
            SpirvError::NonUniformBarrier {
                word_offset: 21,
                merge_depth: 1
            }
        );

        // Out-of-order merge OpLabel %6 before branch target %4 must NOT pop merge_depth.
        #[rustfmt::skip]
        let ooo_bypass: &[u32] = &[
            SPIRV_MAGIC, 0x0001_0500, 0, 16, 0,
            op(54, 5), 1, 2, 0, 1, op(248, 2), 3, op(247, 3), 6, 0, op(250, 4), 1, 4, 5,
            op(248, 2), 6, op(253, 1), op(248, 2), 4, op(224, 4), 2, 2, 0x108, op(249, 2), 6,
            op(248, 2), 5, op(249, 2), 6, op(56, 1),
        ];
        assert_eq!(
            err(ooo_bypass),
            SpirvError::NonUniformBarrier {
                word_offset: 24,
                merge_depth: 1
            }
        );
    }
}
