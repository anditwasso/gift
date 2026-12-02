// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `abi_gfabi1`.

use super::*;

#[test]
fn outcome4_is_exact_24_bytes_with_zero_pad() {
    let layout = outcome4_canonical_layout();
    assert_eq!(layout.total_size, 24);
    assert_eq!(layout.align, 8);
    assert_eq!(layout.zero_pad_ranges, vec![(1, 8)]);
}

#[test]
fn zst_gets_one_byte_sentinel_and_noop_vwt() {
    let layout = compute_struct_layout(&[]);
    assert_eq!(layout.total_size, 1);
    assert!(layout.is_zst_sentinel);
    let vwt = build_vwt("UnitToken", &layout);
    assert!(vwt.is_noop_zst);
    assert!(vwt.drop_fn_sym.is_none());
}

#[test]
fn no_field_reordering_preserves_declaration_order() {
    let layout = compute_struct_layout(&[
        AbiField {
            name: "a".into(),
            size: 1,
            align: 1,
            is_zst: false,
        },
        AbiField {
            name: "b".into(),
            size: 8,
            align: 8,
            is_zst: false,
        },
        AbiField {
            name: "c".into(),
            size: 1,
            align: 1,
            is_zst: false,
        },
    ]);
    assert_eq!(
        layout.field_offsets,
        vec![("a".into(), 0), ("b".into(), 8), ("c".into(), 16)]
    );
    assert_eq!(layout.total_size, 24);
    assert_eq!(layout.zero_pad_ranges, vec![(1, 8), (17, 24)]);
}

#[test]
fn all_primitive_scalars_have_exact_size_and_alignment() {
    let cases = [
        (Gfabi1Scalar::U8, 1, 1, false),
        (Gfabi1Scalar::U16, 2, 2, false),
        (Gfabi1Scalar::U32, 4, 4, false),
        (Gfabi1Scalar::U64, 8, 8, false),
        (Gfabi1Scalar::U128, 16, 16, false),
        (Gfabi1Scalar::I8, 1, 1, false),
        (Gfabi1Scalar::I16, 2, 2, false),
        (Gfabi1Scalar::I32, 4, 4, false),
        (Gfabi1Scalar::I64, 8, 8, false),
        (Gfabi1Scalar::I128, 16, 16, false),
        (Gfabi1Scalar::F32, 4, 4, false),
        (Gfabi1Scalar::F64, 8, 8, false),
        (Gfabi1Scalar::Bool, 1, 1, false),
        (Gfabi1Scalar::Unit, 1, 1, true),
    ];
    for (scalar, size, align, is_zst) in cases {
        let layout = scalar_layout(scalar);
        assert_eq!(layout.total_size, size, "size mismatch for {scalar:?}");
        assert_eq!(layout.align, align, "align mismatch for {scalar:?}");
        assert_eq!(layout.is_zst_sentinel, is_zst);
    }
}

#[test]
fn fixed_array_and_slice_fat_ptr_layouts() {
    let slice_layout = slice_fat_ptr_layout();
    assert_eq!(slice_layout.total_size, 16);
    assert_eq!(slice_layout.align, 8);
    assert!(slice_layout.zero_pad_ranges.is_empty());
    assert_eq!(
        slice_layout.field_offsets,
        vec![("ptr".into(), 0), ("len".into(), 8)]
    );

    let u128_arr =
        compute_array_layout(&scalar_layout(Gfabi1Scalar::U128), 3).expect("u128 array layout");
    assert_eq!(u128_arr.total_size, 48);
    assert_eq!(u128_arr.align, 16);
    assert!(u128_arr.zero_pad_ranges.is_empty());

    // Array of padded structs propagates element zero-pad ranges across every index.
    let elem = compute_struct_layout(&[
        scalar_field("flag", Gfabi1Scalar::U8),
        scalar_field("val", Gfabi1Scalar::F32),
    ]);
    assert_eq!(elem.total_size, 8);
    assert_eq!(elem.zero_pad_ranges, vec![(1, 4)]);
    let arr = compute_array_layout(&elem, 2).expect("padded struct array");
    assert_eq!(arr.total_size, 16);
    assert_eq!(arr.align, 4);
    assert_eq!(arr.zero_pad_ranges, vec![(1, 4), (9, 12)]);

    // Zero-length array lowers to the 1-byte ZST sentinel.
    let empty_arr =
        compute_array_layout(&scalar_layout(Gfabi1Scalar::F64), 0).expect("empty array sentinel");
    assert_eq!(empty_arr.total_size, 1);
    assert!(empty_arr.is_zst_sentinel);
    assert_eq!(empty_arr.zero_pad_ranges, vec![(0, 1)]);
}

#[test]
fn tagged_payload_enum_and_zero_pad_invariant_checks() {
    let small_payload = scalar_layout(Gfabi1Scalar::U32);
    let large_payload = compute_struct_layout(&[
        scalar_field("a", Gfabi1Scalar::U8),
        scalar_field("b", Gfabi1Scalar::U64),
    ]);
    let enum_layout = compute_enum_layout(
        1,
        &[
            AbiEnumVariant {
                tag: 0,
                name: "Empty".into(),
                payload: None,
            },
            AbiEnumVariant {
                tag: 1,
                name: "Small".into(),
                payload: Some(small_payload),
            },
            AbiEnumVariant {
                tag: 2,
                name: "Large".into(),
                payload: Some(large_payload),
            },
        ],
    )
    .expect("valid tagged enum layout");

    assert_eq!(enum_layout.tag_size, 1);
    assert_eq!(enum_layout.payload_offset, 8);
    assert_eq!(enum_layout.total_size, 24);
    assert_eq!(enum_layout.align, 8);
    assert_eq!(enum_layout.header_pad_range, Some((1, 8)));

    // Clean zero-padded buffer passes for all variants.
    let mut buf = vec![0u8; 24];
    buf[0] = 1;
    buf[8] = 0xAA;
    assert_eq!(
        verify_enum_zero_pad_invariant(&enum_layout, 1, &buf),
        Ok(())
    );

    // Dirty byte in header pad [1, 8) fails closed.
    buf[3] = 0xFF;
    assert_eq!(
        verify_enum_zero_pad_invariant(&enum_layout, 1, &buf),
        Err(ZeroPadViolation::NonZeroPadByte {
            offset: 3,
            value: 0xFF,
        })
    );

    // Dirty byte in union tail [12, 24) for Small variant fails closed.
    buf[3] = 0;
    buf[16] = 0x42;
    assert_eq!(
        verify_enum_zero_pad_invariant(&enum_layout, 1, &buf),
        Err(ZeroPadViolation::NonZeroPadByte {
            offset: 16,
            value: 0x42,
        })
    );

    // Unknown tag fails closed.
    assert_eq!(
        verify_enum_zero_pad_invariant(&enum_layout, 99, &buf),
        Err(ZeroPadViolation::UnknownVariantTag { tag: 99 })
    );
}

#[test]
fn struct_zero_fill_and_verify_zero_pad_invariant() {
    let layout = outcome4_canonical_layout();
    let mut dirty = vec![0xAAu8; 24];
    assert_eq!(
        verify_zero_pad_invariant(&layout, &dirty),
        Err(ZeroPadViolation::NonZeroPadByte {
            offset: 1,
            value: 0xAA,
        })
    );
    zero_fill_pad_bytes(&layout, &mut dirty).expect("zero fill succeeds");
    assert_eq!(verify_zero_pad_invariant(&layout, &dirty), Ok(()));
    assert_eq!(dirty[0], 0xAA);
    assert_eq!(dirty[8], 0xAA);
    assert_eq!(
        verify_zero_pad_invariant(&layout, &dirty[..10]),
        Err(ZeroPadViolation::BufferTooShort {
            expected: 24,
            actual: 10,
        })
    );
}
