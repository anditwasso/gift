// SPDX-License-Identifier: MPL-2.0
use WasmVerifyError::*;
use gift_mk_mach_wasm::*;
use gift_tcb_core::EvidenceLevel;

fn err_std(m: &[u8], err: WasmVerifyError) {
    assert_eq!(verify_wasm_det(m, WasmDetPolicy::standard()), Err(err));
}

#[test]
fn valid_minimal_wasm_module_attests_proven() {
    let module = [
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // \0asm v1
        0x01, 0x04, 0x01, 0x60, 0x00, 0x00, // Type: () -> ()
        0x03, 0x02, 0x01, 0x00, // Function: [type 0]
        0x05, 0x04, 0x01, 0x01, 0x01, 0x04, // Memory: bounded 1..=4 pages
        0x0A, 0x05, 0x01, 0x03, 0x00, 0x01, 0x0B, // Code: 0 locals, nop, end
    ];
    let verdict = verify_wasm_det(&module, WasmDetPolicy::standard()).expect("valid wasm");
    assert_eq!(verdict.receipt.mk_id(), MK_ID);
    assert_eq!(verdict.receipt.evidence(), EvidenceLevel::Proven);
    assert!(verdict.receipt.verify_payload(&module));
    assert_eq!(
        (
            verdict.sections_checked,
            verdict.code_bodies_checked,
            verdict.max_declared_pages
        ),
        (4, 1, 4)
    );
}

#[test]
fn valid_bounded_256_page_memory_aligned_with_wasm_emit() {
    let module = [
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // \0asm v1
        0x05, 0x05, 0x01, 0x01, 0x01, 0x80, 0x02, // Memory: bounded 1..=256 pages
    ];
    let verdict = verify_wasm_det(&module, WasmDetPolicy::standard()).expect("bounded 256");
    assert_eq!(verdict.max_declared_pages, DEFAULT_MAX_PAGES);
}

#[test]
fn rejects_bad_magic_and_version() {
    err_std(&[], TruncatedHeader);
    err_std(&[0x00, 0x61, 0x73, 0x6D, 1, 0, 0], TruncatedHeader);
    err_std(&[0x00, 0x61, 0x73, 0x58, 1, 0, 0, 0], InvalidMagic);
    err_std(&[0x00, 0x61, 0x73, 0x6D, 2, 0, 0, 0], UnsupportedVersion);
}

#[test]
fn rejects_truncated_section_and_memory_violations() {
    let truncated = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x01, 0x0A, 0x01, 0x60];
    err_std(
        &truncated,
        TruncatedSection {
            section_id: 1,
            offset: 8,
        },
    );

    let shared = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x04, 0x01, 0x03, 0x01, 0x04,
    ];
    err_std(&shared, SharedMemoryForbidden { offset: 11 });

    let unbounded = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x03, 0x01, 0x00, 0x01,
    ];
    err_std(&unbounded, UnboundedMemory { offset: 11 });

    // Import section (2): 1 import "e"."m" kind=0x02 (memory) flags=0x00 min=1 (unbounded)
    let imported_unbounded = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x02, 0x08, 0x01, 0x01, b'e', 0x01, b'm', 0x02, 0x00,
        0x01,
    ];
    err_std(&imported_unbounded, UnboundedMemory { offset: 16 });

    // Import section (2): 1 import "e"."m" kind=0x02 (memory) flags=0x03 min=1 max=4 (shared)
    let imported_shared = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x02, 0x09, 0x01, 0x01, b'e', 0x01, b'm', 0x02, 0x03,
        0x01, 0x04,
    ];
    err_std(&imported_shared, SharedMemoryForbidden { offset: 16 });

    let too_big = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x04, 0x01, 0x01, 0x01, 0x0A,
    ];
    assert_eq!(
        verify_wasm_det(&too_big, WasmDetPolicy::new(8)),
        Err(MemoryExceedsMaxPages {
            pages: 10,
            max_pages: 8
        })
    );
}

#[test]
fn rejects_atomic_opcode_prefix_0xfe() {
    let atomic_fence = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x0A, 0x07, 0x01, 0x05, 0x00, 0xFE, 0x03, 0x00, 0x0B,
    ];
    err_std(&atomic_fence, AtomicOpcodeForbidden { offset: 13 });

    let atomic_wait32 = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x0A, 0x08, 0x01, 0x06, 0x00, 0xFE, 0x01, 0x02, 0x00,
        0x0B,
    ];
    err_std(&atomic_wait32, AtomicOpcodeForbidden { offset: 13 });

    assert_eq!(MK_ID.get(), 6);
    assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
}

#[test]
fn rejects_unknown_and_out_of_order_sections() {
    let unknown = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 13, 0];
    err_std(
        &unknown,
        UnknownSectionId {
            section_id: 13,
            offset: 8,
        },
    );

    let duplicate_mem = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 5, 4, 1, 1, 1, 4, 5, 4, 1, 1, 1, 4,
    ];
    err_std(
        &duplicate_mem,
        OutOfOrderSection {
            section_id: 5,
            offset: 14,
        },
    );
}

#[test]
fn rejects_truncated_and_overflowing_leb128_and_section_sizes() {
    let trunc_leb = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x01, 0x80];
    err_std(&trunc_leb, TruncatedLeb128 { offset: 9 });

    // 5th LEB128 byte has high bits set (overflows u32)
    let ovf_bits = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0x10,
    ];
    err_std(&ovf_bits, Leb128Overflow { offset: 9 });

    // 6-byte overlong LEB128 exceeds max_bytes = 5
    let overlong = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x01, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00,
    ];
    err_std(&overlong, Leb128Overflow { offset: 9 });

    // Maximum u32 section length must fail closed without wrapping or panicking
    let max_sec = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F,
    ];
    assert!(matches!(
        verify_wasm_det(&max_sec, WasmDetPolicy::standard()),
        Err(TruncatedSection {
            section_id: 1,
            offset: 8
        } | SectionOverflow {
            section_id: 1,
            offset: 8
        })
    ));
}

#[test]
fn rejects_invalid_memory_limits_and_arch_ceiling() {
    // min_pages (5) > max_pages (2)
    let inverted = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x04, 0x01, 0x01, 0x05, 0x02,
    ];
    err_std(
        &inverted,
        InvalidMemoryLimits {
            flags: 0x01,
            offset: 11,
        },
    );

    // Reserved/unknown flags bit (0x04)
    let bad_flags = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x04, 0x01, 0x04, 0x01, 0x02,
    ];
    err_std(
        &bad_flags,
        InvalidMemoryLimits {
            flags: 0x04,
            offset: 11,
        },
    );

    // 65,537 pages exceeds Wasm32 4 GiB architectural ceiling even under permissive policy
    let over_arch = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x06, 0x01, 0x01, 0x01, 0x81, 0x80, 0x04,
    ];
    assert_eq!(
        verify_wasm_det(&over_arch, WasmDetPolicy::new(u32::MAX)),
        Err(InvalidMemoryLimits {
            flags: 0x01,
            offset: 11,
        })
    );

    // Trailing unexpected byte inside Memory section
    let trailing_mem = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x05, 0x01, 0x01, 0x01, 0x04, 0x99,
    ];
    err_std(&trailing_mem, MalformedBody { offset: 14 });
}

#[test]
fn rejects_malformed_code_bodies_local_overflow_and_import_limits() {
    // Two local groups summing to u32::MAX + 1 must fail closed via checked_add
    let local_overflow = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x0A, 12, 0x01, 10, 0x02, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F,
        0x7F, 0x01, 0x7F, 0x0B,
    ];
    err_std(&local_overflow, MalformedBody { offset: 19 });

    // Function body missing terminal 0x0B (end) opcode
    let missing_end = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x0A, 4, 0x01, 2, 0x00, 0x01,
    ];
    err_std(&missing_end, MalformedBody { offset: 14 });

    // Invalid 0xFC sub-opcode (0x7F)
    let bad_fc = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x0A, 6, 0x01, 4, 0x00, 0xFC, 0x7F, 0x0B,
    ];
    err_std(&bad_fc, MalformedBody { offset: 13 });

    // Import table with inverted min (5) > max (2)
    let bad_import_table = [
        0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x02, 10, 0x01, 0x01, b'e', 0x01, b't', 0x01, 0x70,
        0x01, 0x05, 0x02,
    ];
    err_std(&bad_import_table, MalformedBody { offset: 20 });
}
