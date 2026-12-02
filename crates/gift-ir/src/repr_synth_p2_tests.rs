// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `repr_synth` (part 2: struct layout synthesis).

use super::*;

#[test]
fn struct_repr_zero_padding_and_byte_savings_vs_naive_i64() {
    let fields = [
        StructFieldSpec::int_interval("pct", 0, 100, None),
        StructFieldSpec::int_interval("delta", -50, 50, None),
        StructFieldSpec::int_interval("port", 0, 65_535, None),
        StructFieldSpec::int_interval("user_id", 0, 1_000_000, None),
        StructFieldSpec::int_interval("timestamp", 0, i128::from(u64::MAX), None),
    ];
    let layout = synthesize_struct_repr(&fields, None).expect("struct synthesis");
    let order: Vec<_> = layout
        .fields
        .iter()
        .map(|f| {
            (
                f.name.as_str(),
                f.rust_type_name.as_str(),
                f.offset_bytes,
                f.size_bytes,
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            ("timestamp", "u64", 0, 8),
            ("user_id", "u32", 8, 4),
            ("port", "u16", 12, 2),
            ("pct", "u8", 14, 1),
            ("delta", "i8", 15, 1)
        ]
    );
    assert_eq!(
        (
            layout.total_size,
            layout.total_align,
            layout.padding_bytes,
            layout.naive_i64_size,
            layout.saved_bytes_vs_i64_naive
        ),
        (16, 8, 0, 40, 24)
    );
    assert_eq!(
        layout.wire_tags,
        BTreeMap::from([
            ("pct".into(), 1),
            ("delta".into(), 2),
            ("port".into(), 3),
            ("user_id".into(), 4),
            ("timestamp".into(), 5)
        ])
    );
}

#[test]
fn struct_repr_preserves_declaration_order_on_alignment_ties_and_handles_empty() {
    let empty = synthesize_struct_repr(&[], None).expect("empty");
    assert_eq!(
        (
            empty.total_size,
            empty.total_align,
            empty.padding_bytes,
            empty.saved_bytes_vs_i64_naive
        ),
        (0, 1, 0, 0)
    );
    assert!(empty.fields.is_empty());

    let tied = [
        StructFieldSpec::int_interval("a", 0, 10, None),
        StructFieldSpec::fixed("flag", 1, 1, "bool", None),
        StructFieldSpec::int_interval("b", -10, 10, None),
        StructFieldSpec::int_interval("c", 0, 500, None),
    ];
    let layout = synthesize_struct_repr(&tied, None).expect("tied");
    let names: Vec<_> = layout.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["c", "a", "flag", "b"]);
    assert_eq!(
        (layout.total_size, layout.total_align, layout.padding_bytes),
        (6, 2, 1)
    );
}

#[test]
fn struct_repr_rejects_invalid_interval_and_alignment() {
    assert_eq!(
        synthesize_struct_repr(
            &[StructFieldSpec::int_interval("broken", 50, 10, None)],
            None
        ),
        Err(ReprSynthError::InvalidInterval {
            field: "broken".into(),
            lo: 50,
            hi: 10
        })
    );
    assert_eq!(
        synthesize_struct_repr(
            &[StructFieldSpec::fixed("weird", 3, 3, "[u8; 3]", None)],
            None
        ),
        Err(ReprSynthError::InvalidAlignment {
            field: "weird".into(),
            align_bytes: 3
        })
    );
}
