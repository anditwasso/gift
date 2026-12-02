// SPDX-License-Identifier: MPL-2.0
//! Unit tests for canonical [`GiftTy`] algebra and [`TypeLayout`] calculations.

use super::*;

#[test]
fn scalar_and_fat_pointer_layouts_match_gfabi1() {
    assert_eq!(
        GiftTy::I64.layout(),
        TypeLayout {
            size_bytes: 8,
            align_bytes: 8,
            abi_class: AbiClass::ScalarI64,
        }
    );
    assert_eq!(
        GiftTy::U8.layout(),
        TypeLayout {
            size_bytes: 1,
            align_bytes: 1,
            abi_class: AbiClass::ScalarU8,
        }
    );
    assert_eq!(
        GiftTy::Bool.layout(),
        TypeLayout {
            size_bytes: 1,
            align_bytes: 1,
            abi_class: AbiClass::ScalarU8,
        }
    );
    assert_eq!(
        GiftTy::F64Total.layout(),
        TypeLayout {
            size_bytes: 8,
            align_bytes: 8,
            abi_class: AbiClass::ScalarF64,
        }
    );
    assert_eq!(
        GiftTy::ByteSlice.layout(),
        TypeLayout {
            size_bytes: 16,
            align_bytes: 8,
            abi_class: AbiClass::FatPtr2x64,
        }
    );
    assert_eq!(
        GiftTy::StrUtf8.layout(),
        TypeLayout {
            size_bytes: 16,
            align_bytes: 8,
            abi_class: AbiClass::FatPtr2x64,
        }
    );
}

#[test]
fn fixed_array_and_struct_layouts_respect_alignment_and_padding() {
    let arr = GiftTy::FixedArray {
        elem: Box::new(GiftTy::U8),
        len: 13,
    };
    assert_eq!(
        arr.layout(),
        TypeLayout {
            size_bytes: 13,
            align_bytes: 1,
            abi_class: AbiClass::Aggregate,
        }
    );

    // { a: U8 (off 0), b: I64 (off 8..16), c: Bool (off 16), pad[7] } => 24B / align 8
    let record = GiftTy::Struct {
        name: String::from("PacketHeader"),
        fields: vec![
            (String::from("a"), GiftTy::U8),
            (String::from("b"), GiftTy::I64),
            (String::from("c"), GiftTy::Bool),
        ],
    };
    assert_eq!(
        record.layout(),
        TypeLayout {
            size_bytes: 24,
            align_bytes: 8,
            abi_class: AbiClass::Aggregate,
        }
    );
}

#[test]
fn outcome4_and_generic_containers_match_rfc001_layouts() {
    // Small payloads <= 16B pack into canonical 24B / align 8 Outcome4 frame.
    let small_outcome = GiftTy::Outcome4 {
        ok: Box::new(GiftTy::I64),
        err: Box::new(GiftTy::U8),
    };
    assert_eq!(
        small_outcome.layout(),
        TypeLayout {
            size_bytes: 24,
            align_bytes: 8,
            abi_class: AbiClass::Aggregate,
        }
    );

    // Payload > 16B (24B struct) extends Outcome4 to align_up(8 + 24, 8) = 32B.
    let big_struct = GiftTy::Struct {
        name: String::from("BigPayload"),
        fields: vec![
            (String::from("x"), GiftTy::I64),
            (String::from("y"), GiftTy::I64),
            (String::from("z"), GiftTy::I64),
        ],
    };
    let large_outcome = GiftTy::Outcome4 {
        ok: Box::new(big_struct),
        err: Box::new(GiftTy::U8),
    };
    assert_eq!(
        large_outcome.layout(),
        TypeLayout {
            size_bytes: 32,
            align_bytes: 8,
            abi_class: AbiClass::Aggregate,
        }
    );

    let vec_u8 = GiftTy::GenericInst {
        base: String::from("Vec"),
        args: vec![GiftTy::U8],
    };
    assert_eq!(
        vec_u8.layout(),
        TypeLayout {
            size_bytes: 24,
            align_bytes: 8,
            abi_class: AbiClass::Aggregate,
        }
    );

    let slice_i64 = GiftTy::GenericInst {
        base: String::from("Slice"),
        args: vec![GiftTy::I64],
    };
    assert_eq!(
        slice_i64.layout(),
        TypeLayout {
            size_bytes: 16,
            align_bytes: 8,
            abi_class: AbiClass::FatPtr2x64,
        }
    );

    let opt_i64 = GiftTy::GenericInst {
        base: String::from("Option"),
        args: vec![GiftTy::I64],
    };
    assert_eq!(
        opt_i64.layout(),
        TypeLayout {
            size_bytes: 16,
            align_bytes: 8,
            abi_class: AbiClass::Aggregate,
        }
    );

    let res_u8_str = GiftTy::GenericInst {
        base: String::from("Result"),
        args: vec![GiftTy::U8, GiftTy::StrUtf8],
    };
    assert_eq!(
        res_u8_str.layout(),
        TypeLayout {
            size_bytes: 24,
            align_bytes: 8,
            abi_class: AbiClass::Aggregate,
        }
    );
}

#[test]
fn zone_a_legality_rejects_unmonomorphized_params_and_zone_bc_handles() {
    assert!(GiftTy::I64.is_zone_a_legal());
    assert!(GiftTy::U8.is_zone_a_legal());
    assert!(GiftTy::Bool.is_zone_a_legal());
    assert!(GiftTy::F64Total.is_zone_a_legal());
    assert!(GiftTy::ByteSlice.is_zone_a_legal());
    assert!(GiftTy::StrUtf8.is_zone_a_legal());

    let param = GiftTy::GenericParam(String::from("T"));
    assert!(!param.is_zone_a_legal());
    assert_eq!(param.layout().size_bytes, 0);

    let nested_param = GiftTy::FixedArray {
        elem: Box::new(param),
        len: 4,
    };
    assert!(!nested_param.is_zone_a_legal());

    let ptr_handle = GiftTy::GenericInst {
        base: String::from("Ptr"),
        args: vec![GiftTy::U8],
    };
    assert!(!ptr_handle.is_zone_a_legal());

    let legal_vec = GiftTy::GenericInst {
        base: String::from("Vec"),
        args: vec![GiftTy::F64Total],
    };
    assert!(legal_vec.is_zone_a_legal());
}
