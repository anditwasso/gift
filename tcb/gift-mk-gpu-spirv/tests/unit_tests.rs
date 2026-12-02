// SPDX-License-Identifier: MPL-2.0
const STORAGE_CLASS_WORKGROUP: u32 = 4;
use gift_mk_gpu_spirv::*;
use gift_tcb_core::EvidenceLevel;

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
