// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pe64` (part 4).

use super::p1_tests::*;
use super::p2_tests::assert_win64_code_and_fixups;
use super::p3_tests::build_showcase_01_payment_ledger;
use super::*;
use gift_ir::module::{CfgBuilder, CmpPred, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{OpCode, UpqNode};

/// Showcase 03: Outcome4 async dispatch (`BufLease` + `Outcome4` structs + multi-way `Branch`).
pub(super) fn build_showcase_03_outcome4_async() -> UpqModule {
    let mut module = UpqModule::new("showcase_03_outcome4_async");
    module.intern_default_types();
    module.fn_sigs.push(make_sig(1, "main", 0));
    module.entry_fn_id = Some(1);

    let mut cfg = CfgBuilder::new();
    let b_entry = cfg.new_block();
    let b_ok = cfg.new_block();
    let b_fail = cfg.new_block();
    let b_merge = cfg.new_block();

    cfg.switch_to_block(b_entry);
    let c_handle = emit_const(&mut cfg, 7);
    let c_len = emit_const(&mut cfg, 64);
    let c_epoch = emit_const(&mut cfg, 1);
    let c_zero = emit_const(&mut cfg, 0);
    let c_tag_ok = emit_const(&mut cfg, 1);
    let c_tag_fail = emit_const(&mut cfg, 2);
    let lease = emit_struct_new(&mut cfg, &[c_handle, c_len, c_epoch]);
    let epoch = emit_struct_proj(&mut cfg, lease, 2);
    let is_pos = cfg.emit(
        UpqNode::new(
            OpCode::ICmp,
            pure_meta(),
            pure_flags(),
            epoch.raw(),
            c_zero.raw(),
            CmpPred::GtS as u32,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    cfg.emit(
        UpqNode::new(
            OpCode::Branch,
            term_meta(),
            term_flags(),
            is_pos.raw(),
            b_ok.raw(),
            b_fail.raw(),
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    cfg.add_edge(b_entry, b_ok);
    cfg.add_edge(b_entry, b_fail);

    cfg.switch_to_block(b_ok);
    let len = emit_struct_proj(&mut cfg, lease, 1);
    let out_ok = emit_struct_new(&mut cfg, &[c_tag_ok, len]);
    cfg.emit(
        UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_merge.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    cfg.add_edge(b_ok, b_merge);

    cfg.switch_to_block(b_fail);
    let out_fail = emit_struct_new(&mut cfg, &[c_tag_fail, c_epoch]);
    cfg.emit(
        UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_merge.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    cfg.add_edge(b_fail, b_merge);

    cfg.switch_to_block(b_merge);
    let (phi_off, phi_len) =
        cfg.push_ext_operands(&[b_ok.raw(), out_ok.raw(), b_fail.raw(), out_fail.raw()]);
    let phi_out = cfg.emit(
        UpqNode::new(OpCode::Phi, ext_meta(), pure_flags(), phi_off, phi_len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let payload = emit_struct_proj(&mut cfg, phi_out, 1);
    emit_ret(&mut cfg, payload);
    module.functions.push(cfg.finish(1, 1));
    module
}

/// Showcase 04: Constant-time MAC verification (4-word `MacTag` struct + XOR/OR + `CtSelect`).
pub(super) fn build_showcase_04_ct_mac() -> UpqModule {
    let mut module = UpqModule::new("showcase_04_ct_mac");
    module.intern_default_types();
    module.fn_sigs.push(make_sig(1, "ct_verify_mac", 2));
    module.fn_sigs.push(make_sig(2, "main", 0));
    module.entry_fn_id = Some(2);

    let mut vcfg = CfgBuilder::new();
    let vb = vcfg.new_block();
    vcfg.switch_to_block(vb);
    let exp = emit_param(&mut vcfg, 0);
    let act = emit_param(&mut vcfg, 1);
    let e0 = emit_struct_proj(&mut vcfg, exp, 0);
    let a0 = emit_struct_proj(&mut vcfg, act, 0);
    let d0 = emit_bin(&mut vcfg, OpCode::BitXor, e0, a0);
    let e1 = emit_struct_proj(&mut vcfg, exp, 1);
    let a1 = emit_struct_proj(&mut vcfg, act, 1);
    let d1 = emit_bin(&mut vcfg, OpCode::BitXor, e1, a1);
    let e2 = emit_struct_proj(&mut vcfg, exp, 2);
    let a2 = emit_struct_proj(&mut vcfg, act, 2);
    let d2 = emit_bin(&mut vcfg, OpCode::BitXor, e2, a2);
    let e3 = emit_struct_proj(&mut vcfg, exp, 3);
    let a3 = emit_struct_proj(&mut vcfg, act, 3);
    let d3 = emit_bin(&mut vcfg, OpCode::BitXor, e3, a3);
    let o01 = emit_bin(&mut vcfg, OpCode::BitOr, d0, d1);
    let o23 = emit_bin(&mut vcfg, OpCode::BitOr, d2, d3);
    let diff = emit_bin(&mut vcfg, OpCode::BitOr, o01, o23);
    let c0 = emit_const(&mut vcfg, 0);
    let c1 = emit_const(&mut vcfg, 1);
    // Constant-time branchless select: diff != 0 -> 0 (mismatch), diff == 0 -> 1 (match)
    let verified = vcfg.emit(
        UpqNode::new(
            OpCode::CtSelect,
            pure_meta(),
            pure_flags(),
            diff.raw(),
            c0.raw(),
            c1.raw(),
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    emit_ret(&mut vcfg, verified);
    module.functions.push(vcfg.finish(1, 2));

    let mut mcfg = CfgBuilder::new();
    let mb = mcfg.new_block();
    mcfg.switch_to_block(mb);
    let w0 = emit_const(&mut mcfg, 101);
    let w1 = emit_const(&mut mcfg, 202);
    let w2 = emit_const(&mut mcfg, 303);
    let w3 = emit_const(&mut mcfg, 404);
    let tag_a = emit_struct_new(&mut mcfg, &[w0, w1, w2, w3]);
    let tag_b = emit_struct_new(&mut mcfg, &[w0, w1, w2, w3]);
    let ok = emit_call_2(&mut mcfg, 1, tag_a, tag_b);
    emit_ret(&mut mcfg, ok);
    module.functions.push(mcfg.finish(2, 1));
    module
}

#[test]
fn showcase_03_outcome4_async_pe64_structs_and_branches() {
    let module = build_showcase_03_outcome4_async();
    let pe = compile_upq_to_windows_pe64(&module).expect("showcase 03 PE64 compile");
    let info = validate_pe64(&pe).expect("showcase 03 PE64 validation");
    assert_eq!(info.sections.len(), 3);
    assert_win64_code_and_fixups(&pe, &info, true);
}

#[test]
fn showcase_04_ct_mac_pe64_struct_and_ct_select() {
    let module = build_showcase_04_ct_mac();
    let pe = compile_upq_to_windows_pe64(&module).expect("showcase 04 PE64 compile");
    let info = validate_pe64(&pe).expect("showcase 04 PE64 validation");
    assert_eq!(info.sections.len(), 3);
    assert_win64_code_and_fixups(&pe, &info, true);
}

#[test]
fn validate_pe64_rejects_malformed_binaries() {
    let valid = compile_upq_to_windows_pe64(&build_showcase_01_payment_ledger()).unwrap();
    assert!(matches!(
        validate_pe64(&valid[..16]),
        Err(Pe64Error::Truncated { .. })
    ));

    let mut bad_mz = valid.clone();
    bad_mz[0] = b'X';
    assert!(matches!(
        validate_pe64(&bad_mz),
        Err(Pe64Error::InvalidDosMagic(_))
    ));

    let mut bad_pe = valid.clone();
    bad_pe[0x80] = b'X';
    assert!(matches!(
        validate_pe64(&bad_pe),
        Err(Pe64Error::InvalidPeSignature(_))
    ));

    let mut bad_machine = valid.clone();
    bad_machine[0x84..0x86].copy_from_slice(&0x014Cu16.to_le_bytes());
    assert!(matches!(
        validate_pe64(&bad_machine),
        Err(Pe64Error::InvalidMachine(0x014C))
    ));

    let mut bad_magic = valid.clone();
    bad_magic[0x98..0x9A].copy_from_slice(&0x010Bu16.to_le_bytes());
    assert!(matches!(
        validate_pe64(&bad_magic),
        Err(Pe64Error::InvalidOptionalHeaderMagic(0x010B))
    ));

    let mut bad_subsys = valid.clone();
    bad_subsys[0x98 + 68..0x98 + 70].copy_from_slice(&2u16.to_le_bytes());
    assert!(matches!(
        validate_pe64(&bad_subsys),
        Err(Pe64Error::InvalidSubsystem(2))
    ));

    let mut bad_dll = valid.clone();
    bad_dll[0x98 + 70..0x98 + 72].copy_from_slice(&0u16.to_le_bytes());
    assert!(matches!(
        validate_pe64(&bad_dll),
        Err(Pe64Error::InvalidDllCharacteristics(0))
    ));

    let mut bad_img_size = valid.clone();
    bad_img_size[0x98 + 56..0x98 + 60].copy_from_slice(&0x1234u32.to_le_bytes());
    assert!(matches!(
        validate_pe64(&bad_img_size),
        Err(Pe64Error::AlignmentViolation(_))
    ));
}
