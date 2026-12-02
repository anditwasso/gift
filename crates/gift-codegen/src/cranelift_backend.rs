// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Optional Tier-2 Cranelift compiler backend for ELF64 object emission (`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`).
//!
//! Lowers [`gift_ir::module::UpqModule`] GPQ-SSA functions through Cranelift's
//! ISLE instruction selector, `regalloc2` register allocator, and e-graph/LICM
//! mid-end optimizer (`opt_level = "speed"`) to emit native ELF64 `.o` object bytes.
//!
//! When built without `--features cranelift-backend`, a zero-dependency stub is
//! compiled so default 0-dep builds remain warning-free.

use gift_ir::module::UpqModule;

/// Target architecture and OS triple for Cranelift ELF64 object emission.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum CraneliftTarget {
    /// Current host platform triple (`target_lexicon::Triple::host()`).
    Host,
    /// Linux x86-64 ELF64 (`x86_64-unknown-linux-gnu`).
    X86_64Linux,
    /// Linux AArch64 ELF64 (`aarch64-unknown-linux-gnu`).
    AArch64Linux,
    /// Linux RISC-V 64-bit GC ELF64 (`riscv64gc-unknown-linux-gnu`).
    Riscv64Linux,
}

/// Output of a Cranelift module compilation into relocatable object bytes.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CraneliftEmitResult {
    /// Emitted ELF64 (or host-native) relocatable `.o` object bytes.
    pub object_bytes: Vec<u8>,
    /// Canonical target triple string used to configure the Cranelift ISA.
    pub target_triple: String,
    /// Number of function bodies defined and lowered into the object file.
    pub functions_compiled: usize,
    /// Cranelift optimization level configured on the ISA (`"speed"`).
    pub opt_level: &'static str,
}

/// Exported C-ABI entry symbol name used by [`compile_module_cranelift_executable_obj`]
/// so host C shims can invoke the Gift `main` entry point without colliding with libc `main`.
pub const CRANELIFT_ENTRY_SYMBOL: &str = "gift_entry_main";

/// Fixed-width Gift scalar types lowered to multi-width Cranelift IR types.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum GiftScalarTy {
    /// Signed 8-bit integer (`I8`).
    I8,
    /// Unsigned 8-bit integer (`U8`).
    U8,
    /// Signed 16-bit integer (`I16`).
    I16,
    /// Unsigned 16-bit integer (`U16`).
    U16,
    /// Signed 32-bit integer (`I32`).
    I32,
    /// Unsigned 32-bit integer (`U32`).
    U32,
    /// Signed 64-bit integer (`I64`).
    I64,
    /// Unsigned 64-bit integer (`U64`).
    U64,
    /// Signed 128-bit integer (`I128`).
    I128,
    /// Unsigned 128-bit integer (`U128`).
    U128,
    /// IEEE 754-2019 32-bit float (`F32`).
    F32,
    /// IEEE 754-2019 64-bit float (`F64`).
    F64,
}

impl GiftScalarTy {
    /// Maps this Gift scalar type to its canonical [`ClifAbiTy`] representation.
    #[must_use]
    pub const fn to_clif_abi_ty(self) -> ClifAbiTy {
        match self {
            Self::I8 | Self::U8 => ClifAbiTy::I8,
            Self::I16 | Self::U16 => ClifAbiTy::I16,
            Self::I32 | Self::U32 => ClifAbiTy::I32,
            Self::I64 | Self::U64 => ClifAbiTy::I64,
            Self::I128 | Self::U128 => ClifAbiTy::I128,
            Self::F32 => ClifAbiTy::F32,
            Self::F64 => ClifAbiTy::F64,
        }
    }
}

/// Multi-type Cranelift ABI value classification escaping the flat `I64`-only scalar cage.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum ClifAbiTy {
    /// 8-bit integer (`I8` / `U8`).
    I8,
    /// 16-bit integer (`I16` / `U16`).
    I16,
    /// 32-bit integer (`I32` / `U32`).
    I32,
    /// 64-bit integer or pointer (`I64` / `U64` / `Bool`).
    I64,
    /// 128-bit integer (`I128` / `U128`).
    I128,
    /// IEEE-754 32-bit float (`F32`).
    F32,
    /// IEEE-754 64-bit float (`F64`).
    F64,
    /// 16-byte fat pointer (`&[T]` / `Str`), lowered as `(ptr: I64, len: I64)`.
    FatPtr,
}

impl ClifAbiTy {
    /// Number of Cranelift ABI scalar slots occupied by this type.
    #[must_use]
    pub const fn abi_slot_count(self) -> usize {
        match self {
            Self::FatPtr => 2,
            Self::I8 | Self::I16 | Self::I32 | Self::I64 | Self::I128 | Self::F32 | Self::F64 => 1,
        }
    }
}

/// Maps a [`GiftScalarTy`] to its exact Cranelift IR scalar [`cranelift_codegen::ir::Type`].
#[cfg(feature = "cranelift-backend")]
#[must_use]
pub const fn map_scalar_to_clif_type(ty: GiftScalarTy) -> cranelift_codegen::ir::Type {
    use cranelift_codegen::ir::types;
    match ty {
        GiftScalarTy::I8 | GiftScalarTy::U8 => types::I8,
        GiftScalarTy::I16 | GiftScalarTy::U16 => types::I16,
        GiftScalarTy::I32 | GiftScalarTy::U32 => types::I32,
        GiftScalarTy::I64 | GiftScalarTy::U64 => types::I64,
        GiftScalarTy::I128 | GiftScalarTy::U128 => types::I128,
        GiftScalarTy::F32 => types::F32,
        GiftScalarTy::F64 => types::F64,
    }
}

/// Compiles a [`UpqModule`] into relocatable object bytes using Cranelift (`opt_level = "speed"`).
///
/// # Errors
/// Returns an error if `module` has no functions, fails structural arena validation,
/// targets an unsupported ISA triple, contains an unsupported UPQ opcode, or fails
/// Cranelift compilation or object emission.
#[cfg(feature = "cranelift-backend")]
pub fn compile_module_cranelift(
    module: &UpqModule,
    target: CraneliftTarget,
) -> Result<CraneliftEmitResult, String> {
    imp::compile_module(module, target, None)
}

/// Returns an error indicating that the `cranelift-backend` Cargo feature is disabled.
///
/// # Errors
/// Always returns an error when compiled without `--features cranelift-backend`.
#[cfg(not(feature = "cranelift-backend"))]
pub fn compile_module_cranelift(
    _module: &UpqModule,
    _target: CraneliftTarget,
) -> Result<CraneliftEmitResult, String> {
    Err(
        "cranelift-backend feature is not enabled; rebuild with --features cranelift-backend"
            .to_string(),
    )
}

/// Compiles a [`UpqModule`] into a host-native relocatable `.o` object ready to link
/// with a C `main` shim, exporting the Gift entry function as [`CRANELIFT_ENTRY_SYMBOL`]
/// (`gift_entry_main`) so it does not clash with libc's `main`.
///
/// # Errors
/// Returns an error if `module` lacks an entry function, fails arena validation,
/// or fails Cranelift ISA setup, lowering, or host-native object emission.
#[cfg(feature = "cranelift-backend")]
pub fn compile_module_cranelift_executable_obj(module: &UpqModule) -> Result<Vec<u8>, String> {
    imp::compile_module(module, CraneliftTarget::Host, Some(CRANELIFT_ENTRY_SYMBOL))
        .map(|res| res.object_bytes)
}

/// Returns an error indicating that the `cranelift-backend` Cargo feature is disabled.
///
/// # Errors
/// Always returns an error when compiled without `--features cranelift-backend`.
#[cfg(not(feature = "cranelift-backend"))]
pub fn compile_module_cranelift_executable_obj(_module: &UpqModule) -> Result<Vec<u8>, String> {
    Err(
        "cranelift-backend feature is not enabled; rebuild with --features cranelift-backend"
            .to_string(),
    )
}

/// Verified structural summary parsed from a Cranelift-emitted ELF64 relocatable object.
#[cfg(feature = "cranelift-backend")]
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct VerifiedObjectSummary {
    /// Canonical architecture reported by `object::File::architecture` (e.g. `"X86_64"`).
    pub architecture: String,
    /// Size in bytes of the executable `.text` section.
    pub text_bytes: usize,
    /// Sorted list of globally defined (exported) symbol names in the object file.
    pub exported_symbols: Vec<String>,
}

/// Parses and inspects a Cranelift-emitted ELF64 `.o` object file using the `object` crate.
///
/// # Errors
/// Returns an error if `bytes` cannot be parsed as a valid object file, lacks a `.text`
/// (or `__text`) section, or reports a section size exceeding `usize`.
#[cfg(feature = "cranelift-backend")]
pub fn inspect_cranelift_object(bytes: &[u8]) -> Result<VerifiedObjectSummary, String> {
    imp::inspect_object(bytes)
}

#[cfg(feature = "cranelift-backend")]
#[doc(hidden)]
pub mod imp {
    use std::collections::BTreeMap;
    use std::str::FromStr;

    use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
    use cranelift_codegen::ir::{AbiParam, Block, InstBuilder, MemFlags, TrapCode, Value, types};
    use cranelift_codegen::isa;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
    use cranelift_module::{
        DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names,
    };
    use cranelift_object::{ObjectBuilder, ObjectModule};
    use gift_ir::module::{
        CmpPred, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_U64, TY_UNIT, UpqModule,
    };
    use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena};
    use object::{Object, ObjectSection, ObjectSymbol};
    use target_lexicon::Triple;

    use super::{
        ClifAbiTy, CraneliftEmitResult, CraneliftTarget, GiftScalarTy, VerifiedObjectSummary,
    };

    const OPT_LEVEL: &str = "speed";
    const CANONICAL_QNAN_F64_BITS: u64 = 0x7FF8_0000_0000_0000;

    #[derive(Debug, Clone)]
    struct DeclaredFn {
        func_id: FuncId,
        name: String,
        param_tys: Vec<ClifAbiTy>,
        ret_ty: Option<ClifAbiTy>,
    }

    const TARGET_TRIPLES: &[(CraneliftTarget, &str)] = &[
        (CraneliftTarget::X86_64Linux, "x86_64-unknown-linux-gnu"),
        (CraneliftTarget::AArch64Linux, "aarch64-unknown-linux-gnu"),
        (CraneliftTarget::Riscv64Linux, "riscv64gc-unknown-linux-gnu"),
    ];

    /// Compiles `module` into an ELF64 relocatable object using Cranelift ISLE and `regalloc2`.
    pub(super) fn compile_module(
        module: &UpqModule,
        target: CraneliftTarget,
        entry_symbol_alias: Option<&str>,
    ) -> Result<CraneliftEmitResult, String> {
        if module.functions.is_empty() {
            return Err("UpqModule contains no functions to compile".to_string());
        }

        let triple = resolve_triple(target)?;
        let target_triple = triple.to_string();

        let mut flag_builder = settings::builder();
        flag_builder
            .set("opt_level", OPT_LEVEL)
            .map_err(|e| format!("failed to set Cranelift opt_level={OPT_LEVEL}: {e}"))?;
        flag_builder
            .set("is_pic", "true")
            .map_err(|e| format!("failed to set Cranelift is_pic=true: {e}"))?;
        let flags = settings::Flags::new(flag_builder);

        let isa_builder = isa::lookup(triple)
            .map_err(|e| format!("unsupported Cranelift target `{target_triple}`: {e}"))?;
        let target_isa = isa_builder
            .finish(flags)
            .map_err(|e| format!("failed to build Cranelift ISA `{target_triple}`: {e}"))?;

        let obj_name = if module.name.is_empty() {
            "gift_module".to_string()
        } else {
            module.name.clone()
        };
        let obj_builder = ObjectBuilder::new(target_isa, obj_name, default_libcall_names())
            .map_err(|e| format!("failed to create Cranelift ObjectBuilder: {e}"))?;
        let mut obj_module = ObjectModule::new(obj_builder);

        let declared = declare_all_functions(module, &mut obj_module, entry_symbol_alias)?;
        let uses_agg = crate::backend_common::module_uses_agg_arena(module);
        let agg_arena_id: Option<DataId> = if uses_agg {
            let id = obj_module
                .declare_data("__gift_agg_arena", Linkage::Local, true, false)
                .map_err(|e| format!("failed to declare aggregate BSS arena: {e}"))?;
            let mut desc = DataDescription::new();
            desc.define_zeroinit(1_048_576);
            obj_module
                .define_data(id, &desc)
                .map_err(|e| format!("failed to define aggregate BSS arena: {e}"))?;
            Some(id)
        } else {
            None
        };

        let mut ctx = obj_module.make_context();
        let mut fn_builder_ctx = FunctionBuilderContext::new();
        let mut functions_compiled = 0usize;

        for arena in &module.functions {
            if !arena.validate() {
                return Err(format!(
                    "UpqFunctionArena fn_def_id={} failed structural validation",
                    arena.fn_def_id
                ));
            }
            let decl = declared.get(&arena.fn_def_id).ok_or_else(|| {
                format!(
                    "missing Cranelift declaration for fn_def_id={}",
                    arena.fn_def_id
                )
            })?;

            ctx.func.signature = build_typed_signature(&obj_module, &decl.param_tys, decl.ret_ty);

            lower_function(
                module,
                arena,
                decl,
                &declared,
                agg_arena_id,
                &mut obj_module,
                &mut ctx.func,
                &mut fn_builder_ctx,
            )?;

            obj_module
                .define_function(decl.func_id, &mut ctx)
                .map_err(|e| format!("Cranelift failed to define `{}`: {e}", decl.name))?;
            obj_module.clear_context(&mut ctx);
            functions_compiled += 1;
        }

        let product = obj_module.finish();
        let object_bytes = product
            .emit()
            .map_err(|e| format!("failed to emit Cranelift object bytes: {e}"))?;

        Ok(CraneliftEmitResult {
            object_bytes,
            target_triple,
            functions_compiled,
            opt_level: OPT_LEVEL,
        })
    }

    fn resolve_triple(target: CraneliftTarget) -> Result<Triple, String> {
        if target == CraneliftTarget::Host {
            return Ok(Triple::host());
        }
        let spec = TARGET_TRIPLES
            .iter()
            .find_map(|&(t, s)| (t == target).then_some(s))
            .ok_or_else(|| format!("unsupported Cranelift target `{target:?}`"))?;
        Triple::from_str(spec).map_err(|e| format!("invalid Cranelift triple `{spec}`: {e}"))
    }

    fn push_abi_ty(params: &mut Vec<AbiParam>, ty: ClifAbiTy) {
        match ty {
            ClifAbiTy::I8 => params.push(AbiParam::new(types::I8)),
            ClifAbiTy::I16 => params.push(AbiParam::new(types::I16)),
            ClifAbiTy::I32 => params.push(AbiParam::new(types::I32)),
            ClifAbiTy::I64 => params.push(AbiParam::new(types::I64)),
            ClifAbiTy::I128 => params.push(AbiParam::new(types::I128)),
            ClifAbiTy::F32 => params.push(AbiParam::new(types::F32)),
            ClifAbiTy::F64 => params.push(AbiParam::new(types::F64)),
            ClifAbiTy::FatPtr => {
                params.push(AbiParam::new(types::I64));
                params.push(AbiParam::new(types::I64));
            }
        }
    }

    /// Declares and defines an immutable `.rodata` byte constant inside `obj_module`.
    ///
    /// # Errors
    /// Returns an error if `obj_module` fails to declare or define `symbol_name`.
    pub fn define_rodata_bytes(
        obj_module: &mut ObjectModule,
        symbol_name: &str,
        bytes: &[u8],
    ) -> Result<DataId, String> {
        let data_id = obj_module
            .declare_data(symbol_name, Linkage::Local, false, false)
            .map_err(|e| format!("failed to declare .rodata symbol `{symbol_name}`: {e}"))?;
        let mut desc = DataDescription::new();
        desc.define(bytes.to_vec().into_boxed_slice());
        obj_module
            .define_data(data_id, &desc)
            .map_err(|e| format!("failed to define .rodata symbol `{symbol_name}`: {e}"))?;
        Ok(data_id)
    }

    /// Declares and defines an immutable UTF-8 string constant in `.rodata`.
    ///
    /// # Errors
    /// Returns an error if `obj_module` fails to declare or define `symbol_name`.
    pub fn define_rodata_str(
        obj_module: &mut ObjectModule,
        symbol_name: &str,
        text: &str,
    ) -> Result<DataId, String> {
        define_rodata_bytes(obj_module, symbol_name, text.as_bytes())
    }

    /// Builds a Cranelift IR signature from `ClifAbiTy` parameter and return types.
    pub fn build_typed_signature(
        obj_module: &ObjectModule,
        params: &[ClifAbiTy],
        ret: Option<ClifAbiTy>,
    ) -> cranelift_codegen::ir::Signature {
        let mut sig = obj_module.make_signature();
        for &ty in params {
            push_abi_ty(&mut sig.params, ty);
        }
        if let Some(ret_ty) = ret {
            push_abi_ty(&mut sig.returns, ret_ty);
        }
        sig
    }

    fn resolve_gift_scalar_ty(module_types: &[IrTypeInfo], ty: TypeId) -> Option<GiftScalarTy> {
        if ty == TY_I64 {
            return Some(GiftScalarTy::I64);
        }
        if ty == TY_U64 {
            return Some(GiftScalarTy::U64);
        }
        if ty == TY_F64 {
            return Some(GiftScalarTy::F64);
        }
        let info = module_types.iter().find(|t| t.id == ty)?;
        match info.name.as_str() {
            "I8" | "i8" => Some(GiftScalarTy::I8),
            "U8" | "u8" => Some(GiftScalarTy::U8),
            "I16" | "i16" => Some(GiftScalarTy::I16),
            "U16" | "u16" => Some(GiftScalarTy::U16),
            "I32" | "i32" => Some(GiftScalarTy::I32),
            "U32" | "u32" => Some(GiftScalarTy::U32),
            "I64" | "i64" | "Int" => Some(GiftScalarTy::I64),
            "U64" | "u64" => Some(GiftScalarTy::U64),
            "I128" | "i128" => Some(GiftScalarTy::I128),
            "U128" | "u128" => Some(GiftScalarTy::U128),
            "F32" | "f32" => Some(GiftScalarTy::F32),
            "F64" | "f64" => Some(GiftScalarTy::F64),
            _ => None,
        }
    }

    fn resolve_clif_abi_ty(module_types: &[IrTypeInfo], ty: TypeId) -> ClifAbiTy {
        resolve_gift_scalar_ty(module_types, ty)
            .map_or(ClifAbiTy::I64, GiftScalarTy::to_clif_abi_ty)
    }

    fn resolve_cast_width_bits(module_types: &[IrTypeInfo], ty: TypeId, hint_b: u32) -> u8 {
        if ty == TY_BOOL {
            return 1;
        }
        if let Some(scalar) = resolve_gift_scalar_ty(module_types, ty) {
            return match scalar {
                GiftScalarTy::I8 | GiftScalarTy::U8 => 8,
                GiftScalarTy::I16 | GiftScalarTy::U16 => 16,
                GiftScalarTy::I32 | GiftScalarTy::U32 => 32,
                _ => match hint_b {
                    1 | 8 | 16 | 32 | 64 => hint_b as u8,
                    _ => 64,
                },
            };
        }
        if let Some(info) = module_types.iter().find(|t| t.id == ty)
            && matches!(info.name.as_str(), "Bool" | "bool")
        {
            return 1;
        }
        match hint_b {
            1 | 8 | 16 | 32 | 64 => hint_b as u8,
            _ => 64,
        }
    }

    fn abi_val_to_i64_slot(builder: &mut FunctionBuilder<'_>, val: Value, ty: ClifAbiTy) -> Value {
        match ty {
            ClifAbiTy::I64 | ClifAbiTy::FatPtr => val,
            ClifAbiTy::I8 | ClifAbiTy::I16 | ClifAbiTy::I32 => {
                builder.ins().uextend(types::I64, val)
            }
            ClifAbiTy::I128 => builder.ins().ireduce(types::I64, val),
            ClifAbiTy::F32 => {
                let bits32 = builder.ins().bitcast(types::I32, MemFlags::new(), val);
                builder.ins().uextend(types::I64, bits32)
            }
            ClifAbiTy::F64 => builder.ins().bitcast(types::I64, MemFlags::new(), val),
        }
    }

    fn i64_slot_to_abi_val(builder: &mut FunctionBuilder<'_>, val: Value, ty: ClifAbiTy) -> Value {
        match ty {
            ClifAbiTy::I64 | ClifAbiTy::FatPtr => val,
            ClifAbiTy::I8 => builder.ins().ireduce(types::I8, val),
            ClifAbiTy::I16 => builder.ins().ireduce(types::I16, val),
            ClifAbiTy::I32 => builder.ins().ireduce(types::I32, val),
            ClifAbiTy::I128 => builder.ins().sextend(types::I128, val),
            ClifAbiTy::F32 => {
                let bits32 = builder.ins().ireduce(types::I32, val);
                builder.ins().bitcast(types::F32, MemFlags::new(), bits32)
            }
            ClifAbiTy::F64 => builder.ins().bitcast(types::F64, MemFlags::new(), val),
        }
    }

    fn canon_f64_to_i64_slot(builder: &mut FunctionBuilder<'_>, fval: Value) -> Value {
        let bits = builder.ins().bitcast(types::I64, MemFlags::new(), fval);
        let is_nan = builder.ins().fcmp(FloatCC::NotEqual, fval, fval);
        let qnan = builder
            .ins()
            .iconst(types::I64, CANONICAL_QNAN_F64_BITS as i64);
        builder.ins().select(is_nan, qnan, bits)
    }

    fn map_float_cmp_pred(pred: CmpPred) -> FloatCC {
        match pred {
            CmpPred::Eq => FloatCC::Equal,
            CmpPred::Ne => FloatCC::NotEqual,
            CmpPred::LtS | CmpPred::LtU => FloatCC::LessThan,
            CmpPred::LeS | CmpPred::LeU => FloatCC::LessThanOrEqual,
            CmpPred::GtS | CmpPred::GtU => FloatCC::GreaterThan,
            CmpPred::GeS | CmpPred::GeU => FloatCC::GreaterThanOrEqual,
        }
    }

    fn resolve_param_count(sig_param_count: u32, arena: Option<&UpqFunctionArena>) -> usize {
        let mut count = sig_param_count;
        if let Some(a) = arena {
            for node in &a.nodes {
                if node.opcode() == Some(OpCode::Param) {
                    count = count.max(node.a.saturating_add(1));
                }
            }
        }
        count as usize
    }

    fn declare_one(
        obj_module: &mut ObjectModule,
        name: &str,
        param_tys: Vec<ClifAbiTy>,
        ret_ty: Option<ClifAbiTy>,
        linkage: Linkage,
    ) -> Result<DeclaredFn, String> {
        let clif_sig = build_typed_signature(obj_module, &param_tys, ret_ty);
        let func_id = obj_module
            .declare_function(name, linkage, &clif_sig)
            .map_err(|e| format!("failed to declare function `{name}`: {e}"))?;
        Ok(DeclaredFn {
            func_id,
            name: name.to_string(),
            param_tys,
            ret_ty,
        })
    }

    fn declare_all_functions(
        module: &UpqModule,
        obj_module: &mut ObjectModule,
        entry_symbol_alias: Option<&str>,
    ) -> Result<BTreeMap<u64, DeclaredFn>, String> {
        let mut declared = BTreeMap::new();
        let has_named_main = module.fn_sigs.iter().any(|s| s.name == "main");
        let mut entry_mapped = false;

        for fn_sig in &module.fn_sigs {
            let arena = module.find_fn_by_id(fn_sig.fn_def_id);
            let param_count = resolve_param_count(fn_sig.param_count, arena);
            let is_entry = entry_symbol_alias.is_some()
                && arena.is_some()
                && (fn_sig.name == "main"
                    || (!has_named_main && module.entry_fn_id == Some(fn_sig.fn_def_id)));
            let export_name = match entry_symbol_alias {
                Some(alias) if is_entry => {
                    entry_mapped = true;
                    alias
                }
                _ => fn_sig.name.as_str(),
            };
            let param_tys: Vec<ClifAbiTy> = (0..param_count)
                .map(|i| {
                    fn_sig
                        .param_types
                        .get(i)
                        .copied()
                        .map_or(ClifAbiTy::I64, |ty| resolve_clif_abi_ty(&module.types, ty))
                })
                .collect();
            let ret_ty = if is_entry {
                Some(ClifAbiTy::I64)
            } else if fn_sig.ret_type == TY_UNIT {
                None
            } else {
                Some(resolve_clif_abi_ty(&module.types, fn_sig.ret_type))
            };
            let linkage = if arena.is_some() {
                Linkage::Export
            } else {
                Linkage::Import
            };
            let decl = declare_one(obj_module, export_name, param_tys, ret_ty, linkage)?;
            declared.insert(fn_sig.fn_def_id, decl);
        }

        for arena in &module.functions {
            if declared.contains_key(&arena.fn_def_id) {
                continue;
            }
            let is_entry = entry_symbol_alias.is_some()
                && !entry_mapped
                && module.entry_fn_id == Some(arena.fn_def_id);
            let fallback_name = format!("gift_fn_{}", arena.fn_def_id);
            let export_name = match entry_symbol_alias {
                Some(alias) if is_entry => {
                    entry_mapped = true;
                    alias
                }
                _ => fallback_name.as_str(),
            };
            let param_count = resolve_param_count(0, Some(arena));
            let param_tys = vec![ClifAbiTy::I64; param_count];
            let decl = declare_one(
                obj_module,
                export_name,
                param_tys,
                Some(ClifAbiTy::I64),
                Linkage::Export,
            )?;
            declared.insert(arena.fn_def_id, decl);
        }

        if let Some(alias) = entry_symbol_alias
            && !entry_mapped
        {
            return Err(format!(
                "UpqModule has no `main` or entry function to export as `{alias}`"
            ));
        }

        Ok(declared)
    }

    fn map_cmp_pred(pred: CmpPred) -> IntCC {
        match pred {
            CmpPred::Eq => IntCC::Equal,
            CmpPred::Ne => IntCC::NotEqual,
            CmpPred::LtS => IntCC::SignedLessThan,
            CmpPred::LeS => IntCC::SignedLessThanOrEqual,
            CmpPred::GtS => IntCC::SignedGreaterThan,
            CmpPred::GeS => IntCC::SignedGreaterThanOrEqual,
            CmpPred::LtU => IntCC::UnsignedLessThan,
            CmpPred::LeU => IntCC::UnsignedLessThanOrEqual,
            CmpPred::GtU => IntCC::UnsignedGreaterThan,
            CmpPred::GeU => IntCC::UnsignedGreaterThanOrEqual,
        }
    }

    fn resolve_block(
        clif_blocks: &[Block],
        idx: usize,
        fn_name: &str,
        role: &str,
    ) -> Result<Block, String> {
        clif_blocks
            .get(idx)
            .copied()
            .ok_or_else(|| format!("{role} target BlockId({idx}) out of bounds in `{fn_name}`"))
    }

    fn node_var(
        arena: &UpqFunctionArena,
        node_idx: usize,
        operand: u32,
    ) -> Result<Variable, String> {
        let idx = operand as usize;
        if idx >= arena.nodes.len() {
            return Err(format!(
                "operand NodeId({operand}) out of bounds (node_count={}) at fn_def_id={} node {node_idx}",
                arena.nodes.len(),
                arena.fn_def_id
            ));
        }
        Ok(Variable::from_u32(operand))
    }

    fn collect_phi_copies(
        arena: &UpqFunctionArena,
        from_block: u32,
        target_block: usize,
    ) -> Result<Vec<(Variable, Variable)>, String> {
        let Some(span) = arena.block_spans.get(target_block) else {
            return Ok(Vec::new());
        };
        let start = span.node_start as usize;
        let end = start + (span.node_len as usize);
        let mut copies = Vec::new();
        for node_idx in start..end {
            let node = arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(pairs) = arena.ext_slice(node.a, node.b)
            {
                let dst_var = Variable::from_u32(
                    u32::try_from(node_idx).map_err(|_| "node index exceeds u32".to_string())?,
                );
                for pair in pairs.as_chunks::<2>().0 {
                    if pair[0] == from_block {
                        let src_var = node_var(arena, node_idx, pair[1])?;
                        copies.push((dst_var, src_var));
                    }
                }
            }
        }
        Ok(copies)
    }

    fn emit_parallel_phi_copies(
        builder: &mut FunctionBuilder<'_>,
        copies: &[(Variable, Variable)],
    ) {
        if copies.is_empty() {
            return;
        }
        let values: Vec<(Variable, Value)> = copies
            .iter()
            .map(|&(dst, src)| (dst, builder.use_var(src)))
            .collect();
        for (dst, val) in values {
            builder.def_var(dst, val);
        }
    }

    const AGG_ARENA_DATA_CAPACITY: i64 = 1_048_576 - 8;

    fn clif_bump_alloc(
        obj_module: &mut ObjectModule,
        builder: &mut FunctionBuilder<'_>,
        data_id: DataId,
        alloc_bytes: i64,
    ) -> Value {
        let gv = obj_module.declare_data_in_func(data_id, builder.func);
        let base_ptr = builder.ins().global_value(types::I64, gv);
        let cursor = builder.ins().load(types::I64, MemFlags::new(), base_ptr, 0);
        let next_cursor = builder.ins().iadd_imm(cursor, alloc_bytes);
        let wrap = builder
            .ins()
            .icmp(IntCC::UnsignedLessThan, next_cursor, cursor);
        builder.ins().trapnz(wrap, TrapCode::unwrap_user(0x15));
        let oob = builder.ins().icmp_imm(
            IntCC::UnsignedGreaterThan,
            next_cursor,
            AGG_ARENA_DATA_CAPACITY,
        );
        builder.ins().trapnz(oob, TrapCode::unwrap_user(0x15));
        builder
            .ins()
            .store(MemFlags::new(), next_cursor, base_ptr, 0);
        let data_start = builder.ins().iadd_imm(base_ptr, 8);
        builder.ins().iadd(data_start, cursor)
    }

    fn lower_function(
        module: &UpqModule,
        arena: &UpqFunctionArena,
        decl: &DeclaredFn,
        declared: &BTreeMap<u64, DeclaredFn>,
        agg_arena_id: Option<DataId>,
        obj_module: &mut ObjectModule,
        func: &mut cranelift_codegen::ir::Function,
        fn_builder_ctx: &mut FunctionBuilderContext,
    ) -> Result<(), String> {
        let mut builder = FunctionBuilder::new(func, fn_builder_ctx);

        let block_count = if arena.block_spans.is_empty() {
            1
        } else {
            arena.block_spans.len()
        };
        let clif_blocks: Vec<Block> = (0..block_count).map(|_| builder.create_block()).collect();

        builder.append_block_params_for_function_params(clif_blocks[0]);
        let entry_params: Vec<Value> = builder.block_params(clif_blocks[0]).to_vec();

        let node_count = u32::try_from(arena.nodes.len())
            .map_err(|_| format!("node count exceeds u32 in `{}`", decl.name))?;
        for idx in 0..node_count {
            builder.declare_var(Variable::from_u32(idx), types::I64);
        }

        let block_ranges: Vec<(usize, usize)> = if arena.block_spans.is_empty() {
            vec![(0, arena.nodes.len())]
        } else {
            arena
                .block_spans
                .iter()
                .map(|span| {
                    let start = span.node_start as usize;
                    (start, start + (span.node_len as usize))
                })
                .collect()
        };

        for (blk_idx, &(start, end)) in block_ranges.iter().enumerate() {
            builder.switch_to_block(clif_blocks[blk_idx]);
            let cur_block = u32::try_from(blk_idx)
                .map_err(|_| format!("block index exceeds u32 in `{}`", decl.name))?;
            let mut terminated = false;

            for node_idx in start..end {
                if terminated {
                    break;
                }
                let node = arena.nodes[node_idx];
                let op = node.opcode().ok_or_else(|| {
                    format!(
                        "invalid UPQ opcode {:#04x} in `{}` node {node_idx}",
                        node.op, decl.name
                    )
                })?;
                let dst_var = Variable::from_u32(
                    u32::try_from(node_idx)
                        .map_err(|_| format!("node index exceeds u32 in `{}`", decl.name))?,
                );

                match op {
                    OpCode::Nop
                    | OpCode::Phi
                    | OpCode::Assume
                    | OpCode::ProofWitness
                    | OpCode::GhostEval
                    | OpCode::CostTick
                    | OpCode::PotentialShift
                    | OpCode::EndLoan
                    | OpCode::Drop => {}

                    OpCode::Fence => {
                        builder.ins().fence();
                    }

                    OpCode::ConstUnit
                    | OpCode::ZeroInit
                    | OpCode::StackSlot
                    | OpCode::ZoneBridge => {
                        let z = builder.ins().iconst(types::I64, 0);
                        builder.def_var(dst_var, z);
                    }

                    OpCode::Param => {
                        let param_idx = node.a as usize;
                        let &val = entry_params.get(param_idx).ok_or_else(|| {
                            format!(
                                "Param({param_idx}) out of bounds (param_count={}) in `{}`",
                                entry_params.len(),
                                decl.name
                            )
                        })?;
                        let abi_ty = decl
                            .param_tys
                            .get(param_idx)
                            .copied()
                            .unwrap_or(ClifAbiTy::I64);
                        let slot_val = abi_val_to_i64_slot(&mut builder, val, abi_ty);
                        builder.def_var(dst_var, slot_val);
                    }

                    OpCode::ConstInt => {
                        let imm = node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64;
                        let val = builder.ins().iconst(types::I64, imm);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::ConstBool => {
                        let imm = i64::from(node.a != 0);
                        let val = builder.ins().iconst(types::I64, imm);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::IAdd
                    | OpCode::ISub
                    | OpCode::IMul
                    | OpCode::IDivS
                    | OpCode::IDivU
                    | OpCode::IRemS
                    | OpCode::IRemU
                    | OpCode::BitAnd
                    | OpCode::BitOr
                    | OpCode::BitXor
                    | OpCode::Shl
                    | OpCode::ShrS
                    | OpCode::ShrU => {
                        let lhs_var = node_var(arena, node_idx, node.a)?;
                        let rhs_var = node_var(arena, node_idx, node.b)?;
                        let lhs = builder.use_var(lhs_var);
                        let rhs = builder.use_var(rhs_var);
                        let res = match op {
                            OpCode::IAdd => builder.ins().iadd(lhs, rhs),
                            OpCode::ISub => builder.ins().isub(lhs, rhs),
                            OpCode::IMul => builder.ins().imul(lhs, rhs),
                            OpCode::IDivS => builder.ins().sdiv(lhs, rhs),
                            OpCode::IDivU => builder.ins().udiv(lhs, rhs),
                            OpCode::IRemS => builder.ins().srem(lhs, rhs),
                            OpCode::IRemU => builder.ins().urem(lhs, rhs),
                            OpCode::BitAnd => builder.ins().band(lhs, rhs),
                            OpCode::BitOr => builder.ins().bor(lhs, rhs),
                            OpCode::BitXor => builder.ins().bxor(lhs, rhs),
                            OpCode::Shl => builder.ins().ishl(lhs, rhs),
                            OpCode::ShrS => builder.ins().sshr(lhs, rhs),
                            OpCode::ShrU => builder.ins().ushr(lhs, rhs),
                            _ => unreachable!(),
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::INeg | OpCode::BitNot => {
                        let src = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let res = match op {
                            OpCode::INeg => builder.ins().ineg(src),
                            OpCode::BitNot => builder.ins().bnot(src),
                            _ => unreachable!(),
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::ConstFloat => {
                        let raw_bits = node.imm64().unwrap_or_else(|| u64::from(node.a));
                        let canonical = if f64::from_bits(raw_bits).is_nan() {
                            CANONICAL_QNAN_F64_BITS
                        } else {
                            raw_bits
                        };
                        let val = builder.ins().iconst(types::I64, canonical as i64);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::FAdd | OpCode::FSub | OpCode::FMul | OpCode::FDiv => {
                        let lhs_i = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let rhs_i = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let lhs = builder.ins().bitcast(types::F64, MemFlags::new(), lhs_i);
                        let rhs = builder.ins().bitcast(types::F64, MemFlags::new(), rhs_i);
                        let f_res = match op {
                            OpCode::FAdd => builder.ins().fadd(lhs, rhs),
                            OpCode::FSub => builder.ins().fsub(lhs, rhs),
                            OpCode::FMul => builder.ins().fmul(lhs, rhs),
                            OpCode::FDiv => builder.ins().fdiv(lhs, rhs),
                            _ => unreachable!(),
                        };
                        let res = canon_f64_to_i64_slot(&mut builder, f_res);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::FNeg => {
                        let src_i = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let src_f = builder.ins().bitcast(types::F64, MemFlags::new(), src_i);
                        let neg_f = builder.ins().fneg(src_f);
                        let res = builder.ins().bitcast(types::I64, MemFlags::new(), neg_f);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::FCmp => {
                        let pred = CmpPred::from_u32(node.c).ok_or_else(|| {
                            format!(
                                "invalid FCmp predicate {} in `{}` node {node_idx}",
                                node.c, decl.name
                            )
                        })?;
                        let lhs_i = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let rhs_i = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let lhs = builder.ins().bitcast(types::F64, MemFlags::new(), lhs_i);
                        let rhs = builder.ins().bitcast(types::F64, MemFlags::new(), rhs_i);
                        let cmp_i8 = builder.ins().fcmp(map_float_cmp_pred(pred), lhs, rhs);
                        let res = builder.ins().uextend(types::I64, cmp_i8);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::IntToFloat => {
                        let src = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let fval = builder.ins().fcvt_from_sint(types::F64, src);
                        let res = builder.ins().bitcast(types::I64, MemFlags::new(), fval);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::FloatToInt => {
                        let src_i = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let src_f = builder.ins().bitcast(types::F64, MemFlags::new(), src_i);
                        let res = builder.ins().fcvt_to_sint(types::I64, src_f);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::SExt => {
                        let src = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let src_ty = arena.types.get(node.a as usize).copied().unwrap_or(TY_I64);
                        let width = resolve_cast_width_bits(&module.types, src_ty, node.b);
                        let res = match width {
                            1 => {
                                let shift = builder.ins().iconst(types::I64, 63);
                                let shl = builder.ins().ishl(src, shift);
                                builder.ins().sshr(shl, shift)
                            }
                            8 => {
                                let narrow = builder.ins().ireduce(types::I8, src);
                                builder.ins().sextend(types::I64, narrow)
                            }
                            16 => {
                                let narrow = builder.ins().ireduce(types::I16, src);
                                builder.ins().sextend(types::I64, narrow)
                            }
                            32 => {
                                let narrow = builder.ins().ireduce(types::I32, src);
                                builder.ins().sextend(types::I64, narrow)
                            }
                            _ => src,
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::ZExt | OpCode::Trunc => {
                        let src = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let target_ty = arena.types.get(node_idx).copied().unwrap_or(TY_I64);
                        let width = if op == OpCode::ZExt {
                            let src_ty =
                                arena.types.get(node.a as usize).copied().unwrap_or(TY_I64);
                            let sw = resolve_cast_width_bits(&module.types, src_ty, 0);
                            if sw < 64 {
                                sw
                            } else {
                                resolve_cast_width_bits(&module.types, target_ty, node.b)
                            }
                        } else {
                            resolve_cast_width_bits(&module.types, target_ty, node.b)
                        };
                        let res = match width {
                            1 => {
                                let mask = builder.ins().iconst(types::I64, 1);
                                builder.ins().band(src, mask)
                            }
                            8 => {
                                let narrow = builder.ins().ireduce(types::I8, src);
                                builder.ins().uextend(types::I64, narrow)
                            }
                            16 => {
                                let narrow = builder.ins().ireduce(types::I16, src);
                                builder.ins().uextend(types::I64, narrow)
                            }
                            32 => {
                                let narrow = builder.ins().ireduce(types::I32, src);
                                builder.ins().uextend(types::I64, narrow)
                            }
                            _ => src,
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::BitCast => {
                        let src = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let as_f64 = builder.ins().bitcast(types::F64, MemFlags::new(), src);
                        let res = builder.ins().bitcast(types::I64, MemFlags::new(), as_f64);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::Load | OpCode::Dup => {
                        let src_var = node_var(arena, node_idx, node.a)?;
                        let src = builder.use_var(src_var);
                        let is_stack_slot = op == OpCode::Dup
                            || arena.nodes.get(node.a as usize).and_then(|n| n.opcode())
                                == Some(OpCode::StackSlot);
                        let val = if is_stack_slot {
                            src
                        } else {
                            builder.ins().load(types::I64, MemFlags::new(), src, 0)
                        };
                        builder.def_var(dst_var, val);
                    }

                    OpCode::Store => {
                        let target_var = node_var(arena, node_idx, node.a)?;
                        let val_var = node_var(arena, node_idx, node.b)?;
                        let val = builder.use_var(val_var);
                        let is_stack_slot =
                            arena.nodes.get(node.a as usize).and_then(|n| n.opcode())
                                == Some(OpCode::StackSlot);
                        if is_stack_slot {
                            builder.def_var(target_var, val);
                        } else {
                            let ptr = builder.use_var(target_var);
                            builder.ins().store(MemFlags::new(), val, ptr, 0);
                        }
                    }

                    OpCode::ICmp => {
                        let pred = CmpPred::from_u32(node.c).ok_or_else(|| {
                            format!(
                                "invalid ICmp predicate {} in `{}` node {node_idx}",
                                node.c, decl.name
                            )
                        })?;
                        let lhs_var = node_var(arena, node_idx, node.a)?;
                        let rhs_var = node_var(arena, node_idx, node.b)?;
                        let lhs = builder.use_var(lhs_var);
                        let rhs = builder.use_var(rhs_var);
                        let cmp_i8 = builder.ins().icmp(map_cmp_pred(pred), lhs, rhs);
                        let res = builder.ins().uextend(types::I64, cmp_i8);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::Select | OpCode::CtSelect => {
                        let cond = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let then_val = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let else_val = builder.use_var(node_var(arena, node_idx, node.c)?);
                        let cond_bool = builder.ins().icmp_imm(IntCC::NotEqual, cond, 0);
                        let res = if op == OpCode::Select {
                            builder.ins().select(cond_bool, then_val, else_val)
                        } else {
                            // Constant-time branchless bitwise select:
                            // mask = 0 - (cond != 0); (then_val & mask) | (else_val & ~mask)
                            let cond_u64 = builder.ins().uextend(types::I64, cond_bool);
                            let mask = builder.ins().ineg(cond_u64);
                            let not_mask = builder.ins().bnot(mask);
                            let masked_then = builder.ins().band(then_val, mask);
                            let masked_else = builder.ins().band(else_val, not_mask);
                            builder.ins().bor(masked_then, masked_else)
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::StructNew | OpCode::TupleNew => {
                        let data_id = agg_arena_id.ok_or_else(|| {
                            format!("missing aggregate BSS arena in `{}`", decl.name)
                        })?;
                        let field_ids =
                            crate::backend_common::decode_agg_or_enum_operands(arena, node, op)?;
                        let alloc_bytes =
                            i64::try_from(field_ids.len().max(1).saturating_mul(8))
                                .map_err(|_| format!("aggregate too large in `{}`", decl.name))?;
                        let ptr = clif_bump_alloc(obj_module, &mut builder, data_id, alloc_bytes);
                        for (i, field_id) in field_ids.into_iter().enumerate() {
                            let fvar = node_var(arena, node_idx, field_id)?;
                            let fval = builder.use_var(fvar);
                            let off = i32::try_from(i.saturating_mul(8))
                                .map_err(|_| format!("field offset overflow in `{}`", decl.name))?;
                            builder.ins().store(MemFlags::new(), fval, ptr, off);
                        }
                        builder.def_var(dst_var, ptr);
                    }

                    OpCode::StructProj | OpCode::TupleProj => {
                        let base_var = node_var(arena, node_idx, node.a)?;
                        let base_ptr = builder.use_var(base_var);
                        let off =
                            i32::try_from((node.b as usize).saturating_mul(8)).map_err(|_| {
                                format!("projection offset overflow in `{}`", decl.name)
                            })?;
                        let val = builder
                            .ins()
                            .load(types::I64, MemFlags::new(), base_ptr, off);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::FieldAddr => {
                        let base_ptr = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let off = i64::from(node.b).saturating_mul(8);
                        let addr = builder.ins().iadd_imm(base_ptr, off);
                        builder.def_var(dst_var, addr);
                    }

                    OpCode::Alloc => {
                        let data_id = agg_arena_id.ok_or_else(|| {
                            format!("missing aggregate BSS arena in `{}`", decl.name)
                        })?;
                        let words = i64::from(node.a.max(1));
                        let ptr = clif_bump_alloc(obj_module, &mut builder, data_id, words * 8);
                        builder.def_var(dst_var, ptr);
                    }

                    OpCode::EnumNew => {
                        let data_id = agg_arena_id.ok_or_else(|| {
                            format!("missing aggregate BSS arena in `{}`", decl.name)
                        })?;
                        let payload_ids = crate::backend_common::decode_agg_or_enum_operands(
                            arena,
                            node,
                            OpCode::EnumNew,
                        )?;
                        let alloc_bytes =
                            i64::try_from(payload_ids.len().saturating_add(1).saturating_mul(8))
                                .map_err(|_| format!("enum too large in `{}`", decl.name))?;
                        let ptr = clif_bump_alloc(obj_module, &mut builder, data_id, alloc_bytes);
                        let tag_val = builder.ins().iconst(types::I64, i64::from(node.a));
                        builder.ins().store(MemFlags::new(), tag_val, ptr, 0);
                        for (i, field_id) in payload_ids.into_iter().enumerate() {
                            let fvar = node_var(arena, node_idx, field_id)?;
                            let fval = builder.use_var(fvar);
                            let off = i32::try_from((i + 1).saturating_mul(8))
                                .map_err(|_| format!("enum offset overflow in `{}`", decl.name))?;
                            builder.ins().store(MemFlags::new(), fval, ptr, off);
                        }
                        builder.def_var(dst_var, ptr);
                    }

                    OpCode::EnumTag => {
                        let base_ptr = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let tag = builder.ins().load(types::I64, MemFlags::new(), base_ptr, 0);
                        builder.def_var(dst_var, tag);
                    }

                    OpCode::EnumPayload => {
                        let base_ptr = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let off =
                            i32::try_from((node.b as usize).saturating_add(1).saturating_mul(8))
                                .map_err(|_| {
                                    format!("EnumPayload offset overflow in `{}`", decl.name)
                                })?;
                        let val = builder
                            .ins()
                            .load(types::I64, MemFlags::new(), base_ptr, off);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::ArrayNew => {
                        let data_id = agg_arena_id.ok_or_else(|| {
                            format!("missing aggregate BSS arena in `{}`", decl.name)
                        })?;
                        let elem_ids = crate::backend_common::decode_agg_or_enum_operands(
                            arena,
                            node,
                            OpCode::ArrayNew,
                        )?;
                        let len_i64 = i64::try_from(elem_ids.len())
                            .map_err(|_| format!("array too large in `{}`", decl.name))?;
                        let alloc_bytes = (2 + len_i64).saturating_mul(8);
                        let ptr = clif_bump_alloc(obj_module, &mut builder, data_id, alloc_bytes);
                        let data_ptr = builder.ins().iadd_imm(ptr, 16);
                        let len_val = builder.ins().iconst(types::I64, len_i64);
                        builder.ins().store(MemFlags::new(), data_ptr, ptr, 0);
                        builder.ins().store(MemFlags::new(), len_val, ptr, 8);
                        for (i, eid) in elem_ids.into_iter().enumerate() {
                            let evar = node_var(arena, node_idx, eid)?;
                            let eval = builder.use_var(evar);
                            let off = i32::try_from((i + 2).saturating_mul(8))
                                .map_err(|_| format!("array offset overflow in `{}`", decl.name))?;
                            builder.ins().store(MemFlags::new(), eval, ptr, off);
                        }
                        builder.def_var(dst_var, ptr);
                    }

                    OpCode::IndexAddr => {
                        let base_ptr = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let idx_val = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let slice_len =
                            builder.ins().load(types::I64, MemFlags::new(), base_ptr, 8);
                        let oob =
                            builder
                                .ins()
                                .icmp(IntCC::UnsignedGreaterThan, idx_val, slice_len);
                        builder.ins().trapnz(oob, TrapCode::unwrap_user(0x15));
                        let data_ptr = builder.ins().load(types::I64, MemFlags::new(), base_ptr, 0);
                        let byte_off = builder.ins().ishl_imm(idx_val, 3);
                        let addr = builder.ins().iadd(data_ptr, byte_off);
                        builder.def_var(dst_var, addr);
                    }

                    OpCode::SliceNew => {
                        let data_id = agg_arena_id.ok_or_else(|| {
                            format!("missing aggregate BSS arena in `{}`", decl.name)
                        })?;
                        let base_val = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let new_len = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let base_node = arena.nodes.get(node.a as usize).copied();
                        let data_ptr = match base_node.and_then(|n| n.opcode()) {
                            Some(OpCode::IndexAddr) => {
                                let idx_node = base_node.expect("checked Some");
                                let parent_slice =
                                    builder.use_var(node_var(arena, node_idx, idx_node.a)?);
                                let offset =
                                    builder.use_var(node_var(arena, node_idx, idx_node.b)?);
                                let parent_len = builder.ins().load(
                                    types::I64,
                                    MemFlags::new(),
                                    parent_slice,
                                    8,
                                );
                                let remaining = builder.ins().isub(parent_len, offset);
                                let oob = builder.ins().icmp(
                                    IntCC::UnsignedGreaterThan,
                                    new_len,
                                    remaining,
                                );
                                builder.ins().trapnz(oob, TrapCode::unwrap_user(0x15));
                                base_val
                            }
                            Some(OpCode::FieldAddr | OpCode::Alloc) => {
                                let neg = builder.ins().icmp_imm(IntCC::SignedLessThan, new_len, 0);
                                builder.ins().trapnz(neg, TrapCode::unwrap_user(0x15));
                                base_val
                            }
                            _ => {
                                // Slice-of-slice: validate new_len <= parent_len and forward parent data_ptr.
                                let parent_len =
                                    builder.ins().load(types::I64, MemFlags::new(), base_val, 8);
                                let oob = builder.ins().icmp(
                                    IntCC::UnsignedGreaterThan,
                                    new_len,
                                    parent_len,
                                );
                                builder.ins().trapnz(oob, TrapCode::unwrap_user(0x15));
                                builder.ins().load(types::I64, MemFlags::new(), base_val, 0)
                            }
                        };
                        let ptr = clif_bump_alloc(obj_module, &mut builder, data_id, 16);
                        builder.ins().store(MemFlags::new(), data_ptr, ptr, 0);
                        builder.ins().store(MemFlags::new(), new_len, ptr, 8);
                        builder.def_var(dst_var, ptr);
                    }

                    OpCode::SliceLen => {
                        let base_ptr = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let len_val = builder.ins().load(types::I64, MemFlags::new(), base_ptr, 8);
                        builder.def_var(dst_var, len_val);
                    }

                    OpCode::SliceGet => {
                        let base_ptr = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let idx_val = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let slice_len =
                            builder.ins().load(types::I64, MemFlags::new(), base_ptr, 8);
                        let oob = builder.ins().icmp(
                            IntCC::UnsignedGreaterThanOrEqual,
                            idx_val,
                            slice_len,
                        );
                        builder.ins().trapnz(oob, TrapCode::unwrap_user(0x15));
                        let data_ptr = builder.ins().load(types::I64, MemFlags::new(), base_ptr, 0);
                        let byte_off = builder.ins().ishl_imm(idx_val, 3);
                        let elem_addr = builder.ins().iadd(data_ptr, byte_off);
                        let val = builder
                            .ins()
                            .load(types::I64, MemFlags::new(), elem_addr, 0);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::SliceSet => {
                        let base_ptr = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let idx_val = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let new_val = builder.use_var(node_var(arena, node_idx, node.c)?);
                        let slice_len =
                            builder.ins().load(types::I64, MemFlags::new(), base_ptr, 8);
                        let oob = builder.ins().icmp(
                            IntCC::UnsignedGreaterThanOrEqual,
                            idx_val,
                            slice_len,
                        );
                        builder.ins().trapnz(oob, TrapCode::unwrap_user(0x15));
                        let data_ptr = builder.ins().load(types::I64, MemFlags::new(), base_ptr, 0);
                        let byte_off = builder.ins().ishl_imm(idx_val, 3);
                        let elem_addr = builder.ins().iadd(data_ptr, byte_off);
                        builder.ins().store(MemFlags::new(), new_val, elem_addr, 0);
                        let zero = builder.ins().iconst(types::I64, 0);
                        builder.def_var(dst_var, zero);
                    }

                    OpCode::ConstSym => {
                        if let Some(s) = (node.b == 0)
                            .then(|| module.resolve_str_lit(node.a))
                            .flatten()
                        {
                            let data_id = agg_arena_id.ok_or_else(|| {
                                format!("missing aggregate BSS arena in `{}`", decl.name)
                            })?;
                            let bytes = s.as_bytes();
                            let len_i64 = i64::try_from(bytes.len()).unwrap_or(0);
                            let ptr = clif_bump_alloc(
                                obj_module,
                                &mut builder,
                                data_id,
                                (2 + len_i64).saturating_mul(8),
                            );
                            let data_ptr = builder.ins().iadd_imm(ptr, 16);
                            let len_val = builder.ins().iconst(types::I64, len_i64);
                            builder.ins().store(MemFlags::new(), data_ptr, ptr, 0);
                            builder.ins().store(MemFlags::new(), len_val, ptr, 8);
                            for (i, &b) in bytes.iter().enumerate() {
                                let bval = builder.ins().iconst(types::I64, i64::from(b));
                                let off = i32::try_from((i + 2).saturating_mul(8)).unwrap_or(16);
                                builder.ins().store(MemFlags::new(), bval, ptr, off);
                            }
                            builder.def_var(dst_var, ptr);
                        } else {
                            let val = if node.b == 0 {
                                i64::from(node.a)
                            } else {
                                ((u64::from(node.b) << 32) | u64::from(node.a)) as i64
                            };
                            let c = builder.ins().iconst(types::I64, val);
                            builder.def_var(dst_var, c);
                        }
                    }

                    OpCode::MemCopy => {
                        let dst = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let src = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let src_ptr = builder.ins().load(types::I64, MemFlags::new(), src, 0);
                        let dst_ptr = builder.ins().load(types::I64, MemFlags::new(), dst, 0);
                        let src_len = builder.ins().load(types::I64, MemFlags::new(), src, 8);
                        let dst_len = builder.ins().load(types::I64, MemFlags::new(), dst, 8);
                        let src_neg = builder.ins().icmp_imm(IntCC::SignedLessThan, src_len, 0);
                        builder.ins().trapnz(src_neg, TrapCode::unwrap_user(0x15));
                        let dst_neg = builder.ins().icmp_imm(IntCC::SignedLessThan, dst_len, 0);
                        builder.ins().trapnz(dst_neg, TrapCode::unwrap_user(0x15));
                        let oob = builder
                            .ins()
                            .icmp(IntCC::UnsignedGreaterThan, src_len, dst_len);
                        builder.ins().trapnz(oob, TrapCode::unwrap_user(0x15));
                        let bytes = builder.ins().ishl_imm(src_len, 3);
                        builder.call_memmove(obj_module.target_config(), dst_ptr, src_ptr, bytes);
                        let zero = builder.ins().iconst(types::I64, 0);
                        builder.def_var(dst_var, zero);
                    }

                    OpCode::Switch => {
                        let scrut = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let table = arena.ext_slice(node.b, node.c).ok_or_else(|| {
                            format!("Switch ExtSlice out of bounds in `{}`", decl.name)
                        })?;
                        let (default_idx, pairs) = if table.len() % 2 == 1 {
                            (table[0] as usize, &table[1..])
                        } else {
                            (0usize, table)
                        };
                        let default_blk =
                            resolve_block(&clif_blocks, default_idx, &decl.name, "Switch default")?;
                        let mut sw = cranelift_frontend::Switch::new();
                        for pair in pairs.as_chunks::<2>().0 {
                            let val = i64::from(pair[0] as i32) as u128;
                            let target_blk = resolve_block(
                                &clif_blocks,
                                pair[1] as usize,
                                &decl.name,
                                "Switch arm",
                            )?;
                            sw.set_entry(val, target_blk);
                        }
                        sw.emit(&mut builder, scrut, default_blk);
                        terminated = true;
                    }

                    OpCode::Jump => {
                        let target_idx = node.a as usize;
                        let target_blk =
                            resolve_block(&clif_blocks, target_idx, &decl.name, "Jump")?;
                        let copies = collect_phi_copies(arena, cur_block, target_idx)?;
                        emit_parallel_phi_copies(&mut builder, &copies);
                        builder.ins().jump(target_blk, &[]);
                        terminated = true;
                    }

                    OpCode::Branch => {
                        let cond_var = node_var(arena, node_idx, node.a)?;
                        let then_idx = node.b as usize;
                        let else_idx = node.c as usize;
                        let then_blk =
                            resolve_block(&clif_blocks, then_idx, &decl.name, "Branch then")?;
                        let else_blk =
                            resolve_block(&clif_blocks, else_idx, &decl.name, "Branch else")?;

                        let then_copies = collect_phi_copies(arena, cur_block, then_idx)?;
                        let else_copies = collect_phi_copies(arena, cur_block, else_idx)?;
                        let cond = builder.use_var(cond_var);

                        let then_edge = if then_copies.is_empty() {
                            then_blk
                        } else {
                            builder.create_block()
                        };
                        let else_edge = if else_copies.is_empty() {
                            else_blk
                        } else {
                            builder.create_block()
                        };

                        builder.ins().brif(cond, then_edge, &[], else_edge, &[]);

                        if !then_copies.is_empty() {
                            builder.switch_to_block(then_edge);
                            emit_parallel_phi_copies(&mut builder, &then_copies);
                            builder.ins().jump(then_blk, &[]);
                        }
                        if !else_copies.is_empty() {
                            builder.switch_to_block(else_edge);
                            emit_parallel_phi_copies(&mut builder, &else_copies);
                            builder.ins().jump(else_blk, &[]);
                        }
                        terminated = true;
                    }

                    OpCode::Call | OpCode::TailCall => {
                        let callee_id = u64::from(node.a);
                        let callee = declared.get(&callee_id).ok_or_else(|| {
                            format!(
                                "unresolved callee fn_def_id={callee_id} called from `{}`",
                                decl.name
                            )
                        })?;
                        let arg_ids: Vec<u32> = match node.meta_decoded().operand_enc() {
                            OperandEnc::ExtSlice => arena
                                .ext_slice(node.b, node.c)
                                .ok_or_else(|| {
                                    format!(
                                        "invalid ext_operands slice ({}, {}) in `{}`",
                                        node.b, node.c, decl.name
                                    )
                                })?
                                .to_vec(),
                            _ => [node.b, node.c]
                                .into_iter()
                                .take(callee.param_tys.len())
                                .filter(|&id| id != NodeId::NONE.raw())
                                .collect(),
                        };
                        if arg_ids.len() != callee.param_tys.len() {
                            return Err(format!(
                                "call arity mismatch in `{}` calling `{}`: expected {}, got {}",
                                decl.name,
                                callee.name,
                                callee.param_tys.len(),
                                arg_ids.len()
                            ));
                        }
                        let mut arg_vals = Vec::with_capacity(arg_ids.len());
                        for (arg_idx, arg_id) in arg_ids.into_iter().enumerate() {
                            let arg_var = node_var(arena, node_idx, arg_id)?;
                            let raw = builder.use_var(arg_var);
                            let abi_ty = callee
                                .param_tys
                                .get(arg_idx)
                                .copied()
                                .unwrap_or(ClifAbiTy::I64);
                            arg_vals.push(i64_slot_to_abi_val(&mut builder, raw, abi_ty));
                        }
                        let local_callee =
                            obj_module.declare_func_in_func(callee.func_id, builder.func);
                        let call_inst = builder.ins().call(local_callee, &arg_vals);
                        let ret_val = match (
                            builder.inst_results(call_inst).first().copied(),
                            callee.ret_ty,
                        ) {
                            (Some(v), Some(rt)) => abi_val_to_i64_slot(&mut builder, v, rt),
                            (None, None) => builder.ins().iconst(types::I64, 0),
                            (None, Some(rt)) => {
                                return Err(format!(
                                    "call to `{}` expected return type {:?} but produced no value in `{}`",
                                    callee.name, rt, decl.name
                                ));
                            }
                            (Some(_), None) => {
                                return Err(format!(
                                    "void call to `{}` unexpectedly produced a value in `{}`",
                                    callee.name, decl.name
                                ));
                            }
                        };
                        builder.def_var(dst_var, ret_val);

                        if op == OpCode::TailCall {
                            if let Some(rt) = decl.ret_ty {
                                let abi_ret = i64_slot_to_abi_val(&mut builder, ret_val, rt);
                                builder.ins().return_(&[abi_ret]);
                            } else {
                                builder.ins().return_(&[]);
                            }
                            terminated = true;
                        }
                    }

                    OpCode::Return => {
                        if let Some(rt) = decl.ret_ty {
                            let ret_val = if node.a == NodeId::NONE.raw() {
                                builder.ins().iconst(types::I64, 0)
                            } else {
                                let ret_var = node_var(arena, node_idx, node.a)?;
                                builder.use_var(ret_var)
                            };
                            let abi_ret = i64_slot_to_abi_val(&mut builder, ret_val, rt);
                            builder.ins().return_(&[abi_ret]);
                        } else {
                            builder.ins().return_(&[]);
                        }
                        terminated = true;
                    }

                    OpCode::Assert => {
                        let cond_var = node_var(arena, node_idx, node.a)?;
                        let cond = builder.use_var(cond_var);
                        builder.ins().trapz(cond, TrapCode::unwrap_user(1));
                    }

                    OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => {
                        builder.ins().trap(TrapCode::unwrap_user(1));
                        terminated = true;
                    }

                    OpCode::CallIndirect
                    | OpCode::FRem
                    | OpCode::BorrowShared
                    | OpCode::BorrowMut
                    | OpCode::DropReuse
                    | OpCode::ReuseConstruct
                    | OpCode::CowCheck
                    | OpCode::EffPerform
                    | OpCode::EffHandle
                    | OpCode::EffResume
                    | OpCode::EvidenceGet
                    | OpCode::EvidencePush
                    | OpCode::EvidencePop
                    | OpCode::ClosureNew
                    | OpCode::ClosureEnv
                    | OpCode::EpochBarrier
                    | OpCode::CtDeclassify
                    | OpCode::VecSplat
                    | OpCode::VecLoad
                    | OpCode::VecStore
                    | OpCode::VecBinOp
                    | OpCode::VecReduce
                    | OpCode::VecShuffle => {
                        return Err(format!(
                            "unsupported UPQ opcode {} in `{}` node {node_idx}",
                            op.name(),
                            decl.name
                        ));
                    }
                }
            }

            if !terminated {
                if blk_idx + 1 < clif_blocks.len() {
                    let copies = collect_phi_copies(arena, cur_block, blk_idx + 1)?;
                    emit_parallel_phi_copies(&mut builder, &copies);
                    builder.ins().jump(clif_blocks[blk_idx + 1], &[]);
                } else if let Some(rt) = decl.ret_ty {
                    let zero = builder.ins().iconst(types::I64, 0);
                    let abi_zero = i64_slot_to_abi_val(&mut builder, zero, rt);
                    builder.ins().return_(&[abi_zero]);
                } else {
                    builder.ins().return_(&[]);
                }
            }
        }

        builder.seal_all_blocks();
        builder.finalize();
        Ok(())
    }

    /// Parses `bytes` with `object` and returns a structural ELF64 summary.
    pub(super) fn inspect_object(bytes: &[u8]) -> Result<VerifiedObjectSummary, String> {
        let obj_file = object::File::parse(bytes)
            .map_err(|e| format!("failed to parse Cranelift object bytes: {e}"))?;

        let architecture = format!("{:?}", obj_file.architecture());

        let text_section = obj_file
            .section_by_name(".text")
            .or_else(|| obj_file.section_by_name("__text"))
            .ok_or_else(|| "emitted object is missing `.text` section".to_string())?;
        let text_bytes = usize::try_from(text_section.size())
            .map_err(|_| "`.text` section size exceeds usize".to_string())?;

        let mut exported_symbols = Vec::new();
        for sym in obj_file.symbols() {
            if sym.is_definition()
                && sym.is_global()
                && let Ok(name) = sym.name()
                && !name.is_empty()
            {
                exported_symbols.push(name.to_string());
            }
        }
        exported_symbols.sort();
        exported_symbols.dedup();

        Ok(VerifiedObjectSummary {
            architecture,
            text_bytes,
            exported_symbols,
        })
    }
}
