// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pe64` (part 2).

use super::p1_tests::*;
use super::*;
use gift_ir::module::CfgBuilder;

/// Verifies Win64 `_start` shadow-space prologue (`sub rsp, 40`), RIP-relative IAT calls,
/// and (when `.bss` is present) RIP-relative BSS arena addressing.
pub(super) fn assert_win64_code_and_fixups(pe: &[u8], info: &Pe64HeaderInfo, expect_bss: bool) {
    let text_sec = info
        .sections
        .iter()
        .find(|s| s.name == ".text")
        .expect(".text section");
    let text_off = text_sec.pointer_to_raw_data as usize;
    let text_bytes = &pe[text_off..text_off + text_sec.virtual_size as usize];

    let entry_delta = (info.address_of_entry_point - text_sec.virtual_address) as usize;
    let start_slice = &text_bytes[entry_delta..];
    // `_start` emits `endbr64` (4B), `sub rsp, 40` (48 83 EC 28), `call main` (E8 ..),
    // `mov rcx, rax` (48 89 C1), `call [rip + ExitProcess_IAT]` (FF 15 ..), `ud2` (0F 0B).
    assert!(
        start_slice.len() >= 24,
        "_start stub too short: {} bytes",
        start_slice.len()
    );
    assert_eq!(
        &start_slice[0..4],
        &[0xF3, 0x0F, 0x1E, 0xFA],
        "expected endbr64 at entry"
    );
    assert_eq!(
        &start_slice[4..8],
        &[0x48, 0x83, 0xEC, 0x28],
        "expected Win64 shadow-space `sub rsp, 40` before calling main/ExitProcess"
    );
    assert_eq!(start_slice[8], 0xE8, "expected `call main` in _start");
    assert_eq!(
        &start_slice[13..16],
        &[0x48, 0x89, 0xC1],
        "expected `mov rcx, rax` before ExitProcess"
    );
    assert_eq!(
        &start_slice[16..18],
        &[0xFF, 0x15],
        "expected RIP-relative IAT call to ExitProcess"
    );
    let exit_disp = le_i32(start_slice, 18);
    let exit_next_rip = info.address_of_entry_point + 22;
    let exit_target_rva = (i64::from(exit_next_rip) + i64::from(exit_disp)) as u32;
    assert_eq!(
        exit_target_rva,
        info.iat_dir_rva + u32::from(IAT_SLOT_EXIT_PROCESS) * 8,
        "ExitProcess IAT call must resolve to IAT[0]"
    );

    // Scan `.text` for all 3 IAT slots (`ExitProcess`, `GetStdHandle`, `WriteFile`) via `FF 15`.
    let mut iat_targets = Vec::new();
    for i in 0..text_bytes.len().saturating_sub(5) {
        if text_bytes[i] == 0xFF && text_bytes[i + 1] == 0x15 {
            let disp = le_i32(text_bytes, i + 2);
            let next_rip = text_sec.virtual_address + (i as u32) + 6;
            let target = (i64::from(next_rip) + i64::from(disp)) as u32;
            if target >= info.iat_dir_rva
                && target < info.iat_dir_rva + u32::from(IAT_SLOT_COUNT) * 8
            {
                iat_targets.push((target - info.iat_dir_rva) / 8);
            }
        }
    }
    assert!(
        iat_targets.contains(&u32::from(IAT_SLOT_EXIT_PROCESS)),
        "missing ExitProcess IAT call"
    );
    assert!(
        iat_targets.contains(&u32::from(IAT_SLOT_GET_STD_HANDLE)),
        "missing GetStdHandle IAT call"
    );
    assert!(
        iat_targets.contains(&u32::from(IAT_SLOT_WRITE_FILE)),
        "missing WriteFile IAT call"
    );

    // Verify `.bss` section presence & RIP-relative `lea rdx, [rip + disp32]` (`48 8D 15`).
    let bss_sec = info.sections.iter().find(|s| s.name == ".bss");
    if expect_bss {
        let bss = bss_sec.expect("expected `.bss` section for StructNew arena");
        assert_eq!(info.number_of_sections, 3);
        assert_eq!(bss.virtual_size, PE64_BSS_ARENA_SIZE);
        assert_eq!(bss.size_of_raw_data, 0);
        assert_eq!(bss.pointer_to_raw_data, 0);
        assert_eq!(bss.characteristics, SCN_BSS_RW);
        assert_eq!(info.size_of_uninitialized_data, PE64_BSS_ARENA_SIZE);

        let mut bss_refs = 0usize;
        for i in 0..text_bytes.len().saturating_sub(6) {
            if text_bytes[i..i + 3] == [0x48, 0x8D, 0x15] {
                let disp = le_i32(text_bytes, i + 3);
                let next_rip = text_sec.virtual_address + (i as u32) + 7;
                let target = (i64::from(next_rip) + i64::from(disp)) as u32;
                if target == bss.virtual_address {
                    bss_refs += 1;
                }
            }
        }
        assert!(
            bss_refs >= 1,
            "expected at least one RIP-relative .bss reference in .text"
        );
    } else {
        assert!(
            bss_sec.is_none(),
            "unexpected `.bss` section when no structs are allocated"
        );
        assert_eq!(info.number_of_sections, 2);
        assert_eq!(info.size_of_uninitialized_data, 0);
    }
}

#[test]
fn compile_upq_to_windows_pe64_emits_valid_exe() {
    let mut module = UpqModule::new("win64_exit42");
    module.intern_default_types();
    module.fn_sigs.push(make_sig(1, "main", 0));
    module.entry_fn_id = Some(1);
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let c42 = emit_const(&mut cfg, 42);
    emit_ret(&mut cfg, c42);
    module.functions.push(cfg.finish(1, 1));

    let pe = compile_upq_to_windows_pe64(&module).expect("PE64 compile should succeed");
    let info = validate_pe64(&pe).expect("PE64 validation should succeed");
    assert_eq!(info.machine, IMAGE_FILE_MACHINE_AMD64);
    assert_eq!(info.magic, PE32PLUS_MAGIC);
    assert_win64_code_and_fixups(&pe, &info, false);
}

#[test]
fn pe64_multi_page_text_alignment_and_fixups() {
    let mut code = vec![0x90u8; 0x1234];
    code[0..4].copy_from_slice(&[0x48, 0x83, 0xEC, 0x28]);
    code[4..7].copy_from_slice(&[0x48, 0x8D, 0x15]); // lea rdx, [rip + disp32] @ 7
    code[11..13].copy_from_slice(&[0xFF, 0x15]); // call [rip + disp32] @ 13
    let image = CompiledX86Image {
        code,
        entry_offset: 0,
        iat_fixups: vec![(13, IAT_SLOT_EXIT_PROCESS)],
        bss_fixups: vec![7],
    };
    let pe = emit_pe64_from_image(&image);
    let info = validate_pe64(&pe).expect("multi-page .text PE32+ should validate");
    assert_eq!(info.sections[0].virtual_address, 0x1000);
    assert_eq!(info.sections[0].size_of_raw_data, 0x1400);
    assert_eq!(info.sections[1].virtual_address, 0x3000);
    assert_eq!(info.sections[1].pointer_to_raw_data, 0x1600);
    assert_eq!(info.sections[2].virtual_address, 0x4000);
    assert_eq!(info.size_of_image, 0x1_4000);
    assert_eq!(pe.len(), 0x1800);
    assert_eq!(le_i32(&pe, 0x200 + 7), 0x4000 - (0x1000 + 11));
    assert_eq!(
        le_i32(&pe, 0x200 + 13),
        (0x3000 + IDATA_IAT_OFFSET as i32) - (0x1000 + 17)
    );
}
