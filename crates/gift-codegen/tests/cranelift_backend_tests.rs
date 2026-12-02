// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift_codegen::cranelift_backend`.

#![allow(unused_imports)]

use gift_codegen::cranelift_backend::*;
use gift_ir::*;

use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

#[cfg(feature = "cranelift-backend")]
use gift_codegen::cranelift_backend::inspect_cranelift_object;
use gift_codegen::cranelift_backend::{CraneliftTarget, compile_module_cranelift};

fn pure_meta(enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    )
}

#[cfg(feature = "cranelift-backend")]
fn c_symbol_spelling(object_bytes: &[u8], name: &str) -> String {
    use object::{BinaryFormat, Object};

    let object = object::File::parse(object_bytes).expect("parse native object");
    // Mach-O records an underscore before external C symbols.
    if object.format() == BinaryFormat::MachO {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

fn term_meta() -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    )
}

fn const_i64(val: i64) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val as u64,
        0,
    )
}

fn build_fib_module() -> UpqModule {
    let mut module = UpqModule::new("fib_cranelift_test");
    module.intern_default_types();

    let fn_id: u64 = 1;
    let mut cfg = CfgBuilder::new();
    let b_entry = cfg.new_block();
    let b_base = cfg.new_block();
    let b_rec = cfg.new_block();

    cfg.switch_to_block(b_entry);
    let n = cfg.emit(
        UpqNode::new(
            OpCode::Param,
            pure_meta(OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            0,
            0,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let c1 = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
    let cmp = cfg.emit(
        UpqNode::new(
            OpCode::ICmp,
            pure_meta(OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            n.raw(),
            c1.raw(),
            CmpPred::LeS.as_u32(),
        ),
        TY_BOOL,
        DebugSpan::DUMMY,
    );
    cfg.emit(
        UpqNode::new(
            OpCode::Branch,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cmp.raw(),
            b_base.raw(),
            b_rec.raw(),
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    cfg.switch_to_block(b_base);
    cfg.emit(
        UpqNode::new(
            OpCode::Return,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            n.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    cfg.switch_to_block(b_rec);
    let n1 = cfg.emit(
        UpqNode::new(
            OpCode::ISub,
            pure_meta(OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            n.raw(),
            c1.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let f1 = cfg.emit(
        UpqNode::new(
            OpCode::Call,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY,
            fn_id as u32,
            n1.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let c2 = cfg.emit(const_i64(2), TY_I64, DebugSpan::DUMMY);
    let n2 = cfg.emit(
        UpqNode::new(
            OpCode::ISub,
            pure_meta(OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            n.raw(),
            c2.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let f2 = cfg.emit(
        UpqNode::new(
            OpCode::Call,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY,
            fn_id as u32,
            n2.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let sum = cfg.emit(
        UpqNode::new(
            OpCode::IAdd,
            pure_meta(OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            f1.raw(),
            f2.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    cfg.emit(
        UpqNode::new(
            OpCode::Return,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            sum.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    cfg.add_edge(b_entry, b_base);
    cfg.add_edge(b_entry, b_rec);
    let arena = cfg.finish(fn_id, 1);

    module.fn_sigs.push(IrFnSig {
        fn_def_id: fn_id,
        name: String::from("fib"),
        param_count: 1,
        param_types: vec![TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(arena);
    module.entry_fn_id = Some(fn_id);
    module
}

#[cfg(feature = "cranelift-backend")]
#[test]
fn cranelift_emits_elf64_object_for_fib() {
    let module = build_fib_module();
    let result = compile_module_cranelift(&module, CraneliftTarget::X86_64Linux)
        .expect("Cranelift x86_64 compilation should succeed");

    assert!(
        result.object_bytes.starts_with(b"\x7fELF"),
        "emitted object must begin with ELF64 magic"
    );
    assert_eq!(result.functions_compiled, 1);
    assert_eq!(result.opt_level, "speed");
    assert!(result.target_triple.contains("x86_64"));
}

#[cfg(feature = "cranelift-backend")]
#[test]
fn inspect_cranelift_object_verifies_text_arch_and_fib_symbol() {
    let module = build_fib_module();
    let result = compile_module_cranelift(&module, CraneliftTarget::X86_64Linux)
        .expect("Cranelift x86_64 compilation should succeed");

    let summary = inspect_cranelift_object(&result.object_bytes)
        .expect("object::File::parse should inspect emitted Cranelift ELF64 object");

    assert!(
        summary.text_bytes > 0,
        "emitted .text section must be non-empty"
    );
    assert!(
        ["X86_64", "Aarch64", "Riscv64"].contains(&summary.architecture.as_str()),
        "expected X86_64, Aarch64, or Riscv64 architecture, got {}",
        summary.architecture
    );
    assert!(
        summary.exported_symbols.contains(&String::from("fib")),
        "exported symbols must include `fib`, got {:?}",
        summary.exported_symbols
    );
    assert!(
        inspect_cranelift_object(b"invalid-object-bytes").is_err(),
        "corrupted object bytes must return an error"
    );
}

#[cfg(not(feature = "cranelift-backend"))]
#[test]
fn cranelift_stub_reports_disabled_feature_cleanly() {
    let module = build_fib_module();
    let err = compile_module_cranelift(&module, CraneliftTarget::X86_64Linux)
        .expect_err("stub must return Err when cranelift-backend feature is disabled");

    assert!(err.contains("cranelift-backend"));
    assert!(err.contains("--features cranelift-backend"));
}

#[cfg(feature = "cranelift-backend")]
#[test]
fn cranelift_compiles_and_executes_struct_return_and_ct_select() {
    let mut module = UpqModule::new("clif_struct_ct_test");
    module.intern_default_types();
    let pf = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    let tf = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

    // fn make_ledger(a, b, c) -> Ledger
    let mut mk = CfgBuilder::new();
    let b0 = mk.new_block();
    mk.switch_to_block(b0);
    let p0 = mk.emit(
        UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 0, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let p1 = mk.emit(
        UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 1, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let p2 = mk.emit(
        UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 2, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let (off, len) = mk.push_ext_operands(&[p0.raw(), p1.raw(), p2.raw()]);
    let st = mk.emit(
        UpqNode::new(
            OpCode::StructNew,
            pure_meta(OperandEnc::ExtSlice),
            pf,
            off,
            len,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    mk.emit(
        UpqNode::new(OpCode::Return, term_meta(), tf, st.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    // fn test_entry(flag) -> i64: builds Ledger(1000, 400, 1400), selects field 1 (400) if flag!=0 else field 0 (1000)
    let mut en = CfgBuilder::new();
    let eb0 = en.new_block();
    en.switch_to_block(eb0);
    let flag = en.emit(
        UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 0, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let c1000 = en.emit(const_i64(1000), TY_I64, DebugSpan::DUMMY);
    let c400 = en.emit(const_i64(400), TY_I64, DebugSpan::DUMMY);
    let c1400 = en.emit(const_i64(1400), TY_I64, DebugSpan::DUMMY);
    let (aoff, alen) = en.push_ext_operands(&[c1000.raw(), c400.raw(), c1400.raw()]);
    let led = en.emit(
        UpqNode::new(
            OpCode::Call,
            pure_meta(OperandEnc::ExtSlice),
            NodeFlags::EMPTY,
            1,
            aoff,
            alen,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let f0 = en.emit(
        UpqNode::new(
            OpCode::StructProj,
            pure_meta(OperandEnc::Inline3),
            pf,
            led.raw(),
            0,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let f1 = en.emit(
        UpqNode::new(
            OpCode::StructProj,
            pure_meta(OperandEnc::Inline3),
            pf,
            led.raw(),
            1,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let sel = en.emit(
        UpqNode::new(
            OpCode::CtSelect,
            pure_meta(OperandEnc::Inline3),
            pf,
            flag.raw(),
            f1.raw(),
            f0.raw(),
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    en.emit(
        UpqNode::new(OpCode::Return, term_meta(), tf, sel.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    module.fn_sigs.push(IrFnSig {
        fn_def_id: 1,
        name: String::from("make_ledger"),
        param_count: 3,
        param_types: vec![TY_I64, TY_I64, TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.fn_sigs.push(IrFnSig {
        fn_def_id: 2,
        name: String::from("test_entry"),
        param_count: 1,
        param_types: vec![TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.extend([mk.finish(1, 1), en.finish(2, 1)]);
    module.entry_fn_id = Some(2);

    let res = compile_module_cranelift(&module, CraneliftTarget::Host)
        .expect("Cranelift compilation of StructNew/StructProj/CtSelect must succeed");
    let summary = inspect_cranelift_object(&res.object_bytes).expect("inspect object");
    assert!(
        summary
            .exported_symbols
            .contains(&c_symbol_spelling(&res.object_bytes, "test_entry"))
    );

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let pid = std::process::id();
        let obj_path = std::path::PathBuf::from(format!("/var/tmp/gift_clif_{pid}.o"));
        let c_path = std::path::PathBuf::from(format!("/var/tmp/gift_clif_{pid}.c"));
        let bin_path = std::path::PathBuf::from(format!("/var/tmp/gift_clif_{pid}.bin"));
        std::fs::write(&obj_path, &res.object_bytes).expect("write .o");
        std::fs::write(
            &c_path,
            "extern long long test_entry(long long);\nint main(void){ return (test_entry(1)==400 && test_entry(0)==1000) ? 0 : 1; }\n",
        )
        .expect("write .c");
        let status = std::process::Command::new("cc")
            .args([
                c_path.to_str().unwrap(),
                obj_path.to_str().unwrap(),
                "-o",
                bin_path.to_str().unwrap(),
            ])
            .status()
            .expect("link with cc");
        assert!(status.success(), "cc link failed");
        let run = std::process::Command::new(&bin_path)
            .status()
            .expect("run clif binary");
        let _ = std::fs::remove_file(&obj_path);
        let _ = std::fs::remove_file(&c_path);
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            run.success(),
            "Cranelift StructNew/StructProj/CtSelect runtime verification failed"
        );
    }
}

#[cfg(feature = "cranelift-backend")]
#[test]
fn cranelift_executable_obj_exports_gift_entry_main_without_clashing() {
    let mut module = UpqModule::new("clif_exe_entry_test");
    module.intern_default_types();
    let tf = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    let c42 = cfg.emit(const_i64(42), TY_I64, DebugSpan::DUMMY);
    cfg.emit(
        UpqNode::new(OpCode::Return, term_meta(), tf, c42.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    module.fn_sigs.push(IrFnSig {
        fn_def_id: 1,
        name: String::from("main"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(cfg.finish(1, 0));
    module.entry_fn_id = Some(1);

    let obj = gift_codegen::cranelift_backend::compile_module_cranelift_executable_obj(&module)
        .expect("Cranelift executable object compilation should succeed");
    let summary = inspect_cranelift_object(&obj).expect("inspect executable object");
    let entry = c_symbol_spelling(&obj, CRANELIFT_ENTRY_SYMBOL);
    assert!(
        summary.exported_symbols.contains(&entry),
        "expected `{entry}` in exported symbols, got {:?}",
        summary.exported_symbols
    );
    assert!(
        !summary
            .exported_symbols
            .contains(&c_symbol_spelling(&obj, "main")),
        "executable object must not export `main` directly (would clash with C shim)"
    );
}

#[test]
fn clif_abi_ty_slot_counts() {
    use gift_codegen::cranelift_backend::ClifAbiTy;
    assert_eq!(ClifAbiTy::I8.abi_slot_count(), 1);
    assert_eq!(ClifAbiTy::I32.abi_slot_count(), 1);
    assert_eq!(ClifAbiTy::I64.abi_slot_count(), 1);
    assert_eq!(ClifAbiTy::F64.abi_slot_count(), 1);
    assert_eq!(ClifAbiTy::FatPtr.abi_slot_count(), 2);
}

#[cfg(feature = "cranelift-backend")]
#[test]
fn build_typed_signature_maps_scalars_and_expands_fat_ptr() {
    use cranelift_codegen::ir::{AbiParam, types};
    use cranelift_codegen::isa;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_module::default_libcall_names;
    use cranelift_object::{ObjectBuilder, ObjectModule};
    use gift_codegen::cranelift_backend::ClifAbiTy;

    let mut flag_builder = settings::builder();
    flag_builder.set("is_pic", "true").unwrap();
    let flags = settings::Flags::new(flag_builder);
    let isa_builder = isa::lookup(target_lexicon::Triple::host()).unwrap();
    let target_isa = isa_builder.finish(flags).unwrap();
    let obj_module = ObjectModule::new(
        ObjectBuilder::new(target_isa, "abi_test", default_libcall_names()).unwrap(),
    );

    let sig = gift_codegen::cranelift_backend::imp::build_typed_signature(
        &obj_module,
        &[
            ClifAbiTy::I8,
            ClifAbiTy::I32,
            ClifAbiTy::I64,
            ClifAbiTy::F64,
            ClifAbiTy::FatPtr,
        ],
        Some(ClifAbiTy::FatPtr),
    );
    assert_eq!(
        sig.params,
        vec![
            AbiParam::new(types::I8),
            AbiParam::new(types::I32),
            AbiParam::new(types::I64),
            AbiParam::new(types::F64),
            AbiParam::new(types::I64),
            AbiParam::new(types::I64),
        ]
    );
    assert_eq!(
        sig.returns,
        vec![AbiParam::new(types::I64), AbiParam::new(types::I64)]
    );
}

#[cfg(feature = "cranelift-backend")]
#[test]
fn multi_width_scalar_mapping_and_rodata_constants() {
    use cranelift_codegen::ir::types;
    use cranelift_codegen::isa;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_module::default_libcall_names;
    use cranelift_object::{ObjectBuilder, ObjectModule};
    use gift_codegen::cranelift_backend::{ClifAbiTy, GiftScalarTy, map_scalar_to_clif_type};

    let cases = [
        (GiftScalarTy::I8, ClifAbiTy::I8, types::I8),
        (GiftScalarTy::U8, ClifAbiTy::I8, types::I8),
        (GiftScalarTy::I16, ClifAbiTy::I16, types::I16),
        (GiftScalarTy::U16, ClifAbiTy::I16, types::I16),
        (GiftScalarTy::I32, ClifAbiTy::I32, types::I32),
        (GiftScalarTy::U32, ClifAbiTy::I32, types::I32),
        (GiftScalarTy::I64, ClifAbiTy::I64, types::I64),
        (GiftScalarTy::U64, ClifAbiTy::I64, types::I64),
        (GiftScalarTy::I128, ClifAbiTy::I128, types::I128),
        (GiftScalarTy::U128, ClifAbiTy::I128, types::I128),
        (GiftScalarTy::F32, ClifAbiTy::F32, types::F32),
        (GiftScalarTy::F64, ClifAbiTy::F64, types::F64),
    ];
    for (scalar, expected_abi, expected_clif) in cases {
        assert_eq!(scalar.to_clif_abi_ty(), expected_abi);
        assert_eq!(expected_abi.abi_slot_count(), 1);
        assert_eq!(map_scalar_to_clif_type(scalar), expected_clif);
    }

    let mut flag_builder = settings::builder();
    flag_builder.set("is_pic", "true").unwrap();
    let flags = settings::Flags::new(flag_builder);
    let isa_builder = isa::lookup(target_lexicon::Triple::host()).unwrap();
    let target_isa = isa_builder.finish(flags).unwrap();
    let mut obj_module = ObjectModule::new(
        ObjectBuilder::new(target_isa, "rodata_test", default_libcall_names()).unwrap(),
    );
    let id1 = gift_codegen::cranelift_backend::imp::define_rodata_str(
        &mut obj_module,
        "__gift_str_0",
        "hello gift",
    )
    .expect("define .rodata string");
    let id2 = gift_codegen::cranelift_backend::imp::define_rodata_bytes(
        &mut obj_module,
        "__gift_bytes_0",
        &[0xde, 0xad, 0xbe],
    )
    .expect("define .rodata bytes");
    assert_ne!(id1, id2);
    let emitted = obj_module
        .finish()
        .emit()
        .expect("emit object with .rodata");
    assert!(!emitted.is_empty());
}
