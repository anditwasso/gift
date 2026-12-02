// SPDX-License-Identifier: MPL-2.0
//! Proof-grade MECE partition and encoding round-trip tests for all 101 frozen
//! `GPQ-SSA` [`OpCode`] variants and their 12 [`OpCodeFamily`] partitions.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::upq::{ALL_OPCODES, OpCode, OpCodeFamily};

#[test]
fn all_opcodes_contains_each_discriminant_0x00_through_0x64_exactly_once() {
    assert_eq!(ALL_OPCODES.len(), 101);
    assert_eq!(OpCode::COUNT, 101);

    let mut seen_bytes = BTreeSet::new();
    let mut seen_ops = BTreeSet::new();
    for (idx, &op) in ALL_OPCODES.iter().enumerate() {
        let raw = op.as_u8();
        assert_eq!(
            usize::from(raw),
            idx,
            "ALL_OPCODES[{idx}] has out-of-order discriminant 0x{raw:02X} ({})",
            op.name()
        );
        assert!(
            seen_bytes.insert(raw),
            "duplicate opcode byte 0x{raw:02X} ({})",
            op.name()
        );
        assert!(
            seen_ops.insert(op),
            "duplicate OpCode variant {}",
            op.name()
        );
    }

    assert_eq!(seen_bytes.len(), 101);
    assert_eq!(seen_ops.len(), 101);
    for raw in 0x00u8..=0x64u8 {
        assert!(
            seen_bytes.contains(&raw),
            "missing frozen opcode discriminant 0x{raw:02X}"
        );
    }
}

#[test]
fn opcode_from_u8_roundtrips_valid_range_and_rejects_reserved_range() {
    for &op in &ALL_OPCODES {
        let raw = op.as_u8();
        assert_eq!(
            OpCode::from_u8(raw),
            Some(op),
            "OpCode::from_u8(0x{raw:02X}) must decode back to {}",
            op.name()
        );
    }

    for reserved in 0x65u8..=0xFFu8 {
        assert_eq!(
            OpCode::from_u8(reserved),
            None,
            "reserved opcode slot 0x{reserved:02X} must decode to None"
        );
    }
}

#[test]
fn opcode_families_form_exact_12_way_mece_partition_summing_to_101() {
    const EXPECTED_FAMILIES: [(OpCodeFamily, usize); 12] = [
        (OpCodeFamily::Arithmetic, 8),
        (OpCodeFamily::Float, 6),
        (OpCodeFamily::BitwiseShift, 7),
        (OpCodeFamily::ComparisonSelect, 3),
        (OpCodeFamily::ConversionCast, 6),
        (OpCodeFamily::ControlFlow, 11),
        (OpCodeFamily::MemoryPerceus, 15),
        (OpCodeFamily::AggregateClosure, 14),
        (OpCodeFamily::EffectContractCost, 14),
        (OpCodeFamily::ConcurrencyBarrier, 2),
        (OpCodeFamily::SimdVector, 6),
        (OpCodeFamily::SystemConstant, 9),
    ];

    let mut counts: BTreeMap<OpCodeFamily, usize> = BTreeMap::new();
    let mut by_family: BTreeMap<OpCodeFamily, BTreeSet<OpCode>> = BTreeMap::new();

    for &op in &ALL_OPCODES {
        let fam = op.family();
        *counts.entry(fam).or_insert(0) += 1;
        assert!(
            by_family.entry(fam).or_default().insert(op),
            "opcode {} inserted twice in family {:?}",
            op.name(),
            fam
        );
    }

    assert_eq!(counts.len(), 12, "expected exactly 12 OpCodeFamily buckets");

    let mut total = 0usize;
    for (fam, expected_count) in EXPECTED_FAMILIES {
        let actual = counts.get(&fam).copied().unwrap_or(0);
        assert_eq!(
            actual, expected_count,
            "family {:?} expected {expected_count} opcodes, got {actual}",
            fam
        );
        total += actual;
    }

    // Disjointness: pairwise intersection across all 12 family sets is empty.
    for (i, (fam_a, _)) in EXPECTED_FAMILIES.iter().enumerate() {
        for (fam_b, _) in EXPECTED_FAMILIES.iter().skip(i + 1) {
            let set_a = &by_family[fam_a];
            let set_b = &by_family[fam_b];
            assert!(
                set_a.is_disjoint(set_b),
                "families {:?} and {:?} must be disjoint",
                fam_a,
                fam_b
            );
        }
    }

    assert_eq!(total, 101);
    assert_eq!(8 + 6 + 7 + 3 + 6 + 11 + 15 + 14 + 14 + 2 + 6 + 9, 101);
}
